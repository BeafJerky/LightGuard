export type ThemeName =
  | 'dark'
  | 'light'
  | 'claude'
  | 'pixel'
  | 'nes'
  | 'tech'
  | 'win11'
  | 'win11-dark'
  | 'macos'
  | 'macos-dark';
export type ThemeId = 'system' | ThemeName;
export type ThemeMode = 'dark' | 'light';
export type ThemePack = 'default' | 'claude' | 'pixel' | 'nes' | 'tech' | 'win11' | 'macos';
export type ThemeScope = 'console' | 'desktop';

export interface ThemeColors {
  bg: string;
  bgSoft: string;
  surface: string;
  surface2: string;
  surface3: string;
  surfaceGlass: string;
  border: string;
  borderStrong: string;
  borderWidth: string;
  hover: string;
  pressed: string;
  text: string;
  textSecondary: string;
  textMuted: string;
  primary: string;
  primaryHover: string;
  primaryPressed: string;
  primarySoft: string;
  onPrimary: string;
  success: string;
  successSoft: string;
  accent: string;
  accentSoft: string;
  warning: string;
  warningSoft: string;
  danger: string;
  dangerSoft: string;
  info: string;
  infoSoft: string;
  focus: string;
  chartGrid: string;
}

export interface ThemeSurface {
  panelBlur: string;
  panelSaturate?: string;
  /** 控制台背景画布的光晕策略；plain 用于成熟平台主题的平面材质。 */
  appBackdrop?: 'glow' | 'plain';
  texture: string;
  textureSize: string;
  textureOpacity: string;
  appBgImage: string;
  appGridImage: string;
  appGridSize: string;
  desktopWallpaper: string;
  desktopVignette: string;
  windowBg?: string;
  sidebarBg?: string;
  toolbarBg?: string;
  popoverBg?: string;
  menubarBg?: string;
  dockBg?: string;
}

export interface ThemeTypography {
  label: string;
  sm: string;
  body: string;
  title: string;
  sub: string;
  metric: string;
  display: string;
  mono: string;
  lineHeight: string;
}

export interface ThemeMetrics {
  control: string;
  controlSmall: string;
  controlTiny: string;
  controlLarge: string;
  iconButton: string;
  iconButtonSmall: string;
  navHeight: string;
  rowHeight: string;
}

export interface ThemeTokens {
  id: ThemeName;
  label: string;
  description: string;
  mode: ThemeMode;
  pack: ThemePack;
  color: ThemeColors;
  radius: {
    sm: string;
    md: string;
    lg: string;
    xl: string;
    full: string;
  };
  shadow: {
    sm: string;
    lg: string;
    hard: string;
    color: string;
    card?: string;
    overlay?: string;
    window?: string;
  };
  focusRing?: string;
  typography: ThemeTypography;
  metrics: ThemeMetrics;
  font: {
    sans: string;
    mono: string;
    display: string;
  };
  motion: {
    fast: string;
    base: string;
    slow: string;
    ease: string;
    spring: string;
  };
  surface: ThemeSurface;
  desktop: {
    text: string;
    textMuted: string;
    textShadow: string;
  };
  icon: {
    stroke: string;
    linecap: string;
    linejoin: string;
  };
  /** 外壳差异；缺省按 Windows 外壳解析。 */
  chrome?: ThemeChrome;
}

export interface ThemeChromeMetrics {
  menuBarHeight: string;
  windowRadius: string;
  windowBarHeight: string;
  trafficLightSize: string;
  dockHeight: string;
  dockMagnification: string;
}

export interface ThemeChrome {
  windowControls: 'windows' | 'macos';
  menuBar: boolean;
  dock: 'windows' | 'macos';
  material: 'solid' | 'sidebar-blur';
  metrics: ThemeChromeMetrics;
}

export interface ThemeScopeContext {
  theme: Readonly<ThemeTokens>;
  scope: ThemeScope;
  portalEl: HTMLElement | null;
}
