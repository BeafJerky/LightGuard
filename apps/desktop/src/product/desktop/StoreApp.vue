<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { LgButton, LgIcon, LgStatusPill } from '@lightguard/lightui';
import InfoHint from '../InfoHint.vue';
import AppIcon from '../../desktop/AppIcon.vue';
import { confirm, toast } from '../ui';
import { normalizePluginGlyph, pluginList, pluginLoading, pluginLoadError, refreshPlugins } from '../plugins/store';
import {
  installBuiltinPlugin,
  installLocalPlugin,
  setPluginEnabled,
  uninstallPlugin,
} from '../plugins/store';
import type { PluginInfo } from '../plugins/api';

const CAPABILITY_LABELS: Record<string, string> = {
  'session.read': '当前服务器数据',
  storage: '插件本地存储',
  'ui.toast': '桌面提示',
  'ui.clipboard': '剪贴板',
};

const busy = ref<string | null>(null);

const installed = computed(() => pluginList.value.filter((item) => item.installed));
const builtin = computed(() => pluginList.value.filter((item) => item.builtin));

function capabilityText(info: PluginInfo): string {
  const labels = info.manifest.capabilities
    .map((capability) => CAPABILITY_LABELS[capability] ?? capability)
    .filter(Boolean);
  return labels.length ? `需要能力：${labels.join(' · ')}` : '不需要额外能力';
}

function sourceLabel(info: PluginInfo): string {
  if (!info.installed) return '内置源';
  return info.source === 'local' ? '本地安装' : '内置源';
}

function glyphOf(info: PluginInfo) {
  return normalizePluginGlyph(info.manifest.icon);
}

async function run(key: string, task: () => Promise<void>, successTitle?: string) {
  if (busy.value) return;
  busy.value = key;
  try {
    await task();
    if (successTitle) toast({ title: successTitle, tone: 'success', duration: 2200 });
  } catch (error) {
    toast({
      title: '操作失败',
      message: error instanceof Error ? error.message : String(error),
      tone: 'warning',
    });
  } finally {
    busy.value = null;
  }
}

function install(info: PluginInfo) {
  void run(`install:${info.manifest.id}`, () => installBuiltinPlugin(info.manifest.id), `已安装「${info.manifest.name}」`);
}

function installLocal() {
  void run('install-local', () => installLocalPlugin(), '本地插件已安装');
}

function toggle(info: PluginInfo) {
  const next = !info.enabled;
  void run(
    `toggle:${info.manifest.id}`,
    () => setPluginEnabled(info.manifest.id, next),
    next ? `已启用「${info.manifest.name}」` : `已禁用「${info.manifest.name}」`,
  );
}

async function remove(info: PluginInfo) {
  if (busy.value) return;
  const ok = await confirm({
    title: `卸载「${info.manifest.name}」`,
    message: '卸载后将从桌面移除该插件，并删除插件文件与本地数据。内置应用可以随时重新安装。',
    confirmLabel: '卸载',
    tone: 'danger',
  });
  if (!ok) return;
  void run(`remove:${info.manifest.id}`, () => uninstallPlugin(info.manifest.id), `已卸载「${info.manifest.name}」`);
}

function refresh() {
  void run('refresh', () => refreshPlugins());
}

onMounted(() => {
  void refreshPlugins();
});
</script>

<template>
  <div class="lgapp store">
    <div class="lgapp-head">
      <div class="store__title">
        <h2>软件商店</h2>
        <InfoHint
          label="插件来源说明"
          text="当前支持内置源与本地 .lgp 安装包；在线插件仓库将在后续版本接入。软件商店属于基座能力，不会被卸载。"
        />
      </div>
      <div class="store__actions">
        <LgButton size="small" :loading="pluginLoading || busy === 'refresh'" @click="refresh">
          <template #icon><LgIcon name="refresh" :size="14" /></template>
          刷新
        </LgButton>
        <LgButton size="small" :loading="busy === 'install-local'" @click="installLocal">
          <template #icon><LgIcon name="folder" :size="14" /></template>
          从文件安装
        </LgButton>
      </div>
    </div>

    <p v-if="pluginLoadError" class="store__error">
      <LgIcon name="alert" :size="14" />
      {{ pluginLoadError }}
    </p>

    <section class="lgapp-section">
      <h3>已安装 <span class="store__count">{{ installed.length }}</span></h3>
      <div v-if="installed.length === 0" class="lgapp-empty">
        <strong>还没有安装插件</strong>
        <span>从下方内置应用安装，或从本地 .lgp 安装包导入。</span>
      </div>
      <div v-else class="store__list">
        <article v-for="info in installed" :key="info.manifest.id" class="store__item">
          <AppIcon :app="glyphOf(info)" :tile="info.manifest.tile" :size="34" :glyph="24" radius="md" />
          <div class="store__info">
            <div class="store__name">
              <strong>{{ info.manifest.name }}</strong>
              <span>v{{ info.manifest.version }}</span>
              <LgStatusPill
                :label="info.enabled ? '已启用' : '已禁用'"
                :tone="info.enabled ? 'online' : 'muted'"
              />
              <span class="store__source">{{ sourceLabel(info) }}</span>
            </div>
            <p>{{ info.manifest.description }}</p>
            <small>{{ capabilityText(info) }}</small>
          </div>
          <div class="store__item-actions">
            <LgButton
              size="small"
              :disabled="busy !== null"
              :loading="busy === `toggle:${info.manifest.id}`"
              @click="toggle(info)"
            >
              {{ info.enabled ? '禁用' : '启用' }}
            </LgButton>
            <LgButton
              v-if="info.builtin"
              size="small"
              :disabled="busy !== null"
              :loading="busy === `install:${info.manifest.id}`"
              @click="install(info)"
            >
              重装
            </LgButton>
            <LgButton
              size="small"
              type="error"
              ghost
              :disabled="busy !== null"
              :loading="busy === `remove:${info.manifest.id}`"
              @click="remove(info)"
            >
              卸载
            </LgButton>
          </div>
        </article>
      </div>
    </section>

    <section class="lgapp-section">
      <h3>内置应用</h3>
      <div v-if="builtin.length === 0" class="lgapp-empty">
        <strong>没有可用的内置插件</strong>
        <span>内置插件包随安装包分发，请重新安装 LightGuard。</span>
      </div>
      <div v-else class="store__list">
        <article v-for="info in builtin" :key="`builtin:${info.manifest.id}`" class="store__item">
          <AppIcon :app="glyphOf(info)" :tile="info.manifest.tile" :size="34" :glyph="24" radius="md" />
          <div class="store__info">
            <div class="store__name">
              <strong>{{ info.manifest.name }}</strong>
              <span>v{{ info.manifest.version }}</span>
              <LgStatusPill
                :label="info.installed ? (info.enabled ? '已安装' : '已安装 · 已禁用') : '未安装'"
                :tone="info.installed ? (info.enabled ? 'online' : 'warning') : 'muted'"
              />
            </div>
            <p>{{ info.manifest.description }}</p>
            <small>{{ capabilityText(info) }}</small>
          </div>
          <div class="store__item-actions">
            <LgButton
              size="small"
              type="primary"
              :disabled="info.installed || busy !== null"
              :loading="busy === `install:${info.manifest.id}`"
              @click="install(info)"
            >
              {{ info.installed ? '已安装' : '安装' }}
            </LgButton>
          </div>
        </article>
      </div>
    </section>
  </div>
</template>

<style scoped>
.store {
  gap: var(--lg-app-gap);
  padding: var(--lg-app-pad);
}

.store__title {
  display: flex;
  align-items: center;
  gap: var(--lg-space-6);
}

.store__actions {
  display: flex;
  align-items: center;
  gap: var(--lg-space-8);
}

.store__count {
  margin-left: var(--lg-space-4);
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  font-weight: 500;
}

.store__error {
  display: flex;
  align-items: center;
  gap: var(--lg-space-8);
  margin: 0;
  padding: var(--lg-space-10) var(--lg-space-12);
  border: var(--lg-border-width) solid color-mix(in srgb, var(--lg-danger) 36%, var(--lg-border));
  border-radius: var(--lg-radius-sm);
  background: var(--lg-danger-soft);
  color: var(--lg-danger);
  font-size: var(--lg-fs-sm);
}

.store__list {
  display: flex;
  flex-direction: column;
  gap: var(--lg-card-gap);
}

.store__item {
  display: flex;
  align-items: flex-start;
  gap: var(--lg-space-12);
  padding: var(--lg-card-pad-sm);
  border: var(--lg-border-width) solid var(--lg-border);
  border-radius: var(--lg-radius-md);
  background: var(--lg-surface);
}

.store__info {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: var(--lg-space-4);
  min-width: 0;
}

.store__info p {
  margin: 0;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-sm);
}

.store__info small {
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
}

.store__name {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--lg-space-8);
}

.store__name strong {
  font-size: var(--lg-fs-body);
  font-weight: 650;
}

.store__name > span:not(.store__source) {
  color: var(--lg-text-muted);
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-label);
}

.store__source {
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
}

.store__item-actions {
  display: flex;
  flex: 0 0 auto;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: var(--lg-space-8);
}

@media (max-width: 640px) {
  .store__item {
    flex-wrap: wrap;
  }

  .store__item-actions {
    width: 100%;
    justify-content: flex-start;
  }
}
</style>
