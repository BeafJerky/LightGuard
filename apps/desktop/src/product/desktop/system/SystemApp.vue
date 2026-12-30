<script setup lang="ts">
import { ref } from 'vue';
import { LgIcon } from '@lightguard/lightui';
import type { Server } from '../../types';
import OverviewView from './views/OverviewView.vue';
import PerformanceView from './views/PerformanceView.vue';
import ProcessesView from './views/ProcessesView.vue';
import DisksView from './views/DisksView.vue';
import NetworkView from './views/NetworkView.vue';
import ConnectionView from './views/ConnectionView.vue';

defineProps<{ server: Server }>();

type TabKey = 'overview' | 'performance' | 'processes' | 'disks' | 'network' | 'connection';

const tab = ref<TabKey>('overview');

const tabs: Array<{ key: TabKey; label: string; icon: string }> = [
  { key: 'overview', label: '概览', icon: 'dashboard' },
  { key: 'performance', label: '性能', icon: 'activity' },
  { key: 'processes', label: '进程', icon: 'cpu' },
  { key: 'disks', label: '磁盘', icon: 'disk' },
  { key: 'network', label: '网络', icon: 'network' },
  { key: 'connection', label: '连接与安全', icon: 'shield' },
];
</script>

<template>
  <div class="lgapp lgapp--side">
    <div class="lgapp-nav" role="tablist" aria-label="系统分区">
      <button
        v-for="item in tabs"
        :key="item.key"
        type="button"
        role="tab"
        :aria-selected="tab === item.key"
        :class="{ 'is-active': tab === item.key }"
        @click="tab = item.key"
      >
        <LgIcon :name="item.icon" :size="13" />
        {{ item.label }}
      </button>
    </div>

    <div class="lgapp-main">
      <OverviewView v-if="tab === 'overview'" :server="server" />
      <PerformanceView v-else-if="tab === 'performance'" :server="server" />
      <ProcessesView v-else-if="tab === 'processes'" :server="server" />
      <DisksView v-else-if="tab === 'disks'" :server="server" />
      <NetworkView v-else-if="tab === 'network'" :server="server" />
      <ConnectionView v-else :server="server" />
    </div>
  </div>
</template>

<style scoped>
.lgapp--side {
  flex-direction: row;
  gap: 0;
  height: 100%;
  min-height: 0;
  padding: 0;
}

.lgapp--side .lgapp-nav {
  flex: 0 0 158px;
  flex-direction: column;
  align-self: stretch;
  gap: 2px;
  padding: var(--lg-space-12) var(--lg-space-10);
  border: 0;
  border-right: var(--lg-border-width) solid var(--lg-border);
  border-radius: 0;
  background: color-mix(in srgb, var(--lg-surface) 52%, transparent);
  overflow-y: auto;
}

.lgapp--side .lgapp-nav button {
  flex: 0 0 auto;
  justify-content: flex-start;
  padding: 8px 10px;
  border-radius: 6px;
}

.lgapp-main {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: var(--lg-card-gap);
  min-width: 0;
  min-height: 0;
  padding: var(--lg-app-pad);
  overflow-y: auto;
}

@container (max-width: 560px) {
  .lgapp--side {
    flex-direction: column;
    height: auto;
    min-height: 100%;
  }

  .lgapp--side .lgapp-nav {
    flex: 0 0 auto;
    flex-direction: row;
    border-right: 0;
    border-bottom: var(--lg-border-width) solid var(--lg-border);
    overflow-x: auto;
    overflow-y: visible;
  }

  .lgapp--side .lgapp-nav button {
    flex: 1;
    justify-content: center;
  }

  .lgapp-main {
    overflow-y: visible;
  }
}

@media (max-width: 620px) {
  .lgapp--side {
    flex-direction: column;
    height: auto;
    min-height: 100%;
  }

  .lgapp--side .lgapp-nav {
    flex: 0 0 auto;
    flex-direction: row;
    border-right: 0;
    border-bottom: var(--lg-border-width) solid var(--lg-border);
    overflow-x: auto;
    overflow-y: visible;
  }

  .lgapp--side .lgapp-nav button {
    flex: 1;
    justify-content: center;
  }

  .lgapp-main {
    overflow-y: visible;
  }
}
</style>
