import { mixColor } from '@lightguard/lightui';
import type { ThemeColors, ThemeMode, ThemeName, ThemeTokens } from '@lightguard/lightui';

export type AppIconKey = 'about' | 'files' | 'terminal' | 'docker' | 'settings';

export type AppIconScheme = 'a' | 'b';

export interface AppGlyphPart {
  d: string;
  mode?: 'fill' | 'stroke';
  strokeWidth?: number;
}

export interface AppIconSize {
  tile: number;
  glyph: number;
}

export interface SchemeBTile {
  start: string;
  end: string;
  border: string;
  ink: string;
}

export const APP_ICON_SIZES = {
  desktop: { tile: 46, glyph: 32 },
  dock: { tile: 34, glyph: 24 },
  taskbar: { tile: 30, glyph: 21 },
  start: { tile: 30, glyph: 20 },
  narrowTaskbar: { tile: 24, glyph: 17 },
} as const satisfies Record<string, AppIconSize>;

const SCHEME_BY_THEME: Record<ThemeName, AppIconScheme> = {
  dark: 'b',
  light: 'b',
  win11: 'b',
  'win11-dark': 'b',
  macos: 'b',
  'macos-dark': 'b',
  claude: 'a',
  pixel: 'a',
  nes: 'a',
  tech: 'a',
};

const TILE_COLOR_TOKEN: Record<string, keyof ThemeColors> = {
  'tile-about': 'primary',
  'tile-performance': 'accent',
  'tile-disks': 'info',
  'tile-network': 'warning',
  'tile-processes': 'danger',
  'tile-connection': 'success',
  'tile-files': 'accent',
  'tile-transfers': 'info',
  'tile-terminal': 'textSecondary',
  'tile-docker': 'info',
  'tile-settings': 'accent',
  'tile-store': 'primary',
};

const DARK_INK = '#06101c';
const LIGHT_INK = '#f4f8fd';

export const LIGHT_INK_MIN_CONTRAST = 2.7;

export const APP_GLYPHS: Record<AppIconKey, AppGlyphPart[]> = {
  about: [
    {
      d: 'M12 2.4 4 5.6v5.2c0 5 3.4 9 8 10.8 4.6-1.8 8-5.8 8-10.8V5.6l-8-3.2Zm0 4.4a1.4 1.4 0 1 1 0 2.8 1.4 1.4 0 0 1 0-2.8Zm-1.15 4.3h2.3v6.3h-2.3v-6.3Z',
    },
  ],
  files: [
    {
      d: 'M4.4 3.4h4.7c.8 0 1.5.3 2 .8l1.6 1.6h6.9a2.4 2.4 0 0 1 2.4 2.4v9.4a2.4 2.4 0 0 1-2.4 2.4H4.4A2.4 2.4 0 0 1 2 17.6V5.8a2.4 2.4 0 0 1 2.4-2.4Zm1 6.3h13.2a.8.8 0 0 1 0 1.6H5.4a.8.8 0 0 1 0-1.6Z',
    },
  ],
  terminal: [
    {
      d: 'M5.2 3.4h13.6a2.8 2.8 0 0 1 2.8 2.8v11.6a2.8 2.8 0 0 1-2.8 2.8H5.2a2.8 2.8 0 0 1-2.8-2.8V6.2a2.8 2.8 0 0 1 2.8-2.8Zm1.2 4.9 1.9-1.6 4.6 5.1-4.6 5.1-1.9-1.6 3.2-3.5-3.2-3.5Zm6.8 6.3h4.6a.9.9 0 0 1 0 1.8h-4.6a.9.9 0 0 1 0-1.8Z',
    },
  ],
  docker: [
    { d: 'M12 2.2 21 7.2l-9 5-9-5 9-5Z' },
    { d: 'M3 10.2 12 15.2l9-5v2.4l-9 5-9-5v-2.4Z' },
    { d: 'M3 15.2 12 20.2l9-5v2.4l-9 5-9-5v-2.4Z' },
  ],
  settings: [
    { d: 'M4 5.2h7.2v2.2H4V5.2Zm10.2 0H20v2.2h-5.8V5.2ZM4 10.9h12.8v2.2H4v-2.2Zm15.2 0h.8v2.2h-.8v-2.2ZM4 16.6h3.4v2.2H4v-2.2Zm6.4 0H20v2.2h-9.6v-2.2Z' },
    { d: 'M12.4 4.2h2.4v4.2h-2.4V4.2ZM7.4 9.9h2.4v4.2H7.4V9.9ZM19.2 15.6h2.4v4.2h-2.4v-4.2Z' },
  ],
};

export function appIconScheme(theme: ThemeName): AppIconScheme {
  return SCHEME_BY_THEME[theme];
}

export function appTileColor(theme: ThemeTokens, tile: string): string {
  const token = TILE_COLOR_TOKEN[tile] ?? 'primary';
  return theme.color[token];
}

function parseHex(color: string): [number, number, number] | null {
  const value = color.trim();
  if (!value.startsWith('#')) return null;
  const raw = value.slice(1);
  const full = raw.length === 3 ? raw.split('').map((char) => char + char).join('') : raw;
  if (full.length !== 6) return null;
  const int = Number.parseInt(full, 16);
  if (Number.isNaN(int)) return null;
  return [(int >> 16) & 255, (int >> 8) & 255, int & 255];
}

function luminance([r, g, b]: [number, number, number]): number {
  const channel = (value: number) => {
    const x = value / 255;
    return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

export function contrastRatio(a: string, b: string): number {
  const left = parseHex(a);
  const right = parseHex(b);
  if (!left || !right) return 1;
  const la = luminance(left);
  const lb = luminance(right);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

function schemeBInk(start: string, end: string, mode: ThemeMode): string {
  const dark = Math.min(contrastRatio(start, DARK_INK), contrastRatio(end, DARK_INK));
  const light = Math.min(contrastRatio(start, LIGHT_INK), contrastRatio(end, LIGHT_INK));
  if (dark === 1 && light === 1) return mode === 'dark' ? LIGHT_INK : DARK_INK;
  if (light >= LIGHT_INK_MIN_CONTRAST) return LIGHT_INK;
  if (dark >= 3) return DARK_INK;
  return light >= dark ? LIGHT_INK : DARK_INK;
}

export function schemeBTile(tileColor: string, theme: ThemeTokens): SchemeBTile {
  const lightMode = theme.mode === 'light';
  const start = mixColor(tileColor, theme.color.surface2, lightMode ? 0.14 : 0.34);
  const end = mixColor(tileColor, theme.color.surface, lightMode ? 0.20 : 0.44);
  return {
    start,
    end,
    border: mixColor(tileColor, theme.color.border, 0.54),
    ink: schemeBInk(start, end, theme.mode),
  };
}

const pathCache = new Map<string, Path2D>();

function glyphPath(d: string): Path2D {
  let path = pathCache.get(d);
  if (!path) {
    path = new Path2D(d);
    pathCache.set(d, path);
  }
  return path;
}

export function drawAppGlyph(
  ctx: CanvasRenderingContext2D,
  app: AppIconKey,
  cx: number,
  cy: number,
  size: number,
  color: string,
) {
  const parts = APP_GLYPHS[app] ?? APP_GLYPHS.about;
  const scale = size / 24;
  ctx.save();
  ctx.translate(cx - size / 2, cy - size / 2);
  ctx.scale(scale, scale);
  ctx.fillStyle = color;
  ctx.strokeStyle = color;
  for (const part of parts) {
    const path = glyphPath(part.d);
    if (part.mode === 'stroke') {
      ctx.lineWidth = part.strokeWidth ?? 2;
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
      ctx.stroke(path);
    } else {
      ctx.fill(path, 'evenodd');
    }
  }
  ctx.restore();
}
