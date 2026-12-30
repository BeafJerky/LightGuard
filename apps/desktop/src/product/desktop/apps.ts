import type { AppIconKey } from '../../desktop/appIcons';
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
    width: 920,
    height: 620,
  },
  {
    key: 'files',
    title: '文件',
    description: '文件浏览与传输任务',
    icon: 'folder',
    glyph: 'files',
    tile: 'tile-files',
    width: 920,
    height: 600,
  },
  {
    key: 'docker',
    title: '容器',
    description: 'Docker 容器、镜像与仓库',
    icon: 'layers',
    glyph: 'docker',
    tile: 'tile-docker',
    width: 980,
    height: 640,
  },
  {
    key: 'terminal',
    title: '终端',
    description: '完整交互 Shell',
    icon: 'terminal',
    glyph: 'terminal',
    tile: 'tile-terminal',
    width: 760,
    height: 500,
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
