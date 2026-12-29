import { shallowRef } from 'vue';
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
  kind?: 'legacy' | 'store' | 'plugin';
}

export const BASE_DESKTOP_APPS: DesktopAppMeta[] = [
  {
    key: 'store',
    title: '软件商店',
    description: '安装、启用与卸载桌面插件',
    icon: 'grid',
    glyph: 'store',
    tile: 'tile-store',
    width: 880,
    height: 600,
    kind: 'store',
  },
  {
    key: 'performance',
    title: '性能监视器',
    description: '实时 CPU、内存与网络',
    icon: 'activity',
    glyph: 'performance',
    tile: 'tile-performance',
    width: 840,
    height: 580,
    kind: 'legacy',
  },
  {
    key: 'processes',
    title: '进程',
    description: '进程快照与采样日志',
    icon: 'cpu',
    glyph: 'processes',
    tile: 'tile-processes',
    width: 900,
    height: 580,
    kind: 'legacy',
  },
  {
    key: 'connection',
    title: '连接信息',
    description: '当前 SSH 会话详情',
    icon: 'key',
    glyph: 'connection',
    tile: 'tile-connection',
    width: 720,
    height: 570,
    kind: 'legacy',
  },
  {
    key: 'files',
    title: '文件',
    description: '浏览与下载服务器文件',
    icon: 'folder',
    glyph: 'files',
    tile: 'tile-files',
    width: 920,
    height: 600,
    kind: 'legacy',
  },
  {
    key: 'transfers',
    title: '传输',
    description: '上传、下载与拖拽任务',
    icon: 'download',
    glyph: 'transfers',
    tile: 'tile-transfers',
    width: 760,
    height: 560,
    kind: 'legacy',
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
    kind: 'legacy',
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
    kind: 'legacy',
  },
];

export const DESKTOP_APPS = BASE_DESKTOP_APPS;

export const pluginDesktopApps = shallowRef<DesktopAppMeta[]>([]);

export function setPluginDesktopApps(apps: DesktopAppMeta[]) {
  pluginDesktopApps.value = apps;
}

export function allDesktopApps(): DesktopAppMeta[] {
  return [...BASE_DESKTOP_APPS, ...pluginDesktopApps.value];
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
    kind: 'legacy',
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
