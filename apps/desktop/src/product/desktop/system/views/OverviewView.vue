<script setup lang="ts">
import { computed } from 'vue';
import { LgIcon, LgStatusPill } from '@lightguard/lightui';
import { formatRate } from '../../../data';
import { statusLabel, statusTone } from '../../apps';
import type { Server } from '../../../types';
import { barTone, round } from './helpers';

const props = defineProps<{ server: Server }>();

const cores = computed(() =>
  props.server.cpuCoresLoad
    .slice(0, Math.min(Math.max(props.server.cpuCores, 1), 8))
    .map((value) => Math.round(value)),
);

function memoryUsed() {
  if (props.server.memTotal <= 0) return 0;
  return round(Math.max(props.server.memTotal - props.server.memAvailable, 0), 1);
}
</script>

<template>
  <div class="sys-view">
    <div class="lgapp-hero">
      <span class="lgapp-hero__avatar"><LgIcon name="server" :size="22" /></span>
      <div class="lgapp-hero__text">
        <h2>{{ server.name }}</h2>
        <p>{{ server.role }} · {{ server.os }}</p>
      </div>
      <LgStatusPill :label="statusLabel(server.status)" :tone="statusTone(server.status)" />
    </div>

    <div class="lgapp-section">
      <h3>主机规格</h3>
      <div class="lgapp-spec-grid">
        <div class="lgapp-spec">
          <span>处理器</span>
          <strong>{{ server.cpuCores }} vCPU</strong>
          <small>{{ server.cpuModel }}</small>
        </div>
        <div class="lgapp-spec">
          <span>内存</span>
          <strong>{{ server.memTotal }} GB</strong>
          <small v-if="server.memType !== '—'">{{ server.memType }}</small>
        </div>
        <div class="lgapp-spec">
          <span>磁盘</span>
          <strong>{{ server.diskTotal }} GB</strong>
          <small>{{ server.disks.length }} 个挂载点</small>
        </div>
        <div class="lgapp-spec">
          <span>运行时长</span>
          <strong>{{ server.uptime }}</strong>
          <small>{{ server.kernel }}</small>
        </div>
      </div>
    </div>

    <div class="lgapp-section">
      <h3>实时负载</h3>
      <div class="lgapp-spec-grid is-three">
        <div class="lgapp-metric">
          <div class="lgapp-metric__top">
            <span>CPU</span>
            <strong>{{ Math.round(server.metrics.cpu) }}%</strong>
          </div>
          <div class="lgapp-bar">
            <i :class="barTone(server.metrics.cpu)" :style="{ width: `${server.metrics.cpu}%` }" />
          </div>
        </div>
        <div class="lgapp-metric">
          <div class="lgapp-metric__top">
            <span>内存</span>
            <strong>{{ Math.round(server.metrics.mem) }}%</strong>
          </div>
          <div class="lgapp-bar">
            <i :class="barTone(server.metrics.mem)" :style="{ width: `${server.metrics.mem}%` }" />
          </div>
        </div>
        <div class="lgapp-metric">
          <div class="lgapp-metric__top">
            <span>磁盘</span>
            <strong>{{ Math.round(server.metrics.disk) }}%</strong>
          </div>
          <div class="lgapp-bar">
            <i :class="barTone(server.metrics.disk)" :style="{ width: `${server.metrics.disk}%` }" />
          </div>
        </div>
      </div>
    </div>

    <div class="lgapp-section">
      <h3>硬件与温度{{ server.cpuCores > 8 ? `（核心显示前 8 / 共 ${server.cpuCores}）` : '' }}</h3>
      <div v-if="cores.length" class="lgapp-core-grid">
        <div v-for="(value, index) in cores" :key="index" class="lgapp-core">
          <span>Core {{ index }} <b>{{ value }}%</b></span>
          <div class="lgapp-bar">
            <i :class="barTone(value)" :style="{ width: `${value}%` }" />
          </div>
        </div>
      </div>
      <p v-else class="lgapp-table__empty">暂无核心采样数据</p>
      <div class="lgapp-kpis">
        <div class="lgapp-kpi">
          <span>CPU 温度</span>
          <strong>{{ server.temp }}°C</strong>
          <small>{{ server.temp >= 70 ? '偏高' : '正常范围' }}</small>
        </div>
        <div class="lgapp-kpi">
          <span>1 分钟负载</span>
          <strong>{{ server.load[0].toFixed(2) }}</strong>
          <small>5 分钟 {{ server.load[1].toFixed(2) }} · 15 分钟 {{ server.load[2].toFixed(2) }}</small>
        </div>
        <div class="lgapp-kpi">
          <span>内存使用</span>
          <strong>{{ memoryUsed() }} GB</strong>
          <small>可用 {{ server.memAvailable.toFixed(1) }} GB</small>
        </div>
      </div>
    </div>

    <div class="lgapp-section">
      <h3>系统信息</h3>
      <div class="lgapp-info">
        <div class="lgapp-info__row"><span>主机名</span><strong>{{ server.name }}</strong></div>
        <div class="lgapp-info__row"><span>操作系统</span><strong>{{ server.os }}</strong></div>
        <div class="lgapp-info__row"><span>内核版本</span><strong class="lgapp-mono">{{ server.kernel }}</strong></div>
        <div class="lgapp-info__row"><span>架构</span><strong>{{ server.arch }}</strong></div>
        <div class="lgapp-info__row"><span>时区</span><strong>{{ server.timezone }}</strong></div>
        <div class="lgapp-info__row"><span>启动时间</span><strong>{{ server.bootTime }}</strong></div>
        <div class="lgapp-info__row"><span>运行时长</span><strong>{{ server.uptime }}</strong></div>
        <div class="lgapp-info__row"><span>服务器侧依赖</span><strong>无 · SSH 直连</strong></div>
      </div>
    </div>

    <div class="lgapp-section">
      <h3>网络摘要</h3>
      <div class="lgapp-info">
        <div class="lgapp-info__row">
          <span>主机地址</span>
          <strong class="lgapp-mono">{{ server.ip }}:{{ server.port }}</strong>
        </div>
        <div class="lgapp-info__row">
          <span>下行 / 上行</span>
          <strong>{{ formatRate(server.metrics.down) }} · {{ formatRate(server.metrics.up) }}</strong>
        </div>
        <div class="lgapp-info__row">
          <span>SSH 延迟</span>
          <strong>{{ server.latency }} ms</strong>
        </div>
      </div>
    </div>

    <p class="lgapp-note">
      <LgIcon name="info" :size="13" />
      系统信息通过只读 SSH 命令采集（uname、/proc、/etc/os-release 等），不会上传任何文件，也不会修改服务器配置。
    </p>
  </div>
</template>
