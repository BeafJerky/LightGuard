import { computed, ref } from 'vue';
import type { Channel } from '@tauri-apps/api/core';
import { executeWrite, guardState } from '../../guard/store';
import type { WriteKind, WriteProgress, WriteResult } from '../../ssh';

export type WriteFailureKind = 'execute' | 'lost-audit' | 'busy';

export interface WriteFailure {
  kind: WriteFailureKind;
  message: string;
  hint: string;
}

const MAY_HAVE_RUN = /可能已完成|可能已执行|没有审计编号/;

function toFailure(code: string, message: string, hint: string): WriteFailure {
  if (code === 'WRITE_BUSY') return { kind: 'busy', message, hint };
  if (MAY_HAVE_RUN.test(`${message}${hint}`)) return { kind: 'lost-audit', message, hint };
  return { kind: 'execute', message, hint };
}

export function useWriteFlow(serverId: () => string, kind: WriteKind) {
  const failure = ref<WriteFailure | null>(null);
  const busy = computed(() => guardState.busy);

  async function run(
    payload: Record<string, unknown>,
    options?: { transferId?: string; onEvent?: Channel<WriteProgress> },
  ): Promise<WriteResult | null> {
    if (busy.value) return null;
    failure.value = null;
    const result = await executeWrite(serverId(), kind, payload, options);
    if (result) return result;
    if (guardState.errorCode || guardState.error) {
      failure.value = { kind: 'execute', message: guardState.error, hint: guardState.errorHint };
      if (guardState.errorCode) {
        failure.value = toFailure(guardState.errorCode, guardState.error, guardState.errorHint);
      }
    }
    return null;
  }

  function reset(): void {
    failure.value = null;
  }

  return { busy, failure, run, reset };
}
