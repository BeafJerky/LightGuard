<script setup lang="ts">
import { ref } from 'vue';
import {
  LgButton,
  LgCheckbox,
  LgEmpty,
  LgIcon,
  LgModal,
  LgStatusPill,
} from '@lightguard/lightui';
import CredentialsDialog from './CredentialsDialog.vue';
import MonitorCard from './MonitorCard.vue';
import { openServerDesktop } from './router';
import { backendAvailable, retryServer, state } from './store';
import {
  monitoredServers,
  refreshMonitoredNow,
  removeMonitoredServer,
  resetMonitorRetry,
  setMonitoredServers,
} from './monitor';
import { openWizard, toast } from './ui';
import { statusLabel, statusTone } from './desktop/apps';
import type { Server } from './types';

const pickerOpen = ref(false);
const draft = ref<string[]>([]);
const retrying = ref<string[]>([]);
const credentialsFor = ref<Server | null>(null);
const refreshing = ref(false);

function openPicker() {
  const existing = new Set(state.servers.map((server) => server.id));
  draft.value = state.settings.monitoredServerIds.filter((id) => existing.has(id));
  pickerOpen.value = true;
}

function toggleDraft(id: string, checked: boolean) {
  if (checked) {
    if (!draft.value.includes(id)) draft.value = [...draft.value, id];
    return;
  }
  draft.value = draft.value.filter((item) => item !== id);
}

function savePicker() {
  setMonitoredServers(draft.value);
  pickerOpen.value = false;
  toast({
    title: '监控名单已更新',
    message: draft.value.length ? `${draft.value.length} 台服务器加入监控` : '监控名单已清空',
    tone: 'success',
  });
}

function addServerFromPicker() {
  pickerOpen.value = false;
  openWizard();
}

function onOpen(server: Server) {
  if (server.status === 'online' || server.status === 'warning') {
    openServerDesktop(server.id);
    return;
  }
  toast({ title: '无法进入桌面', message: '连接恢复后可打开服务器桌面。', tone: 'warning' });
}

async function onRetry(server: Server) {
  if (retrying.value.includes(server.id)) return;
  resetMonitorRetry(server.id);
  retrying.value = [...retrying.value, server.id];
  const updated = await retryServer(server.id);
  retrying.value = retrying.value.filter((id) => id !== server.id);
  if (!updated) return;
  if (updated.status === 'online' || updated.status === 'warning') {
    toast({ title: '重新连接成功', message: `${updated.name} 已恢复实时数据`, tone: 'success' });
  } else {
    toast({
      title: '连接仍然失败',
      message: updated.error?.message ?? '请检查网络与凭据后重试。',
      tone: 'error',
    });
  }
}

function onRemove(server: Server) {
  removeMonitoredServer(server.id);
  toast({ title: '已移出监控', message: server.name, tone: 'info' });
}

function onCredentials(server: Server) {
  credentialsFor.value = server;
}

function onCredentialsSaved() {
  const server = credentialsFor.value;
  credentialsFor.value = null;
  if (server) resetMonitorRetry(server.id);
  toast({ title: '凭据已更新', message: server ? `${server.name} 已重新连接` : '', tone: 'success' });
}

async function refreshAll() {
  if (refreshing.value || monitoredServers.value.length === 0) return;
  refreshing.value = true;
  try {
    await refreshMonitoredNow();
  } finally {
    refreshing.value = false;
  }
}
</script>

<template>
  <div class="monitor">
    <section class="monitor-toolbar" aria-label="监控操作">
      <div class="monitor-summary">
        <strong>后台持续采集</strong>
        <span>窗口最小化到托盘仍继续连接和采样</span>
        <span v-if="!backendAvailable" class="monitor-summary__note">
          真实 SSH 仅桌面版可用；当前不会自动连接。
        </span>
      </div>
      <div class="monitor-toolbar__actions">
        <LgButton
          size="small"
          :loading="refreshing"
          :disabled="monitoredServers.length === 0"
          @click="refreshAll()"
        >
          <template #icon><LgIcon name="refresh" :size="14" /></template>
          刷新
        </LgButton>
        <LgButton size="small" type="primary" @click="openPicker">
          <template #icon><LgIcon name="plus" :size="15" /></template>
          添加监控服务器
        </LgButton>
      </div>
    </section>

    <div v-if="state.servers.length === 0" class="monitor-empty">
      <LgEmpty description="还没有服务器。添加第一台服务器后即可加入监控。">
        <LgButton type="primary" @click="openWizard">
          <template #icon><LgIcon name="plus" :size="15" /></template>
          添加服务器
        </LgButton>
      </LgEmpty>
    </div>

    <div v-else-if="monitoredServers.length === 0" class="monitor-empty">
      <LgEmpty description="还没有服务器加入监控">
        <p class="monitor-empty__hint">
          选择已配置的服务器加入监控，软件运行期间会自动连接并持续采集数据。
        </p>
        <LgButton type="primary" @click="openPicker">
          <template #icon><LgIcon name="plus" :size="15" /></template>
          添加监控服务器
        </LgButton>
      </LgEmpty>
    </div>

    <section v-else class="monitor-grid" aria-label="监控服务器">
      <MonitorCard
        v-for="server in monitoredServers"
        :key="server.id"
        :server="server"
        :retrying="retrying.includes(server.id)"
        @open="onOpen"
        @retry="onRetry"
        @remove="onRemove"
        @credentials="onCredentials"
      />
    </section>

    <LgModal
      :show="pickerOpen"
      preset="card"
      class="monitor-picker"
      :bordered="false"
      :mask-closable="false"
      :close-on-esc="true"
      title="选择监控服务器"
      @update:show="(value: boolean) => { if (!value) pickerOpen = false; }"
    >
      <div class="monitor-picker__body">
        <p class="monitor-picker__hint">
          选中的服务器会在软件运行期间自动连接并持续采集数据；窗口最小化到托盘时仍继续。
        </p>
        <div v-if="state.servers.length === 0" class="monitor-picker__empty">
          <p>还没有已配置的服务器。</p>
          <LgButton size="small" type="primary" @click="addServerFromPicker">添加服务器</LgButton>
        </div>
        <ul v-else class="monitor-picker__list">
          <li v-for="server in state.servers" :key="server.id">
            <label class="monitor-picker__row">
              <LgCheckbox
                :checked="draft.includes(server.id)"
                @update:checked="(checked: boolean) => toggleDraft(server.id, checked)"
              >
                <span class="monitor-picker__name">{{ server.name }}</span>
              </LgCheckbox>
              <span class="monitor-picker__addr">
                {{ server.ip }}:{{ server.port }} · {{ server.group || '未分组' }}
              </span>
              <LgStatusPill
                :label="statusLabel(server.status)"
                :tone="statusTone(server.status)"
              />
            </label>
          </li>
        </ul>
      </div>
      <template #footer>
        <div class="monitor-picker__actions">
          <LgButton size="small" @click="pickerOpen = false">取消</LgButton>
          <LgButton size="small" type="primary" @click="savePicker">
            保存（已选 {{ draft.length }} 台）
          </LgButton>
        </div>
      </template>
    </LgModal>

    <CredentialsDialog
      :server="credentialsFor"
      @close="credentialsFor = null"
      @saved="onCredentialsSaved"
    />
  </div>
</template>

<style scoped>
.monitor {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.monitor-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 12px;
  border: 1px solid var(--lg-border);
  border-radius: var(--lg-radius-md);
  background: var(--lg-surface);
}

.monitor-summary {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
}

.monitor-summary strong {
  color: var(--lg-text);
  font-size: var(--lg-fs-body);
  font-weight: 650;
}

.monitor-summary span {
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
}

.monitor-summary__note {
  color: var(--lg-warning) !important;
}

.monitor-toolbar__actions {
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  gap: 8px;
}

.monitor-empty {
  padding: 46px 16px;
  border: 1px dashed var(--lg-border-strong);
  border-radius: var(--lg-radius-lg);
  background: color-mix(in srgb, var(--lg-surface) 62%, transparent);
}

.monitor-empty__hint {
  margin: 0 0 10px;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  line-height: 1.6;
}

.monitor-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(360px, 1fr));
  gap: 13px;
}

.monitor-picker__body {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.monitor-picker__hint {
  margin: 0;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  line-height: 1.6;
}

.monitor-picker__empty {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 12px;
  border: 1px dashed var(--lg-border-strong);
  border-radius: var(--lg-radius-sm);
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-sm);
}

.monitor-picker__empty p {
  margin: 0;
}

.monitor-picker__list {
  display: flex;
  max-height: 320px;
  flex-direction: column;
  gap: 6px;
  margin: 0;
  padding: 0;
  overflow: auto;
  list-style: none;
}

.monitor-picker__row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 4px 12px;
  padding: 9px 11px;
  border: 1px solid var(--lg-border);
  border-radius: var(--lg-radius-sm);
  background: var(--lg-surface-2);
}

.monitor-picker__name {
  color: var(--lg-text);
  font-size: var(--lg-fs-body);
  font-weight: 600;
}

.monitor-picker__addr {
  grid-column: 1 / 2;
  padding-left: 24px;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
  overflow-wrap: anywhere;
}

.monitor-picker__row :deep(.n-checkbox) {
  grid-column: 1 / 2;
}

.monitor-picker__row :deep(.lg-status-pill) {
  grid-column: 2 / 3;
  grid-row: 1 / 2;
}

.monitor-picker__actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}

@media (max-width: 760px) {
  .monitor-toolbar {
    align-items: stretch;
    flex-wrap: wrap;
  }

  .monitor-toolbar__actions {
    flex: 1 1 auto;
    justify-content: flex-end;
  }
}

@media (max-width: 540px) {
  .monitor-grid {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
