import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import MonitorCard from './MonitorCard.vue';
import type { Server } from './types';

function server(patch: Partial<Server> = {}): Server {
  return {
    id: 'srv_1',
    name: '测试机',
    role: 'Web',
    ip: '192.168.5.102',
    port: 22,
    group: '生产',
    status: 'online',
    needsAuth: false,
    error: null,
    warning: '',
    latency: 18,
    lastSync: '刚刚',
    diskTotal: 200,
    metrics: { cpu: 35, mem: 52, disk: 41, down: 1.2, up: 0.4 },
    history: { cpu: [10, 20], mem: [30, 40], net: [1, 2] },
    ...patch,
  } as unknown as Server;
}

function button(wrapper: ReturnType<typeof mount>, text: string) {
  return wrapper.findAll('button').find((item) => item.text().includes(text));
}

describe('monitor card actions', () => {
  it('allows removing a connected server even when it is the only one', async () => {
    for (const status of ['online', 'warning'] as const) {
      const wrapper = mount(MonitorCard, { props: { server: server({ status }) } });
      const remove = button(wrapper, '移出监控');
      expect(remove).toBeTruthy();
      expect(remove?.attributes('disabled')).toBeUndefined();
      await remove?.trigger('click');
      expect(wrapper.emitted('remove')?.[0]?.[0]).toMatchObject({ id: 'srv_1' });
    }
  });

  it('keeps remove available while offline and gates entering the desktop', async () => {
    const wrapper = mount(MonitorCard, {
      props: { server: server({ status: 'offline', latency: 0 }) },
    });
    const remove = button(wrapper, '移出监控');
    const open = button(wrapper, '进入桌面');
    expect(remove?.attributes('disabled')).toBeUndefined();
    expect(open?.attributes('disabled')).toBeDefined();
    await remove?.trigger('click');
    expect(wrapper.emitted('remove')).toHaveLength(1);
  });
});
