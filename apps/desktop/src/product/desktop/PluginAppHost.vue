<script setup lang="ts">
import { computed, inject, onBeforeUnmount, onMounted, ref, watch, type Ref } from 'vue';
import { usePreferredDark } from '@vueuse/core';
import { LgButton } from '@lightguard/lightui';
import { state } from '../store';
import { confirmState, toasts } from '../ui';
import { isTauriRuntime, listenEvent } from '../ssh/tauri';
import type { Server } from '../types';
import { pluginApi } from '../plugins/api';
import { pluginContextOf, pluginThemeOf } from '../plugins/store';
import type { DesktopWindowState } from './useDesktopWindows';

const props = defineProps<{
  pluginId: string;
  server: Server;
  win: DesktopWindowState;
}>();

const root = ref<HTMLElement | null>(null);
const status = ref<'opening' | 'ready' | 'error'>('opening');
const errorMessage = ref('');
const desktopRuntime = isTauriRuntime();
const prefersDark = usePreferredDark();
const desktopTheme = computed(() => state.themes.desktop);

const windows = inject<Ref<DesktopWindowState[]>>('lg:desktop-windows', ref([]));
const overlayKey = inject<Ref<string>>('lg:desktop-overlay-key', ref(''));
const focusWindow = inject<(key: string) => void>('lg:focus-window', () => undefined);

const safeServerId = props.server.id.replace(/[^a-zA-Z0-9_-]/g, '').slice(0, 40) || 'server';
const instanceId = `plugin-${props.pluginId}-${safeServerId}`;

let opened = false;
let opening = false;
let disposed = false;
let raf = 0;
const cleanups: Array<() => void> = [];
let observer: MutationObserver | null = null;

interface Layout {
  x: number;
  y: number;
  w: number;
  h: number;
  masks: number[][];
  visible: boolean;
}

function visibleRect(element: Element): DOMRect | null {
  const rect = element.getBoundingClientRect();
  if (rect.width < 1 || rect.height < 1) return null;
  const style = window.getComputedStyle(element);
  if (style.display === 'none' || style.visibility === 'hidden' || style.opacity === '0') return null;
  return rect;
}

function collectMasks(rect: DOMRect, ownRoot: HTMLElement): number[][] {
  const masks: number[][] = [];
  const bounds = { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom };
  const push = (other: DOMRect) => {
    const left = Math.max(bounds.left, other.left);
    const top = Math.max(bounds.top, other.top);
    const right = Math.min(bounds.right, other.right);
    const bottom = Math.min(bounds.bottom, other.bottom);
    if (right - left >= 1 && bottom - top >= 1) {
      masks.push([left, top, right - left, bottom - top]);
    }
  };
  const ownWindow = ownRoot.closest('[data-lg-win]') as HTMLElement | null;
  const ownZ = Number(ownWindow?.dataset.lgWinZ ?? 0);
  for (const element of Array.from(document.querySelectorAll<HTMLElement>('[data-lg-win]'))) {
    if (element === ownWindow) continue;
    const z = Number(element.dataset.lgWinZ ?? 0);
    if (!Number.isFinite(z) || z <= ownZ) continue;
    const other = visibleRect(element);
    if (other) push(other);
  }
  for (const element of Array.from(document.querySelectorAll<HTMLElement>('[data-lg-occluder]'))) {
    if (ownRoot.contains(element)) continue;
    const other = visibleRect(element);
    if (other) push(other);
  }
  return masks;
}

function buildLayout(): Layout | null {
  const element = root.value;
  if (!element) return null;
  const rect = element.getBoundingClientRect();
  if (rect.width < 1 || rect.height < 1) {
    return { x: 0, y: 0, w: 0, h: 0, masks: [], visible: false };
  }
  // 非最大化时给窗口边缘的缩放把手让出 6px，避免被原生子窗口覆盖。
  const edge = props.win.maximized ? 0 : 6;
  const x = rect.left + edge;
  const y = rect.top;
  const w = Math.max(0, rect.width - edge * 2);
  const h = Math.max(0, rect.height - edge);
  if (w < 1 || h < 1) {
    return { x: 0, y: 0, w: 0, h: 0, masks: [], visible: false };
  }
  const surface = new DOMRect(x, y, w, h);
  return {
    x,
    y,
    w,
    h,
    masks: collectMasks(surface, element),
    visible: !props.win.minimized,
  };
}

async function syncNow() {
  if (!desktopRuntime || !opened || disposed) return;
  const layout = buildLayout();
  if (!layout) return;
  try {
    await pluginApi.windowSync({ instanceId, ...layout });
  } catch {
    /* transient sync errors are retried on the next layout change */
  }
}

function scheduleSync() {
  if (raf) return;
  raf = window.requestAnimationFrame(() => {
    raf = 0;
    void syncNow();
  });
}

function involvesOccluder(node: Node | null): boolean {
  let element: Element | null =
    node instanceof Element ? node : node ? node.parentElement : null;
  if (!element) return false;
  if (element.closest('[data-lg-occluder]')) return true;
  return Boolean(element.querySelector?.('[data-lg-occluder]'));
}

async function openNow() {
  if (!desktopRuntime || opening || disposed) return;
  const layout = buildLayout();
  if (!layout) return;
  opening = true;
  status.value = 'opening';
  errorMessage.value = '';
  try {
    await pluginApi.windowOpen({
      instanceId,
      pluginId: props.pluginId,
      serverId: props.server.id,
      x: layout.x,
      y: layout.y,
      w: layout.w,
      h: layout.h,
      masks: layout.masks,
      visible: layout.visible,
      theme: pluginThemeOf(desktopTheme.value, prefersDark.value),
      context: pluginContextOf(props.server),
    });
    opening = false;
    if (disposed) {
      void pluginApi.windowClose(instanceId).catch(() => undefined);
      return;
    }
    opened = true;
    status.value = 'ready';
    scheduleSync();
  } catch (error) {
    opening = false;
    opened = false;
    status.value = 'error';
    errorMessage.value = error instanceof Error ? error.message : String(error);
  }
}

onMounted(() => {
  if (!desktopRuntime) {
    status.value = 'error';
    errorMessage.value = '插件应用仅在桌面端运行。';
    return;
  }
  cleanups.push(
    listenEvent<{ instanceId: string }>('plugin://focus', (payload) => {
      if (payload?.instanceId === instanceId) focusWindow(props.pluginId);
    }),
  );
  cleanups.push(
    listenEvent<{ instanceId: string; reason?: string }>('plugin://closed', (payload) => {
      if (payload?.instanceId !== instanceId || disposed) return;
      if (!opened) return;
      opened = false;
      status.value = 'error';
      errorMessage.value =
        payload.reason === 'closed'
          ? '插件已被禁用、卸载或重装。'
          : '插件进程意外退出，可以从软件商店重装或重新打开。';
    }),
  );

  if (root.value) {
    const resizeObserver = new ResizeObserver(() => scheduleSync());
    resizeObserver.observe(root.value);
    cleanups.push(() => resizeObserver.disconnect());
  }
  window.addEventListener('resize', scheduleSync);
  cleanups.push(() => window.removeEventListener('resize', scheduleSync));

  if (typeof MutationObserver !== 'undefined') {
    observer = new MutationObserver((mutations) => {
      let relevant = false;
      for (const mutation of mutations) {
        if (involvesOccluder(mutation.target)) {
          relevant = true;
          break;
        }
        for (const node of Array.from(mutation.addedNodes)) {
          if (involvesOccluder(node)) {
            relevant = true;
            break;
          }
        }
        if (relevant) break;
      }
      if (relevant) scheduleSync();
    });
    observer.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ['class', 'style', 'hidden'],
    });
    cleanups.push(() => observer?.disconnect());
  }

  watch(
    () => [
      props.win.x,
      props.win.y,
      props.win.w,
      props.win.h,
      props.win.z,
      props.win.minimized,
      props.win.maximized,
    ],
    scheduleSync,
  );
  watch(
    () =>
      windows.value
        .map((win) => `${win.app}:${win.x}:${win.y}:${win.w}:${win.h}:${win.z}:${win.minimized ? 1 : 0}:${win.maximized ? 1 : 0}`)
        .join('|'),
    scheduleSync,
  );
  watch(() => overlayKey.value, scheduleSync);
  watch(() => toasts.length, scheduleSync);
  watch(confirmState, scheduleSync);

  watch(
    () => JSON.stringify(pluginContextOf(props.server)),
    () => {
      if (!opened) return;
      void pluginApi
        .windowContext(instanceId, pluginContextOf(props.server))
        .catch(() => undefined);
    },
  );
  watch(
    () => JSON.stringify(pluginThemeOf(desktopTheme.value, prefersDark.value)),
    () => {
      if (!opened) return;
      void pluginApi
        .windowTheme(instanceId, pluginThemeOf(desktopTheme.value, prefersDark.value))
        .catch(() => undefined);
    },
  );

  void openNow();
});

onBeforeUnmount(() => {
  disposed = true;
  if (raf) {
    window.cancelAnimationFrame(raf);
    raf = 0;
  }
  for (const cleanup of cleanups) cleanup();
  cleanups.length = 0;
  observer = null;
  if (desktopRuntime && (opened || opening)) {
    opened = false;
    void pluginApi.windowClose(instanceId).catch(() => undefined);
  }
});
</script>

<template>
  <div ref="root" class="plugin-host">
    <div v-if="status !== 'ready'" class="plugin-host__state">
      <template v-if="status === 'error'">
        <strong>插件未能启动</strong>
        <span>{{ errorMessage || '请重试或从软件商店重新安装。' }}</span>
        <LgButton v-if="desktopRuntime" size="small" @click="openNow">重新打开</LgButton>
      </template>
      <span v-else>正在打开插件…</span>
    </div>
  </div>
</template>

<style scoped>
.plugin-host {
  position: relative;
  display: flex;
  flex: 1;
  width: 100%;
  height: 100%;
  min-height: 0;
  background: var(--lg-bg);
}

.plugin-host__state {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--lg-space-10);
  padding: var(--lg-space-24);
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  text-align: center;
}

.plugin-host__state strong {
  color: var(--lg-text);
  font-size: var(--lg-fs-body);
  font-weight: 600;
}
</style>
