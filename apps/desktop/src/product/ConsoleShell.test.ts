import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import ConsoleShell from './ConsoleShell.vue';

vi.mock('./router', async () => {
  const { ref } = await import('vue');
  return {
    route: ref({ name: 'overview' }),
    navigate: vi.fn(),
  };
});

vi.mock('./store', async () => {
  const { reactive, ref } = await import('vue');
  return {
    backendAvailable: true,
    fleet: ref({ total: 2, online: 1, warning: 1, attention: 0, sampled: 1 }),
    flushSettings: vi.fn(async () => {}),
    setTheme: vi.fn(),
    state: reactive({ themes: { console: 'macos' }, logs: [] }),
    tickAll: vi.fn(async () => {}),
    unreadEvents: ref(0),
  };
});

vi.mock('./fleetActions', async () => {
  const { ref } = await import('vue');
  return {
    offlineServers: ref([
      { id: 'a', status: 'offline' },
      { id: 'b', status: 'error' },
    ]),
    retryOfflineServers: vi.fn(async () => ({ total: 2, recovered: 2 })),
  };
});

vi.mock('./monitor', async () => {
  const { ref } = await import('vue');
  return { monitoredServers: ref([]) };
});

vi.mock('./alerts/store', async () => {
  const { reactive } = await import('vue');
  return {
    alertsState: reactive({ activeCount: 0 }),
    loadAlerts: vi.fn(async () => {}),
    subscribeAlerts: vi.fn(() => () => {}),
  };
});

vi.mock('./ui', () => ({
  openWizard: vi.fn(),
  toast: vi.fn(),
}));

vi.mock('./updater', async () => {
  const { reactive } = await import('vue');
  const updateController = reactive({
    state: { phase: 'idle', info: null, error: null },
    check: vi.fn(async () => {
      updateController.state.phase = 'up-to-date';
    }),
  });
  return { updateController };
});

vi.mock('./ssh/tauri', () => ({ isTauriRuntime: () => true }));

vi.mock('../windowState', async () => {
  const { ref } = await import('vue');
  return { isFullscreen: ref(false), toggleFullscreen: vi.fn() };
});

import { retryOfflineServers } from './fleetActions';
import { route } from './router';
import { flushSettings } from './store';
import { toast } from './ui';
import { updateController } from './updater';

beforeEach(() => {
  vi.clearAllMocks();
  route.value = { name: 'overview' };
  updateController.state.phase = 'idle';
  updateController.state.info = null;
  updateController.state.error = null;
});

describe('console topbar quick actions', () => {
  it('renders only icon buttons and removes the duplicate workspace menu', () => {
    const wrapper = mount(ConsoleShell, { slots: { default: 'content' } });
    expect(wrapper.find('.console-avatar').exists()).toBe(false);
    expect(wrapper.find('.workspace-menu').exists()).toBe(false);
    const actions = wrapper.findAll('.console-action');
    expect(actions.map((item) => item.attributes('title'))).toEqual([
      '重试离线主机（2 台）',
      '检查更新',
      '隐藏到托盘',
    ]);
    expect(actions[0].text()).toBe('2');
    expect(actions[1].text()).toBe('');
    expect(actions[2].text()).toBe('');
    expect(actions[1].find('use').attributes('href')).toBe('#lg-i-update');
  });

  it('uses a spinning refresh glyph while checking and download + dot when available', async () => {
    updateController.state.phase = 'checking';
    const wrapper = mount(ConsoleShell, { slots: { default: 'content' } });
    const update = wrapper.findAll('.console-action')[1];
    expect(update.find('use').attributes('href')).toBe('#lg-i-refresh');
    expect(update.classes()).toContain('is-busy');
    expect(update.attributes('aria-busy')).toBe('true');

    updateController.state.phase = 'available';
    updateController.state.info = {
      version: '0.25.0',
      currentVersion: '0.24.2',
    };
    await flushPromises();
    expect(update.find('use').attributes('href')).toBe('#lg-i-download');
    expect(update.find('.console-action__dot').exists()).toBe(true);
    expect(update.classes()).not.toContain('is-busy');
  });

  it('retries offline hosts and reports the outcome', async () => {
    const wrapper = mount(ConsoleShell, { slots: { default: 'content' } });
    await wrapper.findAll('.console-action')[0].trigger('click');
    await flushPromises();
    expect(retryOfflineServers).toHaveBeenCalledTimes(1);
    expect(toast).toHaveBeenCalledWith(
      expect.objectContaining({ title: '离线主机已全部恢复', tone: 'success' }),
    );
  });

  it('runs a manual update check and reports up-to-date', async () => {
    const wrapper = mount(ConsoleShell, { slots: { default: 'content' } });
    await wrapper.findAll('.console-action')[1].trigger('click');
    await flushPromises();
    expect(flushSettings).toHaveBeenCalled();
    expect(updateController.check).toHaveBeenCalledWith({ manual: true });
    expect(toast).toHaveBeenCalledWith(
      expect.objectContaining({ title: '已是最新版本', tone: 'success' }),
    );
  });

  it('keeps the add-server action on overview only', async () => {
    const wrapper = mount(ConsoleShell, { slots: { default: 'content' } });
    expect(wrapper.find('.console-head__actions').exists()).toBe(true);
    expect(wrapper.find('.console-head__actions').text()).toContain('添加服务器');

    for (const name of ['monitor', 'alerts', 'connections', 'settings'] as const) {
      route.value = { name };
      await flushPromises();
      expect(wrapper.find('.console-head__actions').exists()).toBe(false);
    }
  });
});
