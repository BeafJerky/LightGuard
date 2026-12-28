import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import WriteConfirmDialog from './WriteConfirmDialog.vue';
import type { WriteFailure } from './useWriteFlow';

function mountDialog(
  failure: WriteFailure | null = null,
  props: Record<string, unknown> = {},
) {
  return mount(WriteConfirmDialog, {
    props: {
      open: true,
      title: '删除',
      serverName: 'web-01',
      targetLabel: '/data',
      failure,
      busy: false,
      submitLabel: '删除',
      ...props,
    },
    slots: { default: '<p class="custom-slot">自定义输入</p>' },
    attachTo: document.body,
    global: { stubs: { teleport: true } },
  });
}

describe('WriteConfirmDialog', () => {
  it('renders the custom slot and target', () => {
    const wrapper = mountDialog();
    expect(wrapper.find('.custom-slot').text()).toBe('自定义输入');
    expect(wrapper.get('.write-confirm__host').text()).toBe('web-01 · /data');
    wrapper.unmount();
  });

  it('emits confirm when the submit button is clicked', async () => {
    const wrapper = mountDialog();
    await wrapper.get('[data-action="confirm"]').trigger('click');
    expect(wrapper.emitted('confirm')).toHaveLength(1);
    wrapper.unmount();
  });

  it('shows failure messages and only links to the audit for lost audits', async () => {
    const execute = mountDialog({ kind: 'execute', message: '目标已存在', hint: '换个名字' });
    expect(execute.text()).toContain('目标已存在');
    expect(execute.text()).toContain('换个名字');
    expect(execute.find('[data-action="view-audit"]').exists()).toBe(false);
    execute.unmount();

    const lostAudit = mountDialog({
      kind: 'lost-audit',
      message: '可能已完成',
      hint: '没有审计编号',
    });
    expect(lostAudit.text()).toContain('可能已完成，无法回退');
    await lostAudit.get('[data-action="view-audit"]').trigger('click');
    expect(lostAudit.emitted('viewAudit')).toHaveLength(1);
    lostAudit.unmount();
  });

  it('disables both actions while busy', () => {
    const wrapper = mountDialog(null, { busy: true });
    expect(wrapper.get('[data-action="confirm"]').attributes('disabled')).toBeDefined();
    expect(wrapper.get('[data-action="cancel"]').attributes('disabled')).toBeDefined();
    wrapper.unmount();
  });

  it('respects submitDisabled', () => {
    const wrapper = mountDialog(null, { submitDisabled: true });
    expect(wrapper.get('[data-action="confirm"]').attributes('disabled')).toBeDefined();
    wrapper.unmount();
  });
});
