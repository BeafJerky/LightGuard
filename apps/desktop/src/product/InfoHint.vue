<script setup lang="ts">
import { ref } from 'vue';
import { LgIcon } from '@lightguard/lightui';

defineProps<{ text: string; label?: string }>();

const open = ref(false);

function hide() {
  open.value = false;
}
</script>

<template>
  <span class="info-hint" @mouseenter="open = true" @mouseleave="hide">
    <button
      type="button"
      class="info-hint__trigger"
      :aria-label="label ?? text"
      :aria-expanded="open"
      @focus="open = true"
      @blur="hide"
      @click.stop
      @keydown.escape.prevent="hide"
    >
      <LgIcon name="info" :size="14" />
    </button>
    <span v-if="open" class="info-hint__bubble" role="tooltip" data-lg-occluder>{{ text }}</span>
  </span>
</template>

<style scoped>
.info-hint {
  position: relative;
  display: inline-flex;
  align-items: center;
  margin-left: 4px;
  vertical-align: middle;
}

.info-hint__trigger {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: var(--lg-text-muted);
  cursor: help;
  transition:
    background-color var(--lg-dur-fast) var(--lg-ease),
    color var(--lg-dur-fast) var(--lg-ease);
}

.info-hint__trigger .lg-icon {
  display: block;
}

.info-hint__trigger:hover,
.info-hint__trigger:focus-visible {
  background: var(--lg-hover);
  color: var(--lg-primary);
}

.info-hint__trigger:focus-visible {
  outline: 2px solid var(--lg-focus);
  outline-offset: 1px;
}

.info-hint__bubble {
  position: absolute;
  z-index: 80;
  top: calc(100% + 6px);
  left: 50%;
  width: max-content;
  max-width: min(320px, calc(100vw - 48px));
  padding: 8px 10px;
  border: 1px solid var(--lg-border-strong);
  border-radius: var(--lg-radius-sm);
  background-color: var(--lg-surface);
  background-image: none;
  box-shadow: var(--lg-shadow-lg);
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-sm);
  font-weight: 400;
  line-height: 1.55;
  white-space: normal;
  opacity: 1;
  transform: translateX(-50%);
  pointer-events: none;
}

@media (max-width: 640px) {
  .info-hint__bubble {
    left: -8px;
    transform: none;
  }
}
</style>
