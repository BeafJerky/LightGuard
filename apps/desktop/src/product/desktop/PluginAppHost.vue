<script setup lang="ts">
import { computed, inject, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { usePreferredDark } from '@vueuse/core';
import { LgButton } from '@lightguard/lightui';
import { state } from '../store';
import { isTauriRuntime, listenEvent } from '../ssh/tauri';
import type { Server } from '../types';
import { pluginApi } from '../plugins/api';
import { pluginContextOf, pluginThemeOf } from '../plugins/store';

const props = defineProps<{
  pluginId: string;
  server: Server;
}>();

const frame = ref<HTMLIFrameElement | null>(null);
const status = ref<'opening' | 'ready' | 'error'>('opening');
const errorMessage = ref('');
const frameUrl = ref('');
const desktopRuntime = isTauriRuntime();
const prefersDark = usePreferredDark();
const desktopTheme = computed(() => state.themes.desktop);
const focusWindow = inject<(key: string) => void>('lg:focus-window', () => undefined);

const safeServerId = props.server.id.replace(/[^a-zA-Z0-9_-]/g, '').slice(0, 40) || 'server';
const instanceId = `plugin-${props.pluginId}-${safeServerId}`;

let opened = false;
let opening = false;
let disposed = false;
let ready = false;
let readyTimer: number | undefined;
const cleanups: Array<() => void> = [];

function postToFrame(message: Record<string, unknown>) {
  const target = frame.value?.contentWindow;
  if (!target) return;
  try {
    target.postMessage(message, '*');
  } catch {
    /* iframe may be navigating */
  }
}

function clearReadyTimer() {
  if (readyTimer !== undefined) {
    window.clearTimeout(readyTimer);
    readyTimer = undefined;
  }
}

function onFrameReady() {
  clearReadyTimer();
  ready = true;
  status.value = 'ready';
  const theme = pluginThemeOf(desktopTheme.value, prefersDark.value);
  postToFrame({
    lg: 'init',
    context: pluginContextOf(props.server),
    themeVars: theme.vars,
    themeMode: theme.mode,
  });
}

async function handleRequest(id: number, method: string, params: Record<string, unknown>) {
  try {
    const result = await pluginApi.call(instanceId, method, params);
    postToFrame({ lg: 'response', id, ok: true, result: result ?? null });
  } catch (error) {
    postToFrame({
      lg: 'response',
      id,
      ok: false,
      error: error instanceof Error ? error.message : String(error),
    });
  }
}

function onWindowMessage(event: MessageEvent) {
  const target = frame.value?.contentWindow;
  if (!target || event.source !== target) return;
  const data = event.data as Record<string, unknown> | null;
  if (!data || typeof data !== 'object' || typeof data.lg !== 'string') return;
  if (data.lg === 'ready') {
    onFrameReady();
    return;
  }
  if (data.lg === 'focus') {
    focusWindow(props.pluginId);
    return;
  }
  if (data.lg === 'request') {
    const id = Number(data.id);
    const method = typeof data.method === 'string' ? data.method : '';
    const params =
      data.params && typeof data.params === 'object'
        ? (data.params as Record<string, unknown>)
        : {};
    if (!Number.isFinite(id) || !method) return;
    void handleRequest(id, method, params);
  }
}

async function openNow() {
  if (!desktopRuntime || opening || disposed) return;
  opening = true;
  status.value = 'opening';
  errorMessage.value = '';
  ready = false;
  clearReadyTimer();
  try {
    if (opened || frameUrl.value) {
      opened = false;
      frameUrl.value = '';
      await pluginApi.windowClose(instanceId).catch(() => undefined);
    }
    const result = await pluginApi.windowOpen({
      instanceId,
      pluginId: props.pluginId,
      serverId: props.server.id,
      context: pluginContextOf(props.server),
    });
    opening = false;
    if (disposed) {
      void pluginApi.windowClose(instanceId).catch(() => undefined);
      return;
    }
    opened = true;
    frameUrl.value = result.url;
    readyTimer = window.setTimeout(() => {
      if (!ready && opened && !disposed) {
        status.value = 'error';
        errorMessage.value = '插件界面加载超时，请重试或从软件商店重新安装。';
      }
    }, 10000);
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
  window.addEventListener('message', onWindowMessage);
  cleanups.push(() => window.removeEventListener('message', onWindowMessage));
  cleanups.push(
    listenEvent<{ instanceId: string; reason?: string }>('plugin://closed', (payload) => {
      if (payload?.instanceId !== instanceId || disposed) return;
      if (!opened) return;
      opened = false;
      ready = false;
      frameUrl.value = '';
      clearReadyTimer();
      status.value = 'error';
      errorMessage.value =
        payload.reason === 'closed'
          ? '插件已被禁用、卸载或重装。'
          : '插件进程意外退出，可以从软件商店重装或重新打开。';
    }),
  );
  watch(
    () => JSON.stringify(pluginContextOf(props.server)),
    () => {
      if (!opened) return;
      const context = pluginContextOf(props.server);
      void pluginApi.windowContext(instanceId, context).catch(() => undefined);
      if (ready) postToFrame({ lg: 'context', context });
    },
  );
  watch(
    () => JSON.stringify(pluginThemeOf(desktopTheme.value, prefersDark.value)),
    () => {
      if (!ready) return;
      const theme = pluginThemeOf(desktopTheme.value, prefersDark.value);
      postToFrame({ lg: 'theme', vars: theme.vars, mode: theme.mode });
    },
  );
  void openNow();
});

onBeforeUnmount(() => {
  disposed = true;
  clearReadyTimer();
  for (const cleanup of cleanups) cleanup();
  cleanups.length = 0;
  if (desktopRuntime && (opened || opening)) {
    opened = false;
    void pluginApi.windowClose(instanceId).catch(() => undefined);
  }
});
</script>

<template>
  <div class="plugin-host">
    <iframe
      v-if="frameUrl"
      ref="frame"
      class="plugin-host__frame"
      :src="frameUrl"
      :title="pluginId"
      sandbox="allow-scripts"
      referrerpolicy="no-referrer"
    />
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

.plugin-host__frame {
  display: block;
  flex: 1;
  width: 100%;
  height: 100%;
  border: 0;
  background: transparent;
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
  background: var(--lg-bg);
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
