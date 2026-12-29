import { nextTick, reactive, ref } from 'vue';
import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Server } from '../types';
import type { DesktopWindowState } from './useDesktopWindows';

const api = vi.hoisted(() => ({
  windowOpen: vi.fn(async (_input: unknown) => undefined),
  windowSync: vi.fn(async (_input: unknown) => undefined),
  windowTheme: vi.fn(async (_instanceId: string, _theme: unknown) => undefined),
  windowContext: vi.fn(async (_instanceId: string, _context: unknown) => undefined),
  windowClose: vi.fn(async (_instanceId: string) => undefined),
}));
const listeners = vi.hoisted(() => new Map<string, (payload: unknown) => void>());
const state = vi.hoisted(() => ({ themes: { desktop: 'dark' } }));

vi.mock('../plugins/api', () => ({ pluginApi: api }));
vi.mock('../store', () => ({ state }));
vi.mock('../ui', () => ({ confirmState: ref(null), toasts: reactive([]) }));
vi.mock('../ssh/tauri', () => ({
  isTauriRuntime: () => true,
  listenEvent: (event: string, handler: (payload: unknown) => void) => {
    listeners.set(event, handler);
    return () => listeners.delete(event);
  },
}));
vi.mock('@vueuse/core', async () => {
  const { ref: makeRef } = await import('vue');
  return { usePreferredDark: () => makeRef(false) };
});

import PluginAppHost from './PluginAppHost.vue';

function makeRect(left: number, top: number, width: number, height: number): DOMRect {
  return {
    left,
    top,
    width,
    height,
    right: left + width,
    bottom: top + height,
    x: left,
    y: top,
    toJSON: () => ({}),
  } as DOMRect;
}

const RECTS = new Map<string, DOMRect>();

function makeServer(): Server {
  return {
    id: 'srv-1',
    name: '生产机',
    ip: '10.0.0.8',
    port: 22,
  } as unknown as Server;
}

function makeWin(over: Partial<DesktopWindowState> = {}): DesktopWindowState {
  return {
    app: 'about',
    x: 100,
    y: 80,
    w: 760,
    h: 520,
    z: 5,
    minimized: false,
    maximized: false,
    restore: null,
    ...over,
  };
}

let originalRect: typeof HTMLElement.prototype.getBoundingClientRect;
let originalRaf: typeof window.requestAnimationFrame;
let originalCancelRaf: typeof window.cancelAnimationFrame;
let originalResizeObserver: typeof ResizeObserver | undefined;

class FakeResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

beforeEach(() => {
  vi.clearAllMocks();
  listeners.clear();
  RECTS.clear();
  originalRect = HTMLElement.prototype.getBoundingClientRect;
  originalRaf = window.requestAnimationFrame;
  originalCancelRaf = window.cancelAnimationFrame;
  originalResizeObserver = globalThis.ResizeObserver;
  window.requestAnimationFrame = ((cb: FrameRequestCallback) => {
    cb(0);
    return 1;
  }) as typeof window.requestAnimationFrame;
  window.cancelAnimationFrame = (() => undefined) as typeof window.cancelAnimationFrame;
  globalThis.ResizeObserver = FakeResizeObserver as unknown as typeof ResizeObserver;
  HTMLElement.prototype.getBoundingClientRect = function getBoundingClientRect() {
    const element = this as HTMLElement;
    if (element.classList.contains('plugin-host')) return makeRect(100, 80, 760, 520);
    const key = element.dataset.rectKey;
    if (key && RECTS.has(key)) return RECTS.get(key) as DOMRect;
    return makeRect(0, 0, 0, 0);
  };
});

afterEach(() => {
  HTMLElement.prototype.getBoundingClientRect = originalRect;
  window.requestAnimationFrame = originalRaf;
  window.cancelAnimationFrame = originalCancelRaf;
  if (originalResizeObserver) globalThis.ResizeObserver = originalResizeObserver;
  else Reflect.deleteProperty(globalThis, 'ResizeObserver');
  document.body.innerHTML = '';
});

describe('PluginAppHost', () => {
  it('opens the plugin process with inset geometry, theme, context and occlusion masks', async () => {
    const server = reactive(makeServer());
    const host = document.createElement('section');
    host.dataset.lgWin = 'about';
    host.dataset.lgWinZ = '5';
    const toast = document.createElement('div');
    toast.dataset.lgOccluder = '';
    toast.dataset.rectKey = 'toast';
    RECTS.set('toast', makeRect(200, 200, 100, 100));
    const higher = document.createElement('section');
    higher.dataset.lgWin = 'other';
    higher.dataset.lgWinZ = '9';
    higher.dataset.rectKey = 'higher';
    RECTS.set('higher', makeRect(300, 300, 80, 80));
    const lower = document.createElement('section');
    lower.dataset.lgWin = 'lower';
    lower.dataset.lgWinZ = '2';
    lower.dataset.rectKey = 'lower';
    RECTS.set('lower', makeRect(400, 400, 50, 50));
    host.appendChild(toast);
    host.appendChild(higher);
    host.appendChild(lower);
    document.body.appendChild(host);

    const win = makeWin();
    const windows = ref([win]);
    const wrapper = mount(PluginAppHost, {
      attachTo: host,
      props: { pluginId: 'about', server, win },
      global: {
        provide: {
          'lg:desktop-windows': windows,
          'lg:desktop-overlay-key': ref(''),
          'lg:focus-window': vi.fn(),
        },
      },
    });
    await flushPromises();

    expect(api.windowOpen).toHaveBeenCalledTimes(1);
    const input = api.windowOpen.mock.calls[0][0] as unknown as Record<string, unknown>;
    expect(input.instanceId).toBe('plugin-about-srv-1');
    expect(input.pluginId).toBe('about');
    expect(input.serverId).toBe('srv-1');
    // 非最大化时左右和底部各让出 6px 给缩放把手。
    expect(input.x).toBe(106);
    expect(input.y).toBe(80);
    expect(input.w).toBe(748);
    expect(input.h).toBe(514);
    expect(input.visible).toBe(true);
    const masks = input.masks as number[][];
    expect(masks).toContainEqual([200, 200, 100, 100]);
    expect(masks).toContainEqual([300, 300, 80, 80]);
    expect(masks).not.toContainEqual([400, 400, 50, 50]);
    expect((input.theme as { mode: string }).mode).toBe('dark');
    expect(input.context).toMatchObject({ id: 'srv-1', name: '生产机' });

    expect(api.windowSync).toHaveBeenCalled();
    const sync = api.windowSync.mock.calls[0][0] as unknown as Record<string, unknown>;
    expect(sync).toMatchObject({ instanceId: 'plugin-about-srv-1', x: 106, y: 80, w: 748, h: 514 });

    server.name = '生产机-新';
    await nextTick();
    await flushPromises();
    expect(api.windowContext).toHaveBeenCalledWith(
      'plugin-about-srv-1',
      expect.objectContaining({ name: '生产机-新' }),
    );

    wrapper.unmount();
    await flushPromises();
    expect(api.windowClose).toHaveBeenCalledWith('plugin-about-srv-1');
  });

  it('hides the native surface when the desktop window is minimized', async () => {
    const server = reactive(makeServer());
    const win = reactive(makeWin({ minimized: true }));
    const wrapper = mount(PluginAppHost, {
      props: { pluginId: 'about', server, win },
      global: {
        provide: {
          'lg:desktop-windows': ref([win]),
          'lg:desktop-overlay-key': ref(''),
          'lg:focus-window': vi.fn(),
        },
      },
    });
    await flushPromises();
    const input = api.windowOpen.mock.calls[0][0] as unknown as Record<string, unknown>;
    expect(input.visible).toBe(false);
    wrapper.unmount();
  });
});
