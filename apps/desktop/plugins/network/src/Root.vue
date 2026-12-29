<script setup lang="ts">
import { LgIconSprite } from '@lightguard/lightui';
import { usePluginServer } from '@lightguard/plugin-sdk';
import View from './App.vue';

const server = usePluginServer();
</script>

<template>
  <LgIconSprite />
  <View v-if="server" :server="server" />
  <div v-else class="plugin-loading">正在读取服务器信息…</div>
</template>
