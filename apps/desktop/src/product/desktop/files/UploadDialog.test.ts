import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../guard/store', () => ({
  executeWrite: vi.fn(),
  guardState: { busy: false, error: '', errorHint: '', errorCode: '' },
}));

import { executeWrite, guardState } from '../../guard/store';
import { resetTransferStore, transferStore } from '../../transfers/store';
import UploadDialog from './UploadDialog.vue';

describe('UploadDialog', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetTransferStore();
    guardState.busy = false;
    guardState.error = '';
    guardState.errorHint = '';
    guardState.errorCode = '';
  });

  it('uploads directly with the chosen conflict policy and a transfer id', async () => {
    vi.mocked(executeWrite).mockResolvedValueOnce({ auditId: 9, path: '/data/a.txt' });

    const wrapper = mount(UploadDialog, {
      props: {
        open: true,
        serverId: 'srv_1',
        serverName: 'web-01',
        dir: '/data',
        files: [{ path: 'C:/tmp/a.txt', name: 'a.txt', size: 3 }],
      },
      attachTo: document.body,
      global: { stubs: { teleport: true } },
    });

    await wrapper.get('[data-policy="rename"]').trigger('click');
    expect(wrapper.find('[data-action="preview"]').exists()).toBe(false);
    await wrapper.get('[data-action="confirm"]').trigger('click');
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(executeWrite).toHaveBeenCalledTimes(1);
    const [serverId, kind, payload, options] = vi.mocked(executeWrite).mock.calls[0];
    expect(serverId).toBe('srv_1');
    expect(kind).toBe('upload');
    expect(payload).toEqual({
      dir: '/data',
      conflictPolicy: 'rename',
      files: [{ path: 'C:/tmp/a.txt', name: 'a.txt', size: 3 }],
    });
    const opts = options as { transferId?: string; onEvent?: unknown };
    expect(opts.transferId).toMatch(/^[A-Za-z0-9_-]{8,64}$/);
    expect('onEvent' in opts).toBe(true);

    expect(wrapper.emitted('uploaded')?.[0]?.[0]).toBe(1);
    expect(transferStore.history.value[0]).toMatchObject({
      direction: 'upload',
      name: 'a.txt',
      kind: 'file',
      status: 'saved',
    });
    wrapper.unmount();
  });
});
