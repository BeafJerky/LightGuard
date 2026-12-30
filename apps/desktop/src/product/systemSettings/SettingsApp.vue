<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from 'vue';
import { LgButton, LgIcon, LgInput, LgModal, LgSwitch } from '@lightguard/lightui';
import type { Server } from '../types';
import { toSshError } from '../ssh';
import { ensureSudoElevation } from '../sudoElevation';
import { confirm, toast } from '../ui';
import {
  systemSettingsApi,
  type ApplySettingsResult,
  type SystemSettingsApi,
  type SystemSettingsKind,
  type SystemSettingsSnapshot,
} from './api';

type SectionKey = 'host' | 'dns' | 'ssh' | 'kernel';
type AdvancedSection = 'ssh' | 'kernel';

const props = defineProps<{ server: Server; api?: SystemSettingsApi }>();
const api = computed(() => props.api ?? systemSettingsApi);

const loading = ref(true);
const error = ref('');
const snapshot = ref<SystemSettingsSnapshot | null>(null);
const active = ref<SectionKey>('host');
const advancedUnlocked = ref(false);
const advancedGateOpen = ref(false);
const busy = ref<SystemSettingsKind | ''>('');
const actionError = ref('');

const hostForm = reactive({ hostname: '', timezone: '', ntp: false });
const dnsInput = ref('');
const sshForm = reactive({
  port: '22',
  permitRootLogin: 'prohibit-password',
  passwordAuthentication: true,
  pubkeyAuthentication: true,
});
const kernelForm = reactive({ swappiness: '60', bbr: false });
const swapSize = ref('2048');

const SSH_PERMIT_OPTIONS = [
  { value: 'prohibit-password', label: '仅密钥允许 root 登录（推荐）' },
  { value: 'no', label: '禁止 root 登录' },
  { value: 'yes', label: '允许 root 登录（含密码）' },
];

function hydrate(value: SystemSettingsSnapshot) {
  hostForm.hostname = value.hostname;
  hostForm.timezone = value.timezone;
  hostForm.ntp = value.ntpEnabled;
  dnsInput.value = value.dns.servers.join(', ');
  sshForm.port = String(value.ssh.port);
  sshForm.permitRootLogin = value.ssh.permitRootLogin;
  sshForm.passwordAuthentication = value.ssh.passwordAuthentication;
  sshForm.pubkeyAuthentication = value.ssh.pubkeyAuthentication;
  kernelForm.swappiness = String(value.kernel.swappiness);
  kernelForm.bbr = value.kernel.bbrEnabled;
  if (!value.swap.managedExists) swapSize.value = '2048';
}

async function load(): Promise<void> {
  loading.value = true;
  error.value = '';
  try {
    const next = await api.value.get(props.server.id);
    snapshot.value = next;
    hydrate(next);
  } catch (raw) {
    error.value = toSshError(raw).message;
  } finally {
    loading.value = false;
  }
}

function selectRegular(section: Exclude<SectionKey, AdvancedSection>) {
  active.value = section;
  advancedUnlocked.value = false;
  actionError.value = '';
}

function openAdvancedGate() {
  advancedGateOpen.value = true;
}

function confirmAdvanced() {
  advancedGateOpen.value = false;
  advancedUnlocked.value = true;
  active.value = 'ssh';
  actionError.value = '';
}

function switchAdvanced(section: AdvancedSection) {
  if (!advancedUnlocked.value) return;
  active.value = section;
  actionError.value = '';
}

async function runApply(
  kind: SystemSettingsKind,
  payload: Record<string, unknown>,
): Promise<ApplySettingsResult | null> {
  if (busy.value) return null;
  busy.value = kind;
  actionError.value = '';
  try {
    try {
      return await api.value.apply(props.server.id, kind, payload);
    } catch (raw) {
      const failure = toSshError(raw);
      if (failure.code !== 'SUDO_REQUIRED') {
        actionError.value = failure.message;
        return null;
      }
    }
    let elevation;
    try {
      elevation = await ensureSudoElevation(
        props.server.id,
        '修改远程系统设置需要服务器账号的 sudo 权限，验证后将继续。',
      );
    } catch (raw) {
      actionError.value = toSshError(raw).message;
      return null;
    }
    if (!elevation) {
      actionError.value = '已取消 sudo 提权';
      return null;
    }
    try {
      return await api.value.apply(props.server.id, kind, payload);
    } catch (raw) {
      actionError.value = toSshError(raw).message;
      return null;
    }
  } finally {
    busy.value = '';
  }
}

async function finishApply(kind: SystemSettingsKind, payload: Record<string, unknown>) {
  const result = await runApply(kind, payload);
  if (!result) return;
  toast({ title: result.message, tone: 'success', duration: 4200 });
  await load();
}

const hostDirty = computed(() => {
  const current = snapshot.value;
  if (!current) return false;
  return (
    hostForm.hostname.trim() !== current.hostname ||
    hostForm.timezone !== current.timezone ||
    hostForm.ntp !== current.ntpEnabled
  );
});

const dnsServers = computed(() =>
  dnsInput.value
    .split(/[\s,，]+/)
    .map((item) => item.trim())
    .filter(Boolean),
);
const dnsDirty = computed(() => {
  const current = snapshot.value;
  if (!current) return false;
  return dnsServers.value.join('\u0000') !== current.dns.servers.join('\u0000');
});

const sshDirty = computed(() => {
  const current = snapshot.value;
  if (!current) return false;
  return (
    String(current.ssh.port) !== sshForm.port.trim() ||
    current.ssh.permitRootLogin !== sshForm.permitRootLogin ||
    current.ssh.passwordAuthentication !== sshForm.passwordAuthentication ||
    current.ssh.pubkeyAuthentication !== sshForm.pubkeyAuthentication
  );
});

const kernelDirty = computed(() => {
  const current = snapshot.value;
  if (!current) return false;
  return (
    String(current.kernel.swappiness) !== kernelForm.swappiness.trim() ||
    current.kernel.bbrEnabled !== kernelForm.bbr
  );
});

async function saveHost() {
  if (!snapshot.value || !hostDirty.value) return;
  const hostname = hostForm.hostname.trim();
  if (!/^[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?$/.test(hostname)) {
    actionError.value = '主机名需为 1–63 位字母、数字或连字符，且不能以连字符开头或结尾';
    return;
  }
  if (!hostForm.timezone) {
    actionError.value = '请选择时区';
    return;
  }
  await finishApply('host', {
    hostname,
    timezone: hostForm.timezone,
    ntp: hostForm.ntp,
  });
}

async function saveDns() {
  if (!snapshot.value || !dnsDirty.value) return;
  const servers = dnsServers.value;
  if (servers.length === 0) {
    actionError.value = '至少填写一个 DNS 服务器';
    return;
  }
  if (servers.length > 3) {
    actionError.value = '最多配置 3 个 DNS 服务器';
    return;
  }
  await finishApply('dns', { servers });
}

async function saveSsh() {
  if (!snapshot.value || !sshDirty.value) return;
  const port = Number(sshForm.port);
  if (!Number.isInteger(port) || port < 1 || port > 65535) {
    actionError.value = 'SSH 端口需为 1–65535 的整数';
    return;
  }
  if (!sshForm.passwordAuthentication && !sshForm.pubkeyAuthentication) {
    actionError.value = '密码登录与公钥登录不能同时关闭';
    return;
  }
  await finishApply('ssh', {
    port,
    permitRootLogin: sshForm.permitRootLogin,
    passwordAuthentication: sshForm.passwordAuthentication,
    pubkeyAuthentication: sshForm.pubkeyAuthentication,
  });
}

async function saveKernel() {
  if (!snapshot.value || !kernelDirty.value) return;
  const swappiness = Number(kernelForm.swappiness);
  if (!Number.isInteger(swappiness) || swappiness < 0 || swappiness > 100) {
    actionError.value = 'swappiness 需为 0–100 的整数';
    return;
  }
  if (kernelForm.bbr && !snapshot.value.kernel.bbrSupported) {
    actionError.value = '当前内核不支持 BBR';
    return;
  }
  await finishApply('kernel', { swappiness, bbr: kernelForm.bbr });
}

async function createSwap() {
  if (!snapshot.value) return;
  const sizeMb = Number(swapSize.value);
  if (!Number.isInteger(sizeMb) || sizeMb < 256 || sizeMb > 65536) {
    actionError.value = 'Swap 大小需为 256–65536 MB 的整数';
    return;
  }
  await finishApply('swap.create', { sizeMb });
}

async function removeSwap() {
  if (!snapshot.value) return;
  const confirmed = await confirm({
    title: '移除 /swapfile',
    message: '将关闭并删除 /swapfile，同时清理 fstab 中的 LightGuard swap 记录。此操作不可恢复。',
    confirmLabel: '移除 Swap',
    tone: 'danger',
  });
  if (!confirmed) return;
  await finishApply('swap.remove', {});
}

function formatMb(value: number): string {
  if (value >= 1024) return `${(value / 1024).toFixed(value % 1024 === 0 ? 0 : 1)} GB`;
  return `${value} MB`;
}

function formatSize(mb: number): string {
  return mb === 0 ? '0' : formatMb(mb);
}

onMounted(() => {
  void load();
});

watch(
  () => props.server.id,
  () => {
    advancedUnlocked.value = false;
    advancedGateOpen.value = false;
    void load();
  },
);
</script>

<template>
  <div class="lgapp lgapp--side rs-app">
    <aside class="lgapp-nav rs-nav" aria-label="远程设置分类">
      <div class="rs-nav__group">常规</div>
      <button
        type="button"
        class="rs-nav__item"
        :class="{ 'is-active': active === 'host' }"
        @click="selectRegular('host')"
      >
        <LgIcon name="clock" :size="14" />
        系统与时间
      </button>
      <button
        type="button"
        class="rs-nav__item"
        :class="{ 'is-active': active === 'dns' }"
        @click="selectRegular('dns')"
      >
        <LgIcon name="network" :size="14" />
        DNS 解析
      </button>

      <div class="rs-nav__group rs-nav__group--advanced">
        高级
        <LgIcon :name="advancedUnlocked ? 'unlock' : 'lock'" :size="11" />
      </div>
      <template v-if="advancedUnlocked">
        <button
          type="button"
          class="rs-nav__item"
          :class="{ 'is-active': active === 'ssh' }"
          @click="switchAdvanced('ssh')"
        >
          <LgIcon name="shield" :size="14" />
          SSH 登录策略
        </button>
        <button
          type="button"
          class="rs-nav__item"
          :class="{ 'is-active': active === 'kernel' }"
          @click="switchAdvanced('kernel')"
        >
          <LgIcon name="cpu" :size="14" />
          Swap 与内核
        </button>
      </template>
      <button
        v-else
        type="button"
        class="rs-nav__item rs-nav__item--locked"
        @click="openAdvancedGate"
      >
        <LgIcon name="lock" :size="14" />
        高级设置
      </button>

      <div class="rs-nav__foot">
        <span class="rs-nav__host">{{ server.user }}@{{ server.ip }}</span>
        <span class="rs-nav__state" :class="{ 'is-active': server.elevation?.active }">
          {{ server.elevation?.active ? '已开启 sudo 提权' : '未开启 sudo 提权' }}
        </span>
      </div>
    </aside>

    <section class="lgapp-main rs-main">
      <header class="rs-head">
        <div class="rs-head__text">
          <h2>
            {{
              active === 'host'
                ? '系统与时间'
                : active === 'dns'
                  ? 'DNS 解析'
                  : active === 'ssh'
                    ? 'SSH 登录策略'
                    : 'Swap 与内核'
            }}
          </h2>
          <p>
            {{
              active === 'host'
                ? '维护远程主机名、系统时区与自动时间同步'
                : active === 'dns'
                  ? '维护 /etc/resolv.conf 中的 DNS 服务器'
                  : active === 'ssh'
                    ? '维护 sshd 端口与登录方式；修改后会自动校验并重载服务'
                    : '维护 vm.swappiness、BBR 与 LightGuard 管理的 /swapfile'
            }}
          </p>
        </div>
        <LgButton :disabled="loading || Boolean(busy)" @click="load()">
          <template #icon><LgIcon name="refresh" :size="13" /></template>
          刷新
        </LgButton>
      </header>

      <div v-if="!api.available" class="rs-empty">
        <strong>真实 SSH 仅桌面版可用</strong>
        <span>请在 LightGuard 桌面客户端中连接服务器后修改远程设置。</span>
      </div>

      <div v-else-if="loading && !snapshot" class="rs-empty">正在读取系统设置…</div>

      <div v-else-if="error && !snapshot" class="rs-error" role="alert">
        <LgIcon name="alert" :size="15" />
        <div>
          <strong>无法读取系统设置</strong>
          <span>{{ error }}</span>
        </div>
        <LgButton size="small" @click="load()">重试</LgButton>
      </div>

      <div v-else-if="snapshot" class="rs-body">
        <p v-if="error" class="rs-error" role="alert">
          <LgIcon name="alert" :size="14" />
          <span>{{ error }}</span>
        </p>

        <template v-if="active === 'host'">
          <div class="rs-card">
            <div class="rs-card__title">
              <strong>主机名</strong>
              <span>修改服务器主机名，不会自动改写 /etc/hosts。</span>
            </div>
            <div class="rs-field">
              <label for="rs-hostname">主机名</label>
              <LgInput
                v-model:value="hostForm.hostname"
                placeholder="例如 web-prod-01"
                :input-props="{ id: 'rs-hostname', 'aria-label': '主机名' }"
              />
            </div>
          </div>
          <div class="rs-card">
            <div class="rs-card__title">
              <strong>时区与时间同步</strong>
              <span v-if="snapshot.ntpEnabled">
                NTP 自动对时已开启，当前{{ snapshot.ntpSynchronized ? '已同步' : '尚未同步' }}。
              </span>
              <span v-else>NTP 自动对时已关闭。</span>
            </div>
            <div class="rs-grid">
              <div class="rs-field">
                <label for="rs-timezone">系统时区</label>
                <select id="rs-timezone" v-model="hostForm.timezone" class="rs-select" :disabled="!snapshot.timeSyncSupported">
                  <option v-for="zone in snapshot.timezones" :key="zone" :value="zone">{{ zone }}</option>
                </select>
              </div>
              <div class="rs-field rs-field--switch">
                <label>NTP 自动对时</label>
                <LgSwitch
                  :value="hostForm.ntp"
                  :disabled="!snapshot.timeSyncSupported"
                  @update:value="(value: boolean) => (hostForm.ntp = value)"
                />
              </div>
            </div>
            <p v-if="!snapshot.timeSyncSupported" class="rs-note">
              <LgIcon name="info" :size="13" />
              服务器未安装 timedatectl，暂不支持修改时区与 NTP。
            </p>
          </div>
          <p v-if="actionError" class="rs-action-error" role="alert">{{ actionError }}</p>
          <div class="rs-actions">
            <LgButton type="primary" :disabled="!hostDirty || Boolean(busy)" :loading="busy === 'host'" @click="saveHost">
              保存系统与时间
            </LgButton>
          </div>
        </template>

        <template v-else-if="active === 'dns'">
          <div class="rs-card">
            <div class="rs-card__title">
              <strong>DNS 服务器</strong>
              <span>修改会重写 /etc/resolv.conf 中的 nameserver 行，search 等其他配置保持不变。</span>
            </div>
            <div v-if="!snapshot.dns.editable" class="rs-notice">
              <LgIcon name="lock" :size="14" />
              <span>{{ snapshot.dns.reason || '当前环境不允许直接修改 /etc/resolv.conf' }}</span>
            </div>
            <div class="rs-field">
              <label for="rs-dns">DNS 服务器（逗号或换行分隔，最多 3 个）</label>
              <LgInput
                :input-props="{ id: 'rs-dns', 'aria-label': 'DNS 服务器' }"
                v-model:value="dnsInput"
                type="textarea"
                :rows="3"
                placeholder="223.5.5.5, 1.1.1.1"
                :disabled="!snapshot.dns.editable"
              />
            </div>
            <div class="rs-current">
              <span>当前生效：</span>
              <code v-for="server in snapshot.dns.servers" :key="server">{{ server }}</code>
              <span v-if="!snapshot.dns.servers.length">未读取到 nameserver</span>
            </div>
          </div>
          <p v-if="actionError" class="rs-action-error" role="alert">{{ actionError }}</p>
          <div class="rs-actions">
            <LgButton
              type="primary"
              :disabled="!snapshot.dns.editable || !dnsDirty || Boolean(busy)"
              :loading="busy === 'dns'"
              @click="saveDns"
            >
              保存 DNS 设置
            </LgButton>
          </div>
        </template>

        <template v-else-if="active === 'ssh'">
          <div class="rs-card">
            <div class="rs-card__title">
              <strong>SSH 登录策略</strong>
              <span>写入 /etc/ssh/sshd_config.d/99-lightguard.conf，保存前执行 sshd -t 并在失败时自动回滚。</span>
            </div>
            <div v-if="!snapshot.ssh.editable" class="rs-notice">
              <LgIcon name="lock" :size="14" />
              <span>{{ snapshot.ssh.reason || '当前环境无法安全修改 SSH 配置' }}</span>
            </div>
            <div class="rs-grid">
              <div class="rs-field">
                <label for="rs-ssh-port">SSH 端口</label>
                <LgInput
                  :input-props="{ id: 'rs-ssh-port', 'aria-label': 'SSH 端口' }"
                  v-model:value="sshForm.port"
                  placeholder="22"
                  :disabled="!snapshot.ssh.editable"
                />
              </div>
              <div class="rs-field">
                <label for="rs-ssh-root">root 登录</label>
                <select id="rs-ssh-root" v-model="sshForm.permitRootLogin" class="rs-select" :disabled="!snapshot.ssh.editable">
                  <option v-for="option in SSH_PERMIT_OPTIONS" :key="option.value" :value="option.value">
                    {{ option.label }}
                  </option>
                </select>
              </div>
            </div>
            <div class="rs-switches">
              <label class="rs-check">
                <LgSwitch
                  :value="sshForm.passwordAuthentication"
                  :disabled="!snapshot.ssh.editable"
                  @update:value="(value: boolean) => (sshForm.passwordAuthentication = value)"
                />
                允许密码登录
              </label>
              <label class="rs-check">
                <LgSwitch
                  :value="sshForm.pubkeyAuthentication"
                  :disabled="!snapshot.ssh.editable"
                  @update:value="(value: boolean) => (sshForm.pubkeyAuthentication = value)"
                />
                允许公钥登录
              </label>
            </div>
            <div class="rs-notice is-warning">
              <LgIcon name="alert" :size="14" />
              <span>
                修改端口不会自动修改防火墙或云安全组规则，请先放行新端口；当前 SSH 会话不会被中断，但新连接需要新端口。
              </span>
            </div>
          </div>
          <p v-if="actionError" class="rs-action-error" role="alert">{{ actionError }}</p>
          <div class="rs-actions">
            <LgButton
              type="primary"
              :disabled="!snapshot.ssh.editable || !sshDirty || Boolean(busy)"
              :loading="busy === 'ssh'"
              @click="saveSsh"
            >
              保存 SSH 登录策略
            </LgButton>
          </div>
        </template>

        <template v-else>
          <div class="rs-card">
            <div class="rs-card__title">
              <strong>内核参数</strong>
              <span>写入 /etc/sysctl.d/99-lightguard.conf 并立即生效，失败时自动恢复旧配置。</span>
            </div>
            <div class="rs-grid">
              <div class="rs-field">
                <label for="rs-swappiness">vm.swappiness（0–100）</label>
                <LgInput
                  v-model:value="kernelForm.swappiness"
                  placeholder="60"
                  :input-props="{ id: 'rs-swappiness', 'aria-label': 'swappiness' }"
                />
              </div>
              <div class="rs-field rs-field--switch">
                <label>
                  TCP BBR
                  <small v-if="!snapshot.kernel.bbrSupported">（当前内核不支持）</small>
                </label>
                <LgSwitch
                  :value="kernelForm.bbr"
                  :disabled="!snapshot.kernel.bbrSupported"
                  @update:value="(value: boolean) => (kernelForm.bbr = value)"
                />
              </div>
            </div>
            <div class="rs-current">
              <span>当前拥塞控制：</span><code>{{ snapshot.kernel.congestionControl || '—' }}</code>
              <span>默认队列：</span><code>{{ snapshot.kernel.defaultQdisc || '—' }}</code>
            </div>
          </div>

          <div class="rs-card">
            <div class="rs-card__title">
              <strong>Swap</strong>
              <span>当前总容量 {{ formatSize(snapshot.swap.totalMb) }}，空闲 {{ formatSize(snapshot.swap.freeMb) }}。</span>
            </div>
            <div v-if="snapshot.swap.swaps.length" class="rs-table" role="table" aria-label="当前 Swap">
              <div class="rs-table__row rs-table__row--head" role="row">
                <span>路径</span><span>类型</span><span>大小</span><span>已用</span>
              </div>
              <div v-for="item in snapshot.swap.swaps" :key="item.path" class="rs-table__row" role="row">
                <span class="rs-mono">{{ item.path }}</span>
                <span>{{ item.kind }}</span>
                <span>{{ formatSize(item.sizeMb) }}</span>
                <span>{{ formatSize(item.usedMb) }}</span>
              </div>
            </div>
            <p v-else class="rs-note">当前没有启用的 Swap。</p>

            <div v-if="snapshot.swap.managedInFstab && snapshot.swap.managedExists" class="rs-swap-managed">
              <div>
                <strong>/swapfile（LightGuard 管理）</strong>
                <span>
                  {{ formatSize(snapshot.swap.managedSizeMb ?? 0) }} ·
                  {{ snapshot.swap.managedActive ? '已启用' : '未启用' }}
                </span>
              </div>
              <LgButton size="small" type="error" secondary :disabled="Boolean(busy)" @click="removeSwap">
                移除 /swapfile
              </LgButton>
            </div>
            <div v-else class="rs-swap-create">
              <div class="rs-field">
                <label for="rs-swap-size">创建 Swap 文件大小（MB，256–65536）</label>
                <LgInput
                  v-model:value="swapSize"
                  placeholder="2048"
                  :disabled="Boolean(busy)"
                  :input-props="{ id: 'rs-swap-size', 'aria-label': 'Swap 大小' }"
                />
              </div>
              <LgButton type="primary" :disabled="Boolean(busy)" :loading="busy === 'swap.create'" @click="createSwap">
                创建 /swapfile
              </LgButton>
            </div>
            <p class="rs-note">
              Swap 文件固定创建在 /swapfile 并写入 /etc/fstab；只支持移除由 LightGuard 管理的 /swapfile。
            </p>
          </div>

          <p v-if="actionError" class="rs-action-error" role="alert">{{ actionError }}</p>
          <div class="rs-actions">
            <LgButton
              type="primary"
              :disabled="!kernelDirty || Boolean(busy)"
              :loading="busy === 'kernel'"
              @click="saveKernel"
            >
              保存内核参数
            </LgButton>
          </div>
        </template>
      </div>
    </section>

    <LgModal
      :show="advancedGateOpen"
      preset="card"
      class="rs-gate"
      :mask-closable="false"
      :bordered="false"
      title="启用高级设置"
      @update:show="(value: boolean) => { if (!value) advancedGateOpen = false; }"
    >
      <div class="rs-gate__body">
        <p>
          高级设置会直接修改远程系统的 SSH 登录策略、内核参数或 Swap。错误配置可能导致无法通过 SSH 连接服务器，或影响内存与网络行为。
        </p>
        <ul>
          <li>修改 SSH 端口不会自动修改防火墙或云安全组。</li>
          <li>SSH 配置会在写入后执行 sshd -t 校验与生效值核对，失败自动回滚。</li>
          <li>所有修改都会写入审计记录；Swap 删除不可恢复。</li>
        </ul>
      </div>
      <template #footer>
        <div class="rs-gate__actions">
          <LgButton size="small" @click="advancedGateOpen = false">取消</LgButton>
          <LgButton size="small" type="primary" @click="confirmAdvanced">我已了解，继续查看</LgButton>
        </div>
      </template>
    </LgModal>
  </div>
</template>

<style scoped>
.rs-app {
  flex-direction: row;
  gap: 0;
  height: 100%;
  min-height: 0;
  padding: 0;
  color: var(--lg-text);
  background: var(--lg-bg);
}

.rs-nav {
  display: flex;
  flex: 0 0 158px;
  flex-direction: column;
  align-items: stretch;
  gap: 2px;
  padding: var(--lg-space-12) var(--lg-space-10);
  border: 0;
  border-right: 1px solid var(--lg-border);
  border-radius: 0;
  background: color-mix(in srgb, var(--lg-surface) 52%, transparent);
  overflow-y: auto;
}

.rs-nav__group {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 10px 10px 4px;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
  font-weight: 600;
}

.rs-nav__group--advanced {
  margin-top: 8px;
}

.rs-nav__item {
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  justify-content: flex-start;
  gap: 8px;
  width: 100%;
  min-height: 32px;
  padding: 8px 10px;
  border: 1px solid transparent;
  border-radius: 6px;
  background: transparent;
  color: var(--lg-text-secondary);
  font: inherit;
  font-size: var(--lg-fs-sm);
  text-align: left;
  cursor: pointer;
}

.rs-nav__item:hover {
  background: var(--lg-hover);
  color: var(--lg-text);
}

.rs-nav__item.is-active:hover {
  background: var(--lg-surface);
}

.rs-nav__item.is-active {
  border-color: var(--lg-border);
  background: var(--lg-surface);
  color: var(--lg-text);
  font-weight: 600;
  box-shadow: var(--lg-shadow-sm);
}

.rs-nav__item--locked {
  color: var(--lg-text-muted);
}

.rs-nav__foot {
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin-top: auto;
  padding: 10px;
  border-top: 1px solid var(--lg-border);
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
}

.rs-nav__host {
  overflow: hidden;
  color: var(--lg-text-secondary);
  font-family: var(--lg-font-mono);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.rs-nav__state.is-active {
  color: var(--lg-primary);
}

.rs-main {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: var(--lg-card-gap);
  min-width: 0;
  min-height: 0;
  padding: var(--lg-app-pad);
  overflow-y: auto;
}

.rs-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.rs-head__text h2 {
  margin: 0;
  font-size: var(--lg-fs-title);
  font-weight: 650;
  letter-spacing: -0.01em;
}

.rs-head__text p {
  margin: 4px 0 0;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
}

.rs-body {
  display: flex;
  flex-direction: column;
  gap: 14px;
  min-width: 0;
}

.rs-card {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 18px;
  border: 1px solid var(--lg-border);
  border-radius: var(--lg-radius-lg);
  background: var(--lg-surface);
  box-shadow: var(--lg-shadow-card, var(--lg-shadow-sm));
}

.rs-card__title {
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.rs-card__title strong {
  font-size: var(--lg-fs-body);
  font-weight: 600;
}

.rs-card__title span {
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  line-height: 1.5;
}

.rs-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
}

.rs-field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  min-width: 0;
}

.rs-field label {
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-sm);
}

.rs-field label small {
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
}

.rs-field--switch {
  align-items: flex-start;
  justify-content: center;
}

.rs-select {
  width: 100%;
  height: var(--lg-control-h);
  padding: 0 12px;
  border: 1px solid var(--lg-border-strong);
  border-radius: var(--lg-radius-sm);
  background: var(--lg-surface-2);
  box-shadow: inset 0 1px 2px color-mix(in srgb, var(--lg-text) 5%, transparent);
  color: var(--lg-text);
  font: inherit;
  font-size: var(--lg-fs-sm);
}

.rs-select:focus-visible {
  outline: 2px solid var(--lg-focus);
  outline-offset: 1px;
}

.rs-switches {
  display: flex;
  flex-wrap: wrap;
  gap: 18px;
}

.rs-check {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-sm);
}

.rs-current {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
}

.rs-current code,
.rs-mono {
  padding: 1px 5px;
  border-radius: 4px;
  background: var(--lg-surface-2);
  color: var(--lg-text-secondary);
  font-family: var(--lg-font-mono);
  font-size: var(--lg-fs-label);
}

.rs-notice,
.rs-note {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  margin: 0;
  padding: 8px 10px;
  border-radius: var(--lg-radius-sm);
  background: color-mix(in srgb, var(--lg-info) 10%, transparent);
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-sm);
  line-height: 1.5;
}

.rs-notice.is-warning {
  background: var(--lg-warning-soft);
  color: var(--lg-text-secondary);
}

.rs-note {
  padding: 0;
  background: transparent;
  color: var(--lg-text-muted);
}

.rs-actions {
  display: flex;
  justify-content: flex-end;
}

.rs-action-error {
  margin: 0;
  color: var(--lg-danger);
  font-size: var(--lg-fs-sm);
}

.rs-error {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  margin: 0;
  padding: 10px 12px;
  border: 1px solid color-mix(in srgb, var(--lg-danger) 30%, var(--lg-border));
  border-radius: var(--lg-radius-sm);
  background: var(--lg-danger-soft);
  color: var(--lg-danger);
  font-size: var(--lg-fs-sm);
}

.rs-error > div {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 2px;
}

.rs-error span {
  color: var(--lg-text-secondary);
}

.rs-empty {
  display: flex;
  flex: 1;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 32px;
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-sm);
  text-align: center;
}

.rs-empty strong {
  color: var(--lg-text);
  font-size: var(--lg-fs-body);
}

.rs-table {
  overflow: hidden;
  border: 1px solid var(--lg-border);
  border-radius: var(--lg-radius-sm);
  background: var(--lg-surface);
  box-shadow: var(--lg-shadow-sm);
  font-size: var(--lg-fs-sm);
}

.rs-table__row {
  display: grid;
  grid-template-columns: minmax(0, 1.5fr) 0.7fr 0.8fr 0.8fr;
  align-items: center;
  gap: 8px;
  min-height: 36px;
  padding: 7px 12px;
}

.rs-table__row + .rs-table__row {
  border-top: 1px solid var(--lg-border);
}

.rs-table__row--head {
  background: var(--lg-surface-2);
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
}

.rs-swap-managed,
.rs-swap-create {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 12px;
}

.rs-swap-managed > div {
  display: flex;
  flex-direction: column;
  gap: 3px;
  font-size: var(--lg-fs-sm);
}

.rs-swap-managed span {
  color: var(--lg-text-muted);
  font-size: var(--lg-fs-label);
}

.rs-swap-create .rs-field {
  flex: 1;
}

.rs-gate__body p {
  margin: 0 0 8px;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-body);
  line-height: 1.6;
}

.rs-gate__body ul {
  margin: 0;
  padding-left: 18px;
  color: var(--lg-text-secondary);
  font-size: var(--lg-fs-sm);
  line-height: 1.7;
}

.rs-gate__actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}

@container (max-width: 560px) {
  .rs-app {
    flex-direction: column;
    height: auto;
    min-height: 100%;
  }

  .rs-nav {
    flex: 0 0 auto;
    flex-direction: row;
    flex-wrap: wrap;
    gap: 4px;
    border-right: 0;
    border-bottom: 1px solid var(--lg-border);
    overflow-x: auto;
    overflow-y: visible;
  }

  .rs-nav__group,
  .rs-nav__foot {
    display: none;
  }

  .rs-nav__item {
    width: auto;
  }

  .rs-main {
    overflow-y: visible;
  }

  .rs-grid {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
