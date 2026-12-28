import { describe, expect, it, vi } from 'vitest';
import { createMonitor, monitorBackoffMs } from './monitor';
import type { Server } from './types';

function server(id: string, patch: Partial<Server> = {}): Server {
  return {
    id,
    name: id,
    status: 'offline',
    needsAuth: false,
    error: null,
    ...patch,
  } as unknown as Server;
}

describe('monitor controller', () => {
  it('refreshes connected servers and retries offline ones with backoff', async () => {
    let now = 0;
    const servers: Record<string, Server> = {
      a: server('a', { status: 'online' }),
      b: server('b', { status: 'offline' }),
    };
    let failRetry = true;
    const retry = vi.fn(async (id: string) => {
      if (failRetry) {
        servers.b.status = 'error';
        servers.b.error = { code: 'TIMEOUT', message: '连接超时', hint: '' };
        return servers.b;
      }
      servers.b.status = 'online';
      return servers.b;
    });
    const refresh = vi.fn(async (id: string) => servers[id]);
    const monitor = createMonitor({
      getMonitoredIds: () => ['a', 'b'],
      getServer: (id) => servers[id],
      retry,
      refresh,
      now: () => now,
      available: () => true,
    });

    await monitor.tick();
    expect(refresh).toHaveBeenCalledWith('a');
    expect(retry).toHaveBeenCalledTimes(1);

    await monitor.tick();
    expect(retry).toHaveBeenCalledTimes(1);

    now = 10_000;
    await monitor.tick();
    expect(retry).toHaveBeenCalledTimes(2);

    now = 39_999;
    await monitor.tick();
    expect(retry).toHaveBeenCalledTimes(2);

    now = 40_000;
    failRetry = false;
    await monitor.tick();
    expect(retry).toHaveBeenCalledTimes(3);
    expect(servers.b.status).toBe('online');

    await monitor.tick();
    expect(refresh).toHaveBeenCalledWith('b');
    expect(monitorBackoffMs(1)).toBe(10_000);
    expect(monitorBackoffMs(2)).toBe(30_000);
    expect(monitorBackoffMs(9)).toBe(60_000);
  });

  it('does not auto-retry auth failures', async () => {
    const servers: Record<string, Server> = {
      a: server('a', { status: 'error', needsAuth: true }),
      b: server('b', {
        status: 'error',
        error: { code: 'AUTH_FAILED', message: '认证失败', hint: '' },
      }),
    };
    const retry = vi.fn(async (id: string) => servers[id]);
    const refresh = vi.fn(async (id: string) => servers[id]);
    const monitor = createMonitor({
      getMonitoredIds: () => ['a', 'b'],
      getServer: (id) => servers[id],
      retry,
      refresh,
      now: () => 0,
      available: () => true,
    });
    await monitor.tick();
    expect(retry).not.toHaveBeenCalled();
    expect(refresh).not.toHaveBeenCalled();
  });

  it('does nothing when the backend is unavailable and prunes removed ids', async () => {
    const servers: Record<string, Server> = { a: server('a', { status: 'online' }) };
    const retry = vi.fn(async () => null);
    const refresh = vi.fn(async (id: string) => servers[id]);
    let available = false;
    const monitor = createMonitor({
      getMonitoredIds: () => ['a'],
      getServer: (id) => servers[id],
      retry,
      refresh,
      available: () => available,
    });
    await monitor.tick();
    expect(refresh).not.toHaveBeenCalled();

    available = true;
    monitor.prune([]);
    monitor.resetRetry();
    await monitor.tick();
    expect(refresh).toHaveBeenCalledWith('a');
  });
});
