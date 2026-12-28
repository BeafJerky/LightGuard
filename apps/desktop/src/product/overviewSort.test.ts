import { describe, expect, it } from 'vitest';
import {
  isOverviewSort,
  mergeOverviewOrder,
  moveOverviewId,
  normalizeIdList,
  sortOverviewServers,
} from './overviewSort';
import type { Server } from './types';

function server(id: string, patch: Partial<Server> = {}): Server {
  return {
    id,
    name: id,
    status: 'offline',
    latency: 0,
    metrics: { cpu: 0, mem: 0, disk: 0, down: 0, up: 0 },
    ...patch,
  } as unknown as Server;
}

describe('overview sorting', () => {
  it('puts connected servers first in auto mode', () => {
    const list = [
      server('s-error', { status: 'error', name: 'A' }),
      server('s-offline', { status: 'offline', name: 'B' }),
      server('s-connecting', { status: 'connecting', name: 'C' }),
      server('s-online', { status: 'online', name: 'D' }),
      server('s-warning', { status: 'warning', name: 'E' }),
    ];
    const sorted = sortOverviewServers(list, 'auto', []);
    expect(sorted.map((item) => item.id)).toEqual([
      's-online',
      's-warning',
      's-connecting',
      's-offline',
      's-error',
    ]);
  });

  it('sorts names, cpu and latency', () => {
    const list = [
      server('a', { name: 'beta', latency: 50, metrics: { cpu: 10, mem: 0, disk: 0, down: 0, up: 0 } }),
      server('b', { name: 'alpha', latency: 10, metrics: { cpu: 90, mem: 0, disk: 0, down: 0, up: 0 } }),
    ];
    expect(sortOverviewServers(list, 'name', []).map((item) => item.name)).toEqual(['alpha', 'beta']);
    expect(sortOverviewServers(list, 'cpu', []).map((item) => item.id)).toEqual(['b', 'a']);
    expect(sortOverviewServers(list, 'latency', []).map((item) => item.id)).toEqual(['b', 'a']);
  });

  it('follows manual order and appends unlisted servers', () => {
    const list = [server('a', { status: 'offline' }), server('b'), server('c')];
    expect(sortOverviewServers(list, 'manual', ['c', 'a']).map((item) => item.id)).toEqual([
      'c',
      'a',
      'b',
    ]);
  });

  it('merges and moves manual order entries', () => {
    expect(mergeOverviewOrder(['b', 'gone', 'a', 'b'], ['a', 'b', 'c'])).toEqual(['b', 'a', 'c']);
    expect(moveOverviewId(['a', 'b', 'c'], ['a', 'b', 'c'], 'c', 'a')).toEqual(['c', 'a', 'b']);
    expect(moveOverviewId(['a', 'b', 'c'], ['a', 'b', 'c'], 'a', 'b', true)).toEqual(['b', 'a', 'c']);
  });

  it('validates sort values and id lists', () => {
    expect(isOverviewSort('auto')).toBe(true);
    expect(isOverviewSort('manual')).toBe(true);
    expect(isOverviewSort('bogus')).toBe(false);
    expect(normalizeIdList(['a', ' a ', 1, '', 'b', 'a'])).toEqual(['a', 'b']);
    expect(normalizeIdList(null)).toEqual([]);
  });
});
