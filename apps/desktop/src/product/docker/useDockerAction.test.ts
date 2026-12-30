import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { DockerApi, DockerWriteResult } from './api';
const elevation = vi.hoisted(() => ({
  ensureSudoElevation: vi.fn(),
}));

vi.mock('../sudoElevation', () => ({
  ensureSudoElevation: elevation.ensureSudoElevation,
}));

import { useDockerSystem, useDockerWrite } from './useDockerAction';

function result(patch: Partial<DockerWriteResult> = {}): DockerWriteResult {
  return { auditId: 7, target: 'shop-web-1', result: 'success', message: '已完成', ...patch };
}

function elevated(docker = true) {
  return {
    active: true,
    passwordless: false,
    files: true,
    docker,
    reasons: docker ? [] : ['未找到 docker 命令，容器操作不提权'],
  };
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
  beforeEach(() => {
    vi.resetAllMocks();
  });

  it('retries automatically after the session elevation succeeds', async () => {
    const fake = api();
    vi.mocked(fake.systemExecute)
      .mockRejectedValueOnce({ code: 'SUDO_REQUIRED', message: '需要 sudo 密码', hint: '' })
      .mockResolvedValueOnce(result({ message: '停止 Docker 服务成功' }));
    elevation.ensureSudoElevation.mockResolvedValueOnce(elevated());
    const hook = useDockerSystem({ id: 'srv_1' } as never, fake);

    const outcome = await hook.run({ kind: 'service.stop', payload: {} });

    expect(outcome?.result).toBe('success');
    expect(elevation.ensureSudoElevation).toHaveBeenCalledWith(
      'srv_1',
      '该操作需要服务器账号的 sudo 权限，输入密码后将继续。',
    );
    expect(fake.systemExecute).toHaveBeenCalledTimes(2);
    expect(fake.systemExecute).toHaveBeenLastCalledWith(
      'srv_1',
      { kind: 'service.stop', payload: {} },
      expect.any(Function),
    );
    expect(hook.done.value?.message).toBe('停止 Docker 服务成功');
    expect(hook.sudoPending.value).toBe(false);
  });

  it('reports a canceled elevation without retrying the system command', async () => {
    const fake = api();
    vi.mocked(fake.systemExecute).mockRejectedValue({
      code: 'SUDO_REQUIRED',
      message: '需要 sudo 密码',
      hint: '',
    });
    elevation.ensureSudoElevation.mockResolvedValueOnce(null);
    const hook = useDockerSystem({ id: 'srv_1' } as never, fake);

    expect(await hook.run({ kind: 'service.stop', payload: {} })).toBeNull();
    expect(hook.error.value).toBe('已取消 sudo 提权');
    expect(fake.systemExecute).toHaveBeenCalledTimes(1);
    expect(hook.sudoPending.value).toBe(false);
  });

  it('stops when the elevated session still lacks the docker capability', async () => {
    const fake = api();
    vi.mocked(fake.systemExecute).mockRejectedValueOnce({
      code: 'SUDO_REQUIRED',
      message: '需要 sudo 密码',
      hint: '',
    });
    elevation.ensureSudoElevation.mockResolvedValueOnce(elevated(false));
    const hook = useDockerSystem({ id: 'srv_1' } as never, fake);

    expect(await hook.run({ kind: 'service.stop', payload: {} })).toBeNull();
    expect(hook.error.value).toContain('未找到 docker 命令');
    expect(fake.systemExecute).toHaveBeenCalledTimes(1);
  });

  it('surfaces elevation failures instead of leaving the dialog silent', async () => {
    const fake = api();
    vi.mocked(fake.systemExecute).mockRejectedValue({
      code: 'SUDO_REQUIRED',
      message: '需要 sudo 密码',
      hint: '',
    });
    elevation.ensureSudoElevation.mockRejectedValueOnce({
      code: 'SUDO_FAILED',
      message: '当前账号没有 sudo 权限',
      hint: '',
    });
    const hook = useDockerSystem({ id: 'srv_1' } as never, fake);

    expect(await hook.run({ kind: 'service.stop', payload: {} })).toBeNull();
    expect(hook.error.value).toContain('没有 sudo 权限');
    expect(fake.systemExecute).toHaveBeenCalledTimes(1);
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
    expect(elevation.ensureSudoElevation).not.toHaveBeenCalled();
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
});
