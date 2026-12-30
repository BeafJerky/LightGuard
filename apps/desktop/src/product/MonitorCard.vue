<script setup lang="ts">
import { computed } from 'vue';
import { LgButton, LgIcon, LgSparkline, LgStatusPill } from '@lightguard/lightui';
import type { Server } from './types';
import { formatRate } from './data';

const props = defineProps<{ server: Server; retrying?: boolean }>();

const emit = defineEmits<{
  open: [server: Server];
  retry: [server: Server];
  remove: [server: Server];
  credentials: [server: Server];
}>();

const alive = computed(() => props.server.status === 'online' || props.server.status === 'warning');
const connecting = computed(() => props.server.status === 'connecting');

const pill = computed(() => {
  switch (props.server.status) {
    case 'online':
      return { label: '在线', tone: 'online' as const };
    case 'warning':
      return { label: '需关注', tone: 'warning' as const };
    case 'connecting':
      return { label: '连接中', tone: 'info' as const };
    case 'error':
      return { label: '连接失败', tone: 'danger' as const };
    default:
      return { label: '已离线', tone: 'muted' as const };
  }
});

const cpuSeries = computed(() => props.server.history.cpu.slice(-48));
const memSeries = computed(() => props.server.history.mem.slice(-48));
const netSeries = computed(() => props.server.history.net.slice(-48));

const level = (value: number, warnAt = 72, dangerAt = 88) =>
  value >= dangerAt ? 'danger' : value >= warnAt ? 'warning' : 'normal';
</script>

<template>
  <article class="monitor-card" :data-status="server.status">
    <header class="monitor-card__head">
      <div class="monitor-card__title">
        <div class="monitor-card__pills">
          <LgStatusPill :label="pill.label" :tone="pill.tone" />
          <span class="monitor-card__group">{{ server.group || '未分组' }}</span>
          <span v-if="server.needsAuth" class="monitor-card__auth">需重新认证</span>
        </div>
        <h3>{{ server.name }}</h3>
        <p>{{ server.role }} · {{ server.ip }}:{{ server.port }}</p>
      </div>
      <div class="monitor-card__actions">
        <LgButton
          v-if="!alive && !connecting"
          size="small"
          :loading="retrying"
          :disabled="retrying"
          @click="emit('retry', server)"
        >
          <template #icon><LgIcon name="refresh" :size="14" /></template>
          重试
        </LgButton>
        <LgButton
          v-if="server.needsAuth"
          size="small"
          type="warning"
          ghost
          @click="emit('credentials', server)"
        >
          更新凭据
        </LgButton>
      </div>
    </header>

    <div v-if="alive" class="monitor-card__metrics">
      <div class="monitor-metric" :data-level="level(server.metrics.cpu)">
        <div class="monitor-metric__head">
          <span>CPU</span>
          <strong>{{ server.metrics.cpu }}%</strong>
        </div>
        <div class="monitor-metric__bar"><i :style="{ width: `${server.metrics.cpu}%` }" /></div>
        <LgSparkline
          :values="cpuSeries"
          :height="30"
          :max="100"
          color="var(--lg-primary)"
          :label="`${server.name} CPU 趋势`"
        />
      </div>

      <div class="monitor-metric" :data-level="level(server.metrics.mem)">
        <div class="monitor-metric__head">
          <span>内存</span>
          <strong>{{ server.metrics.mem }}%</strong>
        </div>
        <div class="monitor-metric__bar"><i :style="{ width: `${server.metrics.mem}%` }" /></div>
        <LgSparkline
          :values="memSeries"
          :height="30"
          :max="100"
          color="var(--lg-accent)"
          :label="`${server.name} 内存趋势`"
        />
      </div>

      <div class="monitor-metric" :data-level="level(server.metrics.disk, 78, 90)">
        <div class="monitor-metric__head">
          <span>磁盘</span>
          <strong>{{ server.metrics.disk }}%</strong>
        </div>
        <div class="monitor-metric__bar"><i :style="{ width: `${server.metrics.disk}%` }" /></div>
        <p class="monitor-metric__note">{{ server.diskTotal ? `总量 ${server.diskTotal} GB` : '只读采集' }}</p>
      </div>

      <div class="monitor-metric">
        <div class="monitor-metric__head">
          <span>网络</span>
        </div>
        <div class="monitor-metric__net">
          <span><LgIcon name="arrow-down" :size="11" />{{ formatRate(server.metrics.down) }}</span>
          <span><LgIcon name="arrow-up" :size="11" />{{ formatRate(server.metrics.up) }}</span>
        </div>
        <LgSparkline
          :values="netSeries"
          :height="30"
          color="var(--lg-info)"
          :label="`${server.name} 网络下行趋势`"
        />
      </div>
    </div>

    <div v-else class="monitor-card__idle">
      <LgIcon :name="connecting ? 'refresh' : 'alert'" :size="15" />
      <span v-if="connecting">正在自动连接…</span>
      <span v-else-if="server.needsAuth">认证失败，请更新凭据后自动恢复。</span>
      <span v-else>{{ server.error?.message ?? '等待自动重连…' }}</span>
    </div>

    <div v-if="server.warning" class="monitor-card__notice is-warning">
      <strong>需要关注</strong>
      <span>{{ server.warning }}</span>
    </div>

    <footer class="monitor-card__foot">
      <span class="monitor-card__meta">
        <LgIcon name="wifi" :size="12" />
        {{ alive ? `${server.latency} ms` : '—' }}
      </span>
      <span class="monitor-card__meta">
        <LgIcon name="clock" :size="12" />
        {{ server.lastSync }}
      </span>
      <span class="monitor-card__spacer" />
      <LgButton @click="emit('remove', server)">移出监控</LgButton>
      <LgButton
        type="primary"
        :disabled="!alive"
        :title="alive ? undefined : '连接恢复后可进入桌面'"
        @click="emit('open', server)"
      >
        进入桌面
      </LgButton>
    </footer>
  </article>
</template>

<style scoped>
.monitor-card {
  display: flex;
  flex-direction: column;
  gap: var(--lg-card-gap);
  padding: var(--lg-card-pad);
  border: 1px solid var(--lg-border);
  border-radius: var(--lg-radius-lg);
  background: var(--lg-surface);
  box-shadow: var(--lg-shadow-card, var(--lg-shadow-sm));
  transition:
    border-color var(--lg-dur-base) var(--lg-ease),
    box-shadow var(--lg-dur-base) var(--lg-ease);
}

.monitor-card:hover {
  border-color: var(--lg-border-strong);
  box-shadow: var(--lg-shadow-lg);
}

.monitor-card[data-status='error'] {
  border-color: color-mix(in srgb, var(--lg-danger) 34%, var(--lg-border));
}

.monitor-card[data-status='warning'] {
  border-color: color-mix(in srgb, var(--lg-warning) 32%, var(--lg-border));
}

.monitor-card__head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
}

.monitor-card__title {
  min-width: 0;
}

.monitor-card__pills {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}

.monitor-card__group,
.monitor-card__auth {
  padding: 2px 7px;
  border-radius: var(--lg-radius-full);
  background: var(--lg-hover);
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
}

.monitor-card__auth {
  background: var(--lg-warning-soft);
  color: var(--lg-warning);
}

.monitor-card__title h3 {
  margin: 7px 0 0;
  font-size: var(--lg-fs-title);
  font-weight: 650;
  letter-spacing: 0.01em;
}

.monitor-card__title p {
  margin: 2px 0 0;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  overflow-wrap: anywhere;
}

.monitor-card__actions {
  display: flex;
  flex: 0 0 auto;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 6px;
}

.monitor-card__metrics {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--lg-space-10);
}

.monitor-metric {
  display: flex;
  flex-direction: column;
  gap: var(--lg-space-6);
  min-width: 0;
  padding: var(--lg-tile-pad-y) var(--lg-tile-pad-x);
  border: 1px solid var(--lg-border);
  border-radius: var(--lg-radius-sm);
  background: var(--lg-bg-soft);
  box-shadow:
    inset 0 1px 0 color-mix(in srgb, var(--lg-surface) 72%, transparent),
    0 1px 2px color-mix(in srgb, var(--lg-shadow-color) 35%, transparent);
}

.monitor-metric__head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
  font-size: var(--lg-fs-label);
  color: var(--lg-text-muted);
}

.monitor-metric__head span {
  white-space: nowrap;
}

.monitor-metric__head strong {
  color: var(--lg-text);
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-sm);
  font-weight: 600;
}

.monitor-metric__bar {
  height: 4px;
  overflow: hidden;
  border-radius: var(--lg-radius-full);
  background: var(--lg-surface-3, var(--lg-hover));
}

.monitor-metric__bar i {
  display: block;
  height: 100%;
  border-radius: var(--lg-radius-full);
  background: var(--lg-primary);
  transition: width var(--lg-dur-base) var(--lg-ease);
}

.monitor-metric[data-level='warning'] .monitor-metric__bar i {
  background: var(--lg-warning);
}

.monitor-metric[data-level='danger'] .monitor-metric__bar i {
  background: var(--lg-danger);
}

.monitor-metric__net {
  display: flex;
  gap: 10px;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-label);
  font-variant-numeric: tabular-nums;
}

.monitor-metric__net span {
  display: inline-flex;
  align-items: center;
  gap: 3px;
}

.monitor-metric__note {
  margin: 0;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
}

.monitor-card__idle {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 14px 12px;
  border: 1px dashed var(--lg-border-strong);
  border-radius: var(--lg-radius-sm);
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
}

.monitor-card__notice {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 8px 10px;
  border-radius: var(--lg-radius-sm);
  background: var(--lg-warning-soft);
  color: var(--lg-warning);
  font-size: var(--lg-fs-sm);
}

.monitor-card__notice strong {
  font-size: var(--lg-fs-label);
}

.monitor-card__notice.is-error {
  background: var(--lg-danger-soft);
  color: var(--lg-danger);
}

.monitor-card__foot {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-top: auto;
  padding-top: 12px;
  border-top: 1px solid var(--lg-border);
}

.monitor-card__foot :deep(.n-button) {
  min-width: 96px;
  font-weight: 600;
}

.monitor-card__meta {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
  font-variant-numeric: tabular-nums;
}

.monitor-card__spacer {
  flex: 1 1 auto;
}

@media (max-width: 520px) {
  .monitor-card__metrics {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
