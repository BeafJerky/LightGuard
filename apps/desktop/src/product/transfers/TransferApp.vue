<script setup lang="ts">
import { computed, ref } from 'vue';
import { LgIcon } from '@lightguard/lightui';
import {
  isActiveTransfer,
  transferStore,
  type TransferDirection,
  type TransferStatus,
  type TransferTask,
} from './store';

type Filter = 'all' | 'active' | 'finished' | 'error';

const filter = ref<Filter>('all');

const filters: { value: Filter; label: string }[] = [
  { value: 'all', label: '全部' },
  { value: 'active', label: '进行中' },
  { value: 'finished', label: '已完成' },
  { value: 'error', label: '失败' },
];

const directionLabel: Record<TransferDirection, string> = {
  upload: '上传',
  download: '下载',
  'drag-in': '拖入',
  'drag-out': '拖出',
};

const statusLabel: Record<TransferStatus, string> = {
  waiting: '等待中',
  running: '传输中',
  saved: '已保存',
  canceled: '已取消',
  error: '失败',
  interrupted: '已中断',
};

const activeCount = computed(() => transferStore.active.value.length);
const finishedCount = computed(
  () =>
    transferStore.tasks.value.filter(
      (task) => !isActiveTransfer(task) && task.status !== 'error',
    ).length,
);
const errorCount = computed(
  () => transferStore.tasks.value.filter((task) => task.status === 'error').length,
);

function countOf(value: Filter): number {
  if (value === 'active') return activeCount.value;
  if (value === 'finished') return finishedCount.value;
  if (value === 'error') return errorCount.value;
  return transferStore.tasks.value.length;
}

function matches(task: TransferTask): boolean {
  if (filter.value === 'active') return isActiveTransfer(task);
  if (filter.value === 'finished') return !isActiveTransfer(task) && task.status !== 'error';
  if (filter.value === 'error') return task.status === 'error';
  return true;
}

const visible = computed(() => transferStore.tasks.value.filter(matches));
const canClear = computed(() => transferStore.history.value.length > 0);

function directionIcon(direction: TransferDirection): string {
  return direction === 'upload' || direction === 'drag-in' ? 'arrow-up' : 'arrow-down';
}

function formatBytes(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let size = value;
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit += 1;
  }
  return `${size >= 10 || unit === 0 ? Math.round(size) : size.toFixed(1)} ${units[unit]}`;
}

function percent(task: TransferTask): number {
  if (task.total && task.total > 0) {
    return Math.min(100, (task.transferred / task.total) * 100);
  }
  if (task.filesTotal && task.filesTotal > 0) {
    return Math.min(100, ((task.filesDone ?? 0) / task.filesTotal) * 100);
  }
  return 0;
}

function progressText(task: TransferTask): string {
  const parts: string[] = [];
  if (task.total) parts.push(`${formatBytes(task.transferred)} / ${formatBytes(task.total)}`);
  if (task.filesTotal) parts.push(`${task.filesDone ?? 0} / ${task.filesTotal} 个文件`);
  if (isActiveTransfer(task) && task.speed > 0) parts.push(`${formatBytes(task.speed)}/s`);
  return parts.join(' · ');
}

function emptyText(): string {
  return filter.value === 'all' ? '暂无传输任务' : '当前筛选下没有任务';
}
</script>

<template>
  <div class="transfer-app">
    <header class="transfer-app__head">
      <div class="transfer-app__heading">
        <strong>传输</strong>
        <span>{{ activeCount }} 个进行中</span>
      </div>
      <button
        type="button"
        class="transfer-app__clear"
        data-action="clear-finished"
        :disabled="!canClear"
        @click="transferStore.clearFinished()"
      >
        清空已结束
      </button>
    </header>

    <nav class="transfer-app__filters" aria-label="传输筛选">
      <button
        v-for="item in filters"
        :key="item.value"
        type="button"
        :data-filter="item.value"
        :class="{ 'is-active': filter === item.value }"
        :aria-pressed="filter === item.value"
        @click="filter = item.value"
      >
        {{ item.label }}
        <span>{{ countOf(item.value) }}</span>
      </button>
    </nav>

    <div class="transfer-app__list">
      <article
        v-for="task in visible"
        :key="task.id"
        class="transfer-app__row"
        :class="`is-${task.status}`"
      >
        <span class="transfer-app__direction" :title="directionLabel[task.direction]">
          <LgIcon :name="directionIcon(task.direction)" :size="15" />
        </span>
        <div class="transfer-app__body">
          <div class="transfer-app__line">
            <strong>{{ task.name }}</strong>
            <span class="transfer-app__server">{{ task.serverName }}</span>
            <span class="transfer-app__status">{{ statusLabel[task.status] }}</span>
          </div>
          <p class="transfer-app__message">{{ task.message }}</p>
          <div
            v-if="isActiveTransfer(task) || percent(task)"
            class="transfer-app__bar"
            :class="{ 'is-indeterminate': !percent(task) }"
            role="progressbar"
            :aria-valuenow="Math.round(percent(task))"
            aria-valuemin="0"
            aria-valuemax="100"
          >
            <i :style="{ width: `${percent(task)}%` }" />
          </div>
          <p v-if="progressText(task)" class="transfer-app__progress">{{ progressText(task) }}</p>
        </div>
        <div class="transfer-app__actions">
          <button
            v-if="isActiveTransfer(task)"
            type="button"
            data-action="cancel"
            @click="transferStore.cancelTask(task.id)"
          >
            取消
          </button>
          <button v-else type="button" data-action="remove" @click="transferStore.remove(task.id)">
            移除
          </button>
        </div>
      </article>
      <p v-if="!visible.length" class="transfer-app__empty">{{ emptyText() }}</p>
    </div>

    <footer class="transfer-app__foot">
      共 {{ transferStore.tasks.value.length }} 条 · {{ activeCount }} 个进行中
    </footer>
  </div>
</template>

<style scoped>
.transfer-app {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  background: var(--lg-bg);
  color: var(--lg-text);
  container-type: inline-size;
}

.transfer-app__head {
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 16px 8px;
}

.transfer-app__heading {
  display: flex;
  align-items: baseline;
  gap: 9px;
}

.transfer-app__heading strong {
  font-size: var(--lg-fs-title);
}

.transfer-app__heading span,
.transfer-app__message,
.transfer-app__progress,
.transfer-app__foot {
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
}

.transfer-app__clear,
.transfer-app__filters button,
.transfer-app__actions button {
  border: var(--lg-border-width) solid var(--lg-border);
  border-radius: var(--lg-radius-sm);
  background: var(--lg-surface);
  color: var(--lg-text);
  font: inherit;
  font-size: var(--lg-fs-sm);
  cursor: pointer;
}

.transfer-app__clear {
  padding: 5px 10px;
}

.transfer-app__clear:disabled {
  cursor: default;
  opacity: 0.45;
}

.transfer-app__filters {
  display: flex;
  flex: 0 0 auto;
  flex-wrap: wrap;
  gap: 6px;
  padding: 0 16px 10px;
  border-bottom: var(--lg-border-width) solid var(--lg-border);
}

.transfer-app__filters button {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 4px 10px;
}

.transfer-app__filters button span {
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-xs, 12px);
}

.transfer-app__filters button.is-active {
  border-color: var(--lg-primary);
  color: var(--lg-primary);
}

.transfer-app__list {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  overflow: auto;
}

.transfer-app__row {
  display: grid;
  grid-template-columns: 24px minmax(0, 1fr) auto;
  gap: 10px;
  align-items: start;
  padding: 11px 16px;
  border-bottom: var(--lg-border-width) solid var(--lg-border);
}

.transfer-app__row:hover {
  background: var(--lg-surface-2);
}

.transfer-app__direction {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  border-radius: 7px;
  background: var(--lg-primary-soft);
  color: var(--lg-primary);
}

.transfer-app__row.is-error .transfer-app__direction {
  background: var(--lg-danger-soft, var(--lg-surface-2));
  color: var(--lg-danger);
}

.transfer-app__row.is-canceled .transfer-app__direction,
.transfer-app__row.is-interrupted .transfer-app__direction {
  background: var(--lg-surface-2);
  color: var(--lg-text-muted);
}

.transfer-app__body {
  min-width: 0;
}

.transfer-app__line {
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
}

.transfer-app__line strong {
  overflow: hidden;
  font-size: var(--lg-fs-body);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.transfer-app__server {
  overflow: hidden;
  color: var(--lg-text-muted);
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-label);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.transfer-app__status {
  flex: 0 0 auto;
  margin-left: auto;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-label);
}

.transfer-app__row.is-error .transfer-app__status {
  color: var(--lg-danger);
}

.transfer-app__row.is-saved .transfer-app__status {
  color: var(--lg-success);
}

.transfer-app__message,
.transfer-app__progress {
  margin: 2px 0 0;
}

.transfer-app__bar {
  height: 4px;
  margin-top: 7px;
  overflow: hidden;
  border-radius: 999px;
  background: var(--lg-bg-soft);
}

.transfer-app__bar i {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--lg-primary);
  transition: width 140ms linear;
}

.transfer-app__bar.is-indeterminate i {
  width: 24% !important;
  animation: transfer-app-indeterminate 1.2s var(--lg-ease) infinite;
}

.transfer-app__actions {
  display: flex;
  align-items: center;
  align-self: center;
}

.transfer-app__actions button {
  padding: 4px 9px;
  color: var(--lg-text-secondary);
}

.transfer-app__actions button:hover {
  border-color: var(--lg-border-strong);
  color: var(--lg-text);
}

.transfer-app__empty {
  margin: auto;
  padding: 32px;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  text-align: center;
}

.transfer-app__foot {
  flex: 0 0 auto;
  padding: 8px 16px;
  border-top: var(--lg-border-width) solid var(--lg-border);
}

@keyframes transfer-app-indeterminate {
  from {
    transform: translateX(-110%);
  }
  to {
    transform: translateX(430%);
  }
}

@container (max-width: 520px) {
  .transfer-app__row {
    grid-template-columns: 22px minmax(0, 1fr);
  }

  .transfer-app__actions {
    grid-column: 2;
    justify-self: end;
  }
}

@media (prefers-reduced-motion: reduce) {
  .transfer-app__bar.is-indeterminate i {
    animation: none;
    width: 40% !important;
  }
}
</style>