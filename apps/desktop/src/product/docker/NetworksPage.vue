<script setup lang="ts">
import { computed, inject, onMounted, ref, type Ref } from 'vue';
import { LgIcon } from '@lightguard/lightui';
import type { Server } from '../types';
import { toSshError } from '../ssh';
import { toast } from '../ui';
import { dockerApi, type DockerNetworkSummary } from './api';
import { useDockerWrite } from './useDockerAction';
import DockerActionDialog from './DockerActionDialog.vue';

const props = defineProps<{ server: Server }>();
const dockerRoot = inject<Ref<HTMLElement | null>>('lg:docker-root', ref(null));

const rows = ref<DockerNetworkSummary[]>([]);
const loading = ref(true);
const error = ref('');
const name = ref('');
const driver = ref('bridge');
const drivers = ['bridge', 'host', 'overlay', 'macvlan', 'ipvlan', 'none'];

const action = useDockerWrite(props.server);
const {
  modal: actionModal,
  busy: actionBusy,
  progress: actionProgress,
  error: actionError,
  done: actionDone,
  run,
  askConfirm,
  confirm,
  close: closeActionState,
} = action;

const summary = computed(() => `共 ${rows.value.length} 个网络`);
const builtin = (value: string) => ['bridge', 'host', 'none'].includes(value);

async function load(): Promise<void> {
  loading.value = true;
  error.value = '';
  try {
    rows.value = await dockerApi.networks(props.server.id);
  } catch (caught) {
    error.value = toSshError(caught).message;
    rows.value = [];
  } finally {
    loading.value = false;
  }
}

async function askCreate(): Promise<void> {
  if (actionBusy.value) return;
  const value = name.value.trim();
  if (!value) {
    error.value = '请输入网络名';
    return;
  }
  const outcome = await run({ kind: 'network.create', target: value, payload: { driver: driver.value } });
  if (!outcome) {
    toast({ title: '无法创建网络', message: actionError.value, tone: 'error' });
  } else if (outcome.result === 'success') {
    toast({ title: '网络已创建', message: outcome.message, tone: 'success' });
    name.value = '';
    await load();
  } else {
    toast({ title: '创建失败', message: outcome.message, tone: 'error' });
  }
}

function askRemove(row: DockerNetworkSummary): void {
  if (actionBusy.value) return;
  askConfirm({ kind: 'network.remove', target: row.name }, row.name);
}

function askPrune(): void {
  if (actionBusy.value) return;
  askConfirm({ kind: 'network.prune', target: '' }, '未使用网络');
}

async function confirmAction(): Promise<void> {
  await confirm();
}

function close(): void {
  const finished = actionDone.value;
  closeActionState();
  if (finished?.result === 'success') {
    toast({ title: '网络操作完成', message: finished.message, tone: 'success' });
    name.value = '';
    void load();
  }
}

onMounted(load);
</script>

<template>
  <section class="lgdocker-page">
    <header class="lgdocker-pagehead">
      <div>
        <h2>网络</h2>
        <p>{{ summary }}</p>
      </div>
      <button type="button" class="lgdocker-btn" :disabled="loading" @click="load()">
        <LgIcon name="refresh" :size="13" />
        刷新
      </button>
    </header>

    <div class="lgdocker-toolbar">
      <label class="lgdocker-search">
        <LgIcon name="network" :size="13" />
        <input v-model="name" type="text" placeholder="新网络名称" aria-label="新网络名称" />
      </label>
      <select v-model="driver" class="lgdocker-select" aria-label="网络驱动">
        <option v-for="item in drivers" :key="item" :value="item">{{ item }}</option>
      </select>
      <button type="button" class="lgdocker-btn" :disabled="actionBusy" @click="askCreate()">创建网络</button>
      <button type="button" class="lgdocker-btn" :disabled="actionBusy" @click="askPrune()">清理未使用</button>
    </div>

    <div v-if="loading" class="lgdocker-empty">正在读取网络…</div>
    <div v-else-if="error" class="lgdocker-error" role="alert">
      <LgIcon name="alert" :size="14" />
      <span>{{ error }}</span>
      <button type="button" class="lgdocker-btn" @click="load()">重试</button>
    </div>
    <div v-else-if="!rows.length" class="lgdocker-empty">没有网络。</div>
    <div v-else class="lgdocker-reslist">
      <article v-for="row in rows" :key="row.id" class="lgdocker-resrow">
        <div class="lgdocker-resrow__main">
          <strong>{{ row.name }}</strong>
          <span>{{ row.driver }} · {{ row.scope }}<template v-if="row.internal"> · internal</template></span>
          <span class="lgdocker-resrow__muted">
            {{ row.containers.length ? `连接容器：${row.containers.join('、')}` : '无容器连接' }}
          </span>
        </div>
        <div class="lgdocker-resrow__actions">
          <button
            type="button"
            class="lgdocker-btn"
            :disabled="actionBusy || row.containers.length > 0 || builtin(row.name)"
            @click="askRemove(row)"
          >
            删除
          </button>
        </div>
      </article>
    </div>

    <Teleport v-if="actionModal && dockerRoot" :to="dockerRoot">
      <DockerActionDialog
        :modal="actionModal"
        :busy="actionBusy"
        :progress="actionProgress"
        :error="actionError"
        :done="actionDone"
        @confirm="confirmAction()"
        @close="close()"
      />
    </Teleport>
  </section>
</template>