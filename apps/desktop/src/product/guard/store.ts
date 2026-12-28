import { reactive } from 'vue';
import type { Channel } from '@tauri-apps/api/core';
import { ssh, toSshError, type WriteKind, type WriteProgress, type WriteResult } from '../ssh';

export const guardState = reactive({
  busy: false,
  error: '',
  errorHint: '',
  errorCode: '',
});

function fail(error: unknown): void {
  const parsed = toSshError(error);
  guardState.error = parsed.message;
  guardState.errorHint = parsed.hint;
  guardState.errorCode = parsed.code;
}

function clearError(): void {
  guardState.error = '';
  guardState.errorHint = '';
  guardState.errorCode = '';
}

export async function executeWrite(
  serverId: string,
  kind: WriteKind,
  payload: Record<string, unknown>,
  options?: { transferId?: string; onEvent?: Channel<WriteProgress> },
): Promise<WriteResult | null> {
  guardState.busy = true;
  clearError();
  try {
    return await ssh.writeExecute(
      { serverId, kind, payload, transferId: options?.transferId },
      options?.onEvent,
    );
  } catch (error) {
    fail(error);
    return null;
  } finally {
    guardState.busy = false;
  }
}

export async function rollbackAudit(auditId: number): Promise<boolean> {
  guardState.busy = true;
  clearError();
  try {
    await ssh.writeRollback(auditId);
    return true;
  } catch (error) {
    fail(error);
    return false;
  } finally {
    guardState.busy = false;
  }
}
