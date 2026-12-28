<script setup lang="ts">
import { ref, watch } from 'vue';
import { LgInput } from '@lightguard/lightui';
import { useWriteFlow } from './useWriteFlow';
import WriteConfirmDialog from './WriteConfirmDialog.vue';

const props = defineProps<{
  open: boolean;
  serverId: string;
  serverName: string;
  path: string;
  currentName: string;
}>();

const emit = defineEmits<{
  close: [];
  renamed: [path: string];
  viewAudit: [];
}>();

const name = ref(props.currentName);
const { busy, failure, run, reset } = useWriteFlow(() => props.serverId, 'rename');

watch(
  () => props.open,
  (open) => {
    if (!open) return;
    name.value = props.currentName;
    reset();
  },
);

async function onSubmit() {
  const result = await run({ path: props.path, newName: name.value.trim() });
  if (!result) return;
  emit('renamed', result.path);
  emit('close');
}
</script>

<template>
  <WriteConfirmDialog
    class="rename-dialog"
    :open="open"
    title="重命名"
    :server-name="serverName"
    :target-label="path"
    :failure="failure"
    :busy="busy"
    submit-label="重命名"
    @confirm="onSubmit"
    @close="emit('close')"
    @view-audit="emit('viewAudit')"
  >
    <label class="rename-dialog__field">
      <span>新名称</span>
      <LgInput
        v-model:value="name"
        :input-props="{ 'aria-label': '新名称', autocomplete: 'off', spellcheck: false }"
        :maxlength="255"
        @keydown.enter="onSubmit"
      />
    </label>
    <p class="rename-dialog__note">名称不能包含 / \、NUL 或控制字符，且不能使用 . 或 ..。</p>
  </WriteConfirmDialog>
</template>

<style scoped>
.rename-dialog__field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: var(--lg-fs-sm);
}

.rename-dialog__note {
  margin: 0;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-xs, 12px);
}
</style>
