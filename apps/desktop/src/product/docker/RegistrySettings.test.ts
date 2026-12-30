// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ref } from 'vue';
import { flushPromises, mount } from '@vue/test-utils';

const mocks = vi.hoisted(() => ({
  capabilities: vi.fn(),
  overview: vi.fn(),
  containers: vi.fn(),
  containerDetail: vi.fn(),
  stats: vi.fn(),
  images: vi.fn(),
  registryConfig: vi.fn(),
  registrySearch: vi.fn(),
  writeExecute: vi.fn(),
  writeCancel: vi.fn(),
  systemExecute: vi.fn(),
  openContainerTerminal: vi.fn(),
}));

const ui = vi.hoisted(() => ({
  toast: vi.fn(),
}));

const elevation = vi.hoisted(() => ({
  ensureSudoElevation: vi.fn(),
}));

// 组件与 hook 都在模块作用域取 dockerApi：这里整体替换成假实现。
vi.mock('./api', () => ({
  dockerApi: { available: true, ...mocks },
}));

vi.mock('../ssh', () => ({
  ssh: {},
  toSshError: (error: unknown) => error,
}));

vi.mock('../ui', () => ({
  toast: ui.toast,
}));

vi.mock('../sudoElevation', () => ({
  ensureSudoElevation: elevation.ensureSudoElevation,
}));

import type { RegistryConfig } from './api';
import type { Server } from '../types';
import RegistrySettings from './RegistrySettings.vue';

const server = { id: 'srv_1' } as Server;

function config(overrides: Partial<RegistryConfig> = {}): RegistryConfig {
  return {
    mirrors: ['https://docker.mirrors.ustc.edu.cn'],
    httpProxy: '',
    httpsProxy: '',
    noProxy: '',
    proxyConfigured: false,
    proxySupported: true,
    readable: true,
    invalid: false,
    note: '',
    ...overrides,
  };
}

function mountSettings(mode: 'mirrors' | 'proxy' = 'mirrors') {
  const root = document.createElement('div');
  document.body.appendChild(root);
  return mount(RegistrySettings, {
    props: { server, open: true, mode },
    attachTo: document.body,
    global: {
      // 面板只在拿到 Docker 应用根节点后才 Teleport 渲染内容。
      provide: { 'lg:docker-root': ref(root) },
      stubs: { teleport: true },
    },
  });
}

function writeResult(patch: Record<string, unknown> = {}) {
  return {
    auditId: 11,
    target: 'daemon.json',
    result: 'success',
    message: '已更新 daemon.json',
    ...patch,
  };
}

function findButton(wrapper: ReturnType<typeof mountSettings>, text: string) {
  return wrapper.findAll('button').find((button) => button.text() === text);
}

beforeEach(() => {
  vi.resetAllMocks();
  window.localStorage.clear();
});

afterEach(() => {
  document.body.innerHTML = '';
});

describe('registry settings', () => {
  it('rejects a non-http mirror before executing', async () => {
    mocks.registryConfig.mockResolvedValueOnce(config());
    const wrapper = mountSettings();
    await flushPromises();

    await wrapper.get('input[aria-label="加速源地址"]').setValue('ftp://mirror.example.com');
    await wrapper.get('.lgdocker-modal__foot .is-primary').trigger('click');
    await flushPromises();

    expect(mocks.systemExecute).not.toHaveBeenCalled();
    expect(wrapper.get('.lgdocker-field-error').text()).toContain('必须是 http:// 或 https:// URL');
    wrapper.unmount();
  });

  it('keeps the typed mirrors and re-reads the config when daemon.json turned invalid', async () => {
    mocks.registryConfig.mockResolvedValueOnce(config()).mockResolvedValueOnce(config());
    mocks.systemExecute.mockRejectedValueOnce({
      code: 'DAEMON_INVALID',
      message: 'daemon.json 解析失败',
      hint: '',
    });

    const wrapper = mountSettings();
    await flushPromises();
    expect(wrapper.get('input[aria-label="加速源地址"]').attributes('value')).toBeUndefined();
    expect((wrapper.get('input[aria-label="加速源地址"]').element as HTMLInputElement).value).toBe(
      'https://docker.mirrors.ustc.edu.cn',
    );

    const typed = 'https://mirror.example.com';
    await wrapper.get('input[aria-label="加速源地址"]').setValue(typed);
    await wrapper.get('.lgdocker-modal__foot .is-primary').trigger('click');
    await flushPromises();

    expect(mocks.systemExecute).toHaveBeenCalledTimes(1);
    // 失败原因展示在进度弹窗里，关闭弹窗后才走固定回归路径：多读一次配置，但不覆盖用户输入。
    expect(wrapper.text()).toContain('daemon.json 解析失败');
    const close = findButton(wrapper, '关闭');
    expect(close).toBeTruthy();
    await close!.trigger('click');
    await flushPromises();

    expect(mocks.registryConfig).toHaveBeenCalledTimes(2);
    expect(mocks.registryConfig).toHaveBeenLastCalledWith('srv_1');
    const after = wrapper.get('input[aria-label="加速源地址"]');
    expect((after.element as HTMLInputElement).value).toBe(typed);
    expect(wrapper.emitted('close')).toBeUndefined();
    wrapper.unmount();
  });

  it('adds a mirror row and sends the ordered list directly', async () => {
    mocks.registryConfig.mockResolvedValueOnce(config());
    mocks.systemExecute.mockResolvedValueOnce(writeResult());
    const wrapper = mountSettings();
    await flushPromises();

    await wrapper.get('.lgdocker-mirror__bar button').trigger('click');
    await flushPromises();
    const inputs = wrapper.findAll('input[aria-label="加速源地址"]');
    expect(inputs).toHaveLength(2);
    await inputs[1].setValue('https://mirror.example.com');
    await wrapper.get('.lgdocker-modal__foot .is-primary').trigger('click');
    await flushPromises();

    expect(mocks.systemExecute).toHaveBeenCalledWith(
      'srv_1',
      {
        kind: 'daemon.update',
        payload: {
          mirrors: ['https://docker.mirrors.ustc.edu.cn', 'https://mirror.example.com'],
        },
      },
      expect.any(Function),
    );
    wrapper.unmount();
  });

  it('encodes proxy credentials into the daemon payload', async () => {
    mocks.registryConfig.mockResolvedValueOnce(config());
    mocks.systemExecute.mockResolvedValueOnce(writeResult());
    const wrapper = mountSettings('proxy');
    await flushPromises();

    await wrapper.get('input[aria-label="开启代理"]').setValue(true);
    await wrapper.get('input[aria-label="代理服务器"]').setValue('http://proxy:3128');
    await wrapper.get('input[aria-label="代理账号"]').setValue('user');
    await wrapper.get('input[aria-label="代理密码"]').setValue('pa:ss');
    await wrapper.get('textarea[aria-label="不代理域名"]').setValue('localhost\n10.0.0.0/8');
    await wrapper.get('.lgdocker-modal__foot .is-primary').trigger('click');
    await flushPromises();

    expect(mocks.systemExecute).toHaveBeenCalledWith(
      'srv_1',
      {
        kind: 'daemon.update',
        payload: {
          httpProxy: 'http://user:pa%3Ass@proxy:3128',
          httpsProxy: 'http://user:pa%3Ass@proxy:3128',
          noProxy: 'localhost,10.0.0.0/8',
        },
      },
      expect.any(Function),
    );
    wrapper.unmount();
  });

  it('locks save and close while the execute request is in flight', async () => {
    let release: (value: unknown) => void = () => {};
    mocks.registryConfig.mockResolvedValueOnce(config());
    // 执行请求挂起：模拟需要 sudo 读取 daemon.json 时的数秒等待。
    mocks.systemExecute.mockReturnValue(
      new Promise((resolve) => {
        release = resolve;
      }),
    );

    const wrapper = mountSettings();
    await flushPromises();

    await wrapper.get('.lgdocker-modal__foot .is-primary').trigger('click');
    await flushPromises();
    // 重新查询：状态变化后 Vue 可能替换按钮节点，旧 wrapper 会读到陈旧文本。
    const save = wrapper.get('.lgdocker-modal__foot .is-primary');
    expect(mocks.systemExecute).toHaveBeenCalledTimes(1);
    expect(save.text()).toContain('处理中');
    expect(save.attributes('disabled')).toBeDefined();

    // 请求在飞时连点保存、点取消都不应产生第二次执行，也不应关闭面板。
    await save.trigger('click');
    await wrapper.get('.lgdocker-modal__foot button').trigger('click');
    await flushPromises();
    expect(mocks.systemExecute).toHaveBeenCalledTimes(1);
    expect(wrapper.emitted('close')).toBeUndefined();

    release(writeResult());
    await flushPromises();
    // 请求结束后按钮恢复可用，进度弹窗接管后续结果展示。
    expect(wrapper.get('.lgdocker-modal__foot .is-primary').text()).toBe('保存并重启 Docker');
    wrapper.unmount();
  });

  it('retries automatically after the session elevation succeeds', async () => {
    mocks.registryConfig.mockResolvedValueOnce(config());
    mocks.systemExecute
      .mockRejectedValueOnce({ code: 'SUDO_REQUIRED', message: '需要 sudo 密码', hint: '' })
      .mockResolvedValueOnce(writeResult());
    elevation.ensureSudoElevation.mockResolvedValueOnce({
      active: true,
      passwordless: false,
      files: true,
      docker: true,
      reasons: [],
    });
    const wrapper = mountSettings();
    await flushPromises();

    await wrapper.get('.lgdocker-modal__foot .is-primary').trigger('click');
    await flushPromises();

    expect(elevation.ensureSudoElevation).toHaveBeenCalledWith(
      'srv_1',
      '该操作需要服务器账号的 sudo 权限，输入密码后将继续。',
    );
    expect(mocks.systemExecute).toHaveBeenCalledTimes(2);
    expect(mocks.systemExecute).toHaveBeenLastCalledWith(
      'srv_1',
      {
        kind: 'daemon.update',
        payload: { mirrors: ['https://docker.mirrors.ustc.edu.cn'] },
      },
      expect.any(Function),
    );
    expect(wrapper.text()).toContain('已更新 daemon.json');
    expect(ui.toast).not.toHaveBeenCalled();
    expect(wrapper.emitted('applied')).toBeUndefined();

    const done = findButton(wrapper, '完成');
    expect(done).toBeTruthy();
    await done!.trigger('click');
    await flushPromises();

    expect(wrapper.emitted('applied')).toHaveLength(1);
    expect(ui.toast).toHaveBeenCalledWith(
      expect.objectContaining({
        title: '已应用并重启 Docker',
        tone: 'success',
      }),
    );
    wrapper.unmount();
  });

  it('asks for session elevation before editing an unreadable config', async () => {
    mocks.registryConfig
      .mockResolvedValueOnce(config({ readable: false, note: '该操作需要系统授权。' }))
      .mockResolvedValueOnce(config());
    elevation.ensureSudoElevation.mockResolvedValueOnce({
      active: true,
      passwordless: false,
      files: true,
      docker: true,
      reasons: [],
    });
    const wrapper = mountSettings();
    await flushPromises();

    expect(wrapper.text()).toContain('需要 sudo 提权后查看');
    const unlock = findButton(wrapper, 'sudo 提权');
    expect(unlock).toBeTruthy();
    await unlock!.trigger('click');
    await flushPromises();

    expect(elevation.ensureSudoElevation).toHaveBeenCalledWith(
      'srv_1',
      '输入服务器账号的 sudo 密码，提权后即可读取与修改 daemon.json。',
    );
    expect(mocks.registryConfig).toHaveBeenCalledTimes(2);
    expect(wrapper.find('input[aria-label="加速源地址"]').exists()).toBe(true);
    wrapper.unmount();
  });
});
