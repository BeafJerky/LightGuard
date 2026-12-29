<script setup lang="ts">
import { computed } from 'vue';
import ConnectionApp from './ConnectionApp.vue';
import DockerApp from '../docker/DockerApp.vue';
import FilesApp from './files/FilesApp.vue';
import PerformanceApp from './PerformanceApp.vue';
import ProcessesApp from './ProcessesApp.vue';
import StoreApp from './StoreApp.vue';
import PluginAppHost from './PluginAppHost.vue';
import TerminalApp from './TerminalApp.vue';
import TransferApp from '../transfers/TransferApp.vue';
import type { DesktopWindowState } from './useDesktopWindows';
import type { Server } from '../types';

const props = defineProps<{
  app: string;
  server: Server;
  session: string;
  startedAt: string;
  win: DesktopWindowState;
}>();

const emit = defineEmits<{ disconnect: []; close: [] }>();

const LEGACY_KEYS = new Set([
  'performance',
  'processes',
  'connection',
  'files',
  'transfers',
  'docker',
  'terminal',
]);

const isPlugin = computed(() => props.app !== 'store' && !LEGACY_KEYS.has(props.app));
</script>

<template>
  <StoreApp v-if="app === 'store'" />
  <PluginAppHost v-else-if="isPlugin" :plugin-id="app" :server="server" :win="win" />
  <PerformanceApp v-else-if="app === 'performance'" :server="server" />
  <ProcessesApp v-else-if="app === 'processes'" :server="server" />
  <ConnectionApp
    v-else-if="app === 'connection'"
    :server="server"
    :session="session"
    :started-at="startedAt"
    @disconnect="emit('disconnect')"
  />
  <FilesApp v-else-if="app === 'files'" :server="server" @close-window="emit('close')" />
  <TransferApp v-else-if="app === 'transfers'" />
  <DockerApp v-else-if="app === 'docker'" :server="server" />
  <TerminalApp v-else :server="server" />
</template>
