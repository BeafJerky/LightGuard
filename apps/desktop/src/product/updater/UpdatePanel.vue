<script setup lang="ts">
import { computed, ref } from 'vue';
import { LgButton, LgProgress, LgTag } from '@lightguard/lightui';
import { APP_VERSION } from '../data';
import { flushSettings } from '../store';
import { confirm, toast } from '../ui';
import { gateMessage, updateGate } from './gate';
import ReleaseNotes from './ReleaseNotes.vue';
import { updateController } from './index';

const state = updateController.state;
const localDeferred = ref(false);
const deferring = ref(false);
// 本次会话的「稍后」之外，还要承接 Rust 跨重启保留的标记。
const deferred = computed(() => localDeferred.value || state.info?.deferred === true);

const canCheck = computed(
  () => !['checking', 'downloading', 'ready', 'installing'].includes(state.phase),
);

const checkLabel = computed(() => {
  if (state.phase === 'checking') return '检查中…';
  if (state.phase === 'ready') return '已就绪';
  return '检查更新';
});

const percent = computed(() => {
  const { downloaded, total } = state.progress;
  if (!total || total <= 0) return 0;
  return Math.min(100, Math.round((downloaded / total) * 100));
});

function formatBytes(bytes?: number) {
  if (!bytes || bytes <= 0) return '—';
  const units = ['B', 'KB', 'MB', 'GB'];
  const index = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  return `${(bytes / 1024 ** index).toFixed(index === 0 ? 0 : 1)} ${units[index]}`;
}

function formatDate(value?: string) {
  if (!value) return '';
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleDateString('zh-CN');
}

async function checkNow() {
  localDeferred.value = false;
  // Rust 的 update_check 直接读已落盘的设置，先把刚选好、还在防抖队列里的更新源刷进去。
  await flushSettings();
  await updateController.check({ manual: true });
}

async function deferUpdate() {
  if (deferring.value) return;
  deferring.value = true;
  try {
    await updateController.defer();
    localDeferred.value = true;
    toast({ title: '已保留更新包', message: '下次启动仍可安装。', tone: 'info' });
  } catch {
    toast({ title: '无法记录稍后安装', message: '请直接重启安装。', tone: 'warning' });
  } finally {
    deferring.value = false;
  }
}

async function confirmInstall() {
  const gate = updateGate();
  const message = gateMessage(gate);
  if (!message) return true;
  return confirm({
    title: '安装更新',
    message,
    confirmLabel: '继续安装',
    tone: 'danger',
  });
}

async function downloadNow() {
  if (!(await confirmInstall())) return;
  await updateController.download();
}

async function installNow() {
  if (!(await confirmInstall())) return;
  const installed = await updateController.install();
  if (!installed) return;
  await relaunchIntoUpdate();
}

async function relaunchIntoUpdate() {
  try {
    const { relaunch } = await import('@tauri-apps/plugin-process');
    await relaunch();
  } catch {
    updateController.reportRelaunchFailure();
  }
}

async function retryLastAction() {
  if (state.failedAction === 'install') return installNow();
  if (state.failedAction === 'relaunch') return relaunchIntoUpdate();
  if (state.failedAction === 'download') return downloadNow();
  return checkNow();
}

// 网络失败时 Rust 已经试过官方与镜像，界面上要说清楚，避免用户以为重试就是换源。
const retryHint = computed(() =>
  state.error?.kind === 'network' ? '已尝试直连与镜像，可在下方手动下载。' : '',
);

const releaseUrl = 'https://github.com/BeafJerky/LightGuard/releases';

const PROXIES = [
  { label: 'wget.la', prefix: 'https://wget.la/' },
  { label: 'gh-proxy', prefix: 'https://gh-proxy.com/' },
  { label: 'boki', prefix: 'https://github.boki.moe/' },
  { label: 'ghfast', prefix: 'https://ghfast.top/' },
  { label: 'gh-proxy.org', prefix: 'https://gh-proxy.org/' },
  { label: 'ghproxy.net', prefix: 'https://ghproxy.net/' },
  { label: 'ghproxy.vip', prefix: 'https://ghproxy.vip/' },
  { label: 'fastgit', prefix: 'https://fastgit.cc/' },
];

// 清单可能来自直连或代理镜像；镜像清单的 url 已经带前缀，先还原成 GitHub 原始地址，
// 否则会拼出 `https://gh-proxy.com/https://gh-proxy.com/...`。
function directAssetUrl(value?: string) {
  if (!value) return '';
  const index = value.indexOf('https://github.com/');
  return index >= 0 ? value.slice(index) : '';
}

const proxyLinks = computed(() => {
  const url = directAssetUrl(state.info?.url);
  if (!url) return [];
  return PROXIES.map((proxy) => ({ label: proxy.label, href: `${proxy.prefix}${url}` }));
});

async function openExternal(url: string) {
  try {
    // 动态导入：Web 预览也会加载本面板，静态导入会把 opener 插件一起拉进来。
    const { openUrl } = await import('@tauri-apps/plugin-opener');
    await openUrl(url);
  } catch {
    toast({
      title: '无法打开发布页',
      message: '请手动在浏览器中打开 GitHub Releases，或使用下方的备用下载链接。',
      tone: 'error',
    });
  }
}
</script>

<template>
  <div class="update-panel">
    <div class="update-panel__row">
      <div class="setting-text">
        <strong>自动更新</strong>
        <span v-if="state.phase === 'idle'">启动后自动检查；当前版本 v{{ APP_VERSION }}</span>
        <span v-else-if="state.phase === 'checking'">正在检查更新…</span>
        <span v-else-if="state.phase === 'up-to-date'">已是最新版本。</span>
        <span v-else-if="state.phase === 'available'">发现新版本，确认后下载。</span>
        <span v-else-if="state.phase === 'downloading'">正在下载并校验更新包…</span>
        <span v-else-if="state.phase === 'ready'">更新包已就绪，重启后安装。</span>
        <span v-else-if="state.phase === 'installing'">正在安装，应用即将重启…</span>
        <span v-else-if="state.phase === 'error'">更新失败。</span>
      </div>
      <div class="update-panel__actions">
        <LgButton
          size="small"
          :disabled="!canCheck"
          @click="checkNow"
        >
          {{ checkLabel }}
        </LgButton>
      </div>
    </div>

    <div
      v-if="state.info && ['available', 'downloading', 'ready', 'installing'].includes(state.phase)"
      class="update-panel__body"
    >
      <div class="update-panel__headline">
        <strong>v{{ state.info.version }}</strong>
        <LgTag size="small" :bordered="false" type="info">可更新</LgTag>
        <span v-if="state.info.date">{{ formatDate(state.info.date) }}</span>
        <span v-if="state.info.size">{{ formatBytes(state.info.size) }}</span>
      </div>
      <ReleaseNotes v-if="state.info.body && !deferred" :body="state.info.body" />
      <template v-if="state.phase === 'downloading'">
        <LgProgress :percentage="percent" :height="6" />
        <span class="update-panel__progress">
          {{ formatBytes(state.progress.downloaded) }}
          <template v-if="state.progress.total"> / {{ formatBytes(state.progress.total) }}</template>
        </span>
        <div class="update-panel__actions">
          <LgButton size="small" @click="updateController.cancel()">取消</LgButton>
        </div>
      </template>
      <div v-if="state.phase === 'available'" class="update-panel__actions">
        <LgButton size="small" type="primary" @click="downloadNow">下载并安装</LgButton>
      </div>
      <div v-else-if="state.phase === 'ready'" class="update-panel__actions">
        <LgButton v-if="!deferred" size="small" :disabled="deferring" @click="deferUpdate">
          稍后
        </LgButton>
        <LgButton size="small" type="primary" @click="installNow">重启并安装</LgButton>
      </div>
      <div v-else-if="state.phase === 'installing'" class="update-panel__actions">
        <LgButton size="small" disabled>正在安装…</LgButton>
      </div>
    </div>

    <div v-if="state.phase === 'error'" class="update-panel__error" role="alert">
      <span>{{ state.error?.message }}</span>
      <div class="update-panel__actions">
        <LgButton size="small" @click="retryLastAction">重试</LgButton>
        <LgButton size="small" secondary @click="openExternal(releaseUrl)">打开发布页</LgButton>
        <LgButton
          v-for="link in proxyLinks"
          :key="link.href"
          size="small"
          secondary
          @click="openExternal(link.href)"
        >
          {{ link.label }} 备用下载
        </LgButton>
      </div>
      <p v-if="retryHint" class="update-panel__hint">{{ retryHint }}</p>
      <p class="update-panel__hint">
        如果清单可访问但更新包被阻断，可手动下载安装包；手动安装包同样来自 GitHub Releases。
      </p>
    </div>
  </div>
</template>

<style scoped>
.update-panel {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding-top: 12px;
  border-top: 1px solid var(--lg-border);
}

.update-panel__row,
.update-panel__headline,
.update-panel__actions {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}

.update-panel__row {
  justify-content: space-between;
}

/* SettingsPage.vue 的 .setting-text 只在它自己的 scoped 块里生效，不会穿透到本组件；
   这里按同样的值复刻一份，保证状态行与其它设置行一致。 */
.setting-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.setting-text strong {
  font-size: var(--lg-fs-body);
  font-weight: 600;
}

.setting-text span {
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  line-height: 1.5;
}

.update-panel__body,
.update-panel__error {
  display: flex;
  flex-direction: column;
  gap: var(--lg-space-10);
  padding: var(--lg-space-12);
  border: var(--lg-border-width) solid var(--lg-border);
  border-radius: var(--lg-radius-md);
  background: var(--lg-surface-soft, var(--lg-surface));
}

.update-panel__body > .update-panel__actions {
  padding-top: var(--lg-space-10);
  border-top: var(--lg-border-width) solid var(--lg-border);
}

.update-panel__error {
  color: var(--lg-danger, var(--lg-error, #c0392b));
}

.update-panel__progress,
.update-panel__hint {
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-xs, 12px);
}

.update-panel__hint {
  margin: 0;
}
</style>
