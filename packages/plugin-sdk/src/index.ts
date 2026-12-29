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

interface HostMessage {
  lg?: string;
  id?: unknown;
  method?: unknown;
  params?: unknown;
  ok?: unknown;
  result?: unknown;
  error?: unknown;
  context?: unknown;
  themeVars?: unknown;
  themeMode?: unknown;
  vars?: unknown;
  mode?: unknown;
}

const server = ref<PluginServerContext | null>(null);
const pending = new Map<number, { resolve: (value: unknown) => void; reject: (error: Error) => void }>();
let seq = 0;
let started = false;

function postToHost(message: Record<string, unknown>) {
  try {
    window.parent.postMessage(message, '*');
  } catch {
    /* host bridge unavailable */
  }
}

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

export function initPluginRuntime(): Promise<void> {
  if (started) return Promise.resolve();
  started = true;
  window.addEventListener('message', (event: MessageEvent) => {
    const data = event.data as HostMessage | null;
    if (!data || typeof data !== 'object' || typeof data.lg !== 'string') return;
    if (data.lg === 'init') {
      applyTheme({
        vars: (data.themeVars ?? {}) as Record<string, string>,
        mode: typeof data.themeMode === 'string' ? data.themeMode : 'dark',
      });
      server.value = (data.context as PluginServerContext | null) ?? null;
      return;
    }
    if (data.lg === 'context') {
      server.value = (data.context as PluginServerContext | null) ?? null;
      return;
    }
    if (data.lg === 'theme') {
      applyTheme({
        vars: (data.vars ?? {}) as Record<string, string>,
        mode: typeof data.mode === 'string' ? data.mode : 'dark',
      });
      return;
    }
    if (data.lg === 'response') {
      const id = Number(data.id);
      const item = pending.get(id);
      if (!item) return;
      pending.delete(id);
      if (data.ok === true) item.resolve(data.result);
      else {
        item.reject(new Error(typeof data.error === 'string' ? data.error : '插件调用失败'));
      }
    }
  });
  window.addEventListener(
    'pointerdown',
    () => {
      postToHost({ lg: 'focus' });
    },
    true,
  );
  postToHost({ lg: 'ready' });
  return Promise.resolve();
}

export function usePluginServer(): Ref<PluginServerContext | null> {
  return server;
}

export function invokePlugin<T = unknown>(
  method: string,
  params: Record<string, unknown> = {},
): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const id = ++seq;
    pending.set(id, { resolve: resolve as (value: unknown) => void, reject });
    postToHost({ lg: 'request', id, method, params });
  });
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

export function formatRate(mbps: number): string {
  if (!Number.isFinite(mbps) || mbps <= 0) return '0 KB/s';
  if (mbps < 1) {
    const kbps = mbps * 1024;
    return kbps < 10 ? `${kbps.toFixed(1)} KB/s` : `${Math.round(kbps)} KB/s`;
  }
  return `${mbps.toFixed(1)} MB/s`;
}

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
