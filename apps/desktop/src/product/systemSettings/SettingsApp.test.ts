// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import type { Server } from '../types';
import type { SystemSettingsApi, SystemSettingsSnapshot } from './api';

const ui = vi.hoisted(() => ({
  toast: vi.fn(),
  confirm: vi.fn(),
}));

const sudo = vi.hoisted(() => ({
  ensureSudoElevation: vi.fn(),
}));

vi.mock('../ui', () => ({
  toast: ui.toast,
  confirm: ui.confirm,
}));

vi.mock('../sudoElevation', () => ({
  ensureSudoElevation: sudo.ensureSudoElevation,
}));

import SettingsApp from './SettingsApp.vue';

function snapshot(patch: Partial<SystemSettingsSnapshot> = {}): SystemSettingsSnapshot {
  return {
    hostname: 'web-01',
    osName: 'Debian GNU/Linux 12',
    timezone: 'UTC',
    ntpEnabled: true,
    ntpSynchronized: true,
    timeSyncSupported: true,
    timezones: ['UTC', 'Asia/Shanghai'],
    dns: { servers: ['223.5.5.5'], managed: false, editable: true, reason: '' },
    ssh: {
      editable: true,
      reason: '',
      port: 22,
      permitRootLogin: 'prohibit-password',
      passwordAuthentication: true,
      pubkeyAuthentication: true,
    },
    kernel: {
      swappiness: 60,
      bbrEnabled: false,
      bbrSupported: true,
      congestionControl: 'cubic',
      defaultQdisc: 'fq_codel',
    },
    swap: {
      swaps: [],
      totalMb: 0,
      freeMb: 0,
      managedExists: false,
      managedActive: false,
      managedSizeMb: null,
      managedInFstab: false,
    },
    ...patch,
  };
}

function fakeApi(current = snapshot()): { api: SystemSettingsApi; get: ReturnType<typeof vi.fn>; apply: ReturnType<typeof vi.fn> } {
  const get = vi.fn().mockResolvedValue(current);
  const apply = vi.fn().mockResolvedValue({ auditId: 1, message: '设置已更新' });
  return {
    api: { available: true, get, apply } as SystemSettingsApi,
    get,
    apply,
  };
}

const server = { id: 'srv_1', user: 'ops', ip: '192.168.5.25', elevation: null } as Server;

function mountApp(api: SystemSettingsApi) {
  return mount(SettingsApp, {
    props: { server, api },
    attachTo: document.body,
    global: { stubs: { teleport: true } },
  });
}

beforeEach(() => {
  vi.resetAllMocks();
  ui.confirm.mockResolvedValue(true);
  sudo.ensureSudoElevation.mockResolvedValue({
    active: true,
    passwordless: false,
    files: true,
    docker: true,
    reasons: [],
  });
  document.body.innerHTML = '';
});

afterEach(() => {
  document.body.innerHTML = '';
});

describe('remote settings app', () => {
  it('hides advanced settings until the risk confirmation is accepted', async () => {
    const { api } = fakeApi();
    const wrapper = mountApp(api);
    await flushPromises();

    expect(wrapper.text()).toContain('系统与时间');
    expect(wrapper.text()).toContain('DNS 解析');
    expect(wrapper.text()).not.toContain('SSH 登录策略');
    expect(wrapper.text()).not.toContain('Swap 与内核');

    const locked = wrapper.findAll('button').find((button) => button.text().includes('高级设置'));
    expect(locked).toBeTruthy();
    await locked!.trigger('click');
    await flushPromises();
    expect(document.body.textContent).toContain('启用高级设置');

    const confirmButton = Array.from(document.body.querySelectorAll('button')).find((button) =>
      button.textContent?.includes('我已了解，继续查看'),
    );
    expect(confirmButton).toBeTruthy();
    confirmButton!.click();
    await flushPromises();

    expect(wrapper.text()).toContain('SSH 登录策略');
    expect(wrapper.text()).toContain('Swap 与内核');
    expect(wrapper.find('#rs-ssh-port').exists()).toBe(true);
    wrapper.unmount();
  });

  it('saves host changes and reloads the snapshot', async () => {
    const data = snapshot();
    const { api, get, apply } = fakeApi(data);
    const wrapper = mountApp(api);
    await flushPromises();

    await wrapper.get('#rs-hostname').setValue('web-02');
    const save = wrapper.findAll('button').find((button) => button.text().includes('保存系统与时间'));
    expect(save).toBeTruthy();
    await save!.trigger('click');
    await flushPromises();

    expect(apply).toHaveBeenCalledWith('srv_1', 'host', {
      hostname: 'web-02',
      timezone: 'UTC',
      ntp: true,
    });
    expect(get).toHaveBeenCalledTimes(2);
    expect(ui.toast).toHaveBeenCalledWith(expect.objectContaining({ title: '设置已更新', tone: 'success' }));
    wrapper.unmount();
  });

  it('prompts for sudo elevation and retries once when SUDO_REQUIRED', async () => {
    const { api, apply } = fakeApi();
    apply
      .mockRejectedValueOnce({ code: 'SUDO_REQUIRED', message: '该操作需要系统授权。', hint: '' })
      .mockResolvedValueOnce({ auditId: 2, message: 'DNS 已更新' });
    const wrapper = mountApp(api);
    await flushPromises();
    const dnsTab = wrapper.findAll('button').find((button) => button.text().includes('DNS 解析'));
    await dnsTab!.trigger('click');
    await flushPromises();
    await wrapper.get('#rs-dns').setValue('8.8.8.8, 1.1.1.1');
    const save = wrapper.findAll('button').find((button) => button.text().includes('保存 DNS 设置'));
    await save!.trigger('click');
    await flushPromises();

    expect(sudo.ensureSudoElevation).toHaveBeenCalledTimes(1);
    expect(apply).toHaveBeenCalledTimes(2);
    expect(apply).toHaveBeenLastCalledWith('srv_1', 'dns', { servers: ['8.8.8.8', '1.1.1.1'] });
    wrapper.unmount();
  });

  it('confirms before removing the managed swap file', async () => {
    const data = snapshot({
      swap: {
        swaps: [{ path: '/swapfile', kind: 'file', sizeMb: 2048, usedMb: 0, priority: -2 }],
        totalMb: 2048,
        freeMb: 2048,
        managedExists: true,
        managedActive: true,
        managedSizeMb: 2048,
        managedInFstab: true,
      },
    });
    const { api, apply } = fakeApi(data);
    const wrapper = mountApp(api);
    await flushPromises();
    const locked = wrapper.findAll('button').find((button) => button.text().includes('高级设置'));
    await locked!.trigger('click');
    await flushPromises();
    const confirmButton = Array.from(document.body.querySelectorAll('button')).find((button) =>
      button.textContent?.includes('我已了解，继续查看'),
    );
    confirmButton!.click();
    await flushPromises();
    const swapTab = wrapper.findAll('button').find((button) => button.text().includes('Swap 与内核'));
    await swapTab!.trigger('click');
    await flushPromises();

    const remove = wrapper.findAll('button').find((button) => button.text().includes('移除 /swapfile'));
    expect(remove).toBeTruthy();
    await remove!.trigger('click');
    await flushPromises();

    expect(ui.confirm).toHaveBeenCalledWith(
      expect.objectContaining({ title: '移除 /swapfile', tone: 'danger' }),
    );
    expect(apply).toHaveBeenCalledWith('srv_1', 'swap.remove', {});
    wrapper.unmount();
  });

  it('shows an unsupported notice outside the desktop client', async () => {
    const api: SystemSettingsApi = {
      available: false,
      get: vi.fn().mockRejectedValue({ code: 'UNSUPPORTED', message: '真实 SSH 仅桌面版可用', hint: '' }),
      apply: vi.fn(),
    };
    const wrapper = mountApp(api);
    await flushPromises();
    expect(wrapper.text()).toContain('真实 SSH 仅桌面版可用');
    wrapper.unmount();
  });
});
