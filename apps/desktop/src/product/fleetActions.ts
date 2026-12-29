import { computed } from 'vue';
import { retryServer, state } from './store';
import type { Server } from './types';

export function offlineServersOf(servers: Server[]): Server[] {
  return servers.filter((server) => server.status === 'offline' || server.status === 'error');
}

export const offlineServers = computed(() => offlineServersOf(state.servers));

export interface RetryOfflineResult {
  total: number;
  recovered: number;
}

export interface RetryOfflineDeps {
  getServers: () => Server[];
  retry: (id: string) => Promise<Server | null>;
  limit?: number;
}

async function eachLimited<T>(items: T[], limit: number, task: (item: T) => Promise<void>) {
  let cursor = 0;
  const runners = Array.from({ length: Math.min(limit, items.length) }, async () => {
    while (cursor < items.length) {
      const current = items[cursor];
      cursor += 1;
      await task(current);
    }
  });
  await Promise.all(runners);
}

export async function retryOfflineServers(
  deps: Partial<RetryOfflineDeps> = {},
): Promise<RetryOfflineResult> {
  const getServers = deps.getServers ?? (() => state.servers);
  const retry = deps.retry ?? retryServer;
  const targets = offlineServersOf(getServers());
  let recovered = 0;
  await eachLimited(targets, deps.limit ?? 2, async (server) => {
    const updated = await retry(server.id);
    if (updated && (updated.status === 'online' || updated.status === 'warning')) recovered += 1;
  });
  return { total: targets.length, recovered };
}
