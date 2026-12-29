import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import InfoHint from './InfoHint.vue';

describe('InfoHint', () => {
  it('shows the explanation on hover and hides it when the pointer leaves', async () => {
    const wrapper = mount(InfoHint, { props: { text: '仅在悬浮样式下生效。' } });
    expect(wrapper.find('[role="tooltip"]').exists()).toBe(false);

    await wrapper.get('.info-hint').trigger('mouseenter');
    expect(wrapper.get('[role="tooltip"]').text()).toBe('仅在悬浮样式下生效。');

    await wrapper.get('.info-hint').trigger('mouseleave');
    expect(wrapper.find('[role="tooltip"]').exists()).toBe(false);
  });

  it('exposes the hint to keyboard focus and closes on blur/Escape', async () => {
    const wrapper = mount(InfoHint, { props: { text: '不会挂载、格式化或删除任何分区。', label: '只读说明' } });
    const button = wrapper.get('button');
    expect(button.attributes('aria-label')).toBe('只读说明');

    await button.trigger('focus');
    expect(wrapper.get('[role="tooltip"]').text()).toContain('不会挂载');

    await button.trigger('keydown', { key: 'Escape' });
    expect(wrapper.find('[role="tooltip"]').exists()).toBe(false);

    await button.trigger('focus');
    await button.trigger('blur');
    expect(wrapper.find('[role="tooltip"]').exists()).toBe(false);
  });
});
