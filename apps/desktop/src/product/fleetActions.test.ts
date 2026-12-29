import { describe, expect, it, vi } from 'vitest';
import { offlineServersOf, retryOfflineServers } from './fleetActions';
import type { Server } from './types';

function server(id: string, status: Server['status']): Server {
  return { id, name: id, status } as unknown as Server;
}

describe('fleet quick actions', () => {
  it('counts offline and failed servers but skips online, warning and connecting ones', () => {
    const list = [
      server('online', 'online'),
      server('warning', 'warning'),
      server('connecting', 'connecting'),
      server('offline', 'offline'),
      server('error', 'error'),
    ];
    expect(offlineServersOf(list).map((item) => item.id)).toEqual(['offline', 'error']);
  });

  it('retries offline servers with a concurrency limit and counts recoveries', async () => {
    const targets = [
      server('a', 'offline'),
      server('b', 'error'),
      server('c', 'offline'),
      server('d', 'online'),
    ];
    let active = 0;
    let peak = 0;
    const retry = vi.fn(async (id: string) => {
      active += 1;
      peak = Math.max(peak, active);
      await Promise.resolve();
      active -= 1;
      const target = targets.find((item) => item.id === id);
      if (!target) return null;
      if (id !== 'c') target.status = 'online';
      return target;
    });
    const result = await retryOfflineServers({
      getServers: () => targets,
      retry,
      limit: 2,
    });
    expect(result).toEqual({ total: 3, recovered: 2 });
    expect(retry).toHaveBeenCalledTimes(3);
    expect(retry).not.toHaveBeenCalledWith('d');
    expect(peak).toBeLessThanOrEqual(2);
  });
});
