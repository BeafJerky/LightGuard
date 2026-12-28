// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';

vi.mock('../../guard/store', () => ({
  executeWrite: vi.fn(),
  guardState: { busy: false, error: '', errorHint: '', errorCode: '' },
}));

import { executeWrite, guardState } from '../../guard/store';
import NewFolderDialog from './NewFolderDialog.vue';

function mountDialog(serverId = 'srv_1', serverName = 'web-01') {
  return mount(NewFolderDialog, {
    props: { open: true, serverId, serverName, dir: '/data' },
    attachTo: document.body,
    // LgModal 会 Teleport 到 body：测试里还原成内联渲染，才能用 wrapper 查询内容。
    global: { stubs: { teleport: true } },
  });
}

async function submitName(
  wrapper: Awaited<ReturnType<typeof mountDialog>>,
  value: string,
) {
  await wrapper.get('input[aria-label="文件夹名称"]').setValue(value);
  await wrapper.get('[data-action="confirm"]').trigger('click');
  await flushPromises();
}

beforeEach(() => {
  vi.clearAllMocks();
  guardState.busy = false;
  guardState.error = '';
  guardState.errorHint = '';
  guardState.errorCode = '';
});

afterEach(() => {
  document.body.innerHTML = '';
});

describe('new folder dialog', () => {
  it('validates the name before calling the backend', async () => {
    const wrapper = mountDialog();
    await submitName(wrapper, 'a/b');
    expect(wrapper.text()).toContain('不能包含');
    expect(executeWrite).not.toHaveBeenCalled();
    wrapper.unmount();
  });

  it('creates the folder directly without a preview step', async () => {
    vi.mocked(executeWrite).mockResolvedValueOnce({ auditId: 9, path: '/data/reports' });
    const wrapper = mountDialog();

    expect(wrapper.find('[data-action="preview"]').exists()).toBe(false);
    await submitName(wrapper, 'reports');
    expect(executeWrite).toHaveBeenCalledWith(
      'srv_1',
      'mkdir',
      { dir: '/data', name: 'reports' },
      undefined,
    );
    expect(wrapper.emitted('created')?.[0]).toEqual(['reports']);
    wrapper.unmount();
  });

  it('shows the backend rejection message and hint', async () => {
    vi.mocked(executeWrite).mockImplementationOnce(async () => {
      guardState.error = '目标已存在：/data/reports';
      guardState.errorHint = '请检查输入后重试。';
      guardState.errorCode = 'INVALID_INPUT';
      return null;
    });
    const wrapper = mountDialog();

    await submitName(wrapper, 'reports');
    expect(wrapper.text()).toContain('目标已存在：/data/reports');
    expect(wrapper.text()).toContain('请检查输入后重试。');
    expect(wrapper.emitted('created')).toBeFalsy();
    expect(wrapper.find('[data-action="view-audit"]').exists()).toBe(false);
    wrapper.unmount();
  });

  it('flags a write that may have completed without an audit id', async () => {
    vi.mocked(executeWrite).mockImplementationOnce(async () => {
      guardState.error =
        '创建文件夹，但审计记录写入失败：磁盘已满；本次操作可能已完成，且没有审计编号，无法在审计中回退。';
      guardState.errorHint =
        '操作可能已完成，但审计记录写入失败，没有审计编号；请在文件列表中刷新核对，避免重复执行。';
      guardState.errorCode = 'WRITE_FAILED';
      return null;
    });
    const wrapper = mountDialog();

    await submitName(wrapper, 'reports');
    expect(wrapper.text()).toContain('可能已完成，无法回退');
    expect(wrapper.text()).toContain('没有审计编号');
    await wrapper.get('[data-action="view-audit"]').trigger('click');
    expect(wrapper.emitted('viewAudit')).toHaveLength(1);
    wrapper.unmount();
  });

  it('shows the host name from props', () => {
    const wrapper = mountDialog('srv_1', 'web-01');
    expect(wrapper.get('.new-folder__target').text()).toContain('web-01');
    wrapper.unmount();
  });

  it('submits on Enter once', async () => {
    vi.mocked(executeWrite).mockResolvedValueOnce({ auditId: 11, path: '/data/reports' });
    const wrapper = mountDialog();

    await wrapper.get('input[aria-label="文件夹名称"]').setValue('reports');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await flushPromises();
    expect(executeWrite).toHaveBeenCalledTimes(1);
    expect(wrapper.emitted('created')).toHaveLength(1);
    wrapper.unmount();
  });
});
