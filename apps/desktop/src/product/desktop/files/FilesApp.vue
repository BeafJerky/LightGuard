<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, provide, ref, watch } from 'vue';
import type { Server } from '../../types';
import FileTabBar from './FileTabBar.vue';
import FilesView from './FilesView.vue';
import TransferApp from '../../transfers/TransferApp.vue';
import { transferStore } from '../../transfers/store';
import { useFileTabs, type FileTab } from './useFileTabs';
import './files.css';

const props = defineProps<{ server: Server }>();
const emit = defineEmits<{ 'close-window': [] }>();

const tabs = useFileTabs(props.server);
const rootRef = ref<HTMLElement | null>(null);
const view = ref<'files' | 'transfers'>('files');
const activeTransfers = computed(() => transferStore.active.value.length);

provide('lg:open-app', (key: string) => {
  if (key === 'transfers') view.value = 'transfers';
});
const barTarget = ref<HTMLElement | null>(null);

function tabTitle(tab: FileTab): string {
  const path = tab.files.currentPath.value;
  if (!path) return '加载中';
  if (path === tab.files.homePath.value) return '主目录';
  if (path === '/') return '根目录';
  return path.split('/').filter(Boolean).pop() || path;
}

const tabViews = computed(() =>
  tabs.tabs.value.map((tab) => ({
    key: tab.key,
    title: tabTitle(tab),
    path: tab.files.currentPath.value || '主目录',
  })),
);

function onCreate() {
  tabs.createTab(tabs.active.value?.files.currentPath.value || undefined);
}

function focusActiveView() {
  void nextTick(() => {
    const view = rootRef.value?.querySelector<HTMLElement>(
      '.lgfiles-view.is-active .lgfiles-list__viewport',
    );
    if (view) view.focus();
    else rootRef.value?.closest<HTMLElement>('.lgdesk-win')?.focus();
  });
}

function onCloseTab(key: string) {
  const wasActive = key === tabs.activeKey.value;
  tabs.closeTab(key);
  if (wasActive) focusActiveView();
}

function onActivateTab(key: string) {
  tabs.activate(key);
  focusActiveView();
}

function onGlobalKey(event: KeyboardEvent) {
  if (event.defaultPrevented) return;
  const win = rootRef.value?.closest('.lgdesk-win');
  if (win && event.target instanceof Node && !win.contains(event.target)) return;
  if (event.ctrlKey && !event.shiftKey && !event.altKey && event.key.toLowerCase() === 't') {
    event.preventDefault();
    onCreate();
  } else if (event.ctrlKey && !event.shiftKey && !event.altKey && event.key.toLowerCase() === 'w') {
    event.preventDefault();
    if (tabs.active.value) onCloseTab(tabs.active.value.key);
  } else if (event.ctrlKey && event.key === 'Tab') {
    event.preventDefault();
    tabs.cycle(event.shiftKey ? -1 : 1);
    focusActiveView();
  } else if (event.ctrlKey && !event.shiftKey && /^[1-8]$/.test(event.key)) {
    const tab = tabs.tabs.value[Number(event.key) - 1];
    if (tab) {
      event.preventDefault();
      onActivateTab(tab.key);
    }
  }
}

watch(
  () => tabs.closed.value,
  (closed) => {
    if (closed) emit('close-window');
  },
);

onMounted(() => {
  const win = rootRef.value?.closest('.lgdesk-win');
  barTarget.value = (win?.querySelector('.lgdesk-win__bar') as HTMLElement | null) ?? null;
  window.addEventListener('keydown', onGlobalKey);
});

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onGlobalKey);
});
</script>

<template>
  <div ref="rootRef" class="lgfiles">
    <nav class="files-view-switch" aria-label="文件视图">
      <button
        type="button"
        :class="{ 'is-active': view === 'files' }"
        :aria-pressed="view === 'files'"
        @click="view = 'files'"
      >
        <LgIcon name="folder" :size="13" />
        文件
      </button>
      <button
        type="button"
        :class="{ 'is-active': view === 'transfers' }"
        :aria-pressed="view === 'transfers'"
        @click="view = 'transfers'"
      >
        <LgIcon name="download" :size="13" />
        传输
        <span v-if="activeTransfers" class="files-view-switch__badge">{{ activeTransfers }}</span>
      </button>
    </nav>
    <template v-if="view === 'files'">
    <Teleport v-if="barTarget" :to="barTarget">
      <FileTabBar
        :tabs="tabViews"
        :active-key="tabs.activeKey.value"
        :server-label="`文件 · ${server.ip}`"
        @activate="onActivateTab"
        @close="onCloseTab"
        @create="onCreate"
      />
    </Teleport>
    <FileTabBar
      v-else
      class="is-inline"
      :tabs="tabViews"
      :active-key="tabs.activeKey.value"
      :server-label="`文件 · ${server.ip}`"
      @activate="onActivateTab"
      @close="onCloseTab"
      @create="onCreate"
    />

    <div v-if="!tabs.tabs.value.length" class="lgfiles-blank">
      <strong>没有打开的标签</strong>
    </div>

    <FilesView
      v-for="tab in tabs.tabs.value"
      v-show="tab.key === tabs.activeKey.value"
      :key="tab.key"
      :tab="tab"
      :server="server"
      :active="tab.key === tabs.activeKey.value"
      @open-tab="tabs.createTab"
    />
    </template>
    <div v-else class="files-transfer-view">
      <TransferApp />
    </div>
  </div>
</template>

<style scoped>
.files-view-switch {
  display: flex;
  flex: 0 0 auto;
  gap: 4px;
  padding: 6px 10px;
  border-bottom: var(--lg-border-width, 1px) solid var(--lg-border);
  background: var(--lg-surface-2);
}

.files-view-switch button {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: var(--lg-control-h-sm, 28px);
  padding: 0 11px;
  border: var(--lg-border-width, 1px) solid transparent;
  border-radius: var(--lg-radius-sm);
  background: transparent;
  color: var(--lg-text-muted);
  font: inherit;
  font-size: var(--lg-fs-sm);
  cursor: pointer;
}

.files-view-switch button:hover {
  color: var(--lg-text);
}

.files-view-switch button.is-active {
  border-color: var(--lg-border);
  background: var(--lg-surface);
  color: var(--lg-text);
  font-weight: 600;
}

.files-view-switch button:focus-visible {
  outline: 2px solid var(--lg-focus);
  outline-offset: 1px;
}

.files-view-switch__badge {
  display: inline-grid;
  place-items: center;
  min-width: 18px;
  height: 18px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--lg-primary-soft);
  color: var(--lg-primary);
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-label);
  font-weight: 600;
}

.files-transfer-view {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
}
</style>
