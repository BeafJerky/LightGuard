import { beforeEach, describe, expect, it, vi } from 'vitest';
import { validatePayload } from './backup';

const STORE_KEY = 'lightguard.app.v1';

async function loadStore() {
  vi.resetModules();
  return import('./store');
}

beforeEach(async () => {
  (await import('./store')).cancelPendingPersist();
  window.localStorage.clear();
});

describe('themeLinked setting', () => {
  it('defaults to separate themes and reads a persisted unified mode', async () => {
    const store = await loadStore();
    expect(store.state.settings.themeLinked).toBe(false);

    window.localStorage.setItem(
      STORE_KEY,
      JSON.stringify({
        version: 2,
        settings: { interval: 5, autoRefresh: true, themeLinked: true },
        servers: [],
        logs: [],
      }),
    );
    const persisted = await loadStore();
    expect(persisted.state.settings.themeLinked).toBe(true);

    window.localStorage.setItem(
      STORE_KEY,
      JSON.stringify({
        version: 2,
        settings: { themeLinked: 'yes' },
        servers: [],
        logs: [],
      }),
    );
    const fallback = await loadStore();
    expect(fallback.state.settings.themeLinked).toBe(false);
  });

  it('normalizes divergent themes to the console theme when unified mode is loaded', async () => {
    window.localStorage.setItem(
      STORE_KEY,
      JSON.stringify({
        version: 2,
        themes: { console: 'macos', desktop: 'pixel' },
        settings: { themeLinked: true },
        servers: [],
        logs: [],
      }),
    );
    const store = await loadStore();
    expect(store.state.themes).toEqual({ console: 'macos', desktop: 'macos' });
  });

  it('normalizes themeLinked in backup payloads', () => {
    const linked = validatePayload({
      appVersion: '0.22.0',
      scope: { settings: true, connections: false },
      settings: { themeLinked: true },
      themes: { console: 'dark', desktop: 'dark' },
      connections: [],
    });
    expect(linked.payload.settings.themeLinked).toBe(true);

    const legacy = validatePayload({
      appVersion: '0.22.0',
      scope: { settings: true, connections: false },
      settings: {},
      themes: { console: 'dark', desktop: 'pixel' },
      connections: [],
    });
    expect(legacy.payload.settings.themeLinked).toBe(false);
  });
});
