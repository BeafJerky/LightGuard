import type { AppIconKey } from '../../desktop/appIcons';
import { DESKTOP_WINDOW_DEFAULT_HEIGHT, DESKTOP_WINDOW_DEFAULT_WIDTH } from './windowMetrics';
import type { ServerStatus } from '../types';

export type DesktopAppKey = string;

export interface DesktopAppMeta {
  key: string;
  title: string;
  description: string;
  icon: string;
  glyph?: AppIconKey;
  tile: string;
  width: number;
  height: number;
}

export const BASE_DESKTOP_APPS: DesktopAppMeta[] = [
  {
    key: 'system',
    title: '系统',
    description: '系统信息、性能、进程、磁盘、网络与连接',
    icon: 'info',
    glyph: 'about',
    tile: 'tile-about',
    width: DESKTOP_WINDOW_DEFAULT_WIDTH,
    height: DESKTOP_WINDOW_DEFAULT_HEIGHT,
  },
  {
    key: 'files',
    title: '文件',
    description: '文件浏览与传输任务',
    icon: 'folder',
    glyph: 'files',
    tile: 'tile-files',
    width: DESKTOP_WINDOW_DEFAULT_WIDTH,
    height: DESKTOP_WINDOW_DEFAULT_HEIGHT,
  },
  {
    key: 'docker',
    title: '容器',
    description: 'Docker 容器、镜像与仓库',
    icon: 'layers',
    glyph: 'docker',
    tile: 'tile-docker',
    width: DESKTOP_WINDOW_DEFAULT_WIDTH,
    height: DESKTOP_WINDOW_DEFAULT_HEIGHT,
  },
  {
    key: 'terminal',
    title: '终端',
    description: '完整交互 Shell',
    icon: 'terminal',
    glyph: 'terminal',
    tile: 'tile-terminal',
    width: DESKTOP_WINDOW_DEFAULT_WIDTH,
    height: DESKTOP_WINDOW_DEFAULT_HEIGHT,
  },
  {
    key: 'settings',
    title: '设置',
    description: '远程主机、时区、DNS、SSH 与内核设置',
    icon: 'sliders',
    glyph: 'settings',
    tile: 'tile-settings',
    width: DESKTOP_WINDOW_DEFAULT_WIDTH,
    height: DESKTOP_WINDOW_DEFAULT_HEIGHT,
  },
];

export const DESKTOP_APPS = BASE_DESKTOP_APPS;

export function allDesktopApps(): DesktopAppMeta[] {
  return DESKTOP_APPS;
}

export function appMeta(key: string): DesktopAppMeta {
  const found = allDesktopApps().find((app) => app.key === key);
  if (found) return found;
  return {
    key,
    title: key,
    description: '',
    icon: 'info',
    glyph: 'about',
    tile: 'tile-about',
    width: 780,
    height: 560,
  };
}

export function statusTone(status: ServerStatus): 'online' | 'warning' | 'danger' | 'muted' | 'info' {
  if (status === 'warning') return 'warning';
  if (status === 'error') return 'danger';
  if (status === 'offline') return 'muted';
  if (status === 'connecting') return 'info';
  return 'online';
}

export function statusLabel(status: ServerStatus): string {
  return {
    online: '在线',
    warning: '需关注',
    error: '连接失败',
    offline: '已离线',
    connecting: '连接中',
  }[status];
}
