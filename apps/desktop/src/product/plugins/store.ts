import { computed, ref, shallowRef, watch } from 'vue';
import { resolveTheme, toCssVars, type ThemeId } from '@lightguard/lightui';
import type { PluginServerContext } from '@lightguard/plugin-sdk';
import { APP_GLYPHS, type AppIconKey } from '../../desktop/appIcons';
import { setPluginDesktopApps, type DesktopAppMeta } from '../desktop/apps';
import { isTauriRuntime } from '../ssh/tauri';
import type { Server } from '../types';
import { pluginApi, type PluginInfo, type PluginThemePayload } from './api';

export const pluginList = shallowRef<PluginInfo[]>([]);
export const pluginLoading = ref(false);
export const pluginLoadError = ref<string | null>(null);

const GLYPH_LG_ICON: Record<string, string> = {
  about: 'info',
  performance: 'activity',
  disks: 'disk',
  network: 'network',
  processes: 'cpu',
  connection: 'key',
  files: 'folder',
  transfers: 'download',
  terminal: 'terminal',
  docker: 'layers',
  store: 'grid',
};

export function normalizePluginGlyph(icon: string): AppIconKey {
  return icon in APP_GLYPHS ? (icon as AppIconKey) : 'about';
}

function toDesktopMeta(info: PluginInfo): DesktopAppMeta {
  const manifest = info.manifest;
  const glyph = normalizePluginGlyph(manifest.icon);
  return {
    key: manifest.id,
    title: manifest.name,
    description: manifest.description,
    icon: GLYPH_LG_ICON[glyph] ?? 'info',
    glyph,
    tile: manifest.tile,
    width: manifest.window.width,
    height: manifest.window.height,
    kind: 'plugin',
  };
}

export const pluginApps = computed<DesktopAppMeta[]>(() =>
  pluginList.value.filter((item) => item.installed && item.enabled).map(toDesktopMeta),
);

watch(
  pluginApps,
  (apps) => setPluginDesktopApps(apps),
  { immediate: true },
);

export async function refreshPlugins(): Promise<void> {
  if (!isTauriRuntime()) {
    pluginList.value = [];
    pluginLoadError.value = null;
    return;
  }
  pluginLoading.value = true;
  try {
    pluginList.value = await pluginApi.list();
    pluginLoadError.value = null;
  } catch (error) {
    pluginLoadError.value = error instanceof Error ? error.message : String(error);
  } finally {
    pluginLoading.value = false;
  }
}

export async function bootstrapPlugins(): Promise<void> {
  await refreshPlugins();
}

export function pluginContextOf(server: Server): PluginServerContext {
  return {
    id: server.id,
    name: server.name,
    hostname: server.hostname,
    role: server.role,
    ip: server.ip,
    port: server.port,
    user: server.user,
    os: server.os,
    kernel: server.kernel,
    arch: server.arch,
    timezone: server.timezone,
    bootTime: server.bootTime,
    uptime: server.uptime,
    cpuModel: server.cpuModel,
    cpuCores: server.cpuCores,
    cpuFreq: server.cpuFreq,
    cpuCoresLoad: [...(server.cpuCoresLoad ?? [])],
    load: [...(server.load ?? [0, 0, 0])] as [number, number, number],
    temp: server.temp,
    memTotal: server.memTotal,
    memAvailable: server.memAvailable,
    memType: server.memType,
    swapTotal: server.swapTotal,
    swapUsed: server.swapUsed,
    diskTotal: server.diskTotal,
    disks: (server.disks ?? []).map((disk) => ({ ...disk })),
    interfaces: (server.interfaces ?? []).map((item) => ({ ...item })),
    gateway: server.gateway,
    dns: server.dns,
    publicIp: server.publicIp,
    mtu: server.mtu,
    status: server.status,
    latency: server.latency,
    authLabel: server.authLabel,
    fingerprint: server.fingerprint,
    hostKeyState: server.hostKeyState,
    encryption: server.encryption ? { ...server.encryption } : null,
    lastSync: server.lastSync,
    sampledAt: server.sampledAt,
    sessionId: server.sessionId,
    startedAt: server.startedAt,
    metrics: { ...server.metrics },
    history: { net: [...(server.history?.net ?? [])].slice(-120) },
    samples: (server.samples ?? []).map((sample) => ({ ...sample })),
    processCount: server.processCount,
  };
}

export function pluginThemeOf(themeId: ThemeId, prefersDark: boolean): PluginThemePayload {
  const resolved = resolveTheme(themeId, prefersDark);
  const vars = toCssVars(resolved) as unknown as Record<string, string>;
  return { vars, mode: resolved.mode };
}

export async function installBuiltinPlugin(id: string): Promise<void> {
  await pluginApi.installBuiltin(id);
  await refreshPlugins();
}

export async function installLocalPlugin(): Promise<void> {
  const path = await pluginApi.pickPackage();
  if (!path) return;
  await pluginApi.installLocal(path);
  await refreshPlugins();
}

export async function setPluginEnabled(id: string, enabled: boolean): Promise<void> {
  await pluginApi.setEnabled(id, enabled);
  await refreshPlugins();
}

export async function uninstallPlugin(id: string): Promise<void> {
  await pluginApi.uninstall(id);
  await refreshPlugins();
}
