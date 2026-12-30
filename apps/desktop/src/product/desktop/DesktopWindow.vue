<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue';
import { LgIcon } from '@lightguard/lightui';
import DesktopAppHost from './DesktopAppHost.vue';
import { appMeta, type DesktopAppKey } from './apps';
import type { DesktopWindowState } from './useDesktopWindows';
import { dragRestoreOrigin } from './useDesktopWindows';
import { DESKTOP_WINDOW_MIN_HEIGHT, DESKTOP_WINDOW_MIN_WIDTH } from './windowMetrics';
import type { Server } from '../types';

const props = defineProps<{
  win: DesktopWindowState;
  active: boolean;
  server: Server;
  session: string;
  startedAt: string;
  topInset?: number;
  bottomInset?: number;
  windowControls?: 'windows' | 'macos';
}>();

const emit = defineEmits<{
  focus: [];
  minimize: [];
  maximize: [];
  close: [];
  move: [x: number, y: number];
  resize: [x: number, y: number, w: number, h: number];
  disconnect: [];
}>();

const root = ref<HTMLElement | null>(null);
const meta = computed(() => appMeta(props.win.app));

const windowStyle = computed(() =>
  props.win.maximized
    ? { zIndex: props.win.z }
    : {
        left: `${props.win.x}px`,
        top: `${props.win.y}px`,
        width: `${props.win.w}px`,
        height: `${props.win.h}px`,
        zIndex: props.win.z,
      },
);

let drag: { pointerId: number; startX: number; startY: number; originX: number; originY: number } | null = null;
let lastDragRestoreAt = 0;
let resizeDrag: {
  pointerId: number;
  startX: number;
  startY: number;
  originX: number;
  originY: number;
  originW: number;
  originH: number;
  direction: string;
} | null = null;

const MIN_W = DESKTOP_WINDOW_MIN_WIDTH;
const MIN_H = DESKTOP_WINDOW_MIN_HEIGHT;
const DRAG_RESTORE_THRESHOLD = 4;

let pendingRestore: {
  pointerId: number;
  startX: number;
  startY: number;
  ratioX: number;
  grabY: number;
  topInset: number;
  bottomInset: number;
} | null = null;

function clamp(value: number, min: number, max: number) {
  return Math.min(Math.max(value, min), Math.max(min, max));
}

function capturePointer(pointerId: number) {
  const el = root.value;
  if (!el || typeof el.setPointerCapture !== 'function') return;
  try {
    el.setPointerCapture(pointerId);
  } catch {
    /* pointer already released */
  }
}

function releasePointer(pointerId: number) {
  const el = root.value;
  if (!el || typeof el.hasPointerCapture !== 'function' || typeof el.releasePointerCapture !== 'function') {
    return;
  }
  try {
    if (el.hasPointerCapture(pointerId)) el.releasePointerCapture(pointerId);
  } catch {
    /* pointer already released */
  }
}

function onPointerMove(event: PointerEvent) {
  if (!drag || event.pointerId !== drag.pointerId) return;
  const bounds = root.value?.parentElement?.getBoundingClientRect();
  const width = bounds?.width ?? window.innerWidth;
  const height = bounds?.height ?? window.innerHeight;
  const topInset = props.topInset ?? 0;
  const x = clamp(drag.originX + event.clientX - drag.startX, 0, Math.max(0, width - props.win.w));
  const y = clamp(
    drag.originY + event.clientY - drag.startY,
    topInset,
    Math.max(topInset, height - props.win.h - (props.bottomInset ?? 54)),
  );
  emit('move', Math.round(x), Math.round(y));
}

function stopDrag(event?: PointerEvent) {
  if (!drag || (event && event.pointerId !== drag.pointerId)) return;
  const pointerId = drag.pointerId;
  drag = null;
  releasePointer(pointerId);
  window.removeEventListener('pointermove', onPointerMove);
  window.removeEventListener('pointerup', stopDrag);
  window.removeEventListener('pointercancel', stopDrag);
}

function onResizeMove(event: PointerEvent) {
  if (!resizeDrag || event.pointerId !== resizeDrag.pointerId) return;
  const bounds = root.value?.parentElement?.getBoundingClientRect();
  const width = bounds?.width ?? window.innerWidth;
  const height = bounds?.height ?? window.innerHeight;
  const maxHeight = height - (props.bottomInset ?? 54);
  const { direction, originX, originY, originW, originH, startX, startY } = resizeDrag;
  const dx = event.clientX - startX;
  const dy = event.clientY - startY;
  let x = originX;
  let y = originY;
  let w = originW;
  let h = originH;

  if (direction.includes('e')) w = clamp(originW + dx, MIN_W, Math.max(MIN_W, width - originX));
  if (direction.includes('s')) h = clamp(originH + dy, MIN_H, Math.max(MIN_H, maxHeight - originY));
  if (direction.includes('w')) {
    const right = originX + originW;
    x = clamp(originX + dx, 0, Math.max(0, right - MIN_W));
    w = right - x;
  }
  if (direction.includes('n')) {
    const bottom = originY + originH;
    const topInset = props.topInset ?? 0;
    y = clamp(originY + dy, topInset, Math.max(topInset, bottom - MIN_H));
    h = bottom - y;
  }

  emit('resize', Math.round(x), Math.round(y), Math.round(w), Math.round(h));
}

function stopResize(event?: PointerEvent) {
  if (!resizeDrag || (event && event.pointerId !== resizeDrag.pointerId)) return;
  const pointerId = resizeDrag.pointerId;
  resizeDrag = null;
  releasePointer(pointerId);
  window.removeEventListener('pointermove', onResizeMove);
  window.removeEventListener('pointerup', stopResize);
  window.removeEventListener('pointercancel', stopResize);
}

function startResize(event: PointerEvent, direction: string) {
  if (event.button !== 0 || props.win.maximized) return;
  emit('focus');
  resizeDrag = {
    pointerId: event.pointerId,
    startX: event.clientX,
    startY: event.clientY,
    originX: props.win.x,
    originY: props.win.y,
    originW: props.win.w,
    originH: props.win.h,
    direction,
  };
  capturePointer(event.pointerId);
  window.addEventListener('pointermove', onResizeMove);
  window.addEventListener('pointerup', stopResize);
  window.addEventListener('pointercancel', stopResize);
}

function beginDrag(event: PointerEvent, originX: number, originY: number) {
  drag = {
    pointerId: event.pointerId,
    startX: event.clientX,
    startY: event.clientY,
    originX,
    originY,
  };
  capturePointer(event.pointerId);
  window.addEventListener('pointermove', onPointerMove);
  window.addEventListener('pointerup', stopDrag);
  window.addEventListener('pointercancel', stopDrag);
}

function clearPendingRestore(releaseCapture: boolean) {
  if (!pendingRestore) return;
  const pointerId = pendingRestore.pointerId;
  pendingRestore = null;
  if (releaseCapture) releasePointer(pointerId);
  window.removeEventListener('pointermove', onPendingRestoreMove);
  window.removeEventListener('pointerup', stopPendingRestore);
  window.removeEventListener('pointercancel', stopPendingRestore);
}

function stopPendingRestore(event?: PointerEvent) {
  if (!pendingRestore || (event && event.pointerId !== pendingRestore.pointerId)) return;
  clearPendingRestore(true);
}

function onLostPointerCapture(event: PointerEvent) {
  // 新一次捕获已生效时忽略旧手势延迟送达的事件
  if (root.value?.hasPointerCapture?.(event.pointerId)) return;
  if (drag?.pointerId === event.pointerId) stopDrag();
  if (resizeDrag?.pointerId === event.pointerId) stopResize();
  if (pendingRestore?.pointerId === event.pointerId) stopPendingRestore();
}

function onPendingRestoreMove(event: PointerEvent) {
  if (!pendingRestore || event.pointerId !== pendingRestore.pointerId) return;
  const dx = event.clientX - pendingRestore.startX;
  const dy = event.clientY - pendingRestore.startY;
  if (Math.hypot(dx, dy) < DRAG_RESTORE_THRESHOLD) return;
  const { ratioX, grabY, topInset, bottomInset } = pendingRestore;
  clearPendingRestore(false);
  const bounds = root.value?.parentElement?.getBoundingClientRect();
  emit('maximize');
  lastDragRestoreAt = performance.now();
  const origin = dragRestoreOrigin({
    pointerX: event.clientX,
    pointerY: event.clientY,
    ratioX,
    grabY,
    w: props.win.w,
    h: props.win.h,
    width: bounds?.width ?? window.innerWidth,
    height: bounds?.height ?? window.innerHeight,
    topInset,
    bottomInset,
  });
  emit('move', origin.x, origin.y);
  beginDrag(event, origin.x, origin.y);
}

function onTitlePointerDown(event: PointerEvent) {
  if (event.button !== 0) return;
  if ((event.target as HTMLElement).closest('.lgdesk-win__controls, [data-win-drag-ignore]')) return;
  emit('focus');
  if (props.win.maximized) {
    const rect = root.value?.getBoundingClientRect();
    const bounds = root.value?.parentElement?.getBoundingClientRect();
    if (!rect || !bounds) return;
    pendingRestore = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      ratioX: clamp((event.clientX - rect.left) / rect.width, 0, 1),
      grabY: clamp(event.clientY - rect.top, 0, rect.height),
      topInset: props.topInset ?? 0,
      bottomInset: props.bottomInset ?? 54,
    };
    capturePointer(event.pointerId);
    window.addEventListener('pointermove', onPendingRestoreMove);
    window.addEventListener('pointerup', stopPendingRestore);
    window.addEventListener('pointercancel', stopPendingRestore);
    return;
  }
  beginDrag(event, props.win.x, props.win.y);
}

function onTitleDoubleClick(event: MouseEvent) {
  if ((event.target as HTMLElement).closest('.lgdesk-win__controls, [data-win-drag-ignore]')) return;
  // 还原后紧接着的单击会与拖动自身的 click 组成双击，不能随即把窗口重新最大化
  if (performance.now() - lastDragRestoreAt < 600) return;
  emit('maximize');
}

function onWindowKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape') return;
  emit('close');
}

onBeforeUnmount(() => {
  stopDrag();
  stopResize();
  stopPendingRestore();
});
</script>

<template>
  <section
    ref="root"
    :data-lg-win="win.app"
    :data-lg-win-z="win.z"
    class="lgdesk-win"
    :class="{
      'is-active': active,
      'is-maximized': win.maximized,
      'is-minimized': win.minimized,
    }"
    :style="windowStyle"
    :aria-label="meta.title"
    role="dialog"
    :aria-modal="false"
    tabindex="-1"
    @pointerdown="emit('focus')"
    @lostpointercapture="onLostPointerCapture"
    @keydown="onWindowKeydown"
  >
    <template v-if="!win.maximized">
      <span class="lgdesk-win__resize is-n" @pointerdown.stop.prevent="startResize($event, 'n')" />
      <span class="lgdesk-win__resize is-s" @pointerdown.stop.prevent="startResize($event, 's')" />
      <span class="lgdesk-win__resize is-e" @pointerdown.stop.prevent="startResize($event, 'e')" />
      <span class="lgdesk-win__resize is-w" @pointerdown.stop.prevent="startResize($event, 'w')" />
      <span class="lgdesk-win__resize is-ne" @pointerdown.stop.prevent="startResize($event, 'ne')" />
      <span class="lgdesk-win__resize is-nw" @pointerdown.stop.prevent="startResize($event, 'nw')" />
      <span class="lgdesk-win__resize is-se" @pointerdown.stop.prevent="startResize($event, 'se')" />
      <span class="lgdesk-win__resize is-sw" @pointerdown.stop.prevent="startResize($event, 'sw')" />
      <span class="lgdesk-win__grip" aria-hidden="true" />
    </template>

    <header
      class="lgdesk-win__bar"
      :class="{ 'is-macos-controls': windowControls === 'macos' }"
      @pointerdown="onTitlePointerDown"
      @dblclick="onTitleDoubleClick"
    >
      <div v-if="windowControls === 'macos'" class="lgdesk-win__traffic" role="group" aria-label="窗口控制" data-win-drag-ignore>
        <button type="button" class="lgdesk-win__light is-close" aria-label="关闭" @click.stop="emit('close')">
          <span aria-hidden="true">×</span>
        </button>
        <button type="button" class="lgdesk-win__light is-min" aria-label="最小化" @click.stop="emit('minimize')">
          <span aria-hidden="true">−</span>
        </button>
        <button
          type="button"
          class="lgdesk-win__light is-max"
          :aria-label="win.maximized ? '还原' : '最大化'"
          @click.stop="emit('maximize')"
        >
          <span aria-hidden="true">{{ win.maximized ? '−' : '+' }}</span>
        </button>
      </div>
      <span class="lgdesk-win__icon" :class="meta.tile" aria-hidden="true">
        <LgIcon :name="meta.icon" :size="14" />
      </span>
      <div class="lgdesk-win__title">
        {{ meta.title }}
        <span>{{ server.ip }}</span>
      </div>
      <div v-if="windowControls !== 'macos'" class="lgdesk-win__controls">
        <button type="button" class="lgdesk-win__ctrl" aria-label="最小化" @click.stop="emit('minimize')">
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2.2 8h11.6" /></svg>
        </button>
        <button
          type="button"
          class="lgdesk-win__ctrl"
          :aria-label="win.maximized ? '还原' : '最大化'"
          @click.stop="emit('maximize')"
        >
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <template v-if="win.maximized">
              <rect x="5.6" y="5.6" width="7.2" height="7.2" rx="1.1" />
              <path d="M3.6 10.4V4.3a1.1 1.1 0 0 1 1.1-1.1h6.1" />
            </template>
            <path v-else d="M2.4 5.9V2.4H5.9M10.1 2.4h3.5v3.5M2.4 10.1v3.5h3.5M10.1 13.6h3.5v-3.5" />
          </svg>
        </button>
        <button type="button" class="lgdesk-win__ctrl is-close" aria-label="关闭" @click.stop="emit('close')">
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="m3.2 3.2 9.6 9.6M12.8 3.2 3.2 12.8" /></svg>
        </button>
      </div>
    </header>

    <div
      class="lgdesk-win__body"
      :class="{ 'is-terminal': win.app === 'terminal', 'is-docker': win.app === 'docker' }"
    >
      <DesktopAppHost
        :app="win.app"
        :server="server"
        :session="session"
        :started-at="startedAt"
        @disconnect="emit('disconnect')"
        @close="emit('close')"
      />
    </div>
  </section>
</template>

<style scoped>
.lgdesk-win {
  position: absolute;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  border: var(--lg-border-width) solid var(--lg-border-strong);
  border-radius: var(--lg-chrome-window-radius, var(--lg-radius-md));
  background: var(--lg-bg);
  box-shadow: var(--lg-shadow-window, var(--lg-shadow-lg));
  outline: none;
  transition:
    box-shadow var(--lg-dur-base) var(--lg-ease),
    opacity var(--lg-dur-base) var(--lg-ease);
}

.lgdesk-win.is-active {
  border-color: color-mix(in srgb, var(--lg-primary) 36%, var(--lg-border-strong));
}

.lgdesk-win.is-minimized {
  display: none;
}

.lgdesk-win.is-maximized {
  inset: calc(var(--desk-max-top, 0px) + 6px) 6px calc(var(--desk-max-bottom, 54px) + 6px) 6px;
  width: auto;
  height: auto;
  border-radius: var(--lg-radius-sm);
}

.lgdesk-win__bar {
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  gap: 8px;
  height: var(--lg-chrome-window-bar-height, 44px);
  padding: 0 4px 0 10px;
  border-bottom: var(--lg-border-width) solid var(--lg-border);
  background: var(--lg-surface-2);
  cursor: grab;
  touch-action: none;
}

.lgdesk-win__bar:active {
  cursor: grabbing;
}

.lgdesk-win__icon {
  display: grid;
  flex: 0 0 auto;
  place-items: center;
  width: 22px;
  height: 22px;
  border-radius: 6px;
}

.lgdesk-win__bar.is-macos-controls {
  gap: 10px;
  padding-left: 12px;
}

.lgdesk-win__traffic {
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  gap: 8px;
}

.lgdesk-win__light {
  display: grid;
  place-items: center;
  width: var(--lg-chrome-traffic-size, 12px);
  height: var(--lg-chrome-traffic-size, 12px);
  padding: 0;
  border: 0;
  border-radius: 999px;
  color: rgba(0, 0, 0, 0.55);
  font-size: 9px;
  line-height: 1;
  cursor: default;
}

.lgdesk-win__light span {
  opacity: 0;
  transition: opacity var(--lg-dur-fast) var(--lg-ease);
}

.lgdesk-win__traffic:hover .lgdesk-win__light span,
.lgdesk-win__light:focus-visible span {
  opacity: 1;
}

.lgdesk-win__light.is-close {
  background: #ff5f57;
}

.lgdesk-win__light.is-min {
  background: #febc2e;
}

.lgdesk-win__light.is-max {
  background: #28c840;
}

.lgdesk-win__light:focus-visible {
  outline: 2px solid var(--lg-focus);
  outline-offset: 2px;
}

.lgdesk-win__title {
  display: flex;
  flex: 1;
  align-items: baseline;
  gap: 7px;
  min-width: 0;
  overflow: hidden;
  color: var(--lg-text);
  font-size: var(--lg-fs-sm);
  font-weight: 600;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.lgdesk-win__title span {
  color: var(--lg-text-muted);
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-label);
  font-weight: 400;
}

.lgdesk-win__grip {
  position: absolute;
  right: 4px;
  bottom: 4px;
  z-index: 21;
  width: 11px;
  height: 11px;
  background-image: repeating-linear-gradient(
    135deg,
    transparent 0 3px,
    var(--lg-border-strong) 3px 4px
  );
  opacity: 0.55;
  pointer-events: none;
}

.lgdesk-win__resize {
  position: absolute;
  z-index: 20;
}

.lgdesk-win__resize.is-n,
.lgdesk-win__resize.is-s {
  right: 8px;
  left: 8px;
  height: 5px;
}

.lgdesk-win__resize.is-n {
  top: 0;
  cursor: n-resize;
}

.lgdesk-win__resize.is-s {
  bottom: 0;
  cursor: s-resize;
}

.lgdesk-win__resize.is-e,
.lgdesk-win__resize.is-w {
  top: 8px;
  bottom: 8px;
  width: 5px;
}

.lgdesk-win__resize.is-e {
  right: 0;
  cursor: e-resize;
}

.lgdesk-win__resize.is-w {
  left: 0;
  cursor: w-resize;
}

.lgdesk-win__resize.is-ne,
.lgdesk-win__resize.is-nw,
.lgdesk-win__resize.is-se,
.lgdesk-win__resize.is-sw {
  width: 10px;
  height: 10px;
}

.lgdesk-win__resize.is-ne {
  top: 0;
  right: 0;
  cursor: ne-resize;
}

.lgdesk-win__resize.is-nw {
  top: 0;
  left: 0;
  cursor: nw-resize;
}

.lgdesk-win__resize.is-se {
  right: 0;
  bottom: 0;
  cursor: se-resize;
}

.lgdesk-win__resize.is-sw {
  bottom: 0;
  left: 0;
  cursor: sw-resize;
}

.lgdesk-win__controls {
  position: relative;
  z-index: 30;
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  gap: 2px;
}

.lgdesk-win__ctrl {
  display: grid;
  place-items: center;
  width: 40px;
  height: 36px;
  padding: 0;
  border: 0;
  border-radius: var(--lg-radius-sm);
  background: transparent;
  color: var(--lg-text-muted);
  cursor: pointer;
}

.lgdesk-win__ctrl:hover {
  background: var(--lg-hover);
  color: var(--lg-text);
}

.lgdesk-win__ctrl.is-close:hover {
  background: var(--lg-danger);
  color: #fff;
}

.lgdesk-win__ctrl svg {
  width: var(--lg-win-ctrl-icon, 17px);
  height: var(--lg-win-ctrl-icon, 17px);
  fill: none;
  stroke: currentColor;
  stroke-width: 1.45;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.lgdesk-win__body {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow: auto;
  background: var(--lg-bg);
  container-type: inline-size;
}

.lgdesk-win__body.is-terminal {
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.lgdesk-win__body.is-terminal :deep(.lgapp-terminal) {
  flex: 1 1 auto;
  height: auto;
}

.lgdesk-win__body.is-docker {
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

@media (max-width: 719px) {
  .lgdesk-win,
  .lgdesk-win.is-maximized {
    inset: calc(var(--desk-max-top, 0px) + 6px) 6px calc(var(--desk-max-bottom, 54px) + 6px) 6px;
    width: auto !important;
    height: auto !important;
    border-radius: var(--lg-radius-sm);
  }

  .lgdesk-win__resize,
  .lgdesk-win__grip {
    display: none;
  }
}
</style>
