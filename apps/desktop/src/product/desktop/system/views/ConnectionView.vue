<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { LgIcon, LgStatusPill } from '@lightguard/lightui';
import { statusLabel, statusTone } from '../../apps';
import { APP_VERSION } from '../../../data';
import { toast } from '../../../ui';
import { dropSudoElevation, requestSudoElevation } from '../../../sudoElevation';
import type { Server } from '../../../types';

const props = defineProps<{ server: Server }>();

const sudoBusy = ref(false);

async function onSudoToggle() {
  if (sudoBusy.value) return;
  sudoBusy.value = true;
  try {
    if (props.server.elevation?.active) {
      await dropSudoElevation(props.server.id);
    } else {
      await requestSudoElevation(props.server.id);
    }
  } finally {
    sudoBusy.value = false;
  }
}

const now = ref(Date.now());
let timer: number | undefined;

onMounted(() => {
  timer = window.setInterval(() => (now.value = Date.now()), 30000);
});

onBeforeUnmount(() => {
  if (timer !== undefined) window.clearInterval(timer);
});

const sessionAge = computed(() => {
  const started = new Date(props.server.startedAt).getTime();
  if (!Number.isFinite(started)) return '—';
  const minutes = Math.max(0, Math.floor((now.value - started) / 60000));
  if (minutes < 60) return `${minutes} 分钟`;
  const hours = Math.floor(minutes / 60);
  return `${hours} 小时 ${minutes % 60} 分钟`;
});

const startedTime = computed(() => {
  const date = new Date(props.server.startedAt);
  if (!Number.isFinite(date.getTime())) return props.server.startedAt || '—';
  return `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}`;
});

const startedAtText = computed(() => {
  const date = new Date(props.server.startedAt);
  if (!Number.isFinite(date.getTime())) return props.server.startedAt || '—';
  const pad = (value: number) => String(value).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
});

const hostKeyText = computed(() => {
  if (props.server.hostKeyState === 'new') return 'TOFU · 首次连接已记录';
  if (props.server.hostKeyState === 'known') return 'TOFU · 指纹与记录一致';
  return '尚未建立连接';
});

const encryptionText = computed(() => {
  const encryption = props.server.encryption;
  if (!encryption) return '—';
  return [encryption.cipher, encryption.kex, encryption.mac].filter(Boolean).join(' · ');
});

async function copy(text: string, label: string) {
  try {
    await navigator.clipboard.writeText(text);
    toast({ title: `${label}已复制`, tone: 'success', duration: 2000 });
  } catch {
    toast({ title: '复制失败', message: '当前环境不允许访问剪贴板。', tone: 'warning' });
  }
}
</script>

<template>
  <div class="sys-view">
    <div class="lgapp-hero">
      <span class="lgapp-hero__avatar"><LgIcon name="key" :size="22" /></span>
      <div class="lgapp-hero__text">
        <h2>{{ server.name }} · SSH 会话</h2>
        <p>
          {{ server.elevation?.active ? 'root' : server.user }}@{{ server.ip }}:{{ server.port }}
          · {{ server.authLabel }}
          <template v-if="server.elevation?.active"> · sudo</template>
        </p>
      </div>
      <LgStatusPill :label="statusLabel(server.status)" :tone="statusTone(server.status)" />
    </div>

    <div class="lgapp-kpis">
      <div class="lgapp-kpi">
        <span>SSH 延迟</span>
        <strong>{{ server.latency }} <small>ms</small></strong>
        <small>{{ server.latency > 80 ? '偏高' : '良好' }}</small>
      </div>
      <div class="lgapp-kpi">
        <span>会话时长</span>
        <strong>{{ sessionAge }}</strong>
        <small>自 {{ startedTime }}</small>
      </div>
      <div class="lgapp-kpi">
        <span>认证方式</span>
        <strong>{{ server.authLabel }}</strong>
        <small>凭据不离开钥匙串</small>
      </div>
    </div>

    <div class="lgapp-section">
      <h3>会话</h3>
      <div class="lgapp-info">
        <div class="lgapp-info__row"><span>会话 ID</span><strong class="lgapp-mono">{{ server.sessionId }}</strong></div>
        <div class="lgapp-info__row"><span>目标地址</span><strong class="lgapp-mono">{{ server.ip }}:{{ server.port }}</strong></div>
        <div class="lgapp-info__row"><span>登录用户</span><strong>{{ server.user }}</strong></div>
        <div class="lgapp-info__row">
          <span>sudo 提权</span>
          <strong>
            {{
              server.elevation?.active
                ? server.elevation.passwordless
                  ? '已提权（免密）'
                  : '已提权'
                : '未提权'
            }}
          </strong>
        </div>
        <div class="lgapp-info__row"><span>启动时间</span><strong>{{ startedAtText }}</strong></div>
        <div class="lgapp-info__row"><span>客户端</span><strong>LightGuard Desktop v{{ APP_VERSION }}</strong></div>
        <div class="lgapp-info__row"><span>来源</span><strong>桌面客户端 · 本机直连</strong></div>
        <div class="lgapp-info__row"><span>上次同步</span><strong>{{ server.lastSync }}</strong></div>
      </div>
    </div>

    <div class="lgapp-section">
      <h3>加密与主机密钥</h3>
      <div class="lgapp-info">
        <div class="lgapp-info__row"><span>加密算法</span><strong class="lgapp-mono">{{ encryptionText }}</strong></div>
        <div class="lgapp-info__row"><span>主机密钥校验</span><strong>{{ hostKeyText }}</strong></div>
      </div>
      <div class="lgapp-fingerprint">
        <span>{{ server.fingerprint }}</span>
        <button
          type="button"
          class="lgapp-copy"
          aria-label="复制主机指纹"
          @click="copy(server.fingerprint, '主机指纹')"
        >
          <LgIcon name="copy" :size="13" />
        </button>
      </div>
    </div>

    <div v-if="server.elevation?.active && server.elevation.reasons.length" class="lgapp-section">
      <h3>提权说明</h3>
      <div class="lgapp-info">
        <div v-for="reason in server.elevation.reasons" :key="reason" class="lgapp-info__row">
          <span>限制</span><strong>{{ reason }}</strong>
        </div>
      </div>
    </div>

    <div class="lgapp-actions">
      <button
        type="button"
        class="sys-btn"
        :disabled="sudoBusy"
        @click="onSudoToggle"
      >
        <LgIcon :name="server.elevation?.active ? 'unlock' : 'lock'" :size="14" />
        {{ sudoBusy ? '处理中…' : server.elevation?.active ? '退出提权' : 'sudo 提权' }}
      </button>
      <button type="button" class="sys-btn" @click="copy(server.sessionId, '会话 ID')">
        <LgIcon name="copy" :size="14" />
        复制会话 ID
      </button>
    </div>

    <p class="lgapp-note">
      <LgIcon name="lock" :size="13" />
      LightGuard 只读取系统信息。若主机指纹发生变化，连接会被阻断并要求人工确认，以防止中间人攻击；连接记录只保存会话 ID、目标地址与主机指纹等元数据，不包含口令、私钥或终端内容。
    </p>
  </div>
</template>
