import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../ssh', () => ({
  ssh: { writeExecute: vi.fn(), writeRollback: vi.fn() },
  toSshError: (error: unknown) => {
    const raw = (error ?? {}) as { code?: string; message?: string; hint?: string };
    return {
      code: raw.code ?? 'INTERNAL',
      message: raw.message ?? '操作失败',
      hint: raw.hint ?? '',
    };
  },
}));

import { ssh } from '../ssh';
import { executeWrite, guardState, rollbackAudit } from './store';

beforeEach(() => {
  vi.clearAllMocks();
  guardState.busy = false;
  guardState.error = '';
  guardState.errorHint = '';
  guardState.errorCode = '';
});

describe('guard store', () => {
  it('executes writes directly and records the backend error', async () => {
    vi.mocked(ssh.writeExecute).mockResolvedValueOnce({ auditId: 7, path: '/data/reports' });
    expect(await executeWrite('srv_1', 'mkdir', { dir: '/data', name: 'reports' })).toEqual({
      auditId: 7,
      path: '/data/reports',
    });
    expect(guardState.busy).toBe(false);
    expect(guardState.errorCode).toBe('');

    vi.mocked(ssh.writeExecute).mockRejectedValueOnce({
      code: 'WRITE_BUSY',
      message: '写操作正在进行。',
      hint: '等待当前操作结束后重试。',
    });
    expect(await executeWrite('srv_1', 'delete', { path: '/data/x' })).toBeNull();
    expect(guardState.errorCode).toBe('WRITE_BUSY');
    expect(guardState.error).toBe('写操作正在进行。');
  });

  it('passes transferId and channel through for uploads', async () => {
    vi.mocked(ssh.writeExecute).mockResolvedValueOnce({ auditId: 9, path: '/data' });
    const channel = { onmessage: null } as never;
    await executeWrite('srv_1', 'upload', { dir: '/data', files: [] }, { transferId: 'up-12345678', onEvent: channel });
    expect(ssh.writeExecute).toHaveBeenCalledWith(
      { serverId: 'srv_1', kind: 'upload', payload: { dir: '/data', files: [] }, transferId: 'up-12345678' },
      channel,
    );
  });

  it('rolls back audits and surfaces errors', async () => {
    vi.mocked(ssh.writeRollback).mockResolvedValueOnce({ auditId: 8, path: '/data/x' });
    expect(await rollbackAudit(7)).toBe(true);
    vi.mocked(ssh.writeRollback).mockRejectedValueOnce({
      code: 'INVALID_INPUT',
      message: '该操作已回退',
      hint: '请检查输入后重试。',
    });
    expect(await rollbackAudit(7)).toBe(false);
    expect(guardState.error).toBe('该操作已回退');
  });
});
