import { ref, type Ref } from 'vue';

export type ServerStatus = 'online' | 'warning' | 'error' | 'offline' | 'connecting';

export interface DiskInfo {
  mount: string;
  fs: string;
  type: string;
  total: number;
  used: number;
  inodePercent: number;
}

export interface InterfaceInfo {
  name: string;
  ip: string;
  mac: string;
  speed: string;
  down: number;
  up: number;
  rxTotal: number;
  txTotal: number;
}

export interface EncryptionInfo {
  cipher: string;
  kex: string;
  mac: string;
}

export interface ServerMetrics {
  cpu: number;
  mem: number;
  disk: number;
  down: number;
  up: number;
}

export interface ServerSample {
  ts: number;
  cpu: number;
  mem: number;
  down: number;
  up: number;
  processes: number;
}

export interface PluginServerContext {
  id: string;
  name: string;
  hostname: string;
  role: string;
  ip: string;
  port: number;
  user: string;
  os: string;
  kernel: string;
  arch: string;
  timezone: string;
  bootTime: string;
  uptime: string;
  cpuModel: string;
  cpuCores: number;
  cpuFreq: string;
  cpuCoresLoad: number[];
  load: [number, number, number];
  temp: number;
  memTotal: number;
  memAvailable: number;
  memType: string;
  swapTotal: number;
  swapUsed: number;
  diskTotal: number;
  disks: DiskInfo[];
  interfaces: InterfaceInfo[];
  gateway: string;
  dns: string;
  publicIp: string;
  mtu: string;
  status: ServerStatus;
  latency: number;
  authLabel: string;
  fingerprint: string;
  hostKeyState: 'new' | 'known' | '';
  encryption: EncryptionInfo | null;
  lastSync: string;
  sampledAt: string;
  sessionId: string;
  startedAt: string;
  metrics: ServerMetrics;
  history: { net: number[] };
  samples: ServerSample[];
  processCount: number;
}

export interface PluginThemePayload {
  vars: Record<string, string>;
  mode: string;
}

export interface ToastInput {
  title: string;
  message?: string;
  tone?: 'success' | 'info' | 'warning' | 'error';
  duration?: number;
}

interface PluginInitial {
  pluginId: string;
  themeVars: Record<string, string>;
  themeMode: string;
  context: PluginServerContext | null;
}

declare global {
  interface Window {
    __lgInitial?: PluginInitial;
    __lgLast?: {
      theme: PluginThemePayload | null;
      context: PluginServerContext | null;
    };
    __lgInvoke?: (method: string, params?: Record<string, unknown>) => Promise<unknown>;
  }
}

const server = ref<PluginServerContext | null>(null);
let initialized = false;

function applyTheme(payload: PluginThemePayload | null | undefined) {
  if (!payload) return;
  const root = document.documentElement;
  for (const [key, value] of Object.entries(payload.vars ?? {})) {
    if (key.startsWith('--lg-')) root.style.setProperty(key, String(value));
  }
  if (payload.mode) {
    root.style.colorScheme = payload.mode === 'light' ? 'light' : 'dark';
    root.dataset.lgMode = payload.mode;
  }
}

export function initPluginRuntime(): void {
  if (initialized || typeof window === 'undefined') return;
  initialized = true;
  const initial = window.__lgInitial;
  const last = window.__lgLast;
  applyTheme(
    last?.theme ??
      (initial
        ? { vars: initial.themeVars ?? {}, mode: initial.themeMode ?? 'dark' }
        : null),
  );
  server.value = last?.context ?? initial?.context ?? null;
  window.addEventListener('lg:context', (event) => {
    server.value = (event as CustomEvent).detail as PluginServerContext;
  });
  window.addEventListener('lg:theme', (event) => {
    applyTheme((event as CustomEvent).detail as PluginThemePayload);
  });
}

export function usePluginServer(): Ref<PluginServerContext | null> {
  initPluginRuntime();
  return server;
}

export function invokePlugin<T = unknown>(
  method: string,
  params: Record<string, unknown> = {},
): Promise<T> {
  const invoke = window.__lgInvoke;
  if (!invoke) return Promise.reject(new Error('插件宿主桥不可用'));
  return invoke(method, params) as Promise<T>;
}

export async function refreshPluginServer(): Promise<void> {
  await invokePlugin('session.refresh');
}

export function pluginToast(input: ToastInput | string): void {
  const value: ToastInput = typeof input === 'string' ? { title: input, tone: 'info' } : input;
  void invokePlugin('ui.toast', value as unknown as Record<string, unknown>).catch(() => undefined);
}

export async function copyPluginText(text: string): Promise<void> {
  await invokePlugin('ui.clipboard', { text });
}

export const pluginStorage = {
  async get<T = unknown>(key: string): Promise<T | null> {
    const value = await invokePlugin<T | null>('storage.get', { key });
    return value ?? null;
  },
  async set(key: string, value: unknown): Promise<void> {
    await invokePlugin('storage.set', { key, value });
  },
};

export function statusTone(status: ServerStatus): 'online' | 'warning' | 'danger' | 'muted' | 'info' {
  if (status === 'warning') return 'warning';
  if (status === 'error') return 'danger';
  if (status === 'offline') return 'muted';
  if (status === 'connecting') return 'info';
  return 'online';
}

export function statusLabel(status: ServerStatus): string {
  return (
    {
      online: '在线',
      warning: '需关注',
      error: '连接失败',
      offline: '已离线',
      connecting: '连接中',
    } as const
  )[status];
}
