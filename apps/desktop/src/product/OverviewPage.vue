<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { LgButton, LgEmpty, LgIcon, LgInput, LgSelect } from '@lightguard/lightui';
import CredentialsDialog from './CredentialsDialog.vue';
import ServerCard from './ServerCard.vue';
import ServerEditDialog from './ServerEditDialog.vue';
import { openServerDesktop } from './router';
import { removeServer, retryServer, state, updateSettings } from './store';
import { moveOverviewId, sortOverviewServers } from './overviewSort';
import { confirm, openWizard, toast } from './ui';
import type { OverviewSort, Server } from './types';

type FilterStatus = 'all' | 'online' | 'attention' | 'offline';

const query = ref('');
const filter = ref<FilterStatus>('all');
const group = ref('all');
const sort = ref<OverviewSort>(state.settings.overviewSort);
const credentialsFor = ref<Server | null>(null);
const editing = ref<Server | null>(null);
const retrying = ref<string[]>([]);
const dragId = ref('');
const dragOverId = ref('');

const groupOf = (server: Server) => server.group || '未分组';

const groupOptions = computed(() => {
  const counts = new Map<string, number>();
  for (const server of state.servers) {
    const name = groupOf(server);
    counts.set(name, (counts.get(name) ?? 0) + 1);
  }
  const names = [...counts.keys()].sort((a, b) => {
    if (a === '未分组') return 1;
    if (b === '未分组') return -1;
    return a.localeCompare(b, 'zh-Hans-CN');
  });
  return [
    { label: `全部分组 (${state.servers.length})`, value: 'all' },
    ...names.map((name) => ({ label: `${name} (${counts.get(name)})`, value: name })),
  ];
});

watch(
  () => state.servers.map(groupOf).join('\u0000'),
  () => {
    if (group.value !== 'all' && !state.servers.some((server) => groupOf(server) === group.value)) {
      group.value = 'all';
    }
  },
);

const counts = computed(() => ({
  all: state.servers.length,
  online: state.servers.filter((server) => server.status === 'online').length,
  attention: state.servers.filter(
    (server) => server.status === 'warning' || server.status === 'error',
  ).length,
  offline: state.servers.filter((server) => server.status === 'offline').length,
}));

const filters: Array<{ key: FilterStatus; label: string }> = [
  { key: 'all', label: '全部' },
  { key: 'online', label: '在线' },
  { key: 'attention', label: '需关注' },
  { key: 'offline', label: '离线' },
];

const sortOptions: Array<{ label: string; value: OverviewSort }> = [
  { label: '自动排序', value: 'auto' },
  { label: '手动排序', value: 'manual' },
  { label: '名称', value: 'name' },
  { label: 'CPU 降序', value: 'cpu' },
  { label: '延迟升序', value: 'latency' },
];

watch(
  () => state.settings.overviewSort,
  (value) => {
    sort.value = value;
  },
);

function onSortChange(value: OverviewSort) {
  if (value === sort.value) return;
  if (value === 'manual') {
    const hasOrder = state.settings.overviewOrder.some((id) =>
      state.servers.some((server) => server.id === id),
    );
    if (!hasOrder) {
      const ordered = sortOverviewServers(
        state.servers,
        sort.value,
        state.settings.overviewOrder,
      ).map((server) => server.id);
      updateSettings({ overviewSort: 'manual', overviewOrder: ordered });
      sort.value = 'manual';
      return;
    }
  }
  updateSettings({ overviewSort: value });
  sort.value = value;
}

const visible = computed(() => {
  const keyword = query.value.trim().toLowerCase();
  const list = state.servers.filter((server) => {
    if (group.value !== 'all' && groupOf(server) !== group.value) return false;
    if (filter.value === 'online' && server.status !== 'online') return false;
    if (filter.value === 'attention' && server.status !== 'warning' && server.status !== 'error') {
      return false;
    }
    if (filter.value === 'offline' && server.status !== 'offline') return false;
    if (!keyword) return true;
    return [server.name, server.ip, server.role, server.group, ...server.tags]
      .join(' ')
      .toLowerCase()
      .includes(keyword);
  });
  return sortOverviewServers(list, sort.value, state.settings.overviewOrder);
});

const hasFilters = computed(
  () => Boolean(query.value.trim()) || filter.value !== 'all' || group.value !== 'all',
);

function resetFilters() {
  query.value = '';
  filter.value = 'all';
  group.value = 'all';
}

const allServerIds = computed(() => state.servers.map((server) => server.id));

function onDragStart(event: DragEvent, server: Server) {
  if (sort.value !== 'manual') {
    event.preventDefault();
    return;
  }
  dragId.value = server.id;
  dragOverId.value = '';
  if (event.dataTransfer) {
    event.dataTransfer.effectAllowed = 'move';
    event.dataTransfer.setData('text/plain', server.id);
  }
}

function onDragOver(event: DragEvent, server: Server) {
  if (sort.value !== 'manual' || !dragId.value || dragId.value === server.id) return;
  event.preventDefault();
  if (event.dataTransfer) event.dataTransfer.dropEffect = 'move';
  dragOverId.value = server.id;
}

function onDragLeave(server: Server) {
  if (dragOverId.value === server.id) dragOverId.value = '';
}

function onDrop(event: DragEvent, server: Server) {
  if (sort.value !== 'manual') return;
  event.preventDefault();
  const source = dragId.value || event.dataTransfer?.getData('text/plain') || '';
  const rect = (event.currentTarget as HTMLElement | null)?.getBoundingClientRect();
  const after = rect ? event.clientY > rect.top + rect.height / 2 : false;
  const next = moveOverviewId(
    state.settings.overviewOrder,
    allServerIds.value,
    source,
    server.id,
    after,
  );
  dragId.value = '';
  dragOverId.value = '';
  if (next.join('\u0000') !== state.settings.overviewOrder.join('\u0000')) {
    updateSettings({ overviewOrder: next });
  }
}

function onDragEnd() {
  dragId.value = '';
  dragOverId.value = '';
}

function onOpen(server: Server) {
  if (server.status === 'online' || server.status === 'warning') {
    openServerDesktop(server.id);
    return;
  }
  toast({
    title: '无法进入桌面',
    message: '连接恢复后可打开服务器桌面。',
    tone: 'warning',
  });
}

async function onRetry(server: Server) {
  if (retrying.value.includes(server.id)) return;
  retrying.value.push(server.id);
  const updated = await retryServer(server.id);
  retrying.value = retrying.value.filter((id) => id !== server.id);
  if (!updated) return;
  if (updated.status === 'online' || updated.status === 'warning') {
    toast({ title: '重新连接成功', message: `${updated.name} 已恢复实时数据`, tone: 'success' });
  } else {
    toast({
      title: '连接仍然失败',
      message: updated.error?.message ?? '请检查网络与凭据后重试。',
      tone: 'error',
    });
  }
}

function onCredentials(server: Server) {
  credentialsFor.value = server;
}

function onEdit(server: Server) {
  editing.value = server;
}

function onServerSaved(server: Server) {
  editing.value = null;
  toast({ title: '服务器已更新', message: `${server.name} 的配置已保存`, tone: 'success' });
}

function onEditCredentials(server: Server) {
  editing.value = null;
  credentialsFor.value = server;
}

function saveCredentials() {
  const server = credentialsFor.value;
  if (!server) return;
  credentialsFor.value = null;
  toast({ title: '凭据已更新', message: `${server.name} 已重新连接`, tone: 'success' });
}

async function onRemove(server: Server) {
  const ok = await confirm({
    title: '移除服务器',
    message: `将从工作区移除 ${server.name}（${server.ip}:${server.port}）。历史连接记录会保留。`,
    confirmLabel: '移除',
    tone: 'danger',
  });
  if (!ok) return;
  await removeServer(server.id);
  if (credentialsFor.value?.id === server.id) credentialsFor.value = null;
  toast({ title: '已移除服务器', message: server.name, tone: 'success' });
}
</script>

<template>
  <div class="overview">
    <section class="overview-toolbar" aria-label="服务器筛选">
      <div class="overview-search">
        <LgInput v-model:value="query" placeholder="搜索名称、地址、角色或标签" clearable>
          <template #prefix><LgIcon name="search" :size="14" /></template>
        </LgInput>
      </div>

      <div class="overview-segment" role="tablist" aria-label="按状态筛选">
        <button
          v-for="item in filters"
          :key="item.key"
          type="button"
          role="tab"
          :aria-selected="filter === item.key"
          :class="{ 'is-active': filter === item.key }"
          @click="filter = item.key"
        >
          {{ item.label }}
          <span>{{ counts[item.key] }}</span>
        </button>
      </div>

      <div class="overview-toolbar__right">
        <span v-if="sort === 'manual'" class="overview-manual-hint">
          <LgIcon name="menu" :size="12" />
          拖拽卡片调整顺序
        </span>
        <LgSelect
          v-model:value="group"
          :options="groupOptions"
          class="overview-group"
          aria-label="按分组筛选"
        />
        <LgSelect
          :value="sort"
          :options="sortOptions"
          class="overview-sort"
          aria-label="排序方式"
          @update:value="onSortChange"
        />
      </div>
    </section>

    <div v-if="state.servers.length === 0" class="overview-empty">
      <LgEmpty description="还没有服务器">
        <LgButton type="primary" @click="openWizard">
          <template #icon><LgIcon name="plus" :size="15" /></template>
          添加服务器
        </LgButton>
      </LgEmpty>
    </div>

    <div v-else-if="visible.length === 0" class="overview-empty">
      <LgEmpty description="没有匹配的服务器">
        <LgButton v-if="hasFilters" @click="resetFilters">清除筛选</LgButton>
        <LgButton v-else type="primary" @click="openWizard">添加服务器</LgButton>
      </LgEmpty>
    </div>

    <section
      v-else
      class="overview-grid"
      :class="{ 'is-manual': sort === 'manual' }"
      aria-label="服务器列表"
    >
      <div
        v-for="server in visible"
        :key="server.id"
        class="overview-card"
        :class="{ 'is-dragging': dragId === server.id, 'is-dragover': dragOverId === server.id }"
        :draggable="sort === 'manual'"
        :title="sort === 'manual' ? `拖动调整 ${server.name} 的顺序` : undefined"
        @dragstart="onDragStart($event, server)"
        @dragover="onDragOver($event, server)"
        @dragleave="onDragLeave(server)"
        @drop="onDrop($event, server)"
        @dragend="onDragEnd"
      >
        <ServerCard
          :server="server"
          @open="onOpen"
          @edit="onEdit"
          @retry="onRetry"
          @credentials="onCredentials"
          @remove="onRemove"
        />
      </div>
    </section>

    <CredentialsDialog
      :server="credentialsFor"
      @close="credentialsFor = null"
      @saved="saveCredentials"
    />

    <ServerEditDialog
      :server="editing"
      @close="editing = null"
      @saved="onServerSaved"
      @credentials="onEditCredentials"
    />
  </div>
</template>

<style scoped>
.overview {
  display: flex;
  flex-direction: column;
  gap: var(--lg-section-gap);
}

.overview-toolbar {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 14px;
  border: 1px solid var(--lg-border);
  border-radius: var(--lg-radius-lg);
  background: var(--lg-surface);
  box-shadow: var(--lg-shadow-card, var(--lg-shadow-sm));
}

.overview-search {
  flex: 1 1 280px;
  max-width: 420px;
  min-width: 0;
}

.overview-segment {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  height: var(--lg-control-h);
  padding: 2px;
  border: 1px solid var(--lg-border);
  border-radius: var(--lg-radius-md);
  background: var(--lg-bg-soft);
  box-shadow: inset 0 1px 2px color-mix(in srgb, var(--lg-text) 5%, transparent);
}

.overview-segment button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  height: 100%;
  padding: 0 12px;
  border: 1px solid transparent;
  border-radius: var(--lg-radius-sm);
  background: transparent;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  line-height: 1;
  cursor: pointer;
  white-space: nowrap;
}

.overview-segment button span {
  color: var(--lg-text-muted);
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-label);
}

.overview-segment button:hover {
  color: var(--lg-text);
}

.overview-segment button.is-active {
  border-color: var(--lg-border);
  background: var(--lg-surface);
  color: var(--lg-text);
  font-weight: 600;
  box-shadow: var(--lg-shadow-sm), 0 2px 8px -4px var(--lg-shadow-color);
}

.overview-segment button.is-active span {
  color: var(--lg-primary);
}

.overview-toolbar__right {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-left: auto;
}

.overview-manual-hint {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
  white-space: nowrap;
}

.overview-group {
  width: 150px;
}

.overview-sort {
  width: 140px;
}

.overview-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(340px, 1fr));
  gap: var(--lg-card-grid-gap);
}

.overview-card {
  position: relative;
  display: flex;
  min-width: 0;
}

.overview-card > :deep(.server-card) {
  flex: 1 1 auto;
}

.overview-grid.is-manual .overview-card {
  cursor: grab;
}

.overview-grid.is-manual .overview-card:active {
  cursor: grabbing;
}

.overview-card.is-dragging {
  opacity: 0.45;
}

.overview-card.is-dragover {
  outline: 2px dashed var(--lg-primary);
  outline-offset: 2px;
  border-radius: var(--lg-radius-lg);
}

.overview-empty {
  padding: 46px 16px;
  border: 1px dashed var(--lg-border-strong);
  border-radius: var(--lg-radius-lg);
  background: color-mix(in srgb, var(--lg-surface) 62%, transparent);
}

@media (max-width: 820px) {
  .overview-toolbar {
    align-items: stretch;
    flex-wrap: wrap;
  }

  .overview-search {
    flex-basis: 100%;
    max-width: none;
  }

  .overview-segment {
    flex: 1 1 auto;
    overflow-x: auto;
  }

  .overview-toolbar__right {
    flex: 1 1 auto;
    justify-content: flex-end;
    margin-left: 0;
  }
}

@media (max-width: 540px) {
  .overview-grid {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
