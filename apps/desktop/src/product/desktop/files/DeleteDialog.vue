<script setup lang="ts">
import { watch } from 'vue';
import { useWriteFlow } from './useWriteFlow';
import WriteConfirmDialog from './WriteConfirmDialog.vue';

const props = defineProps<{
  open: boolean;
  serverId: string;
  serverName: string;
  path: string;
  kind: 'file' | 'dir';
}>();

const emit = defineEmits<{ close: []; deleted: []; viewAudit: [] }>();
const { busy, failure, run, reset } = useWriteFlow(() => props.serverId, 'delete');

watch(
  () => props.open,
  (open) => {
    if (open) reset();
  },
);

async function onDelete() {
  const result = await run({ path: props.path });
  if (!result) return;
  emit('deleted');
  emit('close');
}
</script>

<template>
  <WriteConfirmDialog
    class="delete-dialog"
    :open="open"
    title="删除"
    :server-name="serverName"
    :target-label="path"
    :failure="failure"
    :busy="busy"
    submit-label="删除"
    danger
    @confirm="onDelete"
    @close="emit('close')"
    @view-audit="emit('viewAudit')"
  >
    <p class="delete-dialog__note">
      {{
        kind === 'dir'
          ? '将递归删除该文件夹及其全部内容，删除后无法恢复；会保留符号链接本身而不跟随。'
          : '删除后无法恢复。'
      }}
    </p>
  </WriteConfirmDialog>
</template>

<style scoped>
.delete-dialog__note {
  margin: 0;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-sm);
  line-height: 1.5;
}
</style>
