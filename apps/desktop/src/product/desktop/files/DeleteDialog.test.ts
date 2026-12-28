import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../guard/store', () => ({
  executeWrite: vi.fn(),
  guardState: { busy: false, error: '', errorHint: '', errorCode: '' },
}));

import { executeWrite, guardState } from '../../guard/store';
import DeleteDialog from './DeleteDialog.vue';

beforeEach(() => {
  vi.clearAllMocks();
  guardState.busy = false;
  guardState.error = '';
  guardState.errorHint = '';
  guardState.errorCode = '';
});

function mountDialog() {
  return mount(DeleteDialog, {
    props: { open: true, serverId: 'srv_1', serverName: 'NAS', path: '/data/tmp', kind: 'dir' },
    attachTo: document.body,
    global: { stubs: { teleport: true } },
  });
}

describe('DeleteDialog', () => {
  it('confirms once and deletes directly without a preview step', async () => {
    vi.mocked(executeWrite).mockResolvedValueOnce({ auditId: 4, path: '/data/tmp' });
    const wrapper = mountDialog();
    expect(wrapper.text()).toContain('删除后无法恢复');
    expect(wrapper.find('[data-action="preview"]').exists()).toBe(false);
    expect(wrapper.find('input[type="checkbox"]').exists()).toBe(false);
    await wrapper.find('[data-action="confirm"]').trigger('click');
    await Promise.resolve();
    expect(executeWrite).toHaveBeenCalledWith('srv_1', 'delete', { path: '/data/tmp' }, undefined);
    expect(wrapper.emitted('deleted')).toBeTruthy();
  });

  it('shows the backend failure message without closing', async () => {
    vi.mocked(executeWrite).mockImplementationOnce(async () => {
      guardState.error = '目标已不存在，请刷新后重试';
      guardState.errorHint = '请检查输入后重试。';
      guardState.errorCode = 'INVALID_INPUT';
      return null;
    });
    const wrapper = mountDialog();
    await wrapper.find('[data-action="confirm"]').trigger('click');
    await Promise.resolve();
    await wrapper.vm.$nextTick();
    expect(wrapper.text()).toContain('目标已不存在，请刷新后重试');
    expect(wrapper.emitted('deleted')).toBeFalsy();
  });
});
