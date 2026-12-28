import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { WriteResult } from '../../ssh';

vi.mock('../../guard/store', () => ({
  executeWrite: vi.fn(),
  guardState: { busy: false, error: '', errorHint: '', errorCode: '' },
}));

import { executeWrite, guardState } from '../../guard/store';
import { useWriteFlow } from './useWriteFlow';

beforeEach(() => {
  vi.clearAllMocks();
  guardState.error = '';
  guardState.errorHint = '';
  guardState.errorCode = '';
});

describe('useWriteFlow', () => {
  it('executes directly without a preview step', async () => {
    vi.mocked(executeWrite).mockResolvedValueOnce({ auditId: 3, path: '/data/new' } as WriteResult);
    const flow = useWriteFlow(() => 'srv_1', 'rename');
    const result = await flow.run({ path: '/data/old', newName: 'new' });
    expect(result).toEqual({ auditId: 3, path: '/data/new' });
    expect(executeWrite).toHaveBeenCalledWith('srv_1', 'rename', { path: '/data/old', newName: 'new' }, undefined);
    expect(flow.failure.value).toBeNull();
  });

  it('maps validation failures to an execute failure with the backend message', async () => {
    vi.mocked(executeWrite).mockImplementationOnce(async () => {
      guardState.error = '目标已存在：/data/x';
      guardState.errorHint = '请检查输入后重试。';
      guardState.errorCode = 'INVALID_INPUT';
      return null;
    });
    const flow = useWriteFlow(() => 'srv_1', 'mkdir');
    expect(await flow.run({ dir: '/data', name: 'x' })).toBeNull();
    expect(flow.failure.value).toEqual({
      kind: 'execute',
      message: '目标已存在：/data/x',
      hint: '请检查输入后重试。',
    });
  });

  it('classifies concurrent writes as busy and lost audits as risky', async () => {
    vi.mocked(executeWrite).mockImplementationOnce(async () => {
      guardState.error = '写操作正在进行。';
      guardState.errorHint = '等待当前操作结束后重试。';
      guardState.errorCode = 'WRITE_BUSY';
      return null;
    });
    const flow = useWriteFlow(() => 'srv_1', 'delete');
    await flow.run({ path: '/data/tmp' });
    expect(flow.failure.value?.kind).toBe('busy');

    vi.mocked(executeWrite).mockImplementationOnce(async () => {
      guardState.error = '删除已执行，但审计记录写入失败；本次操作可能已完成。';
      guardState.errorHint = '没有审计编号';
      guardState.errorCode = 'WRITE_FAILED';
      return null;
    });
    await flow.run({ path: '/data/tmp' });
    expect(flow.failure.value?.kind).toBe('lost-audit');
  });
});
