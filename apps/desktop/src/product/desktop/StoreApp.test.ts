import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PluginInfo } from '../plugins/api';

const api = vi.hoisted(() => ({
  list: vi.fn(),
  installBuiltin: vi.fn(),
  installLocal: vi.fn(),
  pickPackage: vi.fn(),
  setEnabled: vi.fn(),
  uninstall: vi.fn(),
}));
const ui = vi.hoisted(() => ({
  confirm: vi.fn(async () => true),
  toast: vi.fn(),
}));

vi.mock('../ssh/tauri', () => ({ isTauriRuntime: () => true }));
vi.mock('../plugins/api', () => ({ pluginApi: api }));
vi.mock('../ui', () => ({ confirm: ui.confirm, toast: ui.toast }));

import StoreApp from './StoreApp.vue';
import { pluginList } from '../plugins/store';

function pluginInfo(over: Partial<PluginInfo> = {}): PluginInfo {
  return {
    manifest: {
      schemaVersion: 1,
      apiVersion: 1,
      id: 'about',
      name: '系统信息',
      version: '1.0.0',
      description: '硬件、系统与安全信息',
      icon: 'about',
      tile: 'tile-about',
      window: { width: 780, height: 560 },
      capabilities: ['session.read', 'ui.toast'],
    },
    installed: true,
    enabled: true,
    builtin: true,
    source: 'builtin',
    ...over,
  };
}

function button(wrapper: ReturnType<typeof mount>, label: string) {
  return wrapper.findAll('button').find((item) => item.text().trim() === label);
}

beforeEach(() => {
  vi.clearAllMocks();
  api.list.mockResolvedValue([
    pluginInfo(),
    pluginInfo({
      manifest: { ...pluginInfo().manifest, id: 'disks', name: '磁盘管理', icon: 'disks' },
      installed: false,
      enabled: false,
    }),
  ]);
});

afterEach(() => {
  pluginList.value = [];
});

describe('StoreApp', () => {
  it('lists installed and builtin plugins with capability hints', async () => {
    const wrapper = mount(StoreApp);
    await flushPromises();
    expect(wrapper.text()).toContain('软件商店');
    expect(wrapper.text()).toContain('系统信息');
    expect(wrapper.text()).toContain('磁盘管理');
    expect(wrapper.text()).toContain('当前服务器数据');
    expect(button(wrapper, '卸载')).toBeTruthy();
    expect(button(wrapper, '安装')).toBeTruthy();
    wrapper.unmount();
  });

  it('installs a builtin plugin from the catalog', async () => {
    api.installBuiltin.mockResolvedValue(
      pluginInfo({ manifest: { ...pluginInfo().manifest, id: 'disks', name: '磁盘管理' } }),
    );
    const wrapper = mount(StoreApp);
    await flushPromises();
    await button(wrapper, '安装')?.trigger('click');
    await flushPromises();
    expect(api.installBuiltin).toHaveBeenCalledWith('disks');
    expect(ui.toast).toHaveBeenCalledWith(expect.objectContaining({ title: '已安装「磁盘管理」' }));
    wrapper.unmount();
  });

  it('asks for confirmation and uninstalls a plugin', async () => {
    api.uninstall.mockResolvedValue(undefined);
    const wrapper = mount(StoreApp);
    await flushPromises();
    await button(wrapper, '卸载')?.trigger('click');
    await flushPromises();
    expect(ui.confirm).toHaveBeenCalledWith(
      expect.objectContaining({ title: '卸载「系统信息」', tone: 'danger' }),
    );
    expect(api.uninstall).toHaveBeenCalledWith('about');
    wrapper.unmount();
  });

  it('does not uninstall when the confirmation is cancelled', async () => {
    ui.confirm.mockResolvedValueOnce(false);
    const wrapper = mount(StoreApp);
    await flushPromises();
    await button(wrapper, '卸载')?.trigger('click');
    await flushPromises();
    expect(api.uninstall).not.toHaveBeenCalled();
    wrapper.unmount();
  });
});
