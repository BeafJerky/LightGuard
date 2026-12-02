<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { Channel } from '@tauri-apps/api/core';
import { ssh, type ArchiveReport, type WriteProgress } from '../../ssh';
import { useWriteFlow } from './useWriteFlow';
import WriteConfirmDialog from './WriteConfirmDialog.vue';
import { transferStore } from '../../transfers/store';
import {
  beginWriteTransfer,
  failWriteTransfer,
  finishWriteTransfer,
  updateWriteTransfer,
} from './writeTransfer';

const props = defineProps<{
  open: boolean;
  serverId: string;
  serverName: string;
  dir: string;
  archivePath: string;
  transferId: string;
  report: ArchiveReport;
}>();

const emit = defineEmits<{
  close: [];
  uploaded: [count: number];
  needPermit: [];
  viewAudit: [];
}>();

const policies = [
  { value: 'skip', label: '跳过已存在' },
  { value: 'overwrite', label: '覆盖' },
] as const;
const policy = ref<'skip' | 'overwrite'>('skip');
const progress = ref<WriteProgress | null>(null);
const taskId = ref('');
let cancelRequested = false;
const { preview, busy, failure, expired, remaining, runPreview, runExecute, reset } =
  useWriteFlow(() => props.serverId, 'upload-dir', () => props.dir);

const conflicts = computed<string[]>(() => {
  const value = preview.value?.details?.conflicts;
  return Array.isArray(value) ? (value as string[]) : [];
});
const topLevel = computed<string[]>(() => {
  const seen: string[] = [];
  for (const entry of props.report.entries) {
    const first = entry.split('/')[0];
    if (first && !seen.includes(first)) seen.push(first);
  }
  return seen;
});

watch(
  () => props.open,
  (open) => {
    if (!open) return;
    policy.value = 'skip';
    progress.value = null;
    taskId.value = '';
    cancelRequested = false;
    reset();
  },
);

async function onPreview() {
  await runPreview({
    dir: props.dir,
    archivePath: props.archivePath,
    policy: policy.value,
    fileCount: props.report.fileCount,
    totalBytes: props.report.totalBytes,
  });
}

async function onExecute() {
  if (!preview.value) return;
  const previewId = preview.value.previewId;
  const names = topLevel.value;
  cancelRequested = false;
  taskId.value = beginWriteTransfer({
    direction: 'drag-in',
    serverId: props.serverId,
    serverName: props.serverName,
    name: names.length === 1 ? names[0] : `${names.length} 个顶层项`,
    kind: 'dir',
    filesTotal: props.report.fileCount,
    targetPath: props.dir,
    cancel: () => {
      cancelRequested = true;
      void ssh.sftpTransferCancel(previewId);
    },
  });
  const channel =
    typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
      ? new Channel<WriteProgress>()
      : undefined;
  if (channel) {
    channel.onmessage = (event) => {
      progress.value = event;
      updateWriteTransfer(taskId.value, event, props.report.fileCount);
    };
  }
  const result = await runExecute(channel);
  if (!result) {
    if (cancelRequested) transferStore.markCanceled(taskId.value);
    else failWriteTransfer(taskId.value, failure.value?.message ?? '上传目录失败');
    return;
  }
  finishWriteTransfer(taskId.value, result);
  const skipped = policy.value === 'skip' ? conflicts.value.length : 0;
  emit('uploaded', Math.max(0, props.report.fileCount - skipped));
  emit('close');
}

function cancelUpload() {
  cancelRequested = true;
  transferStore.cancelTask(taskId.value);
}
</script>

<template>
  <WriteConfirmDialog
    class="upload-dir-dialog"
    :open="open"
    title="上传目录"
    :server-name="serverName"
    :target-label="dir"
    :preview="preview"
    :failure="failure"
    :busy="busy"
    :expired="expired"
    :remaining="remaining"
    @preview="onPreview"
    @confirm="onExecute"
    @close="emit('close')"
    @need-permit="emit('needPermit')"
    @view-audit="emit('viewAudit')"
  >
    <div class="upload-dir-dialog__policy" role="group" aria-label="冲突策略">
      <span>同名项</span>
      <button
        v-for="item in policies"
        :key="item.value"
        type="button"
        :data-policy="item.value"
        :class="{ 'is-active': policy === item.value }"
        :disabled="Boolean(preview)"
        @click="policy = item.value"
      >
        {{ item.label }}
      </button>
    </div>

    <ul class="upload-dir-dialog__files">
      <li v-for="name in topLevel" :key="name">
        <span class="upload-dir-dialog__name">{{ name }}</span>
        <span
          class="upload-dir-dialog__action"
          :class="conflicts.includes(name) ? 'is-conflict' : 'is-create'"
        >
          {{ conflicts.includes(name) ? (policy === 'overwrite' ? '覆盖' : '跳过') : '新建' }}
        </span>
      </li>
    </ul>
    <p class="upload-dir-dialog__meta">
      共 {{ report.fileCount }} 个文件 · {{ report.totalBytes }} B
    </p>

    <p v-if="policy === 'overwrite'" class="upload-dir-dialog__danger">
      覆盖会直接替换同名内容，原内容无法恢复；回滚只删除本次新增的顶层项。
    </p>

    <div v-if="progress" class="upload-dir-dialog__progress" role="status">
      <strong>{{ progress.fileName }}</strong>
      <span>
        {{ progress.transferred }} B
        <template v-if="progress.total"> / {{ progress.total }} B</template>
      </span>
    </div>

    <button v-if="busy" type="button" class="upload-dir-dialog__cancel" @click="cancelUpload">
      取消上传
    </button>
  </WriteConfirmDialog>
</template>

<style scoped>
.upload-dir-dialog__policy {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 10px;
}
.upload-dir-dialog__policy button {
  padding: 4px 10px;
  border: 1px solid var(--lg-border);
  border-radius: 6px;
  background: transparent;
  color: var(--lg-text);
  cursor: pointer;
}
.upload-dir-dialog__policy button.is-active {
  border-color: var(--lg-primary);
  color: var(--lg-primary);
}
.upload-dir-dialog__files {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: 180px;
  overflow-y: auto;
  margin: 0 0 8px;
  padding: 0;
  list-style: none;
}
.upload-dir-dialog__files li {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.upload-dir-dialog__name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.upload-dir-dialog__action.is-conflict {
  color: var(--lg-warning);
}
.upload-dir-dialog__action.is-create {
  color: var(--lg-success);
}
.upload-dir-dialog__meta {
  margin: 0 0 8px;
  color: var(--lg-text-secondary);
  font-size: 12px;
}
.upload-dir-dialog__danger {
  margin: 0 0 8px;
  color: var(--lg-danger);
  font-size: 12px;
}
.upload-dir-dialog__progress {
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin-bottom: 8px;
  font-size: 12px;
}
.upload-dir-dialog__cancel {
  padding: 4px 10px;
  border: 1px solid var(--lg-border);
  border-radius: 6px;
  background: transparent;
  color: var(--lg-text);
  cursor: pointer;
}
</style>