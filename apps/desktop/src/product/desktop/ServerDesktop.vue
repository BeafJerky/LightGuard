<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, provide, ref, watch } from 'vue';
import type { CSSProperties } from 'vue';
import { useElementSize, usePreferredDark, usePreferredReducedMotion } from '@vueuse/core';
import {
  LgButton,
  LgDesktopEffects,
  LgIcon,
  LgInput,
  LgStatusPill,
  chromeOf,
  resolveTheme,
} from '@lightguard/lightui';
import type { ThemeId } from '@lightguard/lightui';
import DesktopIconLayer from '../../desktop/DesktopIconLayer.vue';
import BrandMark from '../BrandMark.vue';
import AppIcon from '../../desktop/AppIcon.vue';
import { APP_ICON_SIZES } from '../../desktop/appIcons';
import DesktopWindow from './DesktopWindow.vue';
import DesktopThemePicker from './DesktopThemePicker.vue';
import {
  allDesktopApps,
  appMeta,
  statusLabel,
  statusTone,
  type DesktopAppKey,
} from './apps';
import { useDesktopWindows } from './useDesktopWindows';
import { useAutoHideChrome } from './useAutoHideChrome';
import { addLog, backendAvailable, disconnectServer, retryServer, state } from '../store';
import { navigateTo } from '../router';
import { selectTheme } from '../theme';
import { confirm, toast } from '../ui';
import { dropSudoElevation, requestSudoElevation } from '../sudoElevation';
import { renderSettings } from '../../render/settings';
import { isFullscreen, toggleFullscreen } from '../../windowState';
import type { Server } from '../types';
import './apps.css';

const props = defineProps<{ server: Server }>();

const reduced = usePreferredReducedMotion();
const prefersDark = usePreferredDark();

const shell = ref<HTMLElement | null>(null);
const { width: shellWidth, height: shellHeight } = useElementSize(shell);

const FULL_BAR_HEIGHT = 46;
const fullBar = computed(() => state.settings.desktopBar === 'full');
const currentChrome = computed(() =>
  chromeOf(resolveTheme(state.themes.desktop, prefersDark.value)),
);
const menuBarInset = computed(() => {
  if (!currentChrome.value.menuBar) return 0;
  const height = Number.parseFloat(currentChrome.value.metrics.menuBarHeight);
  return Number.isFinite(height) ? height : 28;
});
// macOS 外壳把连接状态并入菜单栏，不再渲染悬浮状态条；窗口也不再为它让位。
const barVisible = computed(() => !currentChrome.value.menuBar);
const barInset = computed(() => (fullBar.value && barVisible.value ? FULL_BAR_HEIGHT : 0));
const topInset = computed(() => barInset.value + menuBarInset.value);
// 通栏时 Dock 占布局，窗口要让出 50px；悬浮时 Dock 覆盖在窗口之上，只留 6px 边距。
const DOCK_FULL_HEIGHT = 50;
const DOCK_FLOATING_INSET = 6;
const dockFloating = computed(
  () => state.settings.desktopDock === 'floating' || currentChrome.value.dock === 'macos',
);
const narrowShell = computed(
  () => (shellWidth.value || (typeof window === 'undefined' ? 1280 : window.innerWidth)) <= 719,
);
const dockInset = computed(() =>
  dockFloating.value ? DOCK_FLOATING_INSET : narrowShell.value ? 46 : DOCK_FULL_HEIGHT,
);
const placementBottomInset = computed(() => {
  if (!dockFloating.value) return dockInset.value;
  const dockHeight = currentChrome.value.dock === 'macos' ? 64 : narrowShell.value ? 56 : 60;
  return dockHeight + 12;
});
const iconRows = computed(() => {
  const height = shellHeight.value || (typeof window === 'undefined' ? 900 : window.innerHeight);
  return Math.max(1, Math.floor((height - 138) / 92));
});

function bounds() {
  const rect = shell.value?.getBoundingClientRect();
  return { width: rect?.width ?? window.innerWidth, height: rect?.height ?? window.innerHeight };
}

const {
  windows,
  active,
  open,
  focus,
  minimize,
  toggleMaximize,
  close,
  toggleTaskbar,
  showDesktop,
  move,
  resize,
  fitToBounds,
} = useDesktopWindows(
  bounds,
  () => topInset.value,
  () => dockInset.value,
  () => placementBottomInset.value,
);

watch([shellWidth, shellHeight, topInset, dockInset, placementBottomInset], () => fitToBounds());

// 容器终端在 Docker 应用里发起，但标签页属于终端应用；用注入把“打开应用”交给子组件。
provide('lg:open-app', open);

const sudoBusy = ref(false);
const selectedIcon = ref(-1);
const startOpen = ref(false);
const trayOpen = ref(false);
const themeOpen = ref(false);
const startQuery = ref('');
const menuOpen = ref<string | null>(null);

const barEl = ref<HTMLElement | null>(null);
const dockEl = ref<HTMLElement | null>(null);
const startBtnEl = ref<HTMLElement | null>(null);
const searchBtnEl = ref<HTMLElement | null>(null);
const themeBtnEl = ref<HTMLElement | null>(null);
const trayBtnEl = ref<HTMLElement | null>(null);
const startAnchor = ref<'start' | 'search'>('start');
const startPopStyle = ref<CSSProperties>({});
const trayPopStyle = ref<CSSProperties>({});
const themePopStyle = ref<CSSProperties>({});

const hasMaximizedWindow = computed(() =>
  windows.value.some((win) => win.maximized && !win.minimized),
);
// 自动隐藏只服务于悬浮样式：通栏本来就占布局，隐藏它会让窗口跟着跳动；
// macOS 菜单栏只有 28px 且不覆盖窗口，也无需隐藏。
const barAutoHideActive = computed(
  () => barVisible.value && !fullBar.value && state.settings.desktopBarAutoHide && hasMaximizedWindow.value,
);
const dockAutoHideActive = computed(
  () => dockFloating.value && state.settings.desktopDockAutoHide && hasMaximizedWindow.value,
);
// 开始菜单与托盘挂在 Dock 上，浮层打开期间不能把它们抽走。
const chromeSuppressed = computed(() => startOpen.value || trayOpen.value || themeOpen.value);

const barChrome = useAutoHideChrome({
  active: () => barAutoHideActive.value,
  isPointerInside: () => Boolean(barEl.value?.matches(':hover')),
  isSuppressed: () => chromeSuppressed.value,
});
const dockChrome = useAutoHideChrome({
  active: () => dockAutoHideActive.value,
  isPointerInside: () => Boolean(dockEl.value?.matches(':hover')),
  isSuppressed: () => chromeSuppressed.value,
});
const barHidden = barChrome.hidden;
const dockHidden = dockChrome.hidden;

watch(chromeSuppressed, (suppressed) => {
  if (suppressed) return;
  barChrome.onLeave();
  dockChrome.onLeave();
});

// 呼出区靠指针位置判断，不叠热区 DOM：热区会挡住最大化窗口标题栏的拖动与点击。
const REVEAL_EDGE = 10;

function isInside(element: HTMLElement | null, x: number, y: number) {
  if (!element) return false;
  const rect = element.getBoundingClientRect();
  return x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
}

function onShellPointerMove(event: PointerEvent) {
  if (!barAutoHideActive.value && !dockAutoHideActive.value) return;
  const rect = shell.value?.getBoundingClientRect();
  if (!rect) return;
  const { clientX, clientY } = event;
  if (barAutoHideActive.value) {
    const revealed = clientY - rect.top <= REVEAL_EDGE || isInside(barEl.value, clientX, clientY);
    if (revealed) barChrome.onEnter();
    else barChrome.onLeave();
  }
  if (dockAutoHideActive.value) {
    const revealed = rect.bottom - clientY <= REVEAL_EDGE || isInside(dockEl.value, clientX, clientY);
    if (revealed) dockChrome.onEnter();
    else dockChrome.onLeave();
  }
}

const visibleApps = computed(() => allDesktopApps());
const iconItems = computed(() =>
  visibleApps.value.map((app) => ({
    app: app.glyph ?? 'about',
    name: app.icon,
    label: app.title,
    tile: app.tile,
  })),
);

watch(visibleApps, (apps) => {
  const available = new Set(apps.map((app) => app.key));
  for (const win of [...windows.value]) {
    if (!available.has(win.app)) close(win.app);
  }
});

const startApps = computed(() => {
  const keyword = startQuery.value.trim().toLowerCase();
  if (!keyword) return visibleApps.value;
  return visibleApps.value.filter((app) =>
    `${app.title} ${app.description}`.toLowerCase().includes(keyword),
  );
});

const session = computed(() => props.server.sessionId || '未连接');
const startedAt = computed(() => {
  const date = new Date(props.server.startedAt);
  if (!props.server.startedAt || !Number.isFinite(date.getTime())) return '—';
  const pad = (value: number) => String(value).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
});

const booting = ref(true);
const bootStage = ref(0);
const bootStages = ['解析主机地址', '建立 TCP 通道', 'SSH 密钥交换', '校验主机指纹', '加载系统信息'];

const now = ref(new Date());
const clockTime = computed(() => {
  const pad = (value: number) => String(value).padStart(2, '0');
  return `${pad(now.value.getHours())}:${pad(now.value.getMinutes())}`;
});
const clockDate = computed(() => {
  const weekdays = ['周日', '周一', '周二', '周三', '周四', '周五', '周六'];
  return `${now.value.getMonth() + 1}/${now.value.getDate()} ${weekdays[now.value.getDay()]}`;
});

const activeWindow = computed(() => windows.value.find((win) => win.app === active.value));
const appTitle = computed(() => (active.value ? appMeta(active.value).title : '服务器桌面'));
interface DesktopMenuItem {
  label: string;
  action: () => void;
  disabled?: boolean;
}
interface DesktopMenuGroup {
  id: string;
  label: string;
  items: DesktopMenuItem[];
}
const menuGroups = computed<DesktopMenuGroup[]>(() => [
  {
    id: 'app',
    label: appTitle.value,
    items: [
      {
        label: '关于 LightGuard',
        action: () =>
          toast({ title: 'LightGuard · 轻守卫', message: '服务器值守桌面 · v0.18.0', tone: 'info' }),
      },
      { label: '返回控制台', action: goConsole },
      {
        label: props.server.elevation?.active ? '退出 sudo 提权' : 'sudo 提权',
        disabled: sudoBusy.value,
        action: () => void onSudoToggle(),
      },
      { label: '断开会话', action: onDisconnect },
    ],
  },
  {
    id: 'file',
    label: '文件',
    items: [
      { label: '打开文件', disabled: !backendAvailable, action: () => open('files') },
      {
        label: '关闭窗口',
        disabled: !active.value,
        action: () => {
          if (active.value) close(active.value);
        },
      },
    ],
  },
  {
    id: 'view',
    label: '视图',
    items: [
      { label: isFullscreen.value ? '退出全屏' : '进入全屏', action: toggleFullscreen },
      { label: '显示桌面', action: showDesktop },
    ],
  },
  {
    id: 'window',
    label: '窗口',
    items: [
      {
        label: '最小化',
        disabled: !active.value,
        action: () => {
          if (active.value) minimize(active.value);
        },
      },
      {
        label: activeWindow.value?.maximized ? '还原' : '最大化',
        disabled: !active.value,
        action: () => {
          if (active.value) toggleMaximize(active.value);
        },
      },
    ],
  },
  {
    id: 'help',
    label: '帮助',
    items: [
      {
        label: '快捷键与提示',
        action: () =>
          toast({
            title: '快捷键',
            message: 'F11 全屏 · Esc 关闭菜单 · 双击标题栏最大化 · 拖动标题栏移动窗口',
            tone: 'info',
          }),
      },
    ],
  },
]);

function toggleMenu(id: string) {
  menuOpen.value = menuOpen.value === id ? null : id;
}

function runMenu(item: DesktopMenuItem) {
  if (item.disabled) return;
  menuOpen.value = null;
  item.action();
}

function closeMenusOnOutside(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  if (target?.closest('.desk-menubar')) return;
  menuOpen.value = null;
  if (!target?.closest('.desk-theme-picker') && !target?.closest('.lg-taskbar-theme')) {
    themeOpen.value = false;
  }
}

const activeThemeId = computed<ThemeId>(() =>
  state.settings.themeLinked ? state.themes.console : state.themes.desktop,
);

const retrying = ref(false);
const needsReconnect = computed(
  () => props.server.status === 'error' || props.server.status === 'offline' || props.server.status === 'connecting',
);
const connecting = computed(() => props.server.status === 'connecting');

let timers: number[] = [];

function openBootApp() {
  if (allDesktopApps().some((app) => app.key === 'system')) open('system');
}

provide('lg:focus-window', (key: string) => focus(key));

onMounted(() => {
  document.addEventListener('keydown', onGlobalKey, true);
  document.addEventListener('click', closeMenusOnOutside);
  timers.push(window.setInterval(() => (now.value = new Date()), 20000));
  if (reduced.value === 'reduce') {
    booting.value = false;
    openBootApp();
    return;
  }
  bootStages.forEach((_, index) => {
    timers.push(
      window.setTimeout(() => {
        bootStage.value = index;
      }, 190 + index * 190),
    );
  });
  timers.push(
    window.setTimeout(() => {
      booting.value = false;
      openBootApp();
    }, 1280),
  );
});

onBeforeUnmount(() => {
  document.removeEventListener('keydown', onGlobalKey, true);
  document.removeEventListener('click', closeMenusOnOutside);
  for (const timer of timers) {
    window.clearTimeout(timer);
    window.clearInterval(timer);
  }
  timers = [];
});

function onGlobalKey(event: KeyboardEvent) {
  if (event.key !== 'Escape') return;
  if (menuOpen.value) menuOpen.value = null;
  else if (themeOpen.value) themeOpen.value = false;
  else if (startOpen.value) startOpen.value = false;
  else if (trayOpen.value) trayOpen.value = false;
}

function openApp(key: DesktopAppKey) {
  open(key);
  startOpen.value = false;
  startQuery.value = '';
  trayOpen.value = false;
  themeOpen.value = false;
}

function isOpen(key: DesktopAppKey) {
  return windows.value.some((win) => win.app === key);
}

function isMinimized(key: DesktopAppKey) {
  return windows.value.find((win) => win.app === key)?.minimized ?? false;
}

type PopoverAlign = 'left' | 'center' | 'right';

function dockPopupWidth(kind: 'start' | 'tray' | 'theme') {
  const width = shell.value?.getBoundingClientRect().width ?? window.innerWidth;
  const narrow = width <= 719;
  if (kind === 'start') return narrow ? Math.max(0, width - 12) : Math.min(560, width - 24);
  if (kind === 'tray') return narrow ? Math.min(250, width - 12) : 250;
  return Math.min(390, width - 24);
}

function dockPopoverStyle(
  trigger: HTMLElement | null,
  popupWidth: number,
  align: PopoverAlign,
): CSSProperties {
  const shellRect = shell.value?.getBoundingClientRect();
  const dockRect = dockEl.value?.getBoundingClientRect();
  const triggerRect = trigger?.getBoundingClientRect();
  if (!shellRect || !dockRect || !triggerRect) return {};
  const edge = shellRect.width <= 719 ? 6 : 8;
  const maxLeft = Math.max(edge, shellRect.width - popupWidth - edge);
  let left = triggerRect.left - shellRect.left;
  if (align === 'center') left += (triggerRect.width - popupWidth) / 2;
  else if (align === 'right') left += triggerRect.width - popupWidth;
  left = Math.min(Math.max(Math.round(left), edge), Math.round(maxLeft));
  const bottom = Math.round(shellRect.bottom - dockRect.top + 8);
  const originX = triggerRect.left - shellRect.left + triggerRect.width / 2 - left;
  const origin = Math.max(16, Math.min(popupWidth - 16, Math.round(originX)));
  return {
    left: `${left}px`,
    right: 'auto',
    bottom: `${bottom}px`,
    '--desk-pop-origin-x': `${origin}px`,
  } as CSSProperties;
}

function updateStartPopover() {
  if (!startOpen.value) return;
  const trigger =
    startAnchor.value === 'search'
      ? (searchBtnEl.value ?? startBtnEl.value)
      : (startBtnEl.value ?? searchBtnEl.value);
  startPopStyle.value = dockPopoverStyle(trigger, dockPopupWidth('start'), 'left');
}

function updateTrayPopover() {
  if (!trayOpen.value) return;
  trayPopStyle.value = dockPopoverStyle(trayBtnEl.value, dockPopupWidth('tray'), 'right');
}

function updateThemePopover() {
  if (!themeOpen.value) return;
  themePopStyle.value = dockPopoverStyle(themeBtnEl.value, dockPopupWidth('theme'), 'center');
}

function updateOpenPopovers() {
  updateStartPopover();
  updateTrayPopover();
  updateThemePopover();
}

watch(
  [
    shellWidth,
    shellHeight,
    dockFloating,
    fullBar,
    currentChrome,
    () => state.themes.desktop,
    () => state.settings.desktopDock,
    () => state.settings.desktopBar,
  ],
  () => {
    if (!startOpen.value && !trayOpen.value && !themeOpen.value) return;
    void nextTick(updateOpenPopovers);
  },
);

function openSearch() {
  startAnchor.value = 'search';
  startOpen.value = true;
  trayOpen.value = false;
  themeOpen.value = false;
  updateStartPopover();
}

function onIconSelect(index: number) {
  selectedIcon.value = index;
}

function onIconActivate(index: number) {
  const app = visibleApps.value[index];
  if (app) open(app.key);
}

function onWallpaperClick() {
  selectedIcon.value = -1;
  startOpen.value = false;
  trayOpen.value = false;
  themeOpen.value = false;
}

function onSelectTheme(id: ThemeId) {
  selectTheme('desktop', id);
}

function toggleStart() {
  trayOpen.value = false;
  themeOpen.value = false;
  startOpen.value = !startOpen.value;
  if (startOpen.value) {
    startAnchor.value = 'start';
    updateStartPopover();
  } else {
    startQuery.value = '';
  }
}

function toggleTray() {
  startOpen.value = false;
  themeOpen.value = false;
  trayOpen.value = !trayOpen.value;
  if (trayOpen.value) updateTrayPopover();
}

function toggleThemePicker() {
  startOpen.value = false;
  trayOpen.value = false;
  menuOpen.value = null;
  themeOpen.value = !themeOpen.value;
  if (themeOpen.value) updateThemePopover();
}

function onShowDesktop() {
  showDesktop();
  startOpen.value = false;
  trayOpen.value = false;
  themeOpen.value = false;
}

function goConsole() {
  startOpen.value = false;
  trayOpen.value = false;
  themeOpen.value = false;
  navigateTo('overview');
  toast({ title: '已返回控制台', message: `${props.server.name} 的会话保持连接，后台继续只读采样`, tone: 'info', duration: 2400 });
}

async function onSudoToggle() {
  if (sudoBusy.value) return;
  sudoBusy.value = true;
  try {
    if (props.server.elevation?.active) {
      await dropSudoElevation(props.server.id);
    } else {
      await requestSudoElevation(props.server.id);
    }
  } finally {
    sudoBusy.value = false;
  }
}

async function onDisconnect() {
  const ok = await confirm({
    title: '断开 SSH 会话',
    message: `将结束与 ${props.server.name}（${props.server.ip}:${props.server.port}）的桌面会话，并关闭所有窗口。控制台中的服务器配置不受影响。`,
    confirmLabel: '断开',
    tone: 'danger',
  });
  if (!ok) return;
  await disconnectServer(props.server.id);
  addLog({
    serverId: props.server.id,
    action: '会话断开',
    status: 'success',
    duration: '0.00s',
    source: '桌面客户端',
    session: session.value,
  });
  navigateTo('overview');
  toast({ title: '会话已断开', message: `${props.server.name} 已退出服务器桌面`, tone: 'success' });
}

async function onRetry() {
  if (retrying.value) return;
  retrying.value = true;
  const updated = await retryServer(props.server.id);
  retrying.value = false;
  if (updated && (updated.status === 'online' || updated.status === 'warning')) {
    toast({ title: '重新连接成功', message: `${updated.name} 已恢复实时数据`, tone: 'success' });
  } else {
    toast({
      title: '连接仍然失败',
      message: updated?.error?.message ?? '请检查网络与凭据后重试。',
      tone: 'error',
    });
  }
}
</script>

<template>
  <div
    ref="shell"
    class="serverdesk"
    :class="{
      'is-bar-full': fullBar,
      'is-dock-floating': dockFloating,
      'is-bar-bleed': barAutoHideActive,
      'is-dock-bleed': dockAutoHideActive,
      'is-bar-hidden': barHidden,
      'is-dock-hidden': dockHidden,
      'has-menubar': currentChrome.menuBar,
      'is-macos-dock': currentChrome.dock === 'macos',
    }"
    @pointermove="onShellPointerMove"
  >
    <div class="desk-wallpaper" aria-hidden="true" @click="onWallpaperClick" />

    <nav v-if="currentChrome.menuBar" class="desk-menubar" data-lg-occluder aria-label="全局菜单栏">
      <div class="desk-menubar__left">
        <button type="button" class="desk-menubar__brand" aria-label="LightGuard" aria-haspopup="menu" @click.stop="toggleMenu('app')">
          <BrandMark :size="16" radius="4px" />
        </button>
        <div v-for="group in menuGroups" :key="group.id" class="desk-menubar__group">
          <button
            type="button"
            class="desk-menubar__trigger"
            :class="{ 'is-open': menuOpen === group.id }"
            aria-haspopup="menu"
            :aria-expanded="menuOpen === group.id"
            @click.stop="toggleMenu(group.id)"
          >
            {{ group.label }}
          </button>
          <Transition name="desk-menu">
            <div v-if="menuOpen === group.id" class="desk-menubar__menu" role="menu" data-lg-occluder>
              <button
                v-for="item in group.items"
                :key="item.label"
                type="button"
                role="menuitem"
                :disabled="item.disabled"
                @click.stop="runMenu(item)"
              >
                {{ item.label }}
              </button>
            </div>
          </Transition>
        </div>
      </div>
      <div class="desk-menubar__right">
        <span
          class="desk-menubar__status"
          :title="server.encryption ? `SSH 已加密 · ${server.encryption.cipher}` : 'SSH 直连'"
        >
          <span class="conn-bar__dot" :data-status="server.status" aria-hidden="true" />
          {{ server.name }}
        </span>
        <span class="desk-menubar__meta" :title="`SSH 延迟 ${server.latency} ms`">
          <LgIcon name="wifi" :size="11" />
          {{ server.latency }} ms
        </span>
        <span class="desk-menubar__clock" :title="clockDate">{{ clockTime }}</span>
      </div>
    </nav>

    <header v-if="barVisible" ref="barEl" class="conn-bar" data-lg-occluder aria-label="SSH 会话状态">
      <div class="conn-bar__identity">
        <button type="button" class="conn-bar__back" aria-label="返回控制台" @click="goConsole">
          <LgIcon name="chevron-left" :size="13" />
        </button>
        <span class="conn-bar__dot" :data-status="server.status" aria-hidden="true" />
        <span class="conn-bar__mode">SSH</span>
        <strong class="conn-bar__name">{{ server.name }}</strong>
        <span class="conn-bar__addr">
          {{ server.elevation?.active ? 'root' : server.user }}@{{ server.ip }}:{{ server.port }}
          <template v-if="server.elevation?.active"> · sudo</template>
        </span>
      </div>
      <div class="conn-bar__stats">
        <span class="conn-bar__meta">
          <LgIcon name="wifi" :size="11" />
          {{ server.latency }} ms
        </span>
        <span v-if="server.encryption" class="conn-bar__meta">
          <LgIcon name="lock" :size="11" />
          已加密
        </span>
        <span class="conn-bar__meta conn-bar__uptime">
          <LgIcon name="clock" :size="11" />
          {{ server.uptime }}
        </span>
      </div>
      <button
        type="button"
        class="conn-bar__sudo"
        :class="{ 'is-active': server.elevation?.active }"
        :disabled="sudoBusy"
        :title="
          server.elevation?.active
            ? server.elevation.reasons.join('；') || '当前会话已开启 sudo 提权'
            : '为当前 SSH 会话开启 sudo 提权'
        "
        @click="onSudoToggle"
      >
        <LgIcon :name="server.elevation?.active ? 'unlock' : 'lock'" :size="12" />
        <span class="conn-bar__sudo-text">
          {{ sudoBusy ? '处理中…' : server.elevation?.active ? '退出提权' : 'sudo 提权' }}
        </span>
      </button>
      <button
        v-if="isFullscreen"
        type="button"
        class="conn-bar__fullscreen"
        title="退出全屏 (F11)"
        @click="toggleFullscreen"
      >
        <LgIcon name="monitor" :size="12" />
        <span class="conn-bar__fullscreen-text">退出全屏</span>
      </button>
      <button type="button" class="conn-bar__power" @click="onDisconnect">断开</button>
    </header>

    <LgIcon name="shield" :size="300" class="desk-watermark" aria-hidden="true" />
    <span class="desk-signature" aria-hidden="true">LightGuard Server Desktop</span>

    <DesktopIconLayer
      class="desk-icons"
      :items="iconItems"
      :selected-index="selectedIcon"
      :rows="iconRows"
      aria-label="服务器桌面图标"
      @select="onIconSelect"
      @activate="onIconActivate"
    />

    <div class="desk-hint">
      <LgIcon name="info" :size="14" />
      <span>双击图标打开 · 拖动标题栏移动窗口</span>
    </div>

    <DesktopWindow
      v-for="win in windows"
      :key="win.app"
      :win="win"
      :active="active === win.app"
      :server="server"
      :session="session"
      :started-at="startedAt"
      :window-controls="currentChrome.windowControls"
      :top-inset="topInset"
      :bottom-inset="dockInset"
      @focus="focus(win.app)"
      @minimize="minimize(win.app)"
      @maximize="toggleMaximize(win.app)"
      @close="close(win.app)"
      @move="(x, y) => move(win.app, x, y)"
      @resize="(x, y, w, h) => resize(win.app, x, y, w, h)"
      @disconnect="onDisconnect"
    />

    <Transition name="desk-fade">
      <div v-if="startOpen" class="desk-scrim" data-lg-occluder @click="startOpen = false" />
    </Transition>
    <Transition name="desk-pop">
      <section
        v-if="startOpen"
        class="desk-start"
        :style="startPopStyle"
        role="dialog"
        aria-label="开始菜单"
        data-lg-occluder
      >
      <header class="desk-start__head">
        <span class="desk-start__avatar"><LgIcon name="server" :size="20" /></span>
        <div>
          <strong>{{ server.name }}</strong>
          <small>{{ server.role }} · {{ server.os }}</small>
        </div>
        <LgStatusPill :label="statusLabel(server.status)" :tone="statusTone(server.status)" />
      </header>

      <div class="desk-start__search">
        <LgInput v-model:value="startQuery" size="small" placeholder="搜索应用" clearable>
          <template #prefix><LgIcon name="search" :size="13" /></template>
        </LgInput>
      </div>

      <div class="desk-start__section">
        <h3>应用</h3>
        <div v-if="startApps.length" class="desk-start__apps">
          <button
            v-for="app in startApps"
            :key="app.key"
            type="button"
            class="desk-start__app"
            :title="app.description"
            @click="openApp(app.key)"
          >
            <AppIcon
              :app="app.glyph ?? 'about'"
              :tile="app.tile"
              :size="APP_ICON_SIZES.start.tile"
              :glyph="APP_ICON_SIZES.start.glyph"
            />
            <span>
              <strong>{{ app.title }}</strong>
            </span>
          </button>
        </div>
        <p v-else class="desk-start__empty">没有匹配的应用</p>
      </div>

        <footer class="desk-start__foot">
          <button type="button" @click="goConsole">
            <LgIcon name="chevron-left" :size="13" />
            返回控制台
          </button>
          <button type="button" class="is-danger" @click="onDisconnect">
            <LgIcon name="power" :size="13" />
            断开连接
          </button>
        </footer>
      </section>
    </Transition>

    <Transition name="desk-fade">
      <div v-if="trayOpen" class="desk-scrim" data-lg-occluder @click="trayOpen = false" />
    </Transition>
    <Transition name="desk-pop">
      <section
        v-if="trayOpen"
        class="desk-tray"
        :style="trayPopStyle"
        role="dialog"
        aria-label="系统托盘"
        data-lg-occluder
      >
      <header class="desk-tray__head">
        <BrandMark class="desk-tray__mark" :size="26" radius="8px" />
        <div>
          <strong>LightGuard</strong>
        </div>
      </header>
      <div class="desk-tray__row"><span>会话</span><strong class="desk-tray__mono">{{ session }}</strong></div>
        <div class="desk-tray__actions">
          <button type="button" @click="goConsole">返回控制台</button>
          <button type="button" class="is-danger" @click="onDisconnect">断开</button>
        </div>
      </section>
    </Transition>

    <DesktopThemePicker
      :open="themeOpen"
      :active-id="activeThemeId"
      :placement="themePopStyle"
      data-lg-occluder
      @select="onSelectTheme"
    />

    <footer ref="dockEl" class="desk-taskbar" data-lg-occluder>
      <div class="desk-taskbar__left">
        <button
          ref="startBtnEl"
          type="button"
          class="desk-taskbar__start"
          :class="{ 'is-open': startOpen }"
          :aria-expanded="startOpen"
          aria-label="开始菜单"
          @click="toggleStart"
        >
          <LgIcon name="grid" :size="21" />
        </button>
        <button ref="searchBtnEl" type="button" class="desk-taskbar__search" @click="openSearch">
          <LgIcon name="search" :size="14" />
          搜索应用
        </button>
      </div>

      <div class="desk-taskbar__center" aria-label="固定应用">
        <button
          v-for="app in visibleApps"
          :key="app.key"
          type="button"
          class="desk-taskbar__app"
          :class="{
            'is-open': isOpen(app.key),
            'is-active': active === app.key && !isMinimized(app.key),
            'is-min': isMinimized(app.key),
          }"
          :aria-label="`${app.title}${isOpen(app.key) ? (isMinimized(app.key) ? '（已最小化）' : '（运行中）') : ''}`"
          :title="app.title"
          @click="toggleTaskbar(app.key)"
        >
          <AppIcon
            :app="app.glyph ?? 'about'"
            :tile="app.tile"
            :size="narrowShell ? APP_ICON_SIZES.narrowTaskbar.tile : APP_ICON_SIZES.taskbar.tile"
            :glyph="narrowShell ? APP_ICON_SIZES.narrowTaskbar.glyph : APP_ICON_SIZES.taskbar.glyph"
          />
        </button>
      </div>

      <div class="desk-taskbar__right">
        <button type="button" class="desk-taskbar__icon" aria-label="显示桌面" title="显示桌面" @click="onShowDesktop">
          <LgIcon name="monitor" :size="16" />
        </button>
        <button
          ref="themeBtnEl"
          type="button"
          class="desk-taskbar__icon lg-taskbar-theme"
          :class="{ 'is-open': themeOpen }"
          aria-label="切换桌面主题"
          aria-haspopup="dialog"
          :aria-expanded="themeOpen"
          title="切换桌面主题"
          @click.stop="toggleThemePicker"
        >
          <LgIcon name="sun" :size="15" />
          <span>主题</span>
        </button>
        <button
          ref="trayBtnEl"
          type="button"
          class="desk-taskbar__icon"
          :class="{ 'is-open': trayOpen }"
          aria-label="系统托盘"
          title="系统托盘"
          @click="toggleTray"
        >
          <LgIcon name="tray" :size="16" />
        </button>
        <div class="desk-clock">
          <strong>{{ clockTime }}</strong>
          <span>{{ clockDate }}</span>
        </div>
      </div>
    </footer>

    <div v-if="!booting && needsReconnect" class="desk-offline" role="alertdialog" aria-label="连接状态" data-lg-occluder>
      <div class="desk-offline__card">
        <span class="desk-offline__icon" :class="{ 'is-spinning': connecting }">
          <LgIcon :name="connecting ? 'refresh' : 'alert'" :size="22" />
        </span>
        <h2>{{ connecting ? '正在重新建立会话…' : '会话已中断' }}</h2>
        <p v-if="connecting">{{ server.ip }}:{{ server.port }}</p>
        <template v-else>
          <p>{{ server.error?.message ?? '无法连接目标主机' }}</p>
          <p class="desk-offline__hint">{{ server.error?.hint ?? '请检查网络与凭据后重试。' }}</p>
        </template>
        <div class="desk-offline__actions">
          <LgButton
            size="small"
            type="primary"
            :disabled="connecting || retrying"
            :loading="retrying"
            @click="onRetry"
          >
            重新连接
          </LgButton>
          <LgButton size="small" @click="goConsole">返回控制台</LgButton>
        </div>
      </div>
    </div>

    <div v-if="booting" class="desk-boot" role="status" aria-live="polite" data-lg-occluder>
      <div class="desk-boot__card">
        <BrandMark class="desk-boot__mark" :size="52" radius="15px" />
        <h1>LightGuard</h1>
        <p>{{ server.name }} · {{ server.ip }}:{{ server.port }}</p>
        <ul class="desk-boot__steps">
          <li
            v-for="(stage, index) in bootStages"
            :key="stage"
            :class="{ 'is-done': index < bootStage, 'is-active': index === bootStage }"
          >
            <span class="desk-boot__dot" aria-hidden="true" />
            {{ stage }}
          </li>
        </ul>
        <div class="desk-boot__progress">
          <i :style="{ width: `${((bootStage + 1) / bootStages.length) * 100}%` }" />
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.serverdesk {
  --desk-bar-space: 46px;
  --desk-dock-height: 50px;
  --desk-dock-bottom: 0px;
  /* Dock 顶边位置：开始菜单与托盘浮层贴着它上方展开。 */
  --desk-dock-top: calc(var(--desk-dock-height) + var(--desk-dock-bottom));
  --desk-dock-footprint: calc(var(--desk-dock-height) + var(--desk-dock-bottom));
  /* 最大化窗口的让位量默认等于状态条 / Dock 的实际占位，悬浮胶囊因此不会压住窗口内容；
     开启自动隐藏后（is-*-bleed）归零，让最大化窗口铺满桌面，胶囊呼出时临时浮在窗口之上。 */
  --desk-max-top: var(--desk-bar-space);
  --desk-max-bottom: var(--desk-dock-footprint);
  position: relative;
  display: flex;
  flex-direction: column;
  height: 100dvh;
  overflow: hidden;
  background-color: var(--lg-bg);
  background-image: var(--lg-desktop-wallpaper);
  background-size: cover;
  background-position: center;
  color: var(--lg-desktop-text, var(--lg-text));
}

.desk-wallpaper {
  position: absolute;
  inset: 0;
  z-index: 0;
  background-image: var(--lg-desktop-vignette);
  background-size: cover;
}

.conn-bar {
  position: absolute;
  top: 12px;
  left: 50%;
  z-index: 220;
  display: flex;
  align-items: center;
  gap: 7px;
  height: 34px;
  max-width: calc(100% - 24px);
  padding: 0 6px;
  transform: translateX(-50%);
  border: var(--lg-border-width) solid color-mix(in srgb, var(--lg-border-strong) 72%, var(--lg-border));
  border-radius: var(--lg-radius-full);
  background: color-mix(in srgb, var(--lg-surface) 86%, transparent);
  box-shadow: var(--lg-shadow-overlay, var(--lg-shadow-sm)), inset 0 1px 0 color-mix(in srgb, var(--lg-surface) 65%, transparent);
  backdrop-filter: blur(var(--lg-panel-blur));
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-label);
  /* 状态条保持单行，内部浮层需自行重置 white-space: normal。 */
  white-space: nowrap;
  transition:
    transform 180ms var(--lg-ease),
    opacity 180ms var(--lg-ease),
    visibility 0s;
}

.serverdesk.is-bar-bleed {
  --desk-max-top: 0px;
}

/* 隐藏后仍然占据布局位置会挡住窗口，所以用 visibility 而不是 display，
   并把 visibility 的切换延后到位移结束，避免动画中途消失。 */
.serverdesk.is-bar-hidden .conn-bar {
  transform: translate(-50%, calc(-100% - 18px));
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
  transition:
    transform 180ms var(--lg-ease),
    opacity 180ms var(--lg-ease),
    visibility 0s linear 180ms;
}

.conn-bar__identity,
.conn-bar__stats {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
}

.conn-bar__back {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: var(--lg-radius-full);
  background: transparent;
  color: var(--lg-text-muted);
  cursor: pointer;
}

.conn-bar__back:hover {
  background: var(--lg-hover);
  color: var(--lg-text);
}

.conn-bar__dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--lg-success);
  box-shadow: 0 0 0 3px var(--lg-success-soft);
}

.conn-bar__dot[data-status='warning'] {
  background: var(--lg-warning);
  box-shadow: 0 0 0 3px var(--lg-warning-soft);
}

.conn-bar__dot[data-status='error'] {
  background: var(--lg-danger);
  box-shadow: 0 0 0 3px var(--lg-danger-soft);
}

.conn-bar__dot[data-status='offline'] {
  background: var(--lg-text-muted);
  box-shadow: 0 0 0 3px var(--lg-hover);
}

.conn-bar__dot[data-status='connecting'] {
  background: var(--lg-info);
  box-shadow: 0 0 0 3px var(--lg-info-soft);
}

.conn-bar__mode {
  padding: 1px 6px;
  border: var(--lg-border-width) solid var(--lg-border);
  border-radius: var(--lg-radius-full);
  color: var(--lg-text-muted);
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-label);
  letter-spacing: 0.08em;
}

.conn-bar__name {
  overflow: hidden;
  max-width: 180px;
  color: var(--lg-text);
  font-size: var(--lg-fs-sm);
  font-weight: 650;
  text-overflow: ellipsis;
}

.conn-bar__addr {
  overflow: hidden;
  max-width: 190px;
  color: var(--lg-text-muted);
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-label);
  text-overflow: ellipsis;
}

.conn-bar__meta {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--lg-text-muted);
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-label);
}

.conn-bar__power {
  height: 24px;
  padding: 0 9px;
  border: var(--lg-border-width) solid var(--lg-border);
  border-radius: var(--lg-radius-full);
  background: var(--lg-surface);
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
  cursor: pointer;
}

.conn-bar__power:hover {
  border-color: var(--lg-danger);
  color: var(--lg-danger);
}

.conn-bar__fullscreen {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 24px;
  padding: 0 9px;
  border: var(--lg-border-width) solid var(--lg-border);
  border-radius: var(--lg-radius-full);
  background: var(--lg-surface);
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
  cursor: pointer;
}

.conn-bar__fullscreen:hover {
  border-color: var(--lg-border-strong);
  color: var(--lg-text);
}

.conn-bar__sudo {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 24px;
  padding: 0 9px;
  border: var(--lg-border-width) solid var(--lg-border);
  border-radius: var(--lg-radius-full);
  background: var(--lg-surface);
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
  cursor: pointer;
}

.conn-bar__sudo:hover {
  border-color: var(--lg-border-strong);
  color: var(--lg-text);
}

.conn-bar__sudo.is-active {
  border-color: var(--lg-primary);
  background: var(--lg-primary-soft, var(--lg-info-soft));
  color: var(--lg-primary);
}

.conn-bar__sudo:disabled {
  cursor: default;
  opacity: 0.65;
}

/* 悬浮状态条放大一档；通栏模式继续使用 46px 的 --desk-bar-space。 */
.serverdesk:not(.is-bar-full) {
  --desk-bar-space: 54px;
}

.serverdesk:not(.is-bar-full) .conn-bar {
  gap: 12px;
  height: 42px;
  padding: 0 14px;
}

.serverdesk:not(.is-bar-full) .conn-bar__back {
  width: 28px;
  height: 28px;
}

.serverdesk:not(.is-bar-full) .conn-bar__power,
.serverdesk:not(.is-bar-full) .conn-bar__fullscreen,
.serverdesk:not(.is-bar-full) .conn-bar__sudo {
  height: 28px;
  padding: 0 14px;
}

.serverdesk:not(.is-bar-full) .conn-bar__dot {
  width: 9px;
  height: 9px;
}

.serverdesk:not(.is-bar-full) .conn-bar__name {
  max-width: 220px;
}

.serverdesk.is-bar-full .conn-bar {
  top: 0;
  right: 0;
  left: 0;
  gap: 16px;
  height: var(--desk-bar-space);
  max-width: none;
  padding: 0 18px;
  transform: none;
  border-width: 0 0 var(--lg-border-width);
  border-radius: 0;
  background: color-mix(in srgb, var(--lg-surface) 88%, transparent);
}

.serverdesk.is-bar-full .conn-bar__identity {
  gap: 10px;
}

.serverdesk.is-bar-full .conn-bar__back {
  width: 28px;
  height: 28px;
}

.serverdesk.is-bar-full .conn-bar__mode {
  padding: 2px 7px;
  font-size: var(--lg-fs-label);
}

.serverdesk.is-bar-full .conn-bar__name {
  min-width: 0;
  max-width: 220px;
  font-size: var(--lg-fs-sm);
}

.serverdesk.is-bar-full .conn-bar__addr {
  min-width: 0;
  max-width: 240px;
  padding-left: 10px;
  border-left: var(--lg-border-width) solid var(--lg-border);
  font-size: var(--lg-fs-label);
}

.serverdesk.is-bar-full .conn-bar__stats {
  gap: 0;
  margin-left: auto;
}

.serverdesk.is-bar-full .conn-bar__stats > * + * {
  margin-left: 16px;
  padding-left: 16px;
  border-left: var(--lg-border-width) solid var(--lg-border);
}

.serverdesk.is-bar-full .conn-bar__meta {
  font-size: var(--lg-fs-label);
}

.serverdesk.is-bar-full .conn-bar__power,
.serverdesk.is-bar-full .conn-bar__fullscreen,
.serverdesk.is-bar-full .conn-bar__sudo {
  height: 28px;
  padding: 0 12px;
  font-size: var(--lg-fs-label);
}

.desk-watermark {
  position: absolute;
  right: 4.5%;
  bottom: 15%;
  z-index: 1;
  color: var(--lg-desktop-text, #e8eff9);
  opacity: 0.055;
  pointer-events: none;
}

.desk-signature {
  position: absolute;
  right: 26px;
  bottom: 76px;
  z-index: 2;
  color: var(--lg-desktop-text-muted, var(--lg-text-muted));
  font-size: var(--lg-fs-label);
  letter-spacing: 0.18em;
  text-transform: uppercase;
  opacity: 0.65;
  pointer-events: none;
}

.desk-icons {
  position: absolute;
  top: calc(var(--desk-bar-space) + 16px);
  left: 14px;
  z-index: 3;
}

.desk-hint {
  position: absolute;
  left: 18px;
  bottom: 68px;
  z-index: 2;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 5px 9px;
  border-radius: var(--lg-radius-sm);
  background: color-mix(in srgb, var(--lg-surface) 42%, transparent);
  backdrop-filter: blur(var(--lg-panel-blur));
  color: var(--lg-desktop-text-muted, var(--lg-text-muted));
  font-size: var(--lg-fs-label);
  pointer-events: none;
  animation: desk-hint-fade 9s var(--lg-ease) forwards;
}

@keyframes desk-hint-fade {
  0%,
  72% {
    opacity: 1;
  }
  100% {
    opacity: 0;
  }
}

@media (prefers-reduced-motion: reduce) {
  .desk-hint {
    animation: none;
  }

  .conn-bar,
  .desk-taskbar,
  .serverdesk.is-bar-hidden .conn-bar,
  .serverdesk.is-dock-hidden .desk-taskbar {
    transition: none;
  }
}

.desk-scrim {
  position: absolute;
  inset: 0;
  z-index: 240;
}

.desk-start {
  position: absolute;
  bottom: var(--desk-dock-top);
  left: 12px;
  z-index: 250;
  display: flex;
  flex-direction: column;
  width: min(560px, calc(100vw - 24px));
  max-height: calc(100dvh - var(--desk-dock-top) - 20px);
  padding: var(--lg-overlay-pad-lg);
  overflow: auto;
  border: 1px solid var(--lg-border-strong);
  border-radius: var(--lg-radius-md);
  background: var(--lg-surface);
  box-shadow: var(--lg-shadow-lg);
}

.desk-start__head {
  display: flex;
  align-items: center;
  gap: var(--lg-space-10);
  padding-bottom: var(--lg-space-10);
  border-bottom: 1px solid var(--lg-border);
}

.desk-start__head > div {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}

.desk-start__head strong {
  font-size: var(--lg-fs-body);
}

.desk-start__head small {
  overflow: hidden;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.desk-start__avatar {
  display: grid;
  flex: 0 0 auto;
  place-items: center;
  width: 34px;
  height: 34px;
  border-radius: 10px;
  background: var(--lg-primary-soft);
  color: var(--lg-primary);
}

.desk-start__search {
  padding-top: 10px;
}

.desk-start__empty {
  margin: 4px 0;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  text-align: center;
}

.desk-start__section {
  display: flex;
  flex-direction: column;
  gap: var(--lg-space-8);
  padding-top: var(--lg-space-10);
}

.desk-start__section h3 {
  margin: 0;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
  font-weight: 600;
  letter-spacing: 0.05em;
  text-transform: uppercase;
}

.desk-start__apps {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--lg-space-6);
}

.desk-start__app {
  display: flex;
  align-items: center;
  gap: var(--lg-space-10);
  padding: var(--lg-space-8);
  border: 1px solid transparent;
  border-radius: var(--lg-radius-sm);
  background: transparent;
  color: var(--lg-text);
  text-align: left;
  cursor: pointer;
}

.desk-start__app:hover,
.desk-start__app:focus-visible {
  border-color: var(--lg-border);
  background: var(--lg-hover);
  outline: none;
}

.desk-start__app > span:last-child {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}

.desk-start__app strong {
  font-size: var(--lg-fs-sm);
  font-weight: 600;
}

.desk-start__app small {
  overflow: hidden;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.desk-start__foot {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 12px;
  padding-top: 9px;
  border-top: 1px solid var(--lg-border);
}

.desk-start__foot button {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 4px 8px;
  border: 1px solid var(--lg-border);
  border-radius: 6px;
  background: var(--lg-surface);
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-label);
  cursor: pointer;
}

.desk-start__foot button:hover {
  border-color: var(--lg-primary);
  color: var(--lg-primary);
}

.desk-start__foot button.is-danger:hover {
  border-color: var(--lg-danger);
  color: var(--lg-danger);
}

.desk-start__foot span {
  margin-left: auto;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
}

.desk-tray {
  position: absolute;
  right: var(--lg-space-12);
  bottom: var(--desk-dock-top);
  z-index: 250;
  display: flex;
  flex-direction: column;
  gap: var(--lg-space-10);
  width: 250px;
  padding: var(--lg-overlay-pad);
  border: 1px solid var(--lg-border-strong);
  border-radius: var(--lg-radius-md);
  background: var(--lg-surface);
  box-shadow: var(--lg-shadow-lg);
}

.desk-tray__head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding-bottom: 8px;
  border-bottom: 1px solid var(--lg-border);
}

.desk-tray__head div {
  display: flex;
  flex-direction: column;
}

.desk-tray__head strong {
  font-size: var(--lg-fs-sm);
}

.desk-tray__row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
}

.desk-tray__mono {
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-label);
}

.desk-tray__row strong {
  overflow: hidden;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-label);
  font-weight: 500;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.desk-tray__actions {
  display: flex;
  gap: 5px;
  padding-top: 6px;
  border-top: 1px solid var(--lg-border);
}

.desk-tray__actions button {
  flex: 1;
  padding: 4px 6px;
  border: 1px solid var(--lg-border);
  border-radius: 6px;
  background: var(--lg-surface);
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-label);
  cursor: pointer;
}

.desk-tray__actions button:hover {
  border-color: var(--lg-primary);
  color: var(--lg-primary);
}

.desk-tray__actions button.is-danger:hover {
  border-color: var(--lg-danger);
  color: var(--lg-danger);
}

.desk-taskbar {
  position: relative;
  z-index: 260;
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
  align-items: center;
  gap: 8px;
  height: var(--desk-dock-height);
  margin-top: auto;
  padding: 0 12px;
  border-top: var(--lg-border-width) solid var(--lg-border);
  background: color-mix(in srgb, var(--lg-surface) 88%, transparent);
  box-shadow: 0 -8px 24px -20px var(--lg-shadow-color);
  backdrop-filter: blur(var(--lg-panel-blur));
}

.desk-taskbar__left,
.desk-taskbar__center,
.desk-taskbar__right {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
}

.desk-taskbar__left {
  gap: 6px;
}

/* 悬浮 Dock：底部居中胶囊，脱离布局流，窗口可以延伸到它后方（macOS 式覆盖）。 */
.serverdesk.is-dock-floating {
  --desk-dock-height: 60px;
  --desk-dock-bottom: 12px;
}

.serverdesk.is-dock-floating .desk-taskbar {
  position: absolute;
  right: auto;
  bottom: var(--desk-dock-bottom);
  left: 50%;
  display: flex;
  justify-content: center;
  gap: 16px;
  width: auto;
  max-width: calc(100% - 24px);
  height: var(--desk-dock-height);
  margin: 0;
  padding: 0 18px;
  transform: translateX(-50%);
  border: var(--lg-border-width) solid var(--lg-border-strong);
  border-radius: var(--lg-radius-full);
  background: color-mix(in srgb, var(--lg-surface) 86%, transparent);
  box-shadow: 0 12px 30px rgb(0 0 0 / 22%), var(--lg-shadow-sm);
  transition:
    transform 180ms var(--lg-ease),
    opacity 180ms var(--lg-ease),
    visibility 0s;
}

.serverdesk.is-dock-bleed {
  --desk-max-bottom: 6px;
}

.serverdesk.is-dock-hidden .desk-taskbar {
  transform: translate(-50%, calc(100% + 14px));
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
  transition:
    transform 180ms var(--lg-ease),
    opacity 180ms var(--lg-ease),
    visibility 0s linear 180ms;
}

.desk-taskbar__center {
  justify-content: center;
}

.desk-taskbar__right {
  justify-content: flex-end;
}

.desk-taskbar__start {
  display: grid;
  flex: 0 0 auto;
  place-items: center;
  width: 40px;
  height: 40px;
  padding: 0;
  border: 0;
  border-radius: var(--lg-radius-sm);
  background: transparent;
  color: var(--lg-text-secondary);
  cursor: pointer;
}

.desk-taskbar__start:hover,
.desk-taskbar__start.is-open {
  background: var(--lg-surface-2);
  color: var(--lg-primary);
}

.desk-taskbar__search {
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  gap: 7px;
  height: 34px;
  padding: 0 12px 0 10px;
  border: var(--lg-border-width) solid var(--lg-border);
  border-radius: var(--lg-radius-full);
  background: var(--lg-surface-2);
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  white-space: nowrap;
  cursor: pointer;
}

.desk-taskbar__search:hover {
  border-color: var(--lg-border-strong);
  color: var(--lg-text-secondary);
}

.desk-taskbar__app {
  position: relative;
  display: grid;
  flex: 0 0 auto;
  place-items: center;
  width: 40px;
  height: 40px;
  padding: 0;
  border: 0;
  border-radius: var(--lg-radius-sm);
  background: transparent;
  cursor: pointer;
}

.desk-taskbar__app:hover {
  background: var(--lg-surface-2);
}

.desk-taskbar__app.is-active {
  background: var(--lg-surface-2);
}

.desk-taskbar__app.is-min {
  opacity: 0.72;
}

.desk-taskbar__app.is-open::after {
  content: '';
  position: absolute;
  bottom: 3px;
  left: 50%;
  width: 6px;
  height: 2px;
  transform: translateX(-50%);
  border-radius: 2px;
  background: var(--lg-primary);
}

.desk-taskbar__app.is-active::after {
  width: 16px;
}

.desk-taskbar__app.is-min::after {
  width: 6px;
  opacity: 0.55;
}

.desk-taskbar__icon {
  display: grid;
  flex: 0 0 auto;
  place-items: center;
  width: 32px;
  height: 32px;
  padding: 0;
  border: 0;
  border-radius: var(--lg-radius-sm);
  background: transparent;
  color: var(--lg-text-muted);
  cursor: pointer;
}

.desk-taskbar__icon:hover {
  background: var(--lg-surface-2);
  color: var(--lg-text);
}

.desk-taskbar__icon.lg-taskbar-theme {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  width: auto;
  min-width: 0;
  padding: 0 10px;
  border: var(--lg-border-width) solid transparent;
  border-radius: var(--lg-radius-full);
  font-size: var(--lg-fs-sm);
  font-weight: 600;
  white-space: nowrap;
}

.desk-taskbar__icon.lg-taskbar-theme:hover,
.desk-taskbar__icon.lg-taskbar-theme.is-open {
  border-color: var(--lg-border);
  background: var(--lg-surface);
  color: var(--lg-text);
}

.serverdesk.is-dock-floating .desk-taskbar__icon.lg-taskbar-theme {
  width: auto;
  height: 36px;
  padding: 0 11px;
}

@media (max-width: 719px) {
  .desk-taskbar__icon.lg-taskbar-theme {
    width: 36px;
    padding: 0;
  }

  .desk-taskbar__icon.lg-taskbar-theme span {
    display: none;
  }
}

.desk-taskbar__label,
.desk-taskbar__empty {
  display: none;
}

.desk-clock {
  display: flex;
  flex: 0 0 auto;
  flex-direction: column;
  align-items: flex-end;
  padding: 0 4px 0 10px;
  color: var(--lg-text-secondary);
  font-family: var(--lg-font-mono);
  line-height: 1.2;
  white-space: nowrap;
}

.desk-clock strong {
  font-size: var(--lg-fs-sm);
  font-weight: 600;
}

.desk-clock span {
  color: var(--lg-desktop-text-muted, var(--lg-text-muted));
  font-size: var(--lg-fs-label);
}

/* 悬浮 Dock 放大一档；通栏 Dock 保持原尺寸。 */
.serverdesk.is-dock-floating .desk-taskbar__left {
  gap: 10px;
}

.serverdesk.is-dock-floating .desk-taskbar__center,
.serverdesk.is-dock-floating .desk-taskbar__right {
  gap: 8px;
}

.serverdesk.is-dock-floating .desk-taskbar__start,
.serverdesk.is-dock-floating .desk-taskbar__app {
  width: 48px;
  height: 48px;
}

.serverdesk.is-dock-floating .desk-taskbar__start svg {
  width: 24px;
  height: 24px;
}

/* 图标按比例放大，避免为悬浮 / 通栏两种 Dock 维护两套 APP_ICON_SIZES。 */
.serverdesk.is-dock-floating .desk-taskbar__app > * {
  transform: scale(1.13);
}

.serverdesk.is-dock-floating .desk-taskbar__search {
  height: 40px;
  padding: 0 16px 0 14px;
  gap: 9px;
}

.serverdesk.is-dock-floating .desk-taskbar__icon {
  width: 36px;
  height: 36px;
}

.serverdesk.is-dock-floating .desk-taskbar__icon svg {
  width: 18px;
  height: 18px;
}

.serverdesk.is-dock-floating .desk-clock {
  padding: 0 8px 0 14px;
}

.desk-offline {
  position: absolute;
  inset: 0;
  z-index: 280;
  display: grid;
  place-items: center;
  padding: 20px;
  background: color-mix(in srgb, var(--lg-bg) 62%, transparent);
  backdrop-filter: blur(6px);
}

.desk-offline__card {
  display: flex;
  width: var(--lg-dialog-w-sm);
  max-width: 100%;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  padding: 28px var(--lg-dialog-pad-x) var(--lg-dialog-pad-x);
  border: 1px solid var(--lg-border-strong);
  border-radius: var(--lg-radius-lg);
  background: var(--lg-surface);
  box-shadow: var(--lg-shadow-lg);
  text-align: center;
}

.desk-offline__icon {
  display: grid;
  place-items: center;
  width: 48px;
  height: 48px;
  border-radius: 14px;
  background: var(--lg-danger-soft);
  color: var(--lg-danger);
}

.desk-offline__icon.is-spinning :deep(svg) {
  animation: desk-spin 1.1s linear infinite;
}

.desk-offline h2 {
  margin: 4px 0 0;
  font-size: var(--lg-dialog-title-size);
}

.desk-offline p {
  margin: 0;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-body);
  line-height: 1.65;
}

.desk-offline__hint {
  color: var(--lg-text-secondary) !important;
}

.desk-offline__actions {
  display: flex;
  gap: 10px;
  margin-top: 8px;
}

.desk-offline__actions :deep(.n-button) {
  height: var(--lg-dialog-action-h);
  padding: 0 16px;
  font-size: var(--lg-dialog-action-font);
}

.desk-boot {
  position: absolute;
  inset: 0;
  z-index: 400;
  display: grid;
  place-items: center;
  padding: 20px;
  background: color-mix(in srgb, var(--lg-bg) 88%, transparent);
  backdrop-filter: blur(10px);
}

.desk-boot__card {
  display: flex;
  flex-direction: column;
  align-items: center;
  width: min(360px, 100%);
  padding: 26px;
  border: 1px solid var(--lg-border);
  border-radius: var(--lg-radius-md);
  background: var(--lg-surface);
  box-shadow: var(--lg-shadow-lg);
  text-align: center;
}

.desk-boot__mark {
  animation: desk-pulse 1.6s var(--lg-ease) infinite;
}

.desk-boot h1 {
  margin: 12px 0 0;
  font-size: var(--lg-fs-sub);
  letter-spacing: -0.01em;
}

.desk-boot p {
  margin: 3px 0 0;
  color: var(--lg-text-muted);
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-label);
}

.desk-boot__steps {
  display: flex;
  flex-direction: column;
  gap: 6px;
  width: 100%;
  margin: 16px 0 0;
  padding: 0;
  list-style: none;
  text-align: left;
}

.desk-boot__steps li {
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
}

.desk-boot__steps li.is-active {
  color: var(--lg-primary);
  font-weight: 600;
}

.desk-boot__steps li.is-done {
  color: var(--lg-text-secondary);
}

.desk-boot__dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--lg-border-strong);
}

.desk-boot__steps li.is-active .desk-boot__dot {
  background: var(--lg-primary);
  box-shadow: 0 0 0 3px var(--lg-primary-soft);
}

.desk-boot__steps li.is-done .desk-boot__dot {
  background: var(--lg-success);
}

.desk-boot__progress {
  width: 100%;
  height: 3px;
  margin-top: 14px;
  overflow: hidden;
  border-radius: var(--lg-radius-full);
  background: var(--lg-bg-soft);
}

.desk-boot__progress i {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--lg-primary);
  transition: width 180ms var(--lg-ease);
}

@keyframes desk-pulse {
  0%,
  100% {
    transform: scale(1);
  }
  50% {
    transform: scale(1.07);
  }
}

@keyframes desk-spin {
  to {
    transform: rotate(360deg);
  }
}

@media (max-width: 900px) {
  .conn-bar__addr {
    display: none;
  }
}

@media (max-width: 719px) {
  .serverdesk {
    --desk-bar-space: 40px;
  }

  .serverdesk.is-bar-full {
    --desk-bar-space: 46px;
  }

  /* 窄屏通栏 Dock 只有 46px，让位量跟随 Dock 高度，避免最大化窗口底部多留空。 */
  .serverdesk:not(.is-dock-floating) {
    --desk-dock-height: 46px;
  }

  .conn-bar {
    top: 8px;
  }

  .serverdesk.is-bar-full .conn-bar {
    top: 0;
    height: var(--desk-bar-space);
  }

  .conn-bar__mode,
  .conn-bar__uptime,
  .conn-bar__meta {
    display: none;
  }

  .conn-bar__name {
    max-width: 110px;
  }

  .conn-bar__fullscreen-text,
  .conn-bar__sudo-text {
    display: none;
  }

  .desk-icons {
    top: calc(var(--desk-bar-space) + 10px);
    left: 6px;
  }

  .desk-taskbar {
    gap: 4px;
    padding: 0 8px;
  }

  .serverdesk.is-dock-floating .desk-taskbar {
    max-width: calc(100% - 12px);
    padding: 0 6px;
    gap: 4px;
  }

  .desk-taskbar__search {
    display: none;
  }

  .desk-taskbar__center {
    gap: 0;
  }

  .desk-taskbar__app {
    width: 32px;
    height: 32px;
  }

  /* 窄屏隐藏任务栏首个显示器图标（“显示桌面”）；退出全屏入口已移到顶部状态条。 */
  .desk-taskbar__right .desk-taskbar__icon:first-child {
    display: none;
  }

  .desk-clock small {
    display: none;
  }

  .desk-watermark {
    right: -2%;
    bottom: 12%;
    width: 40vw;
    height: auto;
  }

  .desk-signature {
    display: none;
  }

  .desk-hint {
    display: none;
  }

  .desk-start {
    left: 6px;
    width: calc(100vw - 12px);
  }

  .desk-start__apps {
    grid-template-columns: minmax(0, 1fr);
  }

  .desk-start__foot span {
    display: none;
  }

  .desk-tray {
    right: 6px;
    width: min(250px, calc(100vw - 12px));
  }

  /* 全量密度：窄屏同步放宽，但整体仍低于宽屏一档。 */
  .serverdesk:not(.is-bar-full) {
    --desk-bar-space: 48px;
  }

  .serverdesk:not(.is-bar-full) .conn-bar {
    height: 40px;
    gap: 10px;
    padding: 0 12px;
  }

  /* 窄屏仍限制服务器名长度，避免放大后的胶囊被长名称撑满。 */
  .serverdesk:not(.is-bar-full) .conn-bar__name {
    max-width: 110px;
  }

  .serverdesk.is-dock-floating {
    --desk-dock-height: 56px;
    --desk-dock-bottom: 12px;
  }

  .serverdesk.is-dock-floating .desk-taskbar {
    gap: 10px;
    padding: 0 12px;
  }

  .serverdesk.is-dock-floating .desk-taskbar__start {
    width: 44px;
    height: 44px;
  }

  .serverdesk.is-dock-floating .desk-taskbar__app {
    width: 40px;
    height: 40px;
  }
}

/* macOS 外壳：顶部全局菜单栏、状态条下移与 Dock 材质。 */
.desk-menubar {
  position: absolute;
  top: 0;
  right: 0;
  left: 0;
  z-index: 235;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  height: var(--lg-chrome-menubar-height, 28px);
  padding: 0 10px;
  border-bottom: 1px solid color-mix(in srgb, var(--lg-border-strong) 70%, transparent);
  background: color-mix(in srgb, var(--lg-surface) 64%, transparent);
  box-shadow: 0 1px 0 rgba(255, 255, 255, 0.18);
  backdrop-filter: blur(24px) saturate(1.5);
  color: var(--lg-text);
  font-size: 12px;
  line-height: 1;
  user-select: none;
}

.desk-menubar__left,
.desk-menubar__right,
.desk-menubar__status {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
}

.desk-menubar__right {
  gap: 10px;
}

.desk-menubar__meta {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--lg-text-secondary);
  font-variant-numeric: tabular-nums;
}

.desk-menubar__meta :deep(svg) {
  opacity: 0.8;
}

.desk-menubar__clock {
  color: var(--lg-text);
  font-variant-numeric: tabular-nums;
}

.desk-menubar__brand {
  display: grid;
  place-items: center;
  width: 24px;
  height: 22px;
  padding: 0;
  border: 0;
  border-radius: 5px;
  background: transparent;
  cursor: pointer;
}

.desk-menubar__brand:hover,
.desk-menubar__trigger:hover,
.desk-menubar__trigger.is-open {
  background: color-mix(in srgb, var(--lg-text) 9%, transparent);
}

.desk-menubar__group {
  position: relative;
}

.desk-menubar__trigger {
  height: 22px;
  padding: 0 8px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: inherit;
  font: inherit;
  cursor: pointer;
}

.desk-menubar__menu {
  position: absolute;
  top: calc(100% + 4px);
  left: 0;
  display: flex;
  min-width: 184px;
  flex-direction: column;
  padding: 5px;
  border: 1px solid color-mix(in srgb, var(--lg-border-strong) 76%, transparent);
  border-radius: 9px;
  background: color-mix(in srgb, var(--lg-surface) 88%, transparent);
  box-shadow: 0 18px 40px rgba(0, 0, 0, 0.24);
  backdrop-filter: blur(28px) saturate(1.6);
}

.desk-menubar__menu button {
  height: 26px;
  padding: 0 9px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--lg-text);
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.desk-menubar__menu button:hover:not(:disabled) {
  background: var(--lg-primary);
  color: var(--lg-on-primary);
}

.desk-menubar__menu button:disabled {
  color: var(--lg-text-muted);
  cursor: default;
  opacity: 0.55;
}

.desk-menubar__status {
  max-width: 220px;
  color: var(--lg-text-secondary);
  white-space: nowrap;
}

.desk-menubar__status .conn-bar__dot {
  width: 7px;
  height: 7px;
}

.serverdesk.has-menubar {
  --desk-bar-space: 0px;
  --desk-max-top: var(--lg-chrome-menubar-height, 28px);
}

.serverdesk.has-menubar .desk-icons {
  top: calc(var(--lg-chrome-menubar-height, 28px) + 12px);
}

.serverdesk.is-macos-dock {
  --desk-dock-height: var(--lg-chrome-dock-height, 64px);
}

.serverdesk.is-macos-dock .desk-taskbar {
  height: var(--lg-chrome-dock-height, 64px);
  padding: 0 14px;
  border-color: color-mix(in srgb, var(--lg-border-strong) 70%, transparent);
  border-radius: 22px;
  background: color-mix(in srgb, var(--lg-surface) 58%, transparent);
  box-shadow:
    0 18px 42px rgba(0, 0, 0, 0.3),
    inset 0 1px 0 rgba(255, 255, 255, 0.24);
  backdrop-filter: blur(26px) saturate(1.6);
}

.serverdesk.is-macos-dock .desk-taskbar__app {
  transition: transform 160ms var(--lg-ease);
  transform-origin: bottom center;
}

.serverdesk.is-macos-dock .desk-taskbar__app:hover {
  transform: scale(var(--lg-chrome-dock-scale, 1.22)) translateY(-2px);
}
</style>
