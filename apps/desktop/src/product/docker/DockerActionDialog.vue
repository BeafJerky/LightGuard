<script setup lang="ts">
import { computed } from 'vue';
import { LgIcon } from '@lightguard/lightui';
import type { DockerWriteResult } from './api';
import type { DockerModalState } from './useDockerAction';
import { writeConfirmLabel, writeTitle } from './actions';

const props = defineProps<{
  modal: DockerModalState | null;
  busy: boolean;
  progress: string[];
  error: string;
  done?: DockerWriteResult | null;
  cancellable?: boolean;
}>();
const emit = defineEmits<{ confirm: []; close: []; stop: [] }>();

const confirming = computed(() => props.modal?.mode === 'confirm');
const title = computed(() => (props.modal ? writeTitle(props.modal.kind) : ''));
const target = computed(() => props.done?.target || props.modal?.target || '');
const confirmLabel = computed(() => (props.modal ? writeConfirmLabel(props.modal.kind) : '确认'));
const succeeded = computed(() => props.done?.result === 'success');
const unknown = computed(() => props.done?.result === 'unknown');
const ariaLabel = computed(() =>
  !confirming.value && props.busy ? `${title.value} · 执行中` : title.value,
);

function dismiss(): void {
  if (!props.busy) emit('close');
}
</script>

<template>
  <div
    v-if="modal"
    class="lgdocker-modal"
    role="dialog"
    aria-modal="true"
    :aria-label="ariaLabel"
  >
    <div class="lgdocker-modal__mask" @click="dismiss" />
    <section class="lgdocker-modal__panel">
      <header class="lgdocker-modal__head">
        <div>
          <strong>{{ title }}</strong>
          <span v-if="target">{{ target }}</span>
        </div>
      </header>

      <div class="lgdocker-modal__body">
        <template v-if="confirming">
          <p class="lgdocker-muted">目标：{{ target }}</p>
          <p class="lgdocker-warn" role="note">
            <LgIcon name="alert" :size="13" />
            <span>
              {{ modal.kind.endsWith('.prune') ? '将清理未使用的对象，清理后无法恢复。' : '删除后无法恢复，请确认目标无误。' }}
            </span>
          </p>
        </template>
        <template v-else>
          <div
            v-if="modal.kind === 'image.pull' && busy"
            class="lgdocker-progressbar"
            role="progressbar"
            aria-label="拉取进度"
          >
            <span />
          </div>
          <div v-if="progress.length > 0" class="lgdocker-progress" role="log" aria-label="执行输出">
            <p v-for="(line, index) in progress" :key="index">{{ line }}</p>
          </div>
          <div v-if="error" class="lgdocker-error" role="alert">
            <LgIcon name="alert" :size="15" />
            <div><strong>执行提示</strong><span>{{ error }}</span></div>
          </div>
          <div v-else-if="unknown && done" class="lgdocker-warn" role="alert">
            <LgIcon name="alert" :size="13" />
            <span>结果未知，请刷新核对：{{ done.message }} · 审计 #{{ done.auditId }}</span>
          </div>
          <div v-else-if="succeeded && done" class="lgdocker-result" role="status">
            <LgIcon name="check" :size="14" />
            <span>{{ done.message }} · 审计 #{{ done.auditId }}</span>
          </div>
          <p v-if="busy && !progress.length && !error" class="lgdocker-muted">正在执行…</p>
        </template>
      </div>

      <footer class="lgdocker-modal__foot">
        <template v-if="confirming">
          <button type="button" class="lgdocker-btn" :disabled="busy" @click="emit('close')">
            取消
          </button>
          <button type="button" class="lgdocker-btn is-danger" :disabled="busy" @click="emit('confirm')">
            {{ confirmLabel }}
          </button>
        </template>
        <template v-else>
          <button
            v-if="cancellable && busy"
            type="button"
            class="lgdocker-btn is-danger"
            @click="emit('stop')"
          >
            取消拉取
          </button>
          <button
            type="button"
            class="lgdocker-btn"
            :class="{ 'is-primary': succeeded }"
            :disabled="busy"
            @click="emit('close')"
          >
            {{ busy ? '执行中…' : succeeded ? '完成' : '关闭' }}
          </button>
        </template>
      </footer>
    </section>
  </div>
</template>
