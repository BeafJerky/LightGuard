import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import ReleaseNotes from './ReleaseNotes.vue';

describe('ReleaseNotes', () => {
  it('renders markdown headings, lists, bold and inline code safely', () => {
    const body = [
      '# LightGuard v0.25.0',
      '',
      '自 v0.24.0 起累计。',
      '',
      '## 新增',
      '',
      '- **插件基座**：支持 `session.read` 能力。',
      '- 第二项说明',
      '',
      '## 校验',
      '',
      'SHA256: `abc123`',
    ].join('\n');
    const wrapper = mount(ReleaseNotes, { props: { body } });

    expect(wrapper.text()).not.toContain('LightGuard v0.25.0');
    expect(wrapper.text()).not.toContain('**');
    expect(wrapper.text()).not.toContain('##');
    expect(wrapper.text()).toContain('自 v0.24.0 起累计。');

    const headings = wrapper.findAll('.release-notes__heading');
    expect(headings.map((item) => item.text())).toEqual(['新增', '校验']);
    const items = wrapper.findAll('.release-notes__list li');
    expect(items).toHaveLength(2);
    expect(items[0].find('strong').text()).toBe('插件基座');
    expect(items[0].find('code').text()).toBe('session.read');
    expect(wrapper.text()).toContain('SHA256: abc123');
  });

  it('renders plain release notes as a paragraph', () => {
    const wrapper = mount(ReleaseNotes, { props: { body: '修复与打磨' } });
    expect(wrapper.find('.update-panel__notes').exists()).toBe(true);
    expect(wrapper.find('.release-notes__paragraph').text()).toBe('修复与打磨');
    expect(wrapper.find('.release-notes__heading').exists()).toBe(false);
    expect(wrapper.find('.release-notes__fade').exists()).toBe(false);
  });
});
