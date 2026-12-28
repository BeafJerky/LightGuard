import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../guard/store', () => ({
  executeWrite: vi.fn(),
  guardState: { busy: false, error: '', errorHint: '', errorCode: '' },
}));

import { executeWrite, guardState } from '../../guard/store';
import PermissionDialog from './PermissionDialog.vue';

beforeEach(() => {
  vi.clearAllMocks();
  guardState.busy = false;
  guardState.error = '';
  guardState.errorHint = '';
  guardState.errorCode = '';
});

describe('PermissionDialog', () => {
  it('uses presets and applies the chosen mode directly', async () => {
    vi.mocked(executeWrite).mockResolvedValueOnce({ auditId: 2, path: '/data/x' });
    const wrapper = mount(PermissionDialog, {
      props: {
        open: true,
        serverId: 'srv_1',
        serverName: 'web-01',
        path: '/data/x',
        currentMode: '644',
      },
      attachTo: document.body,
      global: { stubs: { teleport: true } },
    });

    await wrapper.get('[data-preset="755"]').trigger('click');
    expect(wrapper.find('[data-action="preview"]').exists()).toBe(false);
    await wrapper.get('[data-action="confirm"]').trigger('click');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(executeWrite).toHaveBeenCalledWith(
      'srv_1',
      'chmod',
      { path: '/data/x', mode: '755' },
      undefined,
    );
    expect(wrapper.emitted('changed')).toBeTruthy();
    wrapper.unmount();
  });
});
