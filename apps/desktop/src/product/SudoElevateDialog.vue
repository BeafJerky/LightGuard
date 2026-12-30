<script setup lang="ts">
import { nextTick, ref, watch } from 'vue';
import { LgButton, LgIcon, LgModal } from '@lightguard/lightui';
import { cancelSudoDialog, sudoDialog, submitSudoPassword } from './sudoElevation';

const password = ref('');
const field = ref<HTMLInputElement | null>(null);

watch(
  () => sudoDialog.open,
  async (open) => {
    password.value = '';
    if (open) {
      await nextTick();
      field.value?.focus();
    }
  },
);

async function submit() {
  if (sudoDialog.busy) return;
  const value = password.value;
  password.value = '';
  await submitSudoPassword(value);
}

function onShow(value: boolean) {
  if (!value && !sudoDialog.busy) cancelSudoDialog();
}
</script>

<template>
  <LgModal
    :show="sudoDialog.open"
    preset="card"
    class="sudo-elevate"
    data-lg-occluder
    :mask-closable="false"
    :bordered="false"
    :close-on-esc="!sudoDialog.busy"
    title="sudo 提权"
    @update:show="onShow"
  >
    <form class="sudo-elevate__body" @submit.prevent="submit">
      <div class="sudo-elevate__row">
        <span class="sudo-elevate__mark" aria-hidden="true">
          <LgIcon name="key" :size="18" />
        </span>
        <div class="sudo-elevate__text">
          <p>{{ sudoDialog.message }}</p>
          <label class="sudo-elevate__field">
            <LgIcon name="lock" :size="14" />
            <input
              ref="field"
              v-model="password"
              type="password"
              autocomplete="off"
              autocapitalize="off"
              spellcheck="false"
              placeholder="sudo 密码"
              aria-label="sudo 密码"
              :disabled="sudoDialog.busy"
              @keydown.enter.prevent="submit"
            />
          </label>
          <p v-if="sudoDialog.error" class="sudo-elevate__error" role="alert">{{ sudoDialog.error }}</p>
          <p class="sudo-elevate__tip">
            密码只保留在内存中，断开或退出提权后清除；不写入配置、审计、日志或备份。
          </p>
        </div>
      </div>
    </form>
    <template #footer>
      <div class="sudo-elevate__actions">
        <LgButton size="small" :disabled="sudoDialog.busy" @click="cancelSudoDialog">取消</LgButton>
        <LgButton size="small" type="primary" :disabled="sudoDialog.busy" @click="submit">
          {{ sudoDialog.busy ? '提权中…' : '提权' }}
        </LgButton>
      </div>
    </template>
  </LgModal>
</template>

<style scoped>
.sudo-elevate__body {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.sudo-elevate__row {
  display: flex;
  gap: 12px;
  align-items: flex-start;
}

.sudo-elevate__mark {
  display: grid;
  flex: 0 0 auto;
  place-items: center;
  width: 34px;
  height: 34px;
  border-radius: 10px;
  background: var(--lg-info-soft);
  color: var(--lg-info);
}

.sudo-elevate__text {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 10px;
  min-width: 0;
}

.sudo-elevate__text p {
  margin: 0;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-body);
  line-height: 1.6;
}

.sudo-elevate__field {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 36px;
  padding: 0 10px;
  border: 1px solid var(--lg-border-strong);
  border-radius: var(--lg-radius-sm);
  background: var(--lg-surface);
  color: var(--lg-text-muted);
}

.sudo-elevate__field:focus-within {
  border-color: var(--lg-primary);
  box-shadow: 0 0 0 2px var(--lg-focus-ring);
}

.sudo-elevate__field input {
  flex: 1;
  min-width: 0;
  border: 0;
  outline: 0;
  background: transparent;
  color: var(--lg-text);
  font-size: var(--lg-fs-body);
}

.sudo-elevate__text .sudo-elevate__error {
  color: var(--lg-danger);
}

.sudo-elevate__text .sudo-elevate__tip {
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
}

.sudo-elevate__actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
