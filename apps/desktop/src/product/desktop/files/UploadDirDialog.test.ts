import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../guard/store', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../guard/store')>();
  return {
    ...actual,
    previewWrite: vi.fn(),
    executePreview: vi.fn(),
    discardPreview: vi.fn(),
  };
});

import { executePreview, guardState, previewWrite } from '../../guard/store';
import { resetTransferStore, transferStore } from '../../transfers/store';
import UploadDirDialog from './UploadDirDialog.vue';

describe('UploadDirDialog', () => {
  beforeEach(() => {
    resetTransferStore();
    guardState.preview = null;
    guardState.previewServerId = '';
  });

  it('previews upload-dir with archive and skip policy, subtracts conflicts', async () => {
    vi.mocked(previewWrite).mockImplementationOnce(async () => {
      guardState.preview = {
        previewId: 'ud1',
        kind: 'upload-dir',
        path: '/data',
        operation: '上传目录并解压',
        target: '/data',
        impact: '向 /data 解压 2 个文件',
        rollback: '回滚将删除新增顶层项：d',
        irreversible: false,
        expiresAtMs: Date.now() + 60_000,
        details: { conflicts: ['d'], newTopLevel: [], entries: ['d/a', 'd/b'] },
      };
      guardState.previewServerId = 'srv_1';
      return guardState.preview;
    });
    vi.mocked(executePreview).mockResolvedValueOnce({ auditId: 9, path: '/data' });

    const wrapper = mount(UploadDirDialog, {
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

    await wrapper.get('[data-action="preview"]').trigger('click');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(previewWrite).toHaveBeenCalledWith('srv_1', 'upload-dir', {
      dir: '/data',
      archivePath: 'C:/tmp/upload.tar.gz',
      policy: 'skip',
      fileCount: 2,
      totalBytes: 10,
    });
    expect(wrapper.text()).toContain('跳过');

    await wrapper.get('[data-action="confirm"]').trigger('click');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(executePreview).toHaveBeenCalled();
    expect(wrapper.emitted('uploaded')?.[0]?.[0]).toBe(1);
    expect(transferStore.history.value[0]).toMatchObject({
      direction: 'drag-in',
      name: 'd',
      kind: 'dir',
      status: 'saved',
    });
    wrapper.unmount();
  });

  it('shows irreversible warning for overwrite', async () => {
    const wrapper = mount(UploadDirDialog, {
      props: {
        open: true,
        serverId: 'srv_1',
        serverName: 'web-01',
        dir: '/data',
        archivePath: 'C:/tmp/upload.tar.gz',
        transferId: 'upload-1',
        report: { fileCount: 1, totalBytes: 1, entries: ['d/a'] },
      },
      attachTo: document.body,
      global: { stubs: { teleport: true } },
    });
    await wrapper.get('[data-policy="overwrite"]').trigger('click');
    expect(wrapper.text()).toContain('原内容无法恢复');
    wrapper.unmount();
  });
});