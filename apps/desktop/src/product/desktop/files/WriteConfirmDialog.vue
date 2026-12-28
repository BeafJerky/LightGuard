<script setup lang="ts">
import { computed } from 'vue';
import { LgButton, LgModal } from '@lightguard/lightui';
import type { WriteFailure } from './useWriteFlow';

const props = defineProps<{
  open: boolean;
  title: string;
  serverName: string;
  targetLabel: string;
  failure: WriteFailure | null;
  busy: boolean;
  submitLabel: string;
  submitDisabled?: boolean;
  danger?: boolean;
}>();

const emit = defineEmits<{
  confirm: [];
  close: [];
  viewAudit: [];
}>();

const canSubmit = computed(() => !props.busy && !props.submitDisabled);
const failureTitle = computed(() => {
  if (props.failure?.kind === 'lost-audit') return '可能已完成，无法回退';
  if (props.failure?.kind === 'busy') return '写操作进行中';
  return '操作失败';
});
</script>

<template>
  <LgModal
    :show="open"
    preset="card"
    class="write-confirm"
    :bordered="false"
    :mask-closable="!busy"
    :close-on-esc="!busy"
    :title="title"
    @update:show="(value: boolean) => { if (!value) emit('close'); }"
  >
    <div class="write-confirm__body">
      <p class="write-confirm__host">{{ serverName }} · {{ targetLabel }}</p>
      <slot />
      <div v-if="failure" class="write-confirm__failure" role="alert">
        <strong>{{ failureTitle }}</strong>
        <p>{{ failure.message }}</p>
        <p v-if="failure.hint">{{ failure.hint }}</p>
        <button
          v-if="failure.kind === 'lost-audit'"
          type="button"
          data-action="view-audit"
          @click="emit('viewAudit')"
        >
          查看审计
        </button>
      </div>
    </div>
    <template #footer>
      <div class="write-confirm__actions">
        <LgButton size="small" data-action="cancel" :disabled="busy" @click="emit('close')">取消</LgButton>
        <LgButton
          size="small"
          :type="danger ? 'error' : 'primary'"
          data-action="confirm"
          :loading="busy"
          :disabled="!canSubmit"
          @click="emit('confirm')"
        >
          {{ submitLabel }}
        </LgButton>
      </div>
    </template>
  </LgModal>
</template>

<style scoped>
.write-confirm {
  width: min(560px, calc(100vw - 28px));
}

.write-confirm__body {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.write-confirm__host {
  margin: 0;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-sm);
  overflow-wrap: anywhere;
}

.write-confirm__failure {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 10px;
  border-radius: var(--lg-radius-sm);
  background: var(--lg-danger-soft);
  font-size: var(--lg-fs-sm);
}

.write-confirm__failure p {
  margin: 0;
}

.write-confirm__failure button {
  align-self: flex-start;
  padding: 0;
  border: 0;
  background: none;
  color: var(--lg-accent);
  font: inherit;
  cursor: pointer;
  text-decoration: underline;
}

.write-confirm__actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
