import { describe, expect, it } from 'vitest';
import { themes, themeOptions, resolveTheme } from './tokens';
import { toCssVars } from './css';
import { chromeOf } from './chrome';
import { toNaiveOverrides } from './naive';
import type { ThemeName, ThemeTokens } from './types';

const themeEntries = Object.entries(themes) as Array<[ThemeName, ThemeTokens]>;

function walkStrings(value: unknown, path: string, visit: (path: string, value: string) => void) {
  if (typeof value === 'string') {
    visit(path, value);
    return;
  }
  if (value && typeof value === 'object') {
    for (const [key, child] of Object.entries(value)) walkStrings(child, `${path}.${key}`, visit);
  }
}

const colorKeys: Array<keyof ThemeTokens['color']> = [
  'bg',
  'bgSoft',
  'surface',
  'surface2',
  'surface3',
  'surfaceGlass',
  'border',
  'borderStrong',
  'borderWidth',
  'hover',
  'pressed',
  'text',
  'textSecondary',
  'textMuted',
  'primary',
  'primaryHover',
  'primaryPressed',
  'primarySoft',
  'onPrimary',
  'success',
  'successSoft',
  'accent',
  'accentSoft',
  'warning',
  'warningSoft',
  'danger',
  'dangerSoft',
  'info',
  'infoSoft',
  'focus',
  'chartGrid',
];

describe('theme tokens', () => {
  it('defines all 10 concrete themes plus system', () => {
    expect(Object.keys(themes)).toEqual([
      'dark',
      'light',
      'claude',
      'pixel',
      'nes',
      'tech',
      'win11',
      'win11-dark',
      'macos',
      'macos-dark',
    ]);
    expect(themeOptions).toHaveLength(11);
    expect(themeOptions[0].id).toBe('system');
    expect(new Set(themeOptions.map((option) => option.id)).size).toBe(11);
  });

  it.each(themeEntries)('%s has every color token', (_name, theme) => {
    for (const key of colorKeys) {
      expect(theme.color[key], `color.${key}`).toBeTruthy();
    }
    expect(theme.radius.sm && theme.radius.md && theme.radius.lg && theme.radius.xl && theme.radius.full).toBeTruthy();
    expect(theme.font.sans && theme.font.mono && theme.font.display).toBeTruthy();
    expect(theme.motion.fast && theme.motion.base && theme.motion.slow && theme.motion.ease && theme.motion.spring).toBeTruthy();
    expect(theme.surface.desktopWallpaper && theme.surface.appBgImage).toBeTruthy();
    expect(theme.desktop.text && theme.desktop.textMuted).toBeTruthy();
    expect(theme.icon.stroke && theme.icon.linecap && theme.icon.linejoin).toBeTruthy();
  });

  it('resolves system to the default pack only', () => {
    expect(resolveTheme('system', true)).toBe(themes.dark);
    expect(resolveTheme('system', false)).toBe(themes.light);
    for (const id of [
      'dark',
      'light',
      'claude',
      'pixel',
      'nes',
      'tech',
      'win11',
      'win11-dark',
      'macos',
      'macos-dark',
    ] as const) {
      expect(resolveTheme(id, true)).toBe(themes[id]);
      expect(resolveTheme(id, false)).toBe(themes[id]);
    }
  });

  it('ships a Fluent WIN11 pair with Mica surfaces', () => {
    const light = themes.win11;
    const dark = themes['win11-dark'];

    expect(light.mode).toBe('light');
    expect(dark.mode).toBe('dark');
    expect(light.pack).toBe('win11');
    expect(dark.pack).toBe('win11');

    expect(light.radius.sm).toBe('4px');
    expect(light.radius.md).toBe('4px');
    expect(light.radius.lg).toBe('8px');
    expect(dark.radius.md).toBe('4px');
    expect(light.font.sans).toContain('Segoe UI Variable');
    expect(dark.font.sans).toContain('Segoe UI Variable');
    expect(light.font.mono).toContain('Cascadia');
    expect(light.surface.panelBlur).toBe('30px');
    expect(dark.surface.panelBlur).toBe('30px');

    expect(light.color.primary).toBe('#005fb8');
    expect(dark.color.primary).toBe('#60cdff');
    expect(dark.color.onPrimary).toBe('#000000');
    expect(light.motion.base).toBe('167ms');
    expect(light.typography.body).toBe('14px');
    expect(light.metrics.control).toBe('32px');
  });

  it('ships a macOS pair with menu bar and traffic lights', () => {
    const light = themes.macos;
    const dark = themes['macos-dark'];
    expect(light.mode).toBe('light');
    expect(dark.mode).toBe('dark');
    expect(light.pack).toBe('macos');
    expect(chromeOf(light).menuBar).toBe(true);
    expect(chromeOf(dark).windowControls).toBe('macos');
    expect(chromeOf(dark).dock).toBe('macos');
    expect(toCssVars(light)['--lg-chrome-menubar-height']).toBe('28px');
    expect(toCssVars(light)['--lg-chrome-window-bar-height']).toBe('28px');
    expect(toCssVars(themes.win11)['--lg-chrome-window-bar-height']).toBe('40px');
    expect(toCssVars(themes.light)['--lg-chrome-window-bar-height']).toBe('44px');
    expect(chromeOf(themes.dark).menuBar).toBe(false);
  });

  it('keeps every monospace stack monospace-only', () => {
    for (const [_name, theme] of themeEntries) {
      expect(theme.font.mono).toContain('JetBrains Mono');
      expect(theme.font.mono).toMatch(/monospace$/);
      expect(theme.font.mono).not.toContain('LG Inter');
      expect(theme.font.mono).not.toContain('sans-serif');
    }
  });

  it('keeps pixel themes square and stepped', () => {
    for (const name of ['pixel', 'nes'] as const) {
      const theme = themes[name];
      expect(theme.radius.md).toBe('0');
      expect(theme.radius.full).toBe('0');
      expect(theme.motion.ease).toMatch(/^steps\(/);
      expect(theme.font.display).toBe('"LG Pixel", "Fusion Pixel 12px", "Zpix", monospace');
    }
  });
});

describe('toCssVars', () => {
  it.each(themeEntries)('%s emits prefixed, non-empty variables on a single source', (_name, theme) => {
    const vars = toCssVars(theme);
    for (const [key, value] of Object.entries(vars)) {
      expect(key.startsWith('--lg-'), key).toBe(true);
      expect(value, key).toBeTruthy();
    }
    expect(vars['--lg-bg']).toBe(theme.color.bg);
    expect(vars['--lg-primary']).toBe(theme.color.primary);
    expect(vars['--lg-text']).toBe(theme.color.text);
    expect(vars['--lg-border-width']).toBe(theme.color.borderWidth);
    expect(vars['--lg-radius-md']).toBe(theme.radius.md);
    expect(vars['--lg-font-display']).toBe(theme.font.display);
    expect(vars['--lg-dur-base']).toBe(theme.motion.base);
    expect(vars['--lg-ease']).toBe(theme.motion.ease);
    expect(vars['--lg-desktop-wallpaper']).toBe(theme.surface.desktopWallpaper);
    expect(vars['--lg-icon-stroke']).toBe(theme.icon.stroke);
  });

  it('emits theme typography, control metrics and platform materials', () => {
    const win = toCssVars(themes.win11);
    expect(win['--lg-fs-body']).toBe('14px');
    expect(win['--lg-control-h']).toBe('32px');
    expect(win['--lg-window-bg']).toBe(themes.win11.surface.windowBg);
    expect(win['--lg-shadow-window']).toBe(themes.win11.shadow.window);
    expect(win['--lg-focus-ring']).toBe(themes.win11.focusRing);

    const mac = toCssVars(themes.macos);
    expect(mac['--lg-fs-body']).toBe('13px');
    expect(mac['--lg-control-h']).toBe('28px');
    expect(mac['--lg-panel-saturate']).toBe('180%');

    expect(themes.dark.surface.appBackdrop).toBe('plain');
    expect(themes.win11.surface.appBackdrop).toBe('plain');
    expect(themes.macos.surface.appBackdrop).toBe('plain');
    expect(themes.tech.surface.appBackdrop).toBe('plain');
  });

  it('maps the same token set for every theme', () => {
    const reference = Object.keys(toCssVars(themes.dark)).sort();
    for (const [, theme] of themeEntries) {
      expect(Object.keys(toCssVars(theme)).sort()).toEqual(reference);
    }
  });
});

describe('toNaiveOverrides', () => {
  it.each(themeEntries)('%s bridges common and component colors', (_name, theme) => {
    const overrides = toNaiveOverrides(theme);
    expect(overrides.common?.primaryColor).toBe(theme.color.primary);
    expect(overrides.common?.baseColor).toBe(theme.color.bg);
    expect(overrides.common?.textColor1).toBe(theme.color.text);
    expect(overrides.common?.borderColor).toBe(theme.color.border);
    expect(overrides.common?.fontFamily).toBe(theme.font.sans);
    expect(overrides.Button?.colorPrimary).toBe(theme.color.primary);
    expect(overrides.Input?.borderFocus).toBe(`${theme.color.borderWidth} solid ${theme.color.primary}`);
    expect(overrides.Button?.border).toBe(`${theme.color.borderWidth} solid ${theme.color.borderStrong}`);
    expect(overrides.Switch?.railColorActive).toBe(theme.color.primary);
    expect(overrides.Progress?.fillColor).toBe(theme.color.primary);
    expect(overrides.DataTable?.thColor).toBe(theme.color.surface2);
    expect(overrides.Popover?.color).toBe(theme.color.surface2);
    expect(overrides.Dropdown?.optionTextColorActive).toBe(theme.color.primary);
    expect(overrides.Message?.color).toBe(theme.color.surface2);
    expect(overrides.Modal?.color).toBe(theme.color.surface);
    expect(overrides.Dialog?.titleTextColor).toBe(theme.color.text);
    expect(overrides.Input?.boxShadowFocus).toBe(
      theme.focusRing ?? `0 0 0 3px ${theme.color.primarySoft}`,
    );
  });

  it.each(themeEntries)('%s emits complete CSS border shorthands for Naive', (_name, theme) => {
    const overrides = toNaiveOverrides(theme) as Record<string, any>;
    const pattern = new RegExp(`^${theme.color.borderWidth} solid `);
    for (const border of [
      overrides.Button.border,
      overrides.Button.borderHover,
      overrides.Button.borderPrimary,
      overrides.Input.border,
      overrides.Input.borderFocus,
      overrides.Select.peers.InternalSelection.border,
      overrides.Select.peers.InternalSelection.borderActive,
      overrides.Tag.border,
      overrides.Tag.borderPrimary,
      overrides.Alert.borderInfo,
    ]) {
      expect(border).toMatch(pattern);
    }
  });

  it('inverts tooltip surfaces for light and dark modes', () => {
    const darkTooltip = toNaiveOverrides(themes.dark).Tooltip;
    expect(darkTooltip?.color).toBe(themes.dark.color.surface3);
    expect(darkTooltip?.textColor).toBe(themes.dark.color.text);

    const lightTooltip = toNaiveOverrides(themes.light).Tooltip;
    expect(lightTooltip?.color).toBe(themes.light.color.text);
    expect(lightTooltip?.textColor).toBe(themes.light.color.surface);
  });

  it('zeroes Naive geometry for pixel packs', () => {
    for (const name of ['pixel', 'nes'] as const) {
      const overrides = toNaiveOverrides(themes[name]) as Record<string, any>;
      expect(overrides.common.borderRadius).toBe('0');
      expect(overrides.Button.borderRadiusMedium).toBe('0');
      expect(overrides.Input.borderRadius).toBe('0');
      expect(overrides.Select.peers.InternalSelection.borderRadius).toBe('0');
      expect(overrides.Select.peers.InternalSelectMenu.borderRadius).toBe('0');
      expect(overrides.Dropdown.borderRadius).toBe('0');
      expect(overrides.Popover.borderRadius).toBe('0');
      expect(overrides.Dialog.borderRadius).toBe('0');
    }
  });

  it.each(themeEntries)('%s emits only non-empty override values', (_name, theme) => {
    walkStrings(toNaiveOverrides(theme), 'overrides', (path, value) => {
      expect(value, path).toBeTruthy();
    });
  });
});
