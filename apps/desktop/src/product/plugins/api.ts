import { isTauriRuntime } from '../ssh/tauri';

export interface PluginManifest {
  schemaVersion: number;
  apiVersion: number;
  id: string;
  name: string;
  version: string;
  description: string;
  icon: string;
  tile: string;
  window: { width: number; height: number };
  capabilities: string[];
}

export interface PluginInfo {
  manifest: PluginManifest;
  installed: boolean;
  enabled: boolean;
  builtin: boolean;
  source: string | null;
}

export interface PluginThemePayload {
  vars: Record<string, string>;
  mode: string;
}

export interface PluginWindowOpenInput {
  instanceId: string;
  pluginId: string;
  serverId: string;
  x: number;
  y: number;
  w: number;
  h: number;
  masks: number[][];
  visible: boolean;
  theme: PluginThemePayload;
  context: unknown;
}

export interface PluginWindowSyncInput {
  instanceId: string;
  x: number;
  y: number;
  w: number;
  h: number;
  masks: number[][];
  visible: boolean;
}

type CoreModule = typeof import('@tauri-apps/api/core');
let corePromise: Promise<CoreModule> | null = null;
const loadCore = () => (corePromise ??= import('@tauri-apps/api/core'));

async function pluginCall<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) throw new Error('插件功能仅桌面端可用');
  const { invoke } = await loadCore();
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    if (error instanceof Error) throw error;
    throw new Error(typeof error === 'string' ? error : '插件操作失败');
  }
}

export const pluginApi = {
  list: () => pluginCall<PluginInfo[]>('plugins_list'),
  installBuiltin: (id: string) => pluginCall<PluginInfo>('plugins_install_builtin', { id }),
  installLocal: (path: string) => pluginCall<PluginInfo>('plugins_install_local', { path }),
  pickPackage: () => pluginCall<string | null>('plugins_pick_package'),
  setEnabled: (id: string, enabled: boolean) =>
    pluginCall<void>('plugins_set_enabled', { id, enabled }),
  uninstall: (id: string) => pluginCall<void>('plugins_uninstall', { id }),
  windowOpen: (input: PluginWindowOpenInput) =>
    pluginCall<void>('plugin_window_open', { input }),
  windowSync: (input: PluginWindowSyncInput) =>
    pluginCall<void>('plugin_window_sync', { input }),
  windowTheme: (instanceId: string, theme: PluginThemePayload) =>
    pluginCall<void>('plugin_window_theme', {
      input: { instanceId, vars: theme.vars, mode: theme.mode },
    }),
  windowContext: (instanceId: string, context: unknown) =>
    pluginCall<void>('plugin_window_context', { input: { instanceId, context } }),
  windowClose: (instanceId: string) =>
    pluginCall<void>('plugin_window_close', { instanceId }),
  closeAll: () => pluginCall<void>('plugins_close_all'),
  rpcRespond: (
    requestId: string,
    ok: boolean,
    result?: unknown,
    error?: string,
  ) =>
    pluginCall<void>('plugin_rpc_respond', {
      requestId,
      ok,
      result: result ?? null,
      error: error ?? null,
    }),
};
