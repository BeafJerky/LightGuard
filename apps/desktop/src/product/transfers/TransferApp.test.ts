// @vitest-environment jsdom
import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { resetTransferStore, transferStore } from './store';
import TransferApp from './TransferApp.vue';

describe('TransferApp', () => {
  beforeEach(() => resetTransferStore());

  it('filters active tasks and clears finished history', async () => {
    transferStore.begin({
      id: 'a',
      direction: 'download',
      serverId: 's',
      serverName: 'web-01',
      name: 'a',
      kind: 'file',
    });
    transferStore.begin({
      id: 'b',
      direction: 'upload',
      serverId: 's',
      serverName: 'web-02',
      name: 'b',
      kind: 'dir',
    });
    transferStore.succeed('a');
    const wrapper = mount(TransferApp);
    expect(wrapper.text()).toContain('web-02');
    await wrapper.get('[data-filter="active"]').trigger('click');
    expect(wrapper.text()).not.toContain('web-01');
    await wrapper.get('[data-filter="all"]').trigger('click');
    await wrapper.get('[data-action="clear-finished"]').trigger('click');
    expect(transferStore.tasks.value.map((task) => task.id)).toEqual(['b']);
    wrapper.unmount();
  });

  it('cancels a running task through its action', async () => {
    const cancel = vi.fn();
    transferStore.begin({
      id: 'a',
      direction: 'download',
      serverId: 's',
      serverName: 'web-01',
      name: 'a',
      kind: 'file',
      cancel,
    });
    const wrapper = mount(TransferApp);
    await wrapper.get('[data-action="cancel"]').trigger('click');
    expect(cancel).toHaveBeenCalledTimes(1);
    wrapper.unmount();
  });

  it('shows transfer speed for running tasks', () => {
    transferStore.begin({
      id: 'a',
      direction: 'download',
      serverId: 's',
      serverName: 'web-01',
      name: 'a',
      kind: 'file',
    });
    transferStore.progress('a', { transferred: 1024 * 1024, total: 8 * 1024 * 1024 });
    transferStore.tasks.value[0].speed = 2 * 1024 * 1024;
    const wrapper = mount(TransferApp);
    expect(wrapper.text()).toContain('2.0 MB/s');
    wrapper.unmount();
  });
});