import type { OverviewSort, Server, ServerStatus } from './types';

export const OVERVIEW_SORTS: OverviewSort[] = ['auto', 'manual', 'name', 'cpu', 'latency'];

export function isOverviewSort(value: unknown): value is OverviewSort {
  return typeof value === 'string' && (OVERVIEW_SORTS as readonly string[]).includes(value);
}

export function normalizeIdList(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const result: string[] = [];
  for (const item of value) {
    if (typeof item !== 'string') continue;
    const id = item.trim();
    if (!id || seen.has(id)) continue;
    seen.add(id);
    result.push(id);
  }
  return result;
}

// 自动排序：已连接（在线 / 需关注）最前，其后连接中、离线、连接失败；同组按名称。
const AUTO_PRIORITY: Record<ServerStatus, number> = {
  online: 0,
  warning: 0,
  connecting: 1,
  offline: 2,
  error: 3,
};

function byName(a: Server, b: Server): number {
  return a.name.localeCompare(b.name, 'zh-Hans-CN') || a.id.localeCompare(b.id);
}

export function sortOverviewServers(
  servers: Server[],
  sort: OverviewSort,
  manualOrder: string[],
): Server[] {
  const list = servers.slice();
  if (sort === 'manual') {
    const order = new Map<string, number>();
    manualOrder.forEach((id, index) => {
      if (!order.has(id)) order.set(id, index);
    });
    return list
      .map((server, original) => ({
        server,
        original,
        position: order.get(server.id) ?? Number.MAX_SAFE_INTEGER,
      }))
      .sort((a, b) => a.position - b.position || a.original - b.original)
      .map((item) => item.server);
  }
  if (sort === 'name') return list.sort(byName);
  if (sort === 'cpu') return list.sort((a, b) => b.metrics.cpu - a.metrics.cpu || byName(a, b));
  if (sort === 'latency') {
    const latency = (server: Server) =>
      server.status === 'online' || server.status === 'warning'
        ? server.latency
        : Number.MAX_SAFE_INTEGER;
    return list.sort((a, b) => latency(a) - latency(b) || byName(a, b));
  }
  return list.sort((a, b) => AUTO_PRIORITY[a.status] - AUTO_PRIORITY[b.status] || byName(a, b));
}

/** 补齐缺失项并按原顺序保留已有项，清理已不存在的服务器。 */
export function mergeOverviewOrder(order: string[], allIds: string[]): string[] {
  const exists = new Set(allIds);
  const seen = new Set<string>();
  const result: string[] = [];
  for (const id of order) {
    if (!exists.has(id) || seen.has(id)) continue;
    seen.add(id);
    result.push(id);
  }
  for (const id of allIds) {
    if (seen.has(id)) continue;
    seen.add(id);
    result.push(id);
  }
  return result;
}

export function moveOverviewId(
  order: string[],
  allIds: string[],
  dragId: string,
  targetId: string,
  after = false,
): string[] {
  const merged = mergeOverviewOrder(order, allIds);
  if (dragId === targetId) return merged;
  const from = merged.indexOf(dragId);
  if (from < 0) return merged;
  const [moved] = merged.splice(from, 1);
  const targetIndex = merged.indexOf(targetId);
  if (targetIndex < 0) return mergeOverviewOrder(order, allIds);
  merged.splice(after ? targetIndex + 1 : targetIndex, 0, moved);
  return merged;
}
