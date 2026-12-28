import { beforeEach, describe, expect, it, vi } from 'vitest';
import { validatePayload } from './backup';

const STORE_KEY = 'lightguard.app.v1';

async function loadStore() {
  vi.resetModules();
  return import('./store');
}

function persistedServer(id = 'srv_1') {
  return {
    id,
    name: `主机 ${id}`,
    hostname: id,
    role: 'Web',
    ip: '192.168.5.4',
    port: 22,
    region: 'SSH 直连',
    group: '生产',
    tags: [],
    note: '',
    user: 'root',
    auth: 'password',
    authLabel: '密码',
    fingerprint: 'SHA256:abc',
    lastSync: '刚刚',
    lastSeen: '刚刚',
    cpuCores: 4,
    memTotal: 16,
    diskTotal: 240,
    os: 'Debian 12',
    kernel: '6.1.0',
    arch: 'x86_64',
    cpuModel: 'Xeon',
    cpuFreq: '2.4 GHz',
    timezone: 'CST',
  };
}

beforeEach(async () => {
  (await import('./store')).cancelPendingPersist();
  window.localStorage.clear();
});

describe('overview and monitor settings', () => {
  it('defaults new settings fields on first launch and old saved state', async () => {
    const store = await loadStore();
    expect(store.state.settings.overviewSort).toBe('auto');
    expect(store.state.settings.overviewOrder).toEqual([]);
    expect(store.state.settings.monitoredServerIds).toEqual([]);

    window.localStorage.setItem(
      STORE_KEY,
      JSON.stringify({
        version: 2,
        settings: { interval: 5, autoRefresh: true },
        servers: [],
        logs: [],
      }),
    );
    const migrated = await loadStore();
    expect(migrated.state.settings.overviewSort).toBe('auto');
    expect(migrated.state.settings.overviewOrder).toEqual([]);
    expect(migrated.state.settings.monitoredServerIds).toEqual([]);
  });

  it('normalizes persisted sort and dedupes id lists', async () => {
    window.localStorage.setItem(
      STORE_KEY,
      JSON.stringify({
        version: 2,
        settings: {
          overviewSort: 'manual',
          overviewOrder: ['b', 'a', 'b', 7],
          monitoredServerIds: ['a', 'a', '', 'c'],
        },
        servers: [],
        logs: [],
      }),
    );
    const store = await loadStore();
    expect(store.state.settings.overviewSort).toBe('manual');
    expect(store.state.settings.overviewOrder).toEqual(['b', 'a']);
    expect(store.state.settings.monitoredServerIds).toEqual(['a', 'c']);

    window.localStorage.setItem(
      STORE_KEY,
      JSON.stringify({
        version: 2,
        settings: { overviewSort: 'bogus', overviewOrder: 'nope', monitoredServerIds: {} },
        servers: [],
        logs: [],
      }),
    );
    const fallback = await loadStore();
    expect(fallback.state.settings.overviewSort).toBe('auto');
    expect(fallback.state.settings.overviewOrder).toEqual([]);
    expect(fallback.state.settings.monitoredServerIds).toEqual([]);
  });

  it('removes a server from overview order and monitor list', async () => {
    window.localStorage.setItem(
      STORE_KEY,
      JSON.stringify({
        version: 2,
        settings: {
          overviewSort: 'manual',
          overviewOrder: ['srv_1', 'srv_2'],
          monitoredServerIds: ['srv_2', 'srv_1'],
        },
        servers: [persistedServer('srv_1'), persistedServer('srv_2')],
        logs: [],
      }),
    );
    const store = await loadStore();
    await store.removeServer('srv_1');
    expect(store.state.settings.overviewOrder).toEqual(['srv_2']);
    expect(store.state.settings.monitoredServerIds).toEqual(['srv_2']);
    expect(store.state.servers.map((server) => server.id)).toEqual(['srv_2']);
  });

  it('normalizes new fields in backup payloads', () => {
    const { payload } = validatePayload({
      appVersion: '0.21.1',
      scope: { settings: true, connections: false },
      settings: {
        overviewSort: 'manual',
        overviewOrder: ['b', 'a', 'b'],
        monitoredServerIds: ['a', 'a', 'b'],
      },
      themes: { console: 'dark', desktop: 'pixel' },
      connections: [],
    });
    expect(payload.settings.overviewSort).toBe('manual');
    expect(payload.settings.overviewOrder).toEqual(['b', 'a']);
    expect(payload.settings.monitoredServerIds).toEqual(['a', 'b']);

    const legacy = validatePayload({
      appVersion: '0.21.1',
      scope: { settings: true, connections: false },
      settings: {},
      themes: { console: 'dark', desktop: 'pixel' },
      connections: [],
    });
    expect(legacy.payload.settings.overviewSort).toBe('auto');
    expect(legacy.payload.settings.overviewOrder).toEqual([]);
    expect(legacy.payload.settings.monitoredServerIds).toEqual([]);
  });
});
