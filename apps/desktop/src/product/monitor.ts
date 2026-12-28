import { computed, watch } from 'vue';
import { ssh } from './ssh';
import { findServer, refreshServer, retryServer, state, updateSettings } from './store';
import { normalizeIdList } from './overviewSort';
import type { Server } from './types';

export const MONITOR_BACKOFF_MS = [10_000, 30_000, 60_000] as const;

export function monitorBackoffMs(failures: number): number {
  if (failures <= 0) return 0;
  return MONITOR_BACKOFF_MS[Math.min(failures, MONITOR_BACKOFF_MS.length) - 1];
}

export interface MonitorDeps {
  getMonitoredIds: () => string[];
  getServer: (id: string) => Server | undefined;
  retry: (id: string) => Promise<Server | null>;
  refresh: (id: string) => Promise<Server | null>;
  now?: () => number;
  available?: () => boolean;
}

export interface MonitorController {
  tick: () => Promise<void>;
  resetRetry: (id?: string) => void;
  prune: (ids: string[]) => void;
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

/**
 * 监控轮询：在线监控服务器按间隔刷新；断开/离线按 10s→30s→60s 退避自动重连；
 * 认证失败不反复重试（等待用户更新凭据）；不受窗口可见性与 autoRefresh 影响。
 */
export function createMonitor(deps: MonitorDeps): MonitorController {
  let ticking = false;
  const attempts = new Map<string, { failures: number; nextAt: number }>();
  const now = deps.now ?? Date.now;
  const available = deps.available ?? (() => true);

  async function tick(): Promise<void> {
    if (ticking || !available()) return;
    const ids = deps.getMonitoredIds().filter((id) => Boolean(deps.getServer(id)));
    if (ids.length === 0) return;
    ticking = true;
    try {
      await eachLimited(ids, 2, async (id) => {
        const server = deps.getServer(id);
        if (!server) return;
        if (server.status === 'online' || server.status === 'warning') {
          await deps.refresh(id);
          attempts.delete(id);
          return;
        }
        if (server.status === 'connecting') return;
        if (server.needsAuth || server.error?.code === 'AUTH_FAILED') return;
        const entry = attempts.get(id);
        if (entry && now() < entry.nextAt) return;
        const updated = await deps.retry(id);
        if (updated && (updated.status === 'online' || updated.status === 'warning')) {
          attempts.delete(id);
          return;
        }
        if (updated?.needsAuth || updated?.error?.code === 'AUTH_FAILED') {
          attempts.delete(id);
          return;
        }
        const failures = (entry?.failures ?? 0) + 1;
        attempts.set(id, { failures, nextAt: now() + monitorBackoffMs(failures) });
      });
    } finally {
      ticking = false;
    }
  }

  function resetRetry(id?: string): void {
    if (id) attempts.delete(id);
    else attempts.clear();
  }

  function prune(ids: string[]): void {
    const keep = new Set(ids);
    for (const id of [...attempts.keys()]) {
      if (!keep.has(id)) attempts.delete(id);
    }
  }

  return { tick, resetRetry, prune };
}

export const monitoredServers = computed<Server[]>(() =>
  state.settings.monitoredServerIds
    .map((id) => findServer(id))
    .filter((server): server is Server => Boolean(server)),
);

const controller = createMonitor({
  getMonitoredIds: () => state.settings.monitoredServerIds,
  getServer: findServer,
  retry: retryServer,
  refresh: refreshServer,
  available: () => ssh.available,
});

let timer: number | undefined;
let stopListWatch: (() => void) | undefined;
let running = false;

function intervalMs(): number {
  return Math.max(2, state.settings.interval) * 1000;
}

function syncTimer(): void {
  if (timer !== undefined) {
    window.clearInterval(timer);
    timer = undefined;
  }
  if (!running) return;
  timer = window.setInterval(() => {
    void controller.tick();
  }, intervalMs());
}

export function startMonitor(): void {
  if (running) {
    syncTimer();
    return;
  }
  running = true;
  stopListWatch = watch(
    () => state.settings.monitoredServerIds.join('\u0000'),
    () => {
      controller.prune(state.settings.monitoredServerIds);
      void controller.tick();
    },
  );
  syncTimer();
  void controller.tick();
}

export function stopMonitor(): void {
  running = false;
  if (timer !== undefined) {
    window.clearInterval(timer);
    timer = undefined;
  }
  stopListWatch?.();
  stopListWatch = undefined;
}

export function restartMonitor(): void {
  syncTimer();
}

export function isMonitored(serverId: string): boolean {
  return state.settings.monitoredServerIds.includes(serverId);
}

export function setMonitoredServers(ids: string[]): void {
  const valid = new Set(state.servers.map((server) => server.id));
  const next = normalizeIdList(ids).filter((id) => valid.has(id));
  updateSettings({ monitoredServerIds: next });
  controller.prune(next);
  void controller.tick();
}

export function removeMonitoredServer(serverId: string): void {
  if (!isMonitored(serverId)) return;
  setMonitoredServers(state.settings.monitoredServerIds.filter((id) => id !== serverId));
}

export function resetMonitorRetry(serverId?: string): void {
  controller.resetRetry(serverId);
}

export function refreshMonitoredNow(): Promise<void> {
  return controller.tick();
}
