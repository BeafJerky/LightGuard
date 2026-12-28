import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../guard/store', () => ({
  executeWrite: vi.fn(),
  guardState: { busy: false, error: '', errorHint: '', errorCode: '' },
}));

import { executeWrite, guardState } from '../../guard/store';
import { resetTransferStore, transferStore } from '../../transfers/store';
import UploadDirDialog from './UploadDirDialog.vue';

describe('UploadDirDialog', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetTransferStore();
    guardState.busy = false;
    guardState.error = '';
    guardState.errorHint = '';
    guardState.errorCode = '';
  });

  function mountDialog(policy = 'skip') {
    return mount(UploadDirDialog, {
      props: {
        open: true,
        serverId: 'srv_1',
        serverName: 'web-01',
        dir: '/data',
        archivePath: 'C:/tmp/upload.tar.gz',
        transferId: 'upload-1',
        report: { fileCount: 2, totalBytes: 10, entries: ['d/a', 'd/b'] },
      },
      attachTo: document.body,
      global: { stubs: { teleport: true } },
    });
  }

  it('uploads the directory directly with the archive and policy', async () => {
    vi.mocked(executeWrite).mockResolvedValueOnce({ auditId: 9, path: '/data' });

    const wrapper = mountDialog();
    expect(wrapper.find('[data-action="preview"]').exists()).toBe(false);
    await wrapper.get('[data-action="confirm"]').trigger('click');
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(executeWrite).toHaveBeenCalledTimes(1);
    const [serverId, kind, payload, options] = vi.mocked(executeWrite).mock.calls[0];
    expect(serverId).toBe('srv_1');
    expect(kind).toBe('upload-dir');
    expect(payload).toEqual({
      dir: '/data',
      archivePath: 'C:/tmp/upload.tar.gz',
      policy: 'skip',
    });
    const opts = options as { transferId?: string; onEvent?: unknown };
    expect(opts.transferId).toMatch(/^[A-Za-z0-9_-]{8,64}$/);
    expect('onEvent' in opts).toBe(true);

    expect(wrapper.emitted('uploaded')?.[0]?.[0]).toBe(2);
    expect(transferStore.history.value[0]).toMatchObject({
      direction: 'drag-in',
      name: 'd',
      kind: 'dir',
      status: 'saved',
    });
    wrapper.unmount();
  });

  it('shows the overwrite warning and sends the chosen policy', async () => {
    vi.mocked(executeWrite).mockResolvedValueOnce({ auditId: 10, path: '/data' });
    const wrapper = mountDialog();
    await wrapper.get('[data-policy="overwrite"]').trigger('click');
    expect(wrapper.text()).toContain('原内容无法恢复');

    await wrapper.get('[data-action="confirm"]').trigger('click');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(vi.mocked(executeWrite).mock.calls[0][2]).toEqual({
      dir: '/data',
      archivePath: 'C:/tmp/upload.tar.gz',
      policy: 'overwrite',
    });
    wrapper.unmount();
  });
});
