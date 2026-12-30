<script setup lang="ts">
import { computed, h, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { usePreferredDark } from '@vueuse/core';
import {
  LgAppBackground,
  LgButton,
  LgDropdown,
  LgIcon,
  resolveTheme,
  themeOptions,
} from '@lightguard/lightui';
import type { ThemeId } from '@lightguard/lightui';
import { APP_VERSION } from './data';
import BrandMark from './BrandMark.vue';
import { navigate, route } from './router';
import { backendAvailable, fleet, flushSettings, state, tickAll, unreadEvents } from './store';
import { selectTheme } from './theme';
import { offlineServers, retryOfflineServers } from './fleetActions';
import { monitoredServers } from './monitor';
import { alertsState, loadAlerts, subscribeAlerts } from './alerts/store';
import { openWizard, toast } from './ui';
import { updateController } from './updater';
import { isTauriRuntime } from './ssh/tauri';
import { isFullscreen, toggleFullscreen } from '../windowState';

const navItems = [
  { name: 'overview' as const, label: '服务器总览', icon: 'dashboard', href: '#/overview' },
  { name: 'monitor' as const, label: '监控', icon: 'monitor', href: '#/monitor' },
  { name: 'alerts' as const, label: '告警', icon: 'bell', href: '#/alerts' },
  { name: 'connections' as const, label: '连接记录', icon: 'activity', href: '#/connections' },
  { name: 'settings' as const, label: '设置', icon: 'sliders', href: '#/settings' },
].filter((item) => item.name !== 'alerts' || backendAvailable);

const refreshing = ref(false);
const sideOpen = ref(false);

watch(
  () => route.value.name,
  () => {
    sideOpen.value = false;
  },
);

const themeGlyphs: Record<string, string> = {
  system: 'monitor',
  dark: 'moon',
  light: 'sun',
  claude: 'book',
  pixel: 'grid',
  nes: 'cartridge',
  tech: 'spark',
  win11: 'dashboard',
  'win11-dark': 'dashboard',
  macos: 'monitor',
  'macos-dark': 'moon',
};

const currentTheme = computed(
  () => themeOptions.find((option) => option.id === state.themes.console) ?? themeOptions[0],
);
const prefersDark = usePreferredDark();

const themeTrigger = ref<HTMLElement | null>(null);
const themeMenuWidth = ref(208);
let themeObserver: ResizeObserver | null = null;
let stopAlerts: () => void = () => {};

onMounted(() => {
  // Web 构建没有告警命令：调用只会把 UNSUPPORTED 写进 alertsState.error。
  if (backendAvailable) void loadAlerts('open');
  stopAlerts = subscribeAlerts(() => {
    if (route.value.name === 'alerts') void loadAlerts();
  });
  const trigger = themeTrigger.value;
  if (!trigger) return;
  const sync = () => {
    themeMenuWidth.value = trigger.offsetWidth;
  };
  sync();
  if (typeof ResizeObserver !== 'undefined') {
    themeObserver = new ResizeObserver(sync);
    themeObserver.observe(trigger);
  }
});

onBeforeUnmount(() => {
  stopAlerts();
  themeObserver?.disconnect();
  themeObserver = null;
});

const themeMenuOptions = computed(() =>
  themeOptions.map((option) => ({ key: option.id, label: option.label })),
);

function renderThemeLabel(option: { key: string | number; label: string }) {
  const active = option.key === state.themes.console;
  const rowWidth = Math.max(140, themeMenuWidth.value - 28);
  const tokens = resolveTheme(String(option.key) as ThemeId, prefersDark.value);
  return h(
    'div',
    {
      style: {
        display: 'flex',
        alignItems: 'center',
        gap: '9px',
        width: `${rowWidth}px`,
        height: '34px',
        color: active ? 'var(--lg-primary)' : 'var(--lg-text)',
        fontSize: '12.5px',
        fontWeight: active ? '600' : '500',
      },
    },
    [
      h('span', {
        style: {
          flex: '0 0 auto',
          width: '22px',
          height: '16px',
          borderRadius: '4px',
          border: `1px solid ${tokens.color.border}`,
          backgroundColor: tokens.color.bg,
          backgroundImage: tokens.surface.appBgImage,
          backgroundSize: 'cover',
        },
      }),
      h(
        'span',
        {
          style: {
            flex: '1 1 auto',
            minWidth: '0',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
          },
        },
        option.label,
      ),
      h(LgIcon, {
        name: 'check',
        size: 14,
        style: {
          flex: '0 0 auto',
          color: 'var(--lg-primary)',
          visibility: active ? 'visible' : 'hidden',
        },
      }),
    ],
  );
}

const framed = isTauriRuntime();
const retryingOffline = ref(false);
const offlineCount = computed(() => offlineServers.value.length);
const retryOfflineTitle = computed(() => {
  if (retryingOffline.value) return '正在重试离线主机…';
  if (offlineCount.value === 0) return '没有离线主机';
  return `重试离线主机（${offlineCount.value} 台）`;
});

const updatePhase = computed(() => updateController.state.phase);
const updateBusy = computed(() =>
  ['checking', 'downloading', 'installing'].includes(updatePhase.value),
);
const updateReady = computed(
  () => updatePhase.value === 'available' || updatePhase.value === 'ready',
);
const updateTitle = computed(() => {
  if (updatePhase.value === 'checking') return '正在检查更新…';
  if (updatePhase.value === 'downloading') return '正在下载更新…';
  if (updatePhase.value === 'installing') return '正在安装更新…';
  if (updatePhase.value === 'ready') return '更新已下载，点击重启安装';
  if (updatePhase.value === 'available') {
    const version = updateController.state.info?.version;
    return version ? `发现新版本 v${version}，点击查看` : '发现新版本，点击查看';
  }
  return backendAvailable ? '检查更新' : '检查更新（仅桌面版可用）';
});
// 静态下载箭头不参与加载旋转：进行中统一使用 refresh 旋转，可下载时再用 download + 圆点。
const updateIcon = computed(() => {
  if (['checking', 'downloading', 'installing'].includes(updatePhase.value)) return 'refresh';
  if (updatePhase.value === 'available' || updatePhase.value === 'ready') return 'download';
  return 'update';
});

async function retryOfflineFleet() {
  if (retryingOffline.value) return;
  if (!backendAvailable) {
    toast({
      title: '真实 SSH 仅桌面版可用',
      message: '请在桌面客户端中重试离线主机。',
      tone: 'info',
    });
    return;
  }
  if (offlineCount.value === 0) return;
  retryingOffline.value = true;
  try {
    const { total, recovered } = await retryOfflineServers();
    if (recovered === total) {
      toast({
        title: '离线主机已全部恢复',
        message: `${recovered}/${total} 台重新连接成功`,
        tone: 'success',
      });
    } else if (recovered > 0) {
      toast({
        title: '部分主机已恢复',
        message: `${recovered}/${total} 台连接成功，其余请检查网络或更新凭据。`,
        tone: 'warning',
      });
    } else {
      toast({
        title: '未能恢复连接',
        message: `${total} 台重试失败，请检查网络或更新凭据。`,
        tone: 'error',
      });
    }
  } finally {
    retryingOffline.value = false;
  }
}

async function checkForUpdates() {
  if (updateBusy.value) return;
  if (!backendAvailable) {
    toast({
      title: '更新仅在桌面版可用',
      message: '请在桌面客户端中检查更新。',
      tone: 'info',
    });
    return;
  }
  if (updateReady.value) {
    navigate({ name: 'settings', tab: 'about' });
    return;
  }
  await flushSettings();
  await updateController.check({ manual: true });
  const next = updateController.state.phase;
  if (next === 'up-to-date') {
    toast({
      title: '已是最新版本',
      message: `当前为 v${APP_VERSION}`,
      tone: 'success',
    });
    return;
  }
  if (next === 'available' || next === 'ready') {
    const version = updateController.state.info?.version;
    toast({
      title: next === 'ready' ? '更新已下载，可重启安装' : `发现新版本${version ? ` v${version}` : ''}`,
      message: '前往设置 → 关于完成更新。',
      tone: 'info',
    });
    navigate({ name: 'settings', tab: 'about' });
    return;
  }
  if (next === 'error') {
    toast({
      title: '检查更新失败',
      message: updateController.state.error?.message ?? '请稍后重试。',
      tone: 'error',
    });
  }
}

async function hideWindowToTray() {
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().hide();
  } catch {
    toast({
      title: '无法隐藏到托盘',
      message: '请使用窗口关闭按钮或系统托盘。',
      tone: 'warning',
    });
  }
}

const pageMeta = computed(() => {
  if (route.value.name === 'monitor') {
    const alive = monitoredServers.value.filter(
      (server) => server.status === 'online' || server.status === 'warning',
    ).length;
    return {
      eyebrow: 'WORKSPACE / MONITORING',
      title: '监控',
      subtitle: `${monitoredServers.value.length} 台监控中 · ${alive} 台在线`,
    };
  }
  if (route.value.name === 'alerts') {
    return {
      eyebrow: 'WORKSPACE / ALERTS',
      title: '告警中心',
      subtitle: `${alertsState.activeCount} 条未处理`,
    };
  }
  if (route.value.name === 'connections') {
    return {
      eyebrow: 'WORKSPACE / AUDIT LOG',
      title: '连接记录',
      subtitle: `${state.logs.length} 条审计记录`,
    };
  }
  if (route.value.name === 'settings') {
    return {
      eyebrow: 'WORKSPACE / PREFERENCES',
      title: '设置',
      subtitle: '',
    };
  }
  return {
    eyebrow: 'WORKSPACE / FLEET HEALTH',
    title: '服务器总览',
    subtitle: '',
  };
});

async function refreshFleet() {
  if (refreshing.value) return;
  if (!backendAvailable) {
    toast({ title: '真实 SSH 仅桌面版可用', message: '请在桌面客户端中连接服务器。', tone: 'info' });
    return;
  }
  refreshing.value = true;
  try {
    await tickAll();
    toast({
      title: '实时数据已刷新',
      message: `${fleet.value.sampled} 台在线主机已更新`,
      tone: 'success',
      duration: 2200,
    });
  } finally {
    refreshing.value = false;
  }
}

function onThemeSelect(key: string) {
  selectTheme('console', key as ThemeId);
}
</script>

<template>
  <div class="console-app">
    <LgAppBackground />
    <a class="console-skip" href="#lg-main">跳到主要内容</a>

    <button
      v-if="sideOpen"
      type="button"
      class="console-scrim"
      aria-label="关闭导航"
      @click="sideOpen = false"
    />

    <aside class="console-side" :class="{ 'is-open': sideOpen }">
      <a class="console-brand" href="#/overview" aria-label="LightGuard 总览" @click="sideOpen = false">
        <BrandMark class="console-brand__mark" :size="38" radius="var(--lg-radius-md)" />
        <span class="console-brand__text">
          <strong>LightGuard</strong>
        </span>
      </a>

      <nav class="console-nav" aria-label="主导航">
        <a
          v-for="item in navItems"
          :key="item.name"
          class="console-nav__item"
          :class="{ 'is-active': route.name === item.name }"
          :href="item.href"
          :aria-current="route.name === item.name ? 'page' : undefined"
          @click="sideOpen = false"
        >
          <LgIcon :name="item.icon" :size="17" />
          <span>{{ item.label }}</span>
          <span
            v-if="item.name === 'overview' && fleet.attention > 0"
            class="console-nav__badge is-warning"
            :aria-label="`${fleet.attention} 台主机需要关注`"
          >
            {{ fleet.attention > 99 ? '99+' : fleet.attention }}
          </span>
          <span
            v-else-if="item.name === 'alerts' && alertsState.activeCount > 0"
            class="console-nav__badge is-danger"
            :aria-label="`${alertsState.activeCount} 条未处理告警`"
          >
            {{ alertsState.activeCount > 99 ? '99+' : alertsState.activeCount }}
          </span>
          <span
            v-else-if="item.name === 'connections' && unreadEvents > 0"
            class="console-nav__badge"
            :aria-label="`${unreadEvents} 条未读异常记录`"
          >
            {{ unreadEvents > 99 ? '99+' : unreadEvents }}
          </span>
        </a>
      </nav>

      <div class="console-side__foot">
        <div class="console-workspace" :title="backendAvailable ? 'SSH 直连 · 只读采集' : '浏览器预览'">
          <span class="console-mode__dot" :class="{ 'is-off': !backendAvailable }" aria-hidden="true" />
          <span class="console-workspace__label">{{ backendAvailable ? 'SSH 直连' : '浏览器预览' }}</span>
          <span class="console-workspace__version">v{{ APP_VERSION }}</span>
        </div>

        <LgDropdown
          trigger="click"
          placement="top-start"
          :options="themeMenuOptions"
          :render-label="renderThemeLabel"
          @select="onThemeSelect"
        >
          <button
            ref="themeTrigger"
            type="button"
            class="console-theme"
            :aria-label="`控制台主题，当前 ${currentTheme.label}`"
          >
            <LgIcon :name="themeGlyphs[state.themes.console] ?? 'moon'" :size="16" />
            <span>
              <small>控制台主题</small>
              <strong>{{ currentTheme.label }}</strong>
            </span>
            <LgIcon name="chevron-down" :size="13" />
          </button>
        </LgDropdown>
      </div>
    </aside>

    <div class="console-main">
      <header class="console-topbar">
        <button
          type="button"
          class="console-menu"
          aria-label="打开导航"
          :aria-expanded="sideOpen"
          @click="sideOpen = !sideOpen"
        >
          <LgIcon name="menu" :size="17" />
        </button>
        <div class="console-crumbs">
          <LgIcon name="grid" :size="13" />
          <span>工作区</span>
          <LgIcon name="chevron-right" :size="12" />
          <strong>{{ pageMeta.title }}</strong>
        </div>
        <div class="console-topbar__right">
          <button
            v-if="isFullscreen"
            type="button"
            class="console-fullscreen"
            title="退出全屏 (F11)"
            @click="toggleFullscreen"
          >
            <LgIcon name="monitor" :size="13" />
            退出全屏
          </button>
          <span v-if="fleet.attention > 0" class="console-attention">
            <LgIcon name="alert" :size="12" />
            {{ fleet.attention }} 台需关注
          </span>
          <div class="console-actions" role="group" aria-label="快捷操作">
            <button
              type="button"
              class="console-action"
              :class="{ 'is-busy': retryingOffline }"
              :disabled="offlineCount === 0 || retryingOffline"
              :title="retryOfflineTitle"
              :aria-label="retryOfflineTitle"
              :aria-busy="retryingOffline || undefined"
              @click="retryOfflineFleet"
            >
              <LgIcon name="refresh" :size="15" />
              <span v-if="offlineCount > 0" class="console-action__badge" aria-hidden="true">
                {{ offlineCount > 99 ? '99+' : offlineCount }}
              </span>
            </button>
            <button
              type="button"
              class="console-action"
              :class="{ 'is-busy': updateBusy }"
              :disabled="updateBusy"
              :title="updateTitle"
              :aria-label="updateTitle"
              :aria-busy="updateBusy || undefined"
              @click="checkForUpdates"
            >
              <LgIcon :name="updateIcon" :size="15" />
              <span v-if="updateReady" class="console-action__dot" aria-hidden="true" />
            </button>
            <button
              v-if="framed"
              type="button"
              class="console-action"
              title="隐藏到托盘"
              aria-label="隐藏到托盘"
              @click="hideWindowToTray"
            >
              <LgIcon name="tray" :size="15" />
            </button>
          </div>
        </div>
      </header>

      <header class="console-head">
        <div class="console-head__meta">
          <span class="console-eyebrow">{{ pageMeta.eyebrow }}</span>
          <h1>{{ pageMeta.title }}</h1>
          <p v-if="pageMeta.subtitle">{{ pageMeta.subtitle }}</p>
        </div>
        <div v-if="route.name === 'overview' && fleet.total > 0" class="console-head__actions">
          <LgButton :loading="refreshing" @click="refreshFleet">
            <template #icon><LgIcon name="refresh" :size="14" /></template>
            刷新状态
          </LgButton>
          <LgButton type="primary" @click="openWizard">
            <template #icon><LgIcon name="plus" :size="15" /></template>
            添加服务器
          </LgButton>
        </div>
      </header>

      <main id="lg-main" class="console-body" tabindex="-1">
        <slot />
      </main>
    </div>
  </div>
</template>

<style scoped>
.console-app {
  position: relative;
  display: grid;
  grid-template-columns: 248px minmax(0, 1fr);
  min-height: 100vh;
  background-color: var(--lg-bg);
  background-image: var(--lg-app-bg-image), var(--lg-app-grid-image);
  background-size: auto, var(--lg-app-grid-size);
  color: var(--lg-text);
}

.console-skip {
  position: fixed;
  top: -100px;
  left: 16px;
  z-index: 90;
  padding: 8px 12px;
  border-radius: var(--lg-radius-sm);
  background: var(--lg-primary);
  color: var(--lg-on-primary);
  font-size: var(--lg-fs-sm);
  text-decoration: none;
}

.console-skip:focus {
  top: 12px;
}

.console-side {
  position: sticky;
  top: 0;
  z-index: 1;
  display: flex;
  flex-direction: column;
  gap: 24px;
  height: 100vh;
  padding: var(--lg-space-20) var(--lg-space-16);
  border-right: 1px solid var(--lg-border);
  background: color-mix(in srgb, var(--lg-bg-soft) 82%, transparent);
  backdrop-filter: blur(var(--lg-panel-blur));
}

.console-brand {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 2px 8px;
  color: inherit;
  text-decoration: none;
}

.console-brand__text {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.console-brand__text strong {
  font-size: var(--lg-fs-title);
  font-weight: 650;
  letter-spacing: 0.01em;
}

.console-nav {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.console-nav__item {
  position: relative;
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: var(--lg-nav-h);
  padding: 0 12px;
  border: 1px solid transparent;
  border-radius: var(--lg-radius-sm);
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-body);
  line-height: 1.2;
  text-decoration: none;
  transition:
    background-color var(--lg-dur-fast) var(--lg-ease),
    box-shadow var(--lg-dur-fast) var(--lg-ease),
    border-color var(--lg-dur-fast) var(--lg-ease),
    color var(--lg-dur-fast) var(--lg-ease);
}

.console-nav__item:hover {
  background: var(--lg-hover);
  color: var(--lg-text);
}

.console-nav__item .lg-icon {
  flex: 0 0 auto;
}

.console-nav__item.is-active {
  border-color: color-mix(in srgb, var(--lg-primary) 24%, transparent);
  background: var(--lg-primary-soft);
  color: var(--lg-primary);
  font-weight: 600;
}

.console-nav__item.is-active::before {
  content: '';
  position: absolute;
  top: 8px;
  bottom: 8px;
  left: 0;
  width: 2px;
  border-radius: 2px;
  background: var(--lg-primary);
}

.console-nav__badge {
  margin-left: auto;
  padding: 1px 6px;
  border-radius: var(--lg-radius-full);
  background: var(--lg-danger-soft);
  color: var(--lg-danger);
  font-size: var(--lg-fs-label);
  font-weight: 700;
}

.console-nav__badge.is-warning {
  background: var(--lg-warning-soft);
  color: var(--lg-warning);
}

.console-nav__badge.is-danger {
  background: var(--lg-danger);
  color: var(--lg-bg);
}

.console-side__foot {
  display: flex;
  flex-direction: column;
  gap: 10px;
  margin-top: auto;
}

.console-workspace {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 42px;
  padding: 9px 12px;
  border: var(--lg-border-width) solid var(--lg-border);
  border-radius: var(--lg-radius-md);
  background: var(--lg-surface);
  box-shadow: var(--lg-shadow-sm);
}

.console-workspace__label {
  overflow: hidden;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-sm);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.console-workspace__version {
  flex: 0 0 auto;
  margin-left: auto;
  color: var(--lg-text-muted);
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-label);
  white-space: nowrap;
}

.console-actions {
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  gap: 6px;
}

.console-action {
  position: relative;
  display: grid;
  flex: 0 0 auto;
  place-items: center;
  width: var(--lg-icon-btn);
  height: var(--lg-icon-btn);
  padding: 0;
  border: var(--lg-border-width) solid var(--lg-border);
  border-radius: var(--lg-radius-sm);
  background: var(--lg-surface);
  color: var(--lg-text-secondary);
  box-shadow: var(--lg-shadow-sm);
  cursor: pointer;
  transition:
    border-color var(--lg-dur-fast) var(--lg-ease),
    box-shadow var(--lg-dur-fast) var(--lg-ease),
    color var(--lg-dur-fast) var(--lg-ease),
    background-color var(--lg-dur-fast) var(--lg-ease);
}

.console-action:not(:disabled):hover {
  border-color: var(--lg-border-strong);
  background: var(--lg-surface);
  color: var(--lg-text);
  box-shadow: var(--lg-shadow-overlay);
}

.console-action:focus-visible {
  outline: 2px solid var(--lg-primary);
  outline-offset: 2px;
}

.console-action:disabled {
  opacity: 0.45;
  cursor: default;
}

.console-action__badge {
  position: absolute;
  top: -4px;
  right: -4px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 15px;
  height: 15px;
  padding: 0 3px;
  border: 1px solid var(--lg-surface);
  border-radius: var(--lg-radius-full);
  background: var(--lg-warning-soft);
  color: var(--lg-warning);
  font-family: var(--lg-font-mono);
  font-size: 10px;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
  line-height: 1;
}

.console-action__dot {
  position: absolute;
  top: 5px;
  right: 5px;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--lg-primary);
  box-shadow: 0 0 0 2px var(--lg-surface);
}

.console-action.is-busy .lg-icon {
  animation: console-action-spin 900ms linear infinite;
}

@keyframes console-action-spin {
  to {
    transform: rotate(360deg);
  }
}

@media (prefers-reduced-motion: reduce) {
  .console-action.is-busy .lg-icon {
    animation: none;
  }
}

.console-mode__dot {
  flex: 0 0 auto;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--lg-success);
  box-shadow: 0 0 0 4px var(--lg-success-soft);
}

.console-mode__dot.is-off {
  background: var(--lg-warning);
  box-shadow: 0 0 0 4px var(--lg-warning-soft);
}

.console-theme {
  display: flex;
  align-items: center;
  gap: 9px;
  width: 100%;
  padding: 9px 11px;
  border: 1px solid var(--lg-border);
  border-radius: var(--lg-radius-md);
  background: transparent;
  color: var(--lg-text-secondary);
  text-align: left;
  cursor: pointer;
}

.console-theme:hover {
  border-color: var(--lg-border-strong);
  background: var(--lg-hover);
}

.console-theme > span {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}

.console-theme small {
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
}

.console-theme strong {
  color: var(--lg-text);
  font-size: var(--lg-fs-sm);
  font-weight: 600;
}

.console-menu {
  display: none;
}

.console-scrim {
  position: fixed;
  inset: 0;
  z-index: 55;
  padding: 0;
  border: 0;
  background: color-mix(in srgb, #000 42%, transparent);
}

.console-main {
  position: relative;
  z-index: 1;
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.console-topbar {
  position: sticky;
  top: 0;
  z-index: 30;
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  justify-content: space-between;
  gap: var(--lg-space-12);
  height: 54px;
  padding: 0 var(--lg-page-pad-x);
  border-bottom: var(--lg-border-width) solid var(--lg-border);
  background: color-mix(in srgb, var(--lg-bg-soft) 78%, transparent);
  box-shadow: 0 1px 0 var(--lg-border), 0 8px 24px -22px var(--lg-shadow-color);
  backdrop-filter: blur(var(--lg-panel-blur));
}

.console-crumbs {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  white-space: nowrap;
}

.console-crumbs strong {
  overflow: hidden;
  color: var(--lg-text);
  font-weight: 600;
  text-overflow: ellipsis;
}

.console-topbar__right {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 0 0 auto;
}

.console-fullscreen {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  height: var(--lg-control-h-sm);
  padding: 0 12px;
  border: var(--lg-border-width) solid var(--lg-border);
  border-radius: var(--lg-radius-full);
  background: var(--lg-surface);
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-label);
  line-height: 1;
  white-space: nowrap;
  box-shadow: var(--lg-shadow-sm);
  cursor: pointer;
}

.console-fullscreen:hover {
  border-color: var(--lg-border-strong);
  color: var(--lg-text);
}

.console-attention {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  height: var(--lg-control-h-sm);
  padding: 0 10px;
  line-height: 1;
  border: var(--lg-border-width) solid color-mix(in srgb, var(--lg-warning) 28%, var(--lg-border));
  border-radius: var(--lg-radius-full);
  background: var(--lg-warning-soft);
  color: var(--lg-warning);
  font-size: var(--lg-fs-label);
  white-space: nowrap;
}

.console-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--lg-space-20);
  padding: 26px var(--lg-page-pad-x) 0;
  flex-wrap: wrap;
}

.console-eyebrow {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-bottom: var(--lg-space-8);
  color: var(--lg-primary);
  font-size: var(--lg-fs-label);
  font-weight: 600;
  letter-spacing: 0.13em;
  text-transform: uppercase;
}

.console-eyebrow::before {
  content: '';
  width: 18px;
  height: 1px;
  background: var(--lg-primary);
  opacity: 0.7;
}

.console-head__meta h1 {
  margin: 0;
  font-family: var(--lg-font-display, var(--lg-font-sans));
  font-size: var(--lg-fs-display);
  font-weight: 650;
  letter-spacing: -0.02em;
  line-height: 1.2;
}

.console-head__meta p {
  margin: var(--lg-space-6) 0 0;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-body);
}

.console-head__actions {
  display: flex;
  align-items: center;
  gap: var(--lg-space-10);
}

.console-head__actions :deep(.n-button) {
  min-width: 106px;
  font-weight: 600;
}

.console-demo-tag {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 4px 8px;
  border: var(--lg-border-width) solid var(--lg-border);
  border-radius: var(--lg-radius-full);
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  white-space: nowrap;
}

.console-body {
  flex: 1;
  width: 100%;
  max-width: 1560px;
  margin: 0 auto;
  padding: var(--lg-page-pad-top) var(--lg-page-pad-x) var(--lg-page-pad-bottom);
  outline: none;
}

@media (max-width: 640px) {
  .console-attention {
    display: none;
  }

  .console-head {
    padding-top: 18px;
  }

  .console-topbar {
    padding: 0 14px;
  }
}

@media (max-width: 980px) {
  .console-app {
    grid-template-columns: minmax(0, 1fr);
  }

  .console-side {
    position: fixed;
    top: 0;
    left: 0;
    z-index: 60;
    width: min(280px, 82vw);
    height: 100dvh;
    padding: 18px 14px;
    transform: translateX(-100%);
    border-right: var(--lg-border-width) solid var(--lg-border);
    background: var(--lg-bg-soft);
    transition: transform var(--lg-dur-base) var(--lg-ease);
  }

  .console-side.is-open {
    transform: none;
    box-shadow: var(--lg-shadow-lg);
  }

  .console-menu {
    display: grid;
    flex: 0 0 auto;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: var(--lg-border-width) solid var(--lg-border);
    border-radius: var(--lg-radius-sm);
    background: var(--lg-surface);
    color: var(--lg-text-secondary);
    cursor: pointer;
  }

  .console-menu:hover {
    border-color: var(--lg-border-strong);
    color: var(--lg-text);
  }

  .console-side__foot {
    flex-direction: column;
    align-items: stretch;
    margin-top: auto;
  }

  .console-topbar {
    padding: 0 14px;
  }

  .console-theme {
    width: 100%;
    white-space: nowrap;
  }

  .console-head {
    padding-top: 18px;
  }
}

@media (max-width: 620px) {
  .console-head {
    align-items: flex-start;
    flex-direction: column;
    gap: 10px;
  }

  .console-head__actions {
    width: 100%;
    justify-content: space-between;
  }

  .console-side__foot {
    align-items: stretch;
    flex-direction: column;
  }

  .console-theme {
    width: 100%;
  }

  .console-body {
    padding-bottom: var(--lg-space-32);
  }
}
</style>
