import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import WriteConfirmDialog from './WriteConfirmDialog.vue';

function mountDialog(failureKind: 'preview' | 'execute') {
  return mount(WriteConfirmDialog, {
    props: {
      open: true,
      title: '上传目录',
      serverName: 'web-01',
      targetLabel: '/data',
      preview: null,
      failure: {
        kind: failureKind,
        message: '远端脚本退出码 2',
        hint: '请刷新目录核对。',
      },
      busy: false,
      expired: false,
      remaining: '',
    },
    attachTo: document.body,
    global: { stubs: { teleport: true } },
  });
}

describe('WriteConfirmDialog', () => {
  it('labels an execution failure as an operation failure after the preview is consumed', () => {
    const wrapper = mountDialog('execute');
    expect(wrapper.get('.write-confirm__failure strong').text()).toBe('操作失败');
    wrapper.unmount();
  });

  it('keeps preview failures labeled as preview failures', () => {
    const wrapper = mountDialog('preview');
    expect(wrapper.get('.write-confirm__failure strong').text()).toBe('预览失败');
    wrapper.unmount();
  });
});
