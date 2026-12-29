import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.hoisted(() => vi.fn(async () => undefined));
const runtime = vi.hoisted(() => ({ tauri: false }));

vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('./ssh/tauri', () => ({ isTauriRuntime: () => runtime.tauri }));

beforeEach(() => {
  vi.resetModules();
  invoke.mockClear();
});

describe('signalAppReady', () => {
  it('signals the backend once when running in Tauri', async () => {
    runtime.tauri = true;
    const { signalAppReady } = await import('./appReady');
    await signalAppReady();
    await signalAppReady();
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith('app_ready');
  });

  it('does nothing in the web preview', async () => {
    runtime.tauri = false;
    const { signalAppReady } = await import('./appReady');
    await signalAppReady();
    expect(invoke).not.toHaveBeenCalled();
  });
});
