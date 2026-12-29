import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import DesktopThemePicker from './DesktopThemePicker.vue';

describe('DesktopThemePicker', () => {
  it('renders grouped preview cards with the active theme marked', async () => {
    const wrapper = mount(DesktopThemePicker, {
      props: { open: true, activeId: 'macos' },
    });
    expect(wrapper.findAll('.desk-theme-picker__group')).toHaveLength(2);
    expect(wrapper.findAll('.desk-theme-card')).toHaveLength(11);
    const active = wrapper.findAll('.desk-theme-card').filter((card) => card.classes('is-active'));
    expect(active).toHaveLength(1);
    expect(active[0].attributes('aria-pressed')).toBe('true');
    expect(active[0].text()).toContain('macOS');

    await wrapper.findAll('.desk-theme-card')[1].trigger('click');
    expect(wrapper.emitted('select')?.[0]?.[0]).toBeTruthy();
  });

  it('stays hidden until opened', () => {
    const wrapper = mount(DesktopThemePicker, {
      props: { open: false, activeId: 'macos' },
    });
    expect(wrapper.find('.desk-theme-picker').exists()).toBe(false);
  });
});
