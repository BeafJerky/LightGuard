<script setup lang="ts">
// 临时真机探针（Task 1）：验证 Windows OLE 拖出「仅复制」是否可用。
// 真机验证通过后随 Task 1 Step 6 删除本页与 lab 路由，保留后端 drag_out 模块。
import { shallowRef } from 'vue';
import { invoke } from '@tauri-apps/api/core';

const probePath = 'C:\\Windows\\win.ini';

const busy = shallowRef(false);
const result = shallowRef<string | null>(null);
const error = shallowRef<string | null>(null);

function errorMessage(value: unknown): string {
  if (typeof value === 'object' && value !== null && 'message' in value) {
    return String((value as { message: unknown }).message);
  }
  return String(value);
}

async function startDrag(event: PointerEvent) {
  // 必须在按住左键时启动 DoDragDrop；click 在松开后才触发，会立即结束拖拽。
  if (event.button !== 0 || busy.value) return;
  busy.value = true;
  result.value = null;
  error.value = null;
  try {
    result.value = await invoke<string>('drag_probe', { paths: [probePath] });
  } catch (value) {
    error.value = errorMessage(value);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <section class="drag-probe">
    <h1 class="drag-probe__title">Windows 拖出探针（临时）</h1>
    <p class="drag-probe__hint">
      在按钮上按住鼠标左键并拖到资源管理器窗口再松开，应出现 win.ini 副本（仅复制）；按 Esc 取消。
    </p>
    <button type="button" class="drag-probe__button" :disabled="busy" @pointerdown.prevent="startDrag">
      {{ busy ? '拖拽中…松开左键落下 / Esc 取消' : `按住拖出 ${probePath}` }}
    </button>
    <p v-if="result" class="drag-probe__result">结果：{{ result }}</p>
    <p v-if="error" class="drag-probe__error">失败：{{ error }}</p>
  </section>
</template>

<style scoped>
.drag-probe {
  display: flex;
  flex-direction: column;
  gap: 12px;
  max-width: 560px;
  margin: 0 auto;
  padding: 24px;
}
.drag-probe__title {
  margin: 0;
  font-size: 18px;
}
.drag-probe__hint {
  margin: 0;
  font-size: 13px;
  line-height: 1.6;
  opacity: 0.75;
}
.drag-probe__button {
  align-self: flex-start;
  padding: 8px 16px;
  font-size: 14px;
  border: 1px solid currentColor;
  border-radius: 8px;
  background: transparent;
  cursor: pointer;
}
.drag-probe__button:disabled {
  opacity: 0.6;
  cursor: default;
}
.drag-probe__result {
  margin: 0;
  font-size: 14px;
}
.drag-probe__error {
  margin: 0;
  font-size: 14px;
  color: #d33;
}
</style>