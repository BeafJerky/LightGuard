import { ref } from 'vue';
import type { Server } from '../types';
import { toSshError } from '../ssh';
import { ensureSudoElevation } from '../sudoElevation';
import {
  dockerApi,
  type DockerApi,
  type DockerSystemInput,
  type DockerWriteInput,
  type DockerWriteResult,
} from './api';

export interface DockerModalState {
  mode: 'confirm' | 'progress';
  kind: string;
  target: string;
}

/**
 * Docker 写操作：普通操作直接执行；删除 / 清理类先简单确认再执行。
 * 许可与预览已移除，后端只保留执行前校验、同机写锁与审计。
 */
export function useDockerWrite(server: Pick<Server, 'id'>, api: DockerApi = dockerApi) {
  const modal = ref<DockerModalState | null>(null);
  const busy = ref(false);
  const progress = ref<string[]>([]);
  const error = ref('');
  const done = ref<DockerWriteResult | null>(null);
  let activeInput: DockerWriteInput | null = null;

  function clearResult(): void {
    busy.value = false;
    progress.value = [];
    error.value = '';
    done.value = null;
  }

  async function execute(input: DockerWriteInput): Promise<DockerWriteResult | null> {
    if (busy.value) return null;
    clearResult();
    busy.value = true;
    try {
      const outcome = await api.writeExecute(server.id, input, (line) => {
        progress.value = [...progress.value, line].slice(-8);
      });
      done.value = outcome;
      if (outcome.result === 'failed') error.value = outcome.message;
      return outcome;
    } catch (caught) {
      error.value = toSshError(caught).message;
      return null;
    } finally {
      busy.value = false;
    }
  }

  async function run(input: DockerWriteInput): Promise<DockerWriteResult | null> {
    if (busy.value) return null;
    modal.value = null;
    activeInput = null;
    return execute(input);
  }

  async function runInModal(
    input: DockerWriteInput,
    display?: string,
  ): Promise<DockerWriteResult | null> {
    if (busy.value) return null;
    activeInput = input;
    modal.value = {
      mode: 'progress',
      kind: input.kind,
      target: display || input.target,
    };
    return execute(input);
  }

  function askConfirm(input: DockerWriteInput, display?: string): void {
    if (busy.value) return;
    clearResult();
    activeInput = input;
    modal.value = {
      mode: 'confirm',
      kind: input.kind,
      target: display || input.target,
    };
  }

  async function confirm(): Promise<DockerWriteResult | null> {
    const current = modal.value;
    const input = activeInput;
    if (!current || current.mode !== 'confirm' || !input || busy.value) return null;
    modal.value = { ...current, mode: 'progress' };
    return execute(input);
  }

  function close(): void {
    if (busy.value) return;
    modal.value = null;
    activeInput = null;
    clearResult();
  }

  return { modal, busy, progress, error, done, run, runInModal, askConfirm, confirm, close };
}

/**
 * Docker 系统级操作（服务启停、daemon.json）：直接执行，需要 sudo 时复用全局会话提权，
 * 提权成功后自动重试一次。
 */
export function useDockerSystem(server: Pick<Server, 'id'>, api: DockerApi = dockerApi) {
  const modal = ref<DockerModalState | null>(null);
  const busy = ref(false);
  const progress = ref<string[]>([]);
  const error = ref('');
  const errorCode = ref('');
  const done = ref<DockerWriteResult | null>(null);
  const sudoPending = ref(false);
  let request: DockerSystemInput | null = null;

  function close(): void {
    if (busy.value) return;
    modal.value = null;
    request = null;
    busy.value = false;
    progress.value = [];
    error.value = '';
    errorCode.value = '';
    done.value = null;
    sudoPending.value = false;
  }

  async function execute(): Promise<DockerWriteResult | null> {
    if (!request) return null;
    busy.value = true;
    let elevatedRetry = false;
    try {
      for (;;) {
        progress.value = [];
        error.value = '';
        errorCode.value = '';
        done.value = null;
        try {
          const outcome = await api.systemExecute(server.id, request, (line) => {
            progress.value = [...progress.value, line].slice(-8);
          });
          done.value = outcome;
          if (outcome.result === 'failed') error.value = outcome.message;
          return outcome;
        } catch (caught) {
          const failure = toSshError(caught);
          errorCode.value = failure.code;
          if (failure.code === 'SUDO_REQUIRED' && !elevatedRetry) {
            elevatedRetry = true;
            sudoPending.value = true;
            let elevation;
            try {
              elevation = await ensureSudoElevation(
                server.id,
                '该操作需要服务器账号的 sudo 权限，输入密码后将继续。',
              );
            } catch (elevationError) {
              error.value = toSshError(elevationError).message;
              return null;
            } finally {
              sudoPending.value = false;
            }
            if (!elevation) {
              error.value = '已取消 sudo 提权';
              return null;
            }
            if (!elevation.docker) {
              error.value = elevation.reasons.join('；') || '当前会话未开启容器提权。';
              return null;
            }
            continue;
          }
          error.value = failure.message;
          return null;
        }
      }
    } finally {
      busy.value = false;
      sudoPending.value = false;
    }
  }

  async function run(input: DockerSystemInput): Promise<DockerWriteResult | null> {
    request = input;
    busy.value = false;
    progress.value = [];
    error.value = '';
    errorCode.value = '';
    done.value = null;
    modal.value = {
      mode: 'progress',
      kind: input.kind,
      target: input.kind === 'daemon.update' ? 'daemon.json' : 'Docker 服务',
    };
    return execute();
  }

  return {
    modal,
    busy,
    progress,
    error,
    errorCode,
    done,
    sudoPending,
    run,
    close,
  };
}
