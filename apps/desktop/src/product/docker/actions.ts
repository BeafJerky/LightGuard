export type ContainerActionKind =
  | 'container.start'
  | 'container.stop'
  | 'container.restart'
  | 'container.remove';

export type ContainerMenuKind = ContainerActionKind | 'container.terminal';

export interface ActionOption {
  kind: ContainerMenuKind;
  label: string;
  icon: string;
  danger: boolean;
}

const ACTIVE_STATES = new Set(['running', 'paused', 'restarting']);

export function isActiveState(state: string): boolean {
  return ACTIVE_STATES.has(state);
}

/**
 * 行内菜单按状态展示：运行中可停止、重启、打开终端、删除（删除需先停止，后端兜底拒绝），
 * 已停止可启动或删除；正在删除的容器不给任何入口。
 */
export function containerActions(state: string): ActionOption[] {
  if (state === 'removing') return [];
  if (isActiveState(state)) {
    return [
      { kind: 'container.stop', label: '停止', icon: 'power', danger: false },
      { kind: 'container.restart', label: '重启', icon: 'refresh', danger: false },
      { kind: 'container.terminal', label: '终端', icon: 'terminal', danger: false },
      { kind: 'container.remove', label: '删除', icon: 'trash', danger: true },
    ];
  }
  return [
    { kind: 'container.start', label: '启动', icon: 'play', danger: false },
    { kind: 'container.remove', label: '删除', icon: 'trash', danger: true },
  ];
}

const WRITE_TITLES: Record<string, string> = {
  'container.start': '启动容器',
  'container.stop': '停止容器',
  'container.restart': '重启容器',
  'container.remove': '删除容器',
  'container.create': '新建容器',
  'image.pull': '拉取镜像',
  'image.remove': '删除镜像',
  'image.push': '推送镜像',
  'image.prune': '清理悬空镜像',
  'image.import': '导入镜像',
  'image.build': '构建镜像',
  'compose.start': '启动 Compose 项目',
  'compose.stop': '停止 Compose 项目',
  'network.create': '创建网络',
  'network.remove': '删除网络',
  'network.prune': '清理未使用网络',
  'volume.create': '创建数据卷',
  'volume.remove': '删除数据卷',
  'volume.prune': '清理未使用数据卷',
  'service.start': '启动 Docker 服务',
  'service.stop': '停止 Docker 服务',
  'daemon.update': '更新 Docker 配置',
};

export function writeTitle(kind: string): string {
  return WRITE_TITLES[kind] ?? 'Docker 操作';
}

export function writeConfirmLabel(kind: string): string {
  return kind.endsWith('.prune') ? '清理' : '删除';
}
