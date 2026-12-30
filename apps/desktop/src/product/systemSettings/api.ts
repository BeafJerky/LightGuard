import { SshCommandError, UNSUPPORTED_HINT, UNSUPPORTED_MESSAGE } from '../ssh/backend';
import { call, isTauriRuntime } from '../ssh/tauri';

export interface DnsSettings {
  servers: string[];
  managed: boolean;
  editable: boolean;
  reason: string;
}

export interface SshSettings {
  editable: boolean;
  reason: string;
  port: number;
  permitRootLogin: string;
  passwordAuthentication: boolean;
  pubkeyAuthentication: boolean;
}

export interface KernelSettings {
  swappiness: number;
  bbrEnabled: boolean;
  bbrSupported: boolean;
  congestionControl: string;
  defaultQdisc: string;
}

export interface SwapEntry {
  path: string;
  kind: string;
  sizeMb: number;
  usedMb: number;
  priority: number;
}

export interface SwapSettings {
  swaps: SwapEntry[];
  totalMb: number;
  freeMb: number;
  managedExists: boolean;
  managedActive: boolean;
  managedSizeMb: number | null;
  managedInFstab: boolean;
}

export interface SystemSettingsSnapshot {
  hostname: string;
  osName: string;
  timezone: string;
  ntpEnabled: boolean;
  ntpSynchronized: boolean;
  timeSyncSupported: boolean;
  timezones: string[];
  dns: DnsSettings;
  ssh: SshSettings;
  kernel: KernelSettings;
  swap: SwapSettings;
}

export type SystemSettingsKind = 'host' | 'dns' | 'ssh' | 'kernel' | 'swap.create' | 'swap.remove';

export interface ApplySettingsResult {
  auditId: number;
  message: string;
}

export interface SystemSettingsApi {
  readonly available: boolean;
  get(serverId: string): Promise<SystemSettingsSnapshot>;
  apply(serverId: string, kind: SystemSettingsKind, payload: Record<string, unknown>): Promise<ApplySettingsResult>;
}

export function createTauriSystemSettingsApi(): SystemSettingsApi {
  return {
    available: true,
    get(serverId) {
      return call('system_settings_get', { serverId });
    },
    apply(serverId, kind, payload) {
      return call('system_settings_apply', { serverId, kind, payload });
    },
  };
}

export function createUnsupportedSystemSettingsApi(): SystemSettingsApi {
  const reject = <T,>(): Promise<T> =>
    Promise.reject(new SshCommandError('UNSUPPORTED', UNSUPPORTED_MESSAGE, UNSUPPORTED_HINT));
  return {
    available: false,
    get: reject,
    apply: reject,
  };
}

export const systemSettingsApi: SystemSettingsApi = isTauriRuntime()
  ? createTauriSystemSettingsApi()
  : createUnsupportedSystemSettingsApi();
