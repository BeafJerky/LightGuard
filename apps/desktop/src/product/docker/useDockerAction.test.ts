import { describe, expect, it, vi } from 'vitest';
import type { DockerApi, DockerWriteResult } from './api';
import { useDockerSystem, useDockerWrite } from './useDockerAction';

function result(patch: Partial<DockerWriteResult> = {}): DockerWriteResult {
  return { auditId: 7, target: 'shop-web-1', result: 'success', message: '已完成', ...patch };
}

function api(overrides: Partial<DockerApi> = {}): DockerApi {
  return {
    available: true,
    capabilities: vi.fn(),
    overview: vi.fn(),
    containers: vi.fn(),
    containerDetail: vi.fn(),
    stats: vi.fn(),
    images: vi.fn(),
    registryConfig: vi.fn(),
    registrySearch: vi.fn(),
    writeExecute: vi.fn(),
    writeCancel: vi.fn(),
    systemExecute: vi.fn(),
    sudoStatus: vi.fn(),
    openContainerTerminal: vi.fn(),
    ...overrides,
  } as unknown as DockerApi;
}

describe('use docker write', () => {
  it('runs an ordinary write immediately without a dialog', async () => {
    const fake = api();
    vi.mocked(fake.writeExecute).mockResolvedValue(result());
    const hook = useDockerWrite({ id: 'srv_1' } as never, fake);

    const outcome = await hook.run({ kind: 'container.stop', target: 'shop-web-1' });

    expect(outcome?.result).toBe('success');
    expect(hook.modal.value).toBeNull();
    expect(hook.done.value?.auditId).toBe(7);
    expect(fake.writeExecute).toHaveBeenCalledWith(
      'srv_1',
      { kind: 'container.stop', target: 'shop-web-1' },
      expect.any(Function),
    );
  });

  it('asks for simple confirmation on delete and executes only after confirm', async () => {
    const fake = api();
    vi.mocked(fake.writeExecute).mockResolvedValue(result({ message: '删除容器成功' }));
    const hook = useDockerWrite({ id: 'srv_1' } as never, fake);

    hook.askConfirm({ kind: 'container.remove', target: 'abc123' }, 'web（abc123）');
    expect(hook.modal.value).toEqual({
      mode: 'confirm',
      kind: 'container.remove',
      target: 'web（abc123）',
    });
    expect(fake.writeExecute).not.toHaveBeenCalled();

    const outcome = await hook.confirm();
    expect(outcome?.result).toBe('success');
    expect(hook.modal.value?.mode).toBe('progress');
    expect(fake.writeExecute).toHaveBeenCalledTimes(1);
  });

  it('collects progress lines and exposes the failure message', async () => {
    const fake = api();
    vi.mocked(fake.writeExecute).mockImplementation(async (_serverId, _input, onLine) => {
      onLine('Stopping shop-web-1…');
      throw { code: 'WRITE_FAILED', message: '容器未运行', hint: '' };
    });
    const hook = useDockerWrite({ id: 'srv_1' } as never, fake);

    expect(await hook.runInModal({ kind: 'container.stop', target: 'shop-web-1' })).toBeNull();
    expect(hook.progress.value).toEqual(['Stopping shop-web-1…']);
    expect(hook.error.value).toBe('容器未运行');
    expect(hook.modal.value?.mode).toBe('progress');
  });

  it('ignores a second write while one is still in flight', async () => {
    const fake = api();
    let finish: (value: DockerWriteResult) => void = () => {};
    vi.mocked(fake.writeExecute).mockReturnValue(
      new Promise((resolve) => {
        finish = resolve;
      }),
    );
    const hook = useDockerWrite({ id: 'srv_1' } as never, fake);
    const pending = hook.runInModal({ kind: 'container.stop', target: 'shop-web-1' });
    expect(hook.busy.value).toBe(true);
    expect(hook.modal.value).toEqual({
      mode: 'progress',
      kind: 'container.stop',
      target: 'shop-web-1',
    });
    expect(await hook.run({ kind: 'container.start', target: 'shop-web-1' })).toBeNull();
    expect(
      await hook.runInModal({ kind: 'image.pull', target: 'nginx:latest' }),
    ).toBeNull();
    expect(hook.modal.value).toEqual({
      mode: 'progress',
      kind: 'container.stop',
      target: 'shop-web-1',
    });
    hook.askConfirm({ kind: 'container.remove', target: 'shop-web-1' }, 'shop-web-1');
    expect(hook.modal.value?.mode).toBe('progress');
    expect(fake.writeExecute).toHaveBeenCalledTimes(1);
    finish(result());
    await pending;
    expect(hook.busy.value).toBe(false);
  });

  it('refuses to close while a write is still running', async () => {
    const fake = api();
    let finish: (value: DockerWriteResult) => void = () => {};
    vi.mocked(fake.writeExecute).mockReturnValue(
      new Promise((resolve) => {
        finish = resolve;
      }),
    );
    const hook = useDockerWrite({ id: 'srv_1' } as never, fake);
    const pending = hook.runInModal({ kind: 'image.pull', target: 'nginx:latest' });
    expect(hook.busy.value).toBe(true);
    hook.close();
    expect(hook.modal.value).not.toBeNull();
    finish(result());
    await pending;
    hook.close();
    expect(hook.modal.value).toBeNull();
  });
});

describe('use docker system', () => {
  it('opens the sudo dialog when a system write needs authorization', async () => {
    const fake = api();
    vi.mocked(fake.systemExecute).mockRejectedValue({
      code: 'SUDO_REQUIRED',
      message: '需要 sudo 密码',
      hint: '',
    });
    const hook = useDockerSystem({ id: 'srv_1' } as never, fake);

    expect(await hook.run({ kind: 'service.stop', payload: {} })).toBeNull();
    expect(hook.authOpen.value).toBe(true);
    expect(hook.failures.value).toBe(0);
  });

  it('closes the sudo dialog after three failed passwords', async () => {
    const fake = api();
    vi.mocked(fake.systemExecute)
      .mockRejectedValueOnce({ code: 'SUDO_REQUIRED', message: '需要 sudo 密码', hint: '' })
      .mockRejectedValue({ code: 'SUDO_FAILED', message: '密码错误', hint: '' });
    const hook = useDockerSystem({ id: 'srv_1' } as never, fake);

    await hook.run({ kind: 'service.stop', payload: {} });
    expect(hook.authOpen.value).toBe(true);
    expect(hook.failures.value).toBe(0);

    expect(await hook.submit('bad')).toBe(false);
    expect(await hook.submit('bad')).toBe(false);
    expect(await hook.submit('bad')).toBe(false);
    expect(hook.authOpen.value).toBe(false);
    expect(hook.error.value).toContain('连续 3 次');
    expect(hook.failures.value).toBe(0);
  });

  it('surfaces a permission denial instead of leaving the dialog silent', async () => {
    const fake = api();
    vi.mocked(fake.systemExecute).mockRejectedValue({
      code: 'SUDO_FAILED',
      message: '当前账号没有 sudo 权限',
      hint: '',
    });
    const hook = useDockerSystem({ id: 'srv_1' } as never, fake);

    expect(await hook.run({ kind: 'service.stop', payload: {} })).toBeNull();
    expect(hook.error.value).toContain('没有 sudo 权限');
    expect(hook.authOpen.value).toBe(false);
  });

  it('exposes the terminal error code and clears it on success and close', async () => {
    const fake = api();
    vi.mocked(fake.systemExecute)
      .mockRejectedValueOnce({ code: 'DAEMON_INVALID', message: 'daemon.json 解析失败', hint: '' })
      .mockResolvedValueOnce(result({ target: 'daemon.json' }))
      .mockRejectedValueOnce({ code: 'DAEMON_INVALID', message: 'daemon.json 解析失败', hint: '' });
    const hook = useDockerSystem({ id: 'srv_1' } as never, fake);

    expect(await hook.run({ kind: 'daemon.update', payload: {} })).toBeNull();
    expect(hook.errorCode.value).toBe('DAEMON_INVALID');

    expect(await hook.run({ kind: 'daemon.update', payload: {} })).not.toBeNull();
    expect(hook.errorCode.value).toBe('');
    expect(hook.done.value?.target).toBe('daemon.json');

    expect(await hook.run({ kind: 'daemon.update', payload: {} })).toBeNull();
    expect(hook.errorCode.value).toBe('DAEMON_INVALID');
    hook.close();
    expect(hook.errorCode.value).toBe('');
  });

  it('closes the sudo dialog after a successful password submit', async () => {
    const fake = api();
    vi.mocked(fake.systemExecute)
      .mockRejectedValueOnce({ code: 'SUDO_REQUIRED', message: '需要 sudo 密码', hint: '' })
      .mockResolvedValueOnce(result({ message: '停止 Docker 服务成功' }));
    const hook = useDockerSystem({ id: 'srv_1' } as never, fake);

    await hook.run({ kind: 'service.stop', payload: {} });
    expect(hook.authOpen.value).toBe(true);
    expect(await hook.submit('secret')).toBe(true);
    expect(hook.authOpen.value).toBe(false);
    expect(hook.done.value?.result).toBe('success');
    expect(fake.systemExecute).toHaveBeenLastCalledWith(
      'srv_1',
      { kind: 'service.stop', payload: {} },
      'secret',
      expect.any(Function),
    );
  });
});
