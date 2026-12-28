<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from 'vue';
import { LgButton, LgIcon, LgInput, LgModal } from '@lightguard/lightui';
import { useWriteFlow } from './useWriteFlow';
import { validateFolderName } from './folderName';

const props = defineProps<{
  open: boolean;
  serverId: string;
  serverName: string;
  dir: string;
}>();

const emit = defineEmits<{
  close: [];
  created: [name: string];
  viewAudit: [];
}>();

const name = ref('');
const error = ref('');
const { busy, failure, run, reset } = useWriteFlow(() => props.serverId, 'mkdir');

watch(
  () => props.open,
  (open) => {
    if (!open) return;
    name.value = '';
    error.value = '';
    reset();
  },
);

watch(
  () => [props.serverId, props.dir],
  () => {
    name.value = '';
    error.value = '';
    reset();
  },
);

async function submit() {
  if (busy.value) return;
  const problem = validateFolderName(name.value);
  if (problem) {
    error.value = problem;
    return;
  }
  error.value = '';
  const createdName = name.value.trim();
  const result = await run({ dir: props.dir, name: createdName });
  if (!result) return;
  emit('created', createdName);
  emit('close');
}

function close() {
  if (busy.value) return;
  emit('close');
}

function onDocumentKeydown(event: KeyboardEvent) {
  if (!props.open || event.defaultPrevented || event.key !== 'Enter') return;
  if (busy.value) return;
  if (event.target instanceof Element && event.target.closest('button')) return;
  event.preventDefault();
  void submit();
}

window.addEventListener('keydown', onDocumentKeydown);
onBeforeUnmount(() => window.removeEventListener('keydown', onDocumentKeydown));
</script>

<template>
  <LgModal
    :show="open"
    preset="card"
    class="new-folder"
    :bordered="false"
    :mask-closable="!busy"
    :close-on-esc="!busy"
    title="新建文件夹"
    @update:show="(value: boolean) => { if (!value) close(); }"
  >
    <div class="new-folder__body">
      <p class="new-folder__target">
        <LgIcon name="folder" :size="15" />
        <span>将在 {{ serverName }} 的 {{ dir }} 下创建</span>
      </p>
      <label class="new-folder__field">
        <span>文件夹名称</span>
        <LgInput
          v-model:value="name"
          :input-props="{ 'aria-label': '文件夹名称', autocomplete: 'off', spellcheck: false }"
          placeholder="例如 reports-2026"
          :maxlength="255"
          @keydown.enter="submit"
        />
      </label>
      <p v-if="error" class="new-folder__error" role="alert">{{ error }}</p>
      <p class="new-folder__note">名称不能包含 / \、NUL 或控制字符，且不能使用 . 或 ..；最长 255 字节。</p>
      <div v-if="failure" class="new-folder__failure" :class="`is-${failure.kind}`" role="alert">
        <strong>{{ failure.kind === 'lost-audit' ? '可能已完成，无法回退' : failure.kind === 'busy' ? '写操作进行中' : '创建失败' }}</strong>
        <span>{{ failure.message }}</span>
        <span v-if="failure.hint">{{ failure.hint }}</span>
        <div v-if="failure.kind === 'lost-audit'" class="new-folder__failure-actions">
          <button type="button" data-action="view-audit" @click="emit('viewAudit')">查看审计</button>
        </div>
      </div>
    </div>
    <template #footer>
      <div class="new-folder__actions">
        <LgButton size="small" :disabled="busy" @click="close">取消</LgButton>
        <LgButton size="small" type="primary" data-action="confirm" :loading="busy" :disabled="busy" @click="submit">
          {{ busy ? '正在创建…' : '创建' }}
        </LgButton>
      </div>
    </template>
  </LgModal>
</template>

<style scoped>
.new-folder {
  width: min(560px, calc(100vw - 28px));
}

.new-folder__body {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.new-folder__target {
  display: flex;
  align-items: center;
  gap: 6px;
  margin: 0;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-sm);
  overflow-wrap: anywhere;
}

.new-folder__field {
  display: grid;
  gap: 6px;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-sm);
}

.new-folder__error {
  margin: 0;
  color: var(--lg-danger);
  font-size: var(--lg-fs-sm);
}

.new-folder__note {
  margin: 0;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  line-height: 1.55;
}

.new-folder__failure {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 10px 12px;
  border: var(--lg-border-width) solid color-mix(in srgb, var(--lg-danger) 36%, var(--lg-border));
  border-radius: var(--lg-radius-sm);
  background: var(--lg-danger-soft);
  color: var(--lg-danger);
  font-size: var(--lg-fs-sm);
  line-height: 1.55;
}

/* 「可能已完成」既不是成功也不是干净的失败：用警告色，并把结论写在标题里。 */
.new-folder__failure.is-lost-audit,
.new-folder__failure.is-busy {
  border-color: color-mix(in srgb, var(--lg-warning) 36%, var(--lg-border));
  background: var(--lg-warning-soft);
  color: var(--lg-warning);
}

.new-folder__failure-actions {
  display: flex;
  gap: 8px;
}

.new-folder__failure button {
  height: var(--lg-control-h-sm);
  margin-top: 4px;
  padding: 0 10px;
  border: var(--lg-border-width) solid currentColor;
  border-radius: var(--lg-radius-full);
  background: transparent;
  color: inherit;
  font: inherit;
  font-size: var(--lg-fs-sm);
  cursor: pointer;
}

.new-folder__failure button:focus-visible {
  outline: 2px solid var(--lg-focus);
  outline-offset: 2px;
}

.new-folder__actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
