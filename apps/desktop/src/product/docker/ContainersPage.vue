<script setup lang="ts">
import { computed, inject, onMounted, ref, watch, type Ref } from 'vue';
import { LgIcon } from '@lightguard/lightui';
import type { Server } from '../types';
import { toSshError } from '../ssh';
import { toast } from '../ui';
import {
  dockerApi,
  type DockerContainer,
  type DockerContainerDetail,
  type DockerWriteResult,
} from './api';
import type { ContainerMenuKind } from './actions';
import type { DesktopAppKey } from '../desktop/apps';
import { requestContainerTerminal } from '../terminal/bus';
import { filterContainers, mergeStats, sortContainers } from './containers';
import { shortText } from './format';
import { permissionHint } from './status';
import { useDockerWrite } from './useDockerAction';
import ContainerCard from './ContainerCard.vue';
import ContainerDetail from './ContainerDetail.vue';
import DockerActionDialog from './DockerActionDialog.vue';
import CreateContainerDialog from './CreateContainerDialog.vue';

const props = defineProps<{ server: Server }>();

const rows = ref<DockerContainer[]>([]);
const loading = ref(true);
const error = ref('');
const errorCode = ref('');
const keyword = ref('');
const createOpen = ref(false);
const selected = ref<DockerContainer | null>(null);
// 抽屉挂到 Docker 应用根节点，避免随 .lgdocker-main 滚动或被其布局包含改写包含块。
const dockerRoot = inject<Ref<HTMLElement | null>>('lg:docker-root', ref(null));

const action = useDockerWrite(props.server);
const {
  modal: actionModal,
  busy: actionBusy,
  progress: actionProgress,
  error: actionError,
  done: actionDone,
  run: runActionWrite,
  askConfirm,
  confirm: confirmActionWrite,
  close: closeActionState,
} = action;
// 操作成功后重挂详情抽屉，强制读取最新状态。
const detailKey = ref(0);
// 容器终端标签属于桌面「终端」应用：用注入把「打开应用」交给外壳。
const openApp = inject<(key: DesktopAppKey) => void>('lg:open-app', () => undefined);

const visible = computed(() => sortContainers(filterContainers(rows.value, keyword.value)));
const running = computed(() => rows.value.filter((row) => row.state === 'running').length);
const summary = computed(
  () => `共 ${rows.value.length} 个容器 · ${running.value} 个运行中`,
);
// Docker 本身不可用或当前用户无权限时给独立的空态，其余错误保留错误横幅。
const unavailable = computed(
  () => errorCode.value === 'DOCKER_UNAVAILABLE' || errorCode.value === 'DOCKER_PERMISSION',
);

async function load(): Promise<void> {
  loading.value = true;
  error.value = '';
  errorCode.value = '';
  try {
    rows.value = await dockerApi.containers(props.server.id);
    // 刷新后按 id 重新绑定选中项：容器已消失则关闭抽屉，否则换成新行以保留最新名称。
    if (selected.value) {
      selected.value = rows.value.find((row) => row.id === selected.value?.id) ?? null;
    }
    void refreshStats();
  } catch (caught) {
    const sshError = toSshError(caught);
    error.value = sshError.message;
    errorCode.value = sshError.code;
    rows.value = [];
  } finally {
    loading.value = false;
  }
}

/** 列表先渲染，再合并一次 stats 采样，资源列随后补齐。 */
async function refreshStats(): Promise<void> {
  if (rows.value.length === 0) return;
  try {
    rows.value = mergeStats(rows.value, await dockerApi.stats(props.server.id));
  } catch {
    // stats 失败只影响资源列，保留已渲染的列表。
  }
}

function reportOutcome(outcome: DockerWriteResult | null): void {
  if (!outcome) {
    toast({ title: '无法执行', message: actionError.value, tone: 'error' });
    return;
  }
  if (outcome.result === 'success') {
    toast({ title: '操作完成', message: outcome.message, tone: 'success' });
    detailKey.value += 1;
    void load();
  } else {
    toast({ title: '操作失败', message: outcome.message, tone: 'error' });
  }
}

async function runAction(row: DockerContainer, kind: ContainerMenuKind): Promise<void> {
  if (kind === 'container.terminal') {
    openContainerTerminal(row);
    return;
  }
  if (actionBusy.value) return;
  if (kind === 'container.remove') {
    const label = row.name
      ? `${row.name}（${row.shortId || row.id.slice(0, 12)}）`
      : row.id;
    askConfirm({ kind, target: row.id }, label);
    return;
  }
  reportOutcome(await runActionWrite({ kind, target: row.id }));
}

async function confirmAction(): Promise<void> {
  await confirmActionWrite();
}

function openContainerTerminal(target: {
  id: string;
  name: string;
  shortId: string;
  state: string;
}): void {
  if (target.state !== 'running') {
    const paused = target.state === 'paused';
    toast({
      title: paused ? '容器已暂停' : '容器未运行',
      message: paused ? '恢复运行后才能打开终端。' : '启动容器后才能打开终端。',
      tone: 'warning',
    });
    return;
  }
  const name = target.name || target.shortId;
  requestContainerTerminal({
    serverId: props.server.id,
    containerId: target.id,
    name,
    shortId: target.shortId || target.id.slice(0, 12),
    title: props.server.name ? `${name} · ${props.server.name}` : name,
  });
  openApp('terminal');
}

function openDetailTerminal(detail: DockerContainerDetail): void {
  openContainerTerminal({
    id: detail.id,
    name: detail.name,
    shortId: detail.id.slice(0, 12),
    state: detail.state,
  });
}

async function onCreate(payload: Record<string, unknown>): Promise<void> {
  if (actionBusy.value) return;
  createOpen.value = false;
  reportOutcome(await runActionWrite({ kind: 'container.create', target: '', payload }));
}

function closeAction(): void {
  const finished = actionDone.value;
  closeActionState();
  if (finished?.result === 'success') {
    toast({ title: '操作完成', message: finished.message, tone: 'success' });
    detailKey.value += 1;
    void load();
  }
}

watch(
  () => props.server.id,
  () => {
    selected.value = null;
    void load();
  },
);

onMounted(load);
</script>

<template>
  <section class="lgdocker-page">
    <header class="lgdocker-pagehead">
      <div>
        <h2>容器</h2>
      </div>
      <div class="lgdocker-pagehead__actions">
        <button type="button" class="lgdocker-btn is-primary" @click="createOpen = true">
          <LgIcon name="plus" :size="13" />
          新建容器
        </button>
        <button type="button" class="lgdocker-btn" :disabled="loading" @click="load()">
          <LgIcon name="refresh" :size="13" />
          刷新
        </button>
      </div>
    </header>

    <div class="lgdocker-toolbar">
      <label class="lgdocker-search">
        <LgIcon name="search" :size="13" />
        <input v-model="keyword" type="search" placeholder="搜索名称、镜像或项目" aria-label="搜索容器" />
      </label>
      <span class="lgdocker-count">{{ summary }}</span>
    </div>

    <div v-if="loading" class="lgdocker-empty">正在读取容器列表…</div>

    <div v-else-if="error && unavailable" class="lgdocker-empty">
      <strong>{{ errorCode === 'DOCKER_UNAVAILABLE' ? 'Docker 不可用' : '没有 Docker 权限' }}</strong>
      <span>{{ error }}</span>
      <span v-if="permissionHint(errorCode)">{{ permissionHint(errorCode) }}</span>
      <button type="button" class="lgdocker-btn" @click="load()">重试</button>
    </div>

    <div v-else-if="error" class="lgdocker-error" role="alert">
      <LgIcon name="alert" :size="15" />
      <div><strong>无法读取容器</strong><span>{{ error }}</span></div>
      <button type="button" class="lgdocker-btn" @click="load()">重试</button>
    </div>

    <div v-else-if="rows.length === 0" class="lgdocker-empty">
      <strong>还没有容器</strong>
      <span>在服务器上运行 docker run 后刷新。</span>
    </div>

    <div v-else-if="visible.length === 0" class="lgdocker-empty">
      <strong>没有匹配的容器</strong>
      <span>试试 {{ shortText(keyword, 24) }} 以外的关键词。</span>
    </div>

    <div v-else class="lgdocker-rows">
      <ContainerCard
        v-for="row in visible"
        :key="row.id"
        :row="row"
        :active="selected?.id === row.id"
        :busy="actionBusy"
        @detail="selected = $event"
        @action="runAction"
      />
    </div>

    <Teleport v-if="selected && dockerRoot" :to="dockerRoot">
      <ContainerDetail
        :key="`${selected.id}-${detailKey}`"
        :server="server"
        :container-id="selected.id"
        :container-name="selected.name || selected.shortId"
        @close="selected = null"
        @terminal="openDetailTerminal"
      />
    </Teleport>

    <Teleport v-if="createOpen && dockerRoot" :to="dockerRoot">
      <CreateContainerDialog
        :server="server"
        @close="createOpen = false"
        @create="onCreate"
      />
    </Teleport>

    <Teleport v-if="actionModal && dockerRoot" :to="dockerRoot">
      <DockerActionDialog
        :modal="actionModal"
        :busy="actionBusy"
        :progress="actionProgress"
        :error="actionError"
        :done="actionDone"
        @confirm="confirmAction()"
        @close="closeAction"
      />
    </Teleport>
  </section>
</template>
