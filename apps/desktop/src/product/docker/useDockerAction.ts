import { ref } from 'vue';
import type { Server } from '../types';
import { toSshError } from '../ssh';
import {
  dockerApi,
  type DockerApi,
  type DockerSystemInput,
  type DockerWriteInput,
  type DockerWriteResult,
} from './api';

const MAX_AUTH_FAILURES = 3;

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
 * Docker 系统级操作（服务启停、daemon.json）：直接执行，需要 sudo 时弹授权框；
 * 失败后带密码重试。
 */
export function useDockerSystem(server: Pick<Server, 'id'>, api: DockerApi = dockerApi) {
  const modal = ref<DockerModalState | null>(null);
  const busy = ref(false);
  const progress = ref<string[]>([]);
  const error = ref('');
  const errorCode = ref('');
  const done = ref<DockerWriteResult | null>(null);
  const authOpen = ref(false);
  const authMessage = ref('');
  const authError = ref('');
  const authBusy = ref(false);
  const failures = ref(0);
  let request: DockerSystemInput | null = null;

  function resetAuth(): void {
    authOpen.value = false;
    authMessage.value = '';
    authError.value = '';
    authBusy.value = false;
    failures.value = 0;
  }

  function close(): void {
    if (busy.value) return;
    modal.value = null;
    request = null;
    busy.value = false;
    progress.value = [];
    error.value = '';
    errorCode.value = '';
    done.value = null;
    resetAuth();
  }

  async function execute(
    password: string | undefined,
    counted: boolean,
  ): Promise<DockerWriteResult | null> {
    if (!request) return null;
    busy.value = true;
    authBusy.value = password !== undefined;
    progress.value = [];
    error.value = '';
    errorCode.value = '';
    done.value = null;
    try {
      const outcome = await api.systemExecute(server.id, request, password, (line) => {
        progress.value = [...progress.value, line].slice(-8);
      });
      done.value = outcome;
      if (outcome.result === 'failed') error.value = outcome.message;
      resetAuth();
      return outcome;
    } catch (caught) {
      const failure = toSshError(caught);
      errorCode.value = failure.code;
      if (failure.code === 'SUDO_REQUIRED') {
        authMessage.value = '该操作需要服务器账号的 sudo 权限。';
        authOpen.value = true;
        return null;
      }
      if (failure.code === 'SUDO_FAILED') {
        if (failure.message.includes('没有 sudo 权限')) {
          resetAuth();
          error.value = failure.message;
          return null;
        }
        if (counted) failures.value += 1;
        if (failures.value >= MAX_AUTH_FAILURES) {
          resetAuth();
          error.value = '连续 3 次授权失败：请检查 sudo 权限或改用有权限的账号。';
          return null;
        }
        authMessage.value = '系统授权失败，请重新输入 sudo 密码。';
        authError.value = failure.message;
        authOpen.value = true;
        return null;
      }
      resetAuth();
      error.value = failure.message;
      return null;
    } finally {
      busy.value = false;
      authBusy.value = false;
    }
  }

  async function run(input: DockerSystemInput): Promise<DockerWriteResult | null> {
    resetAuth();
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
    return execute(undefined, false);
  }

  async function submit(password: string): Promise<boolean> {
    authError.value = '';
    if (!password) {
      authError.value = '请输入 sudo 密码';
      return false;
    }
    const outcome = await execute(password, true);
    return outcome !== null;
  }

  return {
    modal,
    busy,
    progress,
    error,
    errorCode,
    done,
    authOpen,
    authMessage,
    authError,
    authBusy,
    failures,
    run,
    submit,
    close,
  };
}
