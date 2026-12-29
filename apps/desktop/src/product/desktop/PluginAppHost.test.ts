import { nextTick, reactive } from 'vue';
import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Server } from '../types';

const api = vi.hoisted(() => ({
  windowOpen: vi.fn(async (_input: unknown) => ({
    url: 'http://127.0.0.1:4321/plugin/token/index.html',
  })),
  windowContext: vi.fn(async (_instanceId: string, _context: unknown) => undefined),
  call: vi.fn(async (_instanceId: string, _method: string, _params: Record<string, unknown>) => 'ok'),
  windowClose: vi.fn(async (_instanceId: string) => undefined),
}));
const listeners = vi.hoisted(() => new Map<string, (payload: unknown) => void>());

vi.mock('../plugins/api', () => ({ pluginApi: api }));
vi.mock('../store', async () => {
  const { reactive: makeReactive } = await import('vue');
  return { state: makeReactive({ themes: { desktop: 'dark' } }) };
});
vi.mock('../ssh/tauri', () => ({
  isTauriRuntime: () => true,
  listenEvent: (event: string, handler: (payload: unknown) => void) => {
    listeners.set(event, handler);
    return () => listeners.delete(event);
  },
}));
vi.mock('@vueuse/core', async () => {
  const { ref } = await import('vue');
  return { usePreferredDark: () => ref(false) };
});

import PluginAppHost from './PluginAppHost.vue';
import { state } from '../store';

function makeServer(): Server {
  return {
    id: 'srv-1',
    name: '生产机',
    ip: '10.0.0.8',
    port: 22,
  } as unknown as Server;
}

function fakeFrameWindow(frame: HTMLIFrameElement) {
  const fake = { postMessage: vi.fn() };
  Object.defineProperty(frame, 'contentWindow', { configurable: true, value: fake });
  return fake;
}

function dispatchFromFrame(frame: HTMLIFrameElement, data: unknown) {
  const source = frame.contentWindow;
  const event = new MessageEvent('message', { data });
  Object.defineProperty(event, 'source', { value: source });
  window.dispatchEvent(event);
}

beforeEach(() => {
  vi.clearAllMocks();
  listeners.clear();
  state.themes.desktop = 'dark';
});

afterEach(() => {
  document.body.innerHTML = '';
});

describe('PluginAppHost', () => {
  it('loads a sandboxed iframe, handshakes, forwards calls and syncs context/theme', async () => {
    const server = reactive(makeServer());
    const focus = vi.fn();
    const wrapper = mount(PluginAppHost, {
      props: { pluginId: 'about', server },
      global: { provide: { 'lg:focus-window': focus } },
    });
    await flushPromises();

    expect(api.windowOpen).toHaveBeenCalledWith(
      expect.objectContaining({ instanceId: 'plugin-about-srv-1', pluginId: 'about', serverId: 'srv-1' }),
    );
    const iframe = wrapper.get('iframe');
    expect(iframe.attributes('sandbox')).toBe('allow-scripts');
    expect(iframe.attributes('src')).toBe('http://127.0.0.1:4321/plugin/token/index.html');
    const contentWindow = iframe.element as HTMLIFrameElement;
    const fake = fakeFrameWindow(contentWindow);
    const post = fake.postMessage;

    dispatchFromFrame(contentWindow, { lg: 'ready' });
    await flushPromises();
    expect(post).toHaveBeenCalledWith(
      expect.objectContaining({ lg: 'init', context: expect.objectContaining({ id: 'srv-1' }) }),
      '*',
    );
    expect(wrapper.text()).not.toContain('正在打开插件');

    dispatchFromFrame(contentWindow, { lg: 'request', id: 7, method: 'session.refresh', params: {} });
    await flushPromises();
    expect(api.call).toHaveBeenCalledWith('plugin-about-srv-1', 'session.refresh', {});
    expect(post).toHaveBeenCalledWith({ lg: 'response', id: 7, ok: true, result: 'ok' }, '*');

    dispatchFromFrame(contentWindow, { lg: 'focus' });
    expect(focus).toHaveBeenCalledWith('about');

    server.name = '生产机-新';
    await nextTick();
    await flushPromises();
    expect(api.windowContext).toHaveBeenCalledWith(
      'plugin-about-srv-1',
      expect.objectContaining({ name: '生产机-新' }),
    );
    expect(post).toHaveBeenCalledWith(
      expect.objectContaining({ lg: 'context', context: expect.objectContaining({ name: '生产机-新' }) }),
      '*',
    );

    state.themes.desktop = 'dark';
    state.themes.desktop = 'win11-dark';
    await nextTick();
    await flushPromises();
    expect(post).toHaveBeenCalledWith(expect.objectContaining({ lg: 'theme' }), '*');

    wrapper.unmount();
    await flushPromises();
    expect(api.windowClose).toHaveBeenCalledWith('plugin-about-srv-1');
  });

  it('reports an error when opening fails and allows retry', async () => {
    api.windowOpen.mockRejectedValueOnce(new Error('插件未安装'));
    const server = reactive(makeServer());
    const wrapper = mount(PluginAppHost, { props: { pluginId: 'about', server } });
    await flushPromises();
    expect(wrapper.text()).toContain('插件未能启动');
    expect(wrapper.text()).toContain('插件未安装');

    await wrapper.get('button').trigger('click');
    await flushPromises();
    expect(api.windowOpen).toHaveBeenCalledTimes(2);
    expect(wrapper.find('iframe').exists()).toBe(true);
    wrapper.unmount();
  });

  it('handles backend closed and call error responses', async () => {
    const server = reactive(makeServer());
    const wrapper = mount(PluginAppHost, { props: { pluginId: 'about', server } });
    await flushPromises();
    const iframe = wrapper.element.querySelector('iframe') as HTMLIFrameElement;
    const fake = fakeFrameWindow(iframe);
    const post = fake.postMessage;
    dispatchFromFrame(iframe, { lg: 'ready' });
    await flushPromises();

    api.call.mockRejectedValueOnce(new Error('能力未授权'));
    dispatchFromFrame(iframe, { lg: 'request', id: 9, method: 'ui.clipboard', params: {} });
    await flushPromises();
    expect(post).toHaveBeenCalledWith(
      { lg: 'response', id: 9, ok: false, error: '能力未授权' },
      '*',
    );

    listeners.get('plugin://closed')?.({ instanceId: 'plugin-about-srv-1', reason: 'closed' });
    await nextTick();
    expect(wrapper.text()).toContain('插件已被禁用、卸载或重装');
    wrapper.unmount();
  });
});
