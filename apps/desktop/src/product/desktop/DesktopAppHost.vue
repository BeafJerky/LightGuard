<script setup lang="ts">
import SystemApp from './system/SystemApp.vue';
import FilesApp from './files/FilesApp.vue';
import DockerApp from '../docker/DockerApp.vue';
import TerminalApp from './TerminalApp.vue';
import SettingsApp from '../systemSettings/SettingsApp.vue';
import type { Server } from '../types';

defineProps<{
  app: string;
  server: Server;
  session: string;
  startedAt: string;
}>();

const emit = defineEmits<{ disconnect: []; close: [] }>();
</script>

<template>
  <SystemApp v-if="app === 'system'" :server="server" />
  <FilesApp v-else-if="app === 'files'" :server="server" @close-window="emit('close')" />
  <DockerApp v-else-if="app === 'docker'" :server="server" />
  <SettingsApp v-else-if="app === 'settings'" :server="server" />
  <TerminalApp v-else :server="server" />
</template>
