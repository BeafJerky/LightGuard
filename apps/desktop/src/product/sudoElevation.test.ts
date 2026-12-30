import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ElevateStatus } from './types';

const ctx = vi.hoisted(() => ({
  server: {
    id: 'srv_1',
    name: '生产 Web',
    elevation: null as ElevateStatus | null,
  },
  elevate: vi.fn(),
  dropElevation: vi.fn(),
  toast: vi.fn(),
}));

vi.mock('./store', () => ({
  findServer: (id: string) => (id === ctx.server.id ? ctx.server : undefined),
  setServerElevation: (id: string, elevation: ElevateStatus | null) => {
    if (id === ctx.server.id) ctx.server.elevation = elevation;
  },
}));

vi.mock('./ssh', () => ({
  ssh: {
    elevate: ctx.elevate,
    dropElevation: ctx.dropElevation,
  },
  toSshError: (error: unknown) =>
    error && typeof error === 'object' && 'code' in error
      ? error
      : { code: 'INTERNAL', message: String(error), hint: '' },
}));

vi.mock('./ui', () => ({
  toast: ctx.toast,
}));

import {
  cancelSudoDialog,
  dropSudoElevation,
  ensureSudoElevation,
  requestSudoElevation,
  submitSudoPassword,
  sudoDialog,
} from './sudoElevation';

function status(patch: Partial<ElevateStatus> = {}): ElevateStatus {
  return {
    active: true,
    passwordless: false,
    files: true,
    docker: true,
    reasons: [],
    ...patch,
  };
}

beforeEach(() => {
  vi.resetAllMocks();
  ctx.server.elevation = null;
  Object.assign(sudoDialog, {
    open: false,
    serverId: '',
    serverName: '',
    message: '',
    error: '',
    busy: false,
  });
});

describe('session sudo elevation', () => {
  it('reuses the active session elevation without asking again', async () => {
    const existing = status({ passwordless: true });
    ctx.server.elevation = existing;

    expect(await ensureSudoElevation('srv_1')).toBe(existing);
    expect(ctx.elevate).not.toHaveBeenCalled();
  });

  it('activates passwordless sudo silently and publishes the status', async () => {
    const active = status({ passwordless: true });
    ctx.elevate.mockResolvedValueOnce(active);

    const result = await ensureSudoElevation('srv_1');

    expect(result).toEqual(active);
    expect(ctx.elevate).toHaveBeenCalledWith('srv_1');
    expect(ctx.server.elevation).toEqual(active);
    expect(sudoDialog.open).toBe(false);
    expect(ctx.toast).toHaveBeenCalledWith(
      expect.objectContaining({ title: '已开启 sudo 提权', tone: 'success' }),
    );
  });

  it('opens the password dialog and resolves after a successful submit', async () => {
    const active = status();
    ctx.elevate
      .mockRejectedValueOnce({ code: 'SUDO_REQUIRED', message: '需要 sudo 密码', hint: '' })
      .mockResolvedValueOnce(active);

    const pending = ensureSudoElevation('srv_1', '需要管理员密码');
    await Promise.resolve();
    await Promise.resolve();
    expect(sudoDialog.open).toBe(true);
    expect(sudoDialog.message).toBe('需要管理员密码');

    const submitting = submitSudoPassword('secret');
    const result = await pending;
    expect(await submitting).toBe(true);
    expect(result).toEqual(active);
    expect(ctx.elevate).toHaveBeenLastCalledWith('srv_1', 'secret');
    expect(ctx.server.elevation).toEqual(active);
    expect(sudoDialog.open).toBe(false);
  });

  it('keeps the dialog open with an error after a wrong password', async () => {
    ctx.elevate
      .mockRejectedValueOnce({ code: 'SUDO_REQUIRED', message: '需要 sudo 密码', hint: '' })
      .mockRejectedValueOnce({ code: 'SUDO_FAILED', message: 'sudo 密码错误', hint: '' });

    const pending = ensureSudoElevation('srv_1');
    await Promise.resolve();
    await Promise.resolve();
    expect(await submitSudoPassword('bad')).toBe(false);
    expect(sudoDialog.open).toBe(true);
    expect(sudoDialog.error).toBe('sudo 密码错误');
    expect(sudoDialog.busy).toBe(false);

    cancelSudoDialog();
    expect(await pending).toBeNull();
    expect(sudoDialog.open).toBe(false);
  });

  it('reports elevation failures from the passwordless probe as a toast', async () => {
    ctx.elevate.mockRejectedValueOnce({
      code: 'SUDO_FAILED',
      message: '当前账号没有 sudo 权限',
      hint: '',
    });

    expect(await requestSudoElevation('srv_1')).toBeNull();
    expect(ctx.toast).toHaveBeenCalledWith(
      expect.objectContaining({ title: '无法开启 sudo 提权', message: '当前账号没有 sudo 权限', tone: 'error' }),
    );
  });

  it('drops elevation and refreshes the session status', async () => {
    ctx.server.elevation = status();
    const dropped = status({ active: false, passwordless: false, files: false, docker: false });
    ctx.dropElevation.mockResolvedValueOnce(dropped);

    expect(await dropSudoElevation('srv_1')).toBe(true);
    expect(ctx.dropElevation).toHaveBeenCalledWith('srv_1');
    expect(ctx.server.elevation).toEqual(dropped);
    expect(ctx.toast).toHaveBeenCalledWith(
      expect.objectContaining({ title: '已退出 sudo 提权', tone: 'success' }),
    );
  });
});
