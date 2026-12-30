<script setup lang="ts">
import { computed } from 'vue';
import type { CSSProperties } from 'vue';
import { usePreferredDark } from '@vueuse/core';
import { LgIcon, resolveTheme, themeOptions } from '@lightguard/lightui';
import type { ThemeId } from '@lightguard/lightui';

const props = defineProps<{ open: boolean; activeId: ThemeId; placement?: CSSProperties }>();
const emit = defineEmits<{ select: [id: ThemeId] }>();

const prefersDark = usePreferredDark();

const groups = computed(() => {
  const resolve = (option: (typeof themeOptions)[number]) => ({
    ...option,
    tokens: resolveTheme(option.id, prefersDark.value),
  });
  return [
    {
      label: '基础主题',
      options: themeOptions.filter((option) => option.pack === 'default').map(resolve),
    },
    {
      label: '风格主题',
      options: themeOptions.filter((option) => option.pack !== 'default').map(resolve),
    },
  ];
});
</script>

<template>
  <Transition name="desk-pop">
    <section
      v-if="props.open"
      class="desk-theme-picker"
      :style="props.placement"
      role="dialog"
      aria-label="切换桌面主题"
      @click.stop
    >
    <div v-for="group in groups" :key="group.label" class="desk-theme-picker__group">
      <span class="desk-theme-picker__label">{{ group.label }}</span>
      <div class="desk-theme-picker__grid">
        <button
          v-for="option in group.options"
          :key="option.id"
          type="button"
          class="desk-theme-card"
          :class="{ 'is-active': option.id === props.activeId }"
          :aria-pressed="option.id === props.activeId"
          :title="option.description"
          @click="emit('select', option.id)"
        >
          <span
            class="desk-theme-card__preview"
            :style="{
              backgroundColor: option.tokens.color.bg,
              backgroundImage: option.tokens.surface.desktopWallpaper,
            }"
          >
            <span
              class="desk-theme-card__win"
              :style="{
                background: option.tokens.color.surfaceGlass,
                borderColor: option.tokens.color.border,
              }"
            >
              <i :style="{ background: option.tokens.color.primary }" />
              <em :style="{ background: option.tokens.color.textMuted }" />
              <em :style="{ background: option.tokens.color.accent }" />
            </span>
            <span
              class="desk-theme-card__bar"
              :style="{
                background: option.tokens.color.surfaceGlass,
                borderColor: option.tokens.color.border,
              }"
            >
              <i :style="{ background: option.tokens.color.primary }" />
              <i :style="{ background: option.tokens.color.textMuted }" />
              <i :style="{ background: option.tokens.color.textMuted }" />
            </span>
          </span>
          <span class="desk-theme-card__label">{{ option.label }}</span>
          <span v-if="option.id === props.activeId" class="desk-theme-card__check" aria-hidden="true">
            <LgIcon name="check" :size="10" />
          </span>
        </button>
        </div>
      </div>
    </section>
  </Transition>
</template>

<style scoped>
.desk-theme-picker {
  position: absolute;
  right: 92px;
  bottom: calc(var(--desk-dock-top) + 10px);
  z-index: 250;
  display: flex;
  flex-direction: column;
  gap: var(--lg-space-12);
  width: min(390px, calc(100vw - 24px));
  max-height: calc(100vh - var(--desk-dock-top) - 28px);
  padding: var(--lg-overlay-pad-lg);
  overflow: auto;
  border: 1px solid var(--lg-border-strong);
  border-radius: var(--lg-radius-lg);
  background: var(--lg-surface);
  box-shadow: var(--lg-shadow-lg);
  color: var(--lg-text);
}

.desk-theme-picker__group {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.desk-theme-picker__label {
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
  letter-spacing: 0.04em;
}

.desk-theme-picker__grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 7px;
}

.desk-theme-card {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: var(--lg-space-6);
  padding: var(--lg-space-6);
  border: 1px solid var(--lg-border);
  border-radius: var(--lg-radius-sm);
  background: var(--lg-surface);
  color: var(--lg-text-secondary);
  font-family: inherit;
  font-size: var(--lg-fs-sm);
  text-align: left;
  cursor: pointer;
  transition:
    border-color var(--lg-dur-fast) var(--lg-ease),
    box-shadow var(--lg-dur-fast) var(--lg-ease);
}

.desk-theme-card:hover {
  border-color: var(--lg-border-strong);
}

.desk-theme-card:focus-visible {
  outline: 2px solid var(--lg-focus);
  outline-offset: 1px;
}

.desk-theme-card.is-active {
  border-color: var(--lg-primary);
  box-shadow: 0 0 0 1px var(--lg-primary);
}

.desk-theme-card__preview {
  position: relative;
  display: block;
  height: 54px;
  overflow: hidden;
  border: 1px solid rgba(127, 127, 127, 0.18);
  border-radius: 5px;
  background-size: cover;
}

.desk-theme-card__win {
  position: absolute;
  top: 8px;
  right: 18px;
  left: 9px;
  display: flex;
  flex-direction: column;
  gap: 3px;
  height: 26px;
  padding: 4px 5px;
  border: 1px solid;
  border-radius: 4px;
}

.desk-theme-card__win i {
  display: block;
  width: 22%;
  height: 4px;
  border-radius: 2px;
}

.desk-theme-card__win em {
  display: block;
  height: 3px;
  border-radius: 2px;
  opacity: 0.65;
}

.desk-theme-card__win em:nth-child(2) {
  width: 72%;
}

.desk-theme-card__win em:nth-child(3) {
  width: 45%;
}

.desk-theme-card__bar {
  position: absolute;
  right: 6px;
  bottom: 4px;
  left: 6px;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 3px;
  height: 10px;
  border: 1px solid;
  border-radius: 4px;
}

.desk-theme-card__bar i {
  display: block;
  width: 4px;
  height: 4px;
  border-radius: 50%;
  opacity: 0.85;
}

.desk-theme-card__label {
  overflow: hidden;
  color: var(--lg-text);
  font-size: var(--lg-fs-sm);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.desk-theme-card__check {
  position: absolute;
  top: 8px;
  right: 8px;
  display: grid;
  place-items: center;
  width: 14px;
  height: 14px;
  border-radius: 50%;
  background: var(--lg-primary);
  color: var(--lg-on-primary);
}

@media (max-width: 719px) {
  .desk-theme-picker {
    right: 8px;
  }
}
</style>
