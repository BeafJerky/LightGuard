import { computed, reactive, ref, type ComputedRef, type Ref } from 'vue';

export type TransferDirection = 'upload' | 'download' | 'drag-in' | 'drag-out';
export type TransferStatus =
  | 'waiting'
  | 'running'
  | 'saved'
  | 'canceled'
  | 'error'
  | 'interrupted';

export interface TransferTask {
  id: string;
  direction: TransferDirection;
  serverId: string;
  serverName: string;
  name: string;
  kind: 'file' | 'dir';
  remotePath?: string;
  targetPath?: string;
  transferred: number;
  total: number | null;
  speed: number;
  status: TransferStatus;
  message: string;
  startedAt: number;
  finishedAt?: number;
  filesDone?: number;
  filesTotal?: number;
}

export interface TransferStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export interface BeginTransferInput {
  id: string;
  direction: TransferDirection;
  serverId: string;
  serverName: string;
  name: string;
  kind: 'file' | 'dir';
  remotePath?: string;
  targetPath?: string;
  transferred?: number;
  total?: number | null;
  status?: TransferStatus;
  message?: string;
  filesDone?: number;
  filesTotal?: number;
  cancel?: () => void;
}

export type TransferPatch = Partial<
  Pick<
    TransferTask,
    'transferred' | 'total' | 'message' | 'targetPath' | 'filesDone' | 'filesTotal'
  >
> & { status?: TransferStatus };

export type FinishTransferPatch = TransferPatch;

export interface TransferStore {
  tasks: Ref<TransferTask[]>;
  active: ComputedRef<TransferTask[]>;
  history: ComputedRef<TransferTask[]>;
  begin(input: BeginTransferInput): TransferTask;
  progress(id: string, patch: TransferPatch): void;
  succeed(id: string, patch?: FinishTransferPatch): void;
  fail(id: string, message: string): void;
  cancelTask(id: string): void;
  markCanceled(id: string): void;
  remove(id: string): void;
  clearFinished(): void;
  reset(): void;
}

export const TRANSFER_STORAGE_KEY = 'lg.transfer.center.v1';
const MAX_HISTORY = 200;

export function isActiveTransfer(task: TransferTask): boolean {
  return task.status === 'waiting' || task.status === 'running';
}

export function isTerminalTransfer(task: TransferTask): boolean {
  return !isActiveTransfer(task);
}

function defaultStorage(): TransferStorage | null {
  return typeof window === 'undefined' ? null : window.localStorage;
}

function isTask(value: unknown): value is TransferTask {
  if (!value || typeof value !== 'object') return false;
  const task = value as Partial<TransferTask>;
  return (
    typeof task.id === 'string' &&
    typeof task.direction === 'string' &&
    typeof task.serverId === 'string' &&
    typeof task.serverName === 'string' &&
    typeof task.name === 'string' &&
    (task.kind === 'file' || task.kind === 'dir') &&
    typeof task.status === 'string' &&
    typeof task.startedAt === 'number'
  );
}

export function createTransferStore(
  options: { storage?: TransferStorage | null; now?: () => number } = {},
): TransferStore {
  const storage = options.storage === undefined ? defaultStorage() : options.storage;
  const now = options.now ?? Date.now;
  const tasks = ref<TransferTask[]>([]);
  const cancelHandlers = new Map<string, () => void>();
  const speedSamples = new Map<string, { at: number; bytes: number }>();

  function persist(): void {
    if (!storage) return;
    try {
      storage.setItem(TRANSFER_STORAGE_KEY, JSON.stringify(tasks.value));
    } catch {
      // Storage can be unavailable or full; the session still carries the tasks.
    }
  }

  function trimHistory(): void {
    const terminal = tasks.value.filter(isTerminalTransfer);
    if (terminal.length <= MAX_HISTORY) return;
    const removeIds = new Set(terminal.slice(MAX_HISTORY).map((task) => task.id));
    for (let index = tasks.value.length - 1; index >= 0; index -= 1) {
      if (removeIds.has(tasks.value[index].id)) tasks.value.splice(index, 1);
    }
  }

  function finish(id: string, status: TransferStatus, patch: FinishTransferPatch = {}): boolean {
    const task = tasks.value.find((item) => item.id === id);
    if (!task || !isActiveTransfer(task)) return false;
    Object.assign(task, patch);
    task.status = status;
    task.speed = 0;
    task.finishedAt = now();
    cancelHandlers.delete(id);
    speedSamples.delete(id);
    trimHistory();
    persist();
    return true;
  }

  function load(): void {
    if (!storage) return;
    let stored: unknown;
    try {
      const raw = storage.getItem(TRANSFER_STORAGE_KEY);
      stored = raw ? JSON.parse(raw) : [];
    } catch {
      try {
        storage.removeItem(TRANSFER_STORAGE_KEY);
      } catch {
        // Ignore storage failures; start with an empty history.
      }
      return;
    }
    if (!Array.isArray(stored)) return;
    const loaded: TransferTask[] = [];
    for (const value of stored) {
      if (!isTask(value)) continue;
      const task: TransferTask = {
        ...value,
        transferred: Number.isFinite(value.transferred) ? value.transferred : 0,
        total: typeof value.total === 'number' ? value.total : null,
        speed: 0,
        message: typeof value.message === 'string' ? value.message : '',
      };
      if (isActiveTransfer(task)) {
        task.status = 'interrupted';
        task.message = '应用已退出，任务已中断';
        task.finishedAt = now();
      }
      loaded.push(task);
    }
    tasks.value.splice(0, tasks.value.length, ...loaded);
    trimHistory();
    persist();
  }

  function begin(input: BeginTransferInput): TransferTask {
    const existing = tasks.value.find((task) => task.id === input.id);
    if (existing) {
      if (input.cancel) cancelHandlers.set(input.id, input.cancel);
      return existing;
    }
    const { cancel, ...fields } = input;
    const status = fields.status ?? 'waiting';
    const task = reactive<TransferTask>({
      transferred: 0,
      total: null,
      speed: 0,
      message: status === 'running' ? '传输中' : '等待中',
      ...fields,
      status,
      startedAt: now(),
    });
    if (cancel) cancelHandlers.set(task.id, cancel);
    tasks.value.unshift(task);
    persist();
    return task;
  }

  function progress(id: string, patch: TransferPatch): void {
    const task = tasks.value.find((item) => item.id === id);
    if (!task || !isActiveTransfer(task)) return;
    if (patch.transferred !== undefined) {
      const at = now();
      const bytes = patch.transferred;
      const sample = speedSamples.get(id);
      if (!sample) {
        speedSamples.set(id, { at, bytes });
      } else {
        const elapsed = at - sample.at;
        const delta = bytes - sample.bytes;
        if (delta < 0 || elapsed > 5_000) {
          task.speed = 0;
          speedSamples.set(id, { at, bytes });
        } else if (elapsed >= 200) {
          const instant = (delta * 1_000) / elapsed;
          task.speed =
            task.speed > 0 ? Math.round(task.speed * 0.6 + instant * 0.4) : Math.round(instant);
          speedSamples.set(id, { at, bytes });
        }
      }
    }
    Object.assign(task, patch);
    if (!patch.status && task.status === 'waiting') task.status = 'running';
    if (!patch.message && task.status === 'running') task.message = '传输中';
  }

  function succeed(id: string, patch: FinishTransferPatch = {}): void {
    const task = tasks.value.find((item) => item.id === id);
    const targetPath = patch.targetPath ?? task?.targetPath ?? '';
    finish(id, 'saved', {
      ...patch,
      message: patch.message ?? (targetPath ? `已保存到 ${targetPath}` : '已保存'),
    });
  }

  function fail(id: string, message: string): void {
    finish(id, 'error', { message });
  }

  function cancelTask(id: string): void {
    const task = tasks.value.find((item) => item.id === id);
    if (!task || !isActiveTransfer(task)) return;
    task.message = '正在取消';
    const cancel = cancelHandlers.get(id);
    cancelHandlers.delete(id);
    cancel?.();
  }

  function markCanceled(id: string): void {
    finish(id, 'canceled', { message: '已取消' });
  }

  function remove(id: string): void {
    const task = tasks.value.find((item) => item.id === id);
    if (!task || isActiveTransfer(task)) return;
    const index = tasks.value.indexOf(task);
    if (index >= 0) tasks.value.splice(index, 1);
    cancelHandlers.delete(id);
    speedSamples.delete(id);
    persist();
  }

  function clearFinished(): void {
    for (let index = tasks.value.length - 1; index >= 0; index -= 1) {
      if (isTerminalTransfer(tasks.value[index])) tasks.value.splice(index, 1);
    }
    persist();
  }

  function reset(): void {
    tasks.value.splice(0, tasks.value.length);
    cancelHandlers.clear();
    speedSamples.clear();
    try {
      storage?.removeItem(TRANSFER_STORAGE_KEY);
    } catch {
      // Ignore storage failures during reset.
    }
  }

  load();

  return {
    tasks,
    active: computed(() => tasks.value.filter(isActiveTransfer)),
    history: computed(() => tasks.value.filter(isTerminalTransfer)),
    begin,
    progress,
    succeed,
    fail,
    cancelTask,
    markCanceled,
    remove,
    clearFinished,
    reset,
  };
}

export const transferStore = createTransferStore();

export function resetTransferStore(): void {
  transferStore.reset();
}