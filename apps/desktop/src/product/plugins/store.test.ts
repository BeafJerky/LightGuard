import { nextTick } from 'vue';
import { afterEach, describe, expect, it } from 'vitest';
import { allDesktopApps } from '../desktop/apps';
import { pluginList, normalizePluginGlyph, pluginContextOf, pluginThemeOf } from './store';
import type { PluginInfo } from './api';
import type { Server } from '../types';

function makeInfo(over: Partial<PluginInfo> = {}): PluginInfo {
  return {
    manifest: {
      schemaVersion: 1,
      apiVersion: 1,
      id: 'about',
      name: '系统信息',
      version: '1.0.0',
      description: '硬件、系统与安全信息',
      icon: 'about',
      tile: 'tile-about',
      window: { width: 780, height: 560 },
      capabilities: ['session.read'],
    },
    installed: true,
    enabled: true,
    builtin: true,
    source: 'builtin',
    ...over,
  };
}

function makeServer(): Server {
  return {
    id: 'srv-1',
    name: '生产机',
    hostname: 'prod-01',
    role: 'web',
    ip: '10.0.0.8',
    port: 22,
    user: 'ops',
    os: 'Ubuntu 24.04',
    kernel: '6.8.0',
    arch: 'x86_64',
    timezone: 'CST',
    bootTime: '2026-01-01',
    uptime: '3 天',
    cpuModel: 'Xeon',
    cpuCores: 4,
    cpuFreq: '2.4GHz',
    cpuCoresLoad: [10, 20, 30, 40],
    load: [0.5, 0.6, 0.7],
    temp: 42,
    memTotal: 16,
    memAvailable: 8,
    memType: 'DDR4',
    swapTotal: 2,
    swapUsed: 0.5,
    diskTotal: 100,
    disks: [{ mount: '/', fs: 'ext4', type: 'ssd', total: 100, used: 40, inodePercent: 12 }],
    interfaces: [
      { name: 'eth0', ip: '10.0.0.8', mac: 'aa:bb:cc:dd:ee:ff', speed: '1Gbps', down: 1, up: 2, rxTotal: 10, txTotal: 20 },
    ],
    gateway: '10.0.0.1',
    dns: '1.1.1.1',
    publicIp: '203.0.113.8',
    mtu: '1500',
    status: 'online',
    latency: 18,
    authLabel: 'SSH 私钥',
    fingerprint: 'SHA256:test',
    hostKeyState: 'known',
    encryption: { cipher: 'aes', kex: 'curve', mac: 'hmac' },
    lastSync: '刚刚',
    sampledAt: '2026-12-29T00:00:00Z',
    sessionId: 'sess-1',
    startedAt: '2026-12-29T00:00:00Z',
    metrics: { cpu: 12, mem: 50, disk: 40, down: 1.2, up: 0.3 },
    history: { cpu: [], mem: [], net: [0.5, 1.5] },
    samples: [{ ts: 1, cpu: 12, mem: 50, down: 1.2, up: 0.3, processes: 100 }],
    processCount: 100,
    processes: [],
  } as unknown as Server;
}

afterEach(async () => {
  pluginList.value = [];
  await nextTick();
});

describe('plugin desktop registry', () => {
  it('installs enabled installed plugins into the desktop app registry', async () => {
    pluginList.value = [
      makeInfo(),
      makeInfo({ manifest: { ...makeInfo().manifest, id: 'disks', name: '磁盘管理', icon: 'disks' } }),
    ];
    await nextTick();
    const about = allDesktopApps().find((app) => app.key === 'about');
    expect(about?.kind).toBe('plugin');
    expect(about?.title).toBe('系统信息');
    expect(about?.glyph).toBe('about');
    expect(about?.width).toBe(780);
    expect(about?.height).toBe(560);

    pluginList.value = [makeInfo({ enabled: false })];
    await nextTick();
    expect(allDesktopApps().some((app) => app.key === 'about')).toBe(false);
  });

  it('falls back to a builtin glyph for unknown plugin icons', () => {
    expect(normalizePluginGlyph('network')).toBe('network');
    expect(normalizePluginGlyph('unknown-icon')).toBe('about');
  });
});

describe('plugin context', () => {
  it('projects only the whitelisted server context fields as plain data', () => {
    const server = makeServer();
    const context = pluginContextOf(server);
    expect(context.id).toBe('srv-1');
    expect(context.name).toBe('生产机');
    expect(context.disks).toEqual(server.disks);
    expect(context.disks).not.toBe(server.disks);
    expect(context.history.net).toEqual([0.5, 1.5]);
    expect(context.encryption).toEqual(server.encryption);
    expect('processes' in context).toBe(false);
  });

  it('builds theme CSS variables and mode for the plugin document', () => {
    const theme = pluginThemeOf('dark', true);
    expect(theme.mode).toBe('dark');
    expect(typeof theme.vars['--lg-bg']).toBe('string');
    expect(theme.vars['--lg-bg']?.startsWith('#')).toBe(true);
  });
});
