import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../guard/store', () => ({
  executeWrite: vi.fn(),
  guardState: { busy: false, error: '', errorHint: '', errorCode: '' },
}));

import { executeWrite, guardState } from '../../guard/store';
import RenameDialog from './RenameDialog.vue';

beforeEach(() => {
  vi.clearAllMocks();
  guardState.busy = false;
  guardState.error = '';
  guardState.errorHint = '';
  guardState.errorCode = '';
});

describe('RenameDialog', () => {
  it('renames directly without a preview step', async () => {
    vi.mocked(executeWrite).mockResolvedValueOnce({ auditId: 3, path: '/data/new' });

    const wrapper = mount(RenameDialog, {
      props: {
        open: true,
        serverId: 'srv_1',
        serverName: 'web-01',
        path: '/data/old',
        currentName: 'old',
      },
      attachTo: document.body,
      global: { stubs: { teleport: true } },
    });

    await wrapper.get('input[aria-label="新名称"]').setValue('new');
    expect(wrapper.find('[data-action="preview"]').exists()).toBe(false);
    await wrapper.get('[data-action="confirm"]').trigger('click');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(executeWrite).toHaveBeenCalledWith(
      'srv_1',
      'rename',
      { path: '/data/old', newName: 'new' },
      undefined,
    );
    expect(wrapper.emitted('renamed')?.[0]?.[0]).toBe('/data/new');
    wrapper.unmount();
  });

  it('shows the backend failure message', async () => {
    vi.mocked(executeWrite).mockImplementationOnce(async () => {
      guardState.error = '目标已存在：/data/new';
      guardState.errorHint = '请检查输入后重试。';
      guardState.errorCode = 'INVALID_INPUT';
      return null;
    });
    const wrapper = mount(RenameDialog, {
      props: {
        open: true,
        serverId: 'srv_1',
        serverName: 'web-01',
        path: '/data/old',
        currentName: 'old',
      },
      attachTo: document.body,
      global: { stubs: { teleport: true } },
    });
    await wrapper.get('input[aria-label="新名称"]').setValue('new');
    await wrapper.get('[data-action="confirm"]').trigger('click');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(wrapper.text()).toContain('目标已存在：/data/new');
    expect(wrapper.emitted('renamed')).toBeFalsy();
    wrapper.unmount();
  });
});
