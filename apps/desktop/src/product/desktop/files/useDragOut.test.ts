import { beforeEach, describe, expect, it, vi } from 'vitest';
import { flushPromises } from '@vue/test-utils';
import { useDragOut } from './useDragOut';
import { ssh, type DragOutResult } from '../../ssh';
import { toast } from '../../ui';
import { resetTransferStore, transferStore } from '../../transfers/store';

vi.mock('../../ssh', () => ({
  ssh: {
    dragOutCapabilities: vi.fn(),
    startDragOut: vi.fn(),
    prepareDragOut: vi.fn(async () => ({
      transferId: 't1',
      localPaths: ['C:/x/a.txt'],
      fellBackToArchive: false,
    })),
    dragOutFiles: vi.fn(async () => 'Dropped'),
    cleanupDragDir: vi.fn(async () => {}),
    sftpTransferCancel: vi.fn(async () => {}),
  },
}));
vi.mock('../../ssh/tauri', () => ({ isTauriRuntime: () => true }));
vi.mock('../../ui', () => ({ toast: vi.fn() }));

const entry = { path: '/a.txt', kind: 'file' as const };

describe('useDragOut', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetTransferStore();
    vi.mocked(ssh.dragOutCapabilities).mockResolvedValue({
      shellHook: 'ready',
      protocol: 1,
    });
    vi.mocked(ssh.startDragOut).mockResolvedValue({
      status: 'saved',
      bytes: 3,
      saved: 1,
      failed: [],
    });
  });

  it('starts the native drag without preparing a temporary copy', async () => {
    vi.mocked(ssh.startDragOut).mockImplementationOnce(() => new Promise(() => {}));
    const { start, phase } = useDragOut('s1', 'web-01');
    void start([entry]);
    await flushPromises();

    expect(phase.value).toBe('dragging');
    expect(ssh.prepareDragOut).not.toHaveBeenCalled();
    expect(ssh.startDragOut).toHaveBeenCalledWith(
      expect.objectContaining({ serverId: 's1', entries: [entry] }),
    );
  });

  it('surfaces transfer progress and saves through the handoff command', async () => {
    vi.mocked(ssh.startDragOut).mockImplementationOnce(async (input) => {
      input.onEvent({ type: 'progress', transferred: 3, total: 3 });
      return {
        status: 'saved',
        destination: 'D:/target',
        bytes: 3,
        saved: 1,
        failed: [],
      };
    });
    const { start, progress, phase } = useDragOut('s1', 'web-01');
    await start([entry]);

    expect(progress.value).toBeNull();
    expect(phase.value).toBe('idle');
    expect(transferStore.history.value[0]).toMatchObject({
      direction: 'drag-out',
      serverName: 'web-01',
      status: 'saved',
    });
    expect(toast).toHaveBeenCalledWith(
      expect.objectContaining({ title: '已复制', message: '已复制到 D:/target' }),
    );
    expect(ssh.prepareDragOut).not.toHaveBeenCalled();
  });

  it('reports an unsupported target without an error toast', async () => {
    vi.mocked(ssh.startDragOut).mockResolvedValueOnce({
      status: 'unsupported',
      bytes: 0,
      saved: 0,
      failed: [],
    });
    const { start } = useDragOut('s1', 'web-01');
    await start([entry]);

    expect(toast).toHaveBeenCalledWith(
      expect.objectContaining({ title: '拖出仅支持资源管理器' }),
    );
  });

  it('falls back explicitly when the shell hook is missing', async () => {
    vi.mocked(ssh.dragOutCapabilities).mockResolvedValueOnce({
      shellHook: 'missing',
      protocol: 1,
    });
    const { start, phase } = useDragOut('s1', 'web-01');
    await start([entry]);

    expect(toast).toHaveBeenCalledWith(
      expect.objectContaining({ title: '拖出增强组件未加载' }),
    );
    expect(ssh.prepareDragOut).toHaveBeenCalled();
    expect(ssh.dragOutFiles).toHaveBeenCalledWith('t1', ['C:/x/a.txt']);
    expect(phase.value).toBe('idle');
  });

  it('cancels an active transfer by transfer id', async () => {
    let resolve: ((value: DragOutResult) => void) | undefined;
    vi.mocked(ssh.startDragOut).mockImplementationOnce(async (input) => {
      input.onEvent({ type: 'progress', transferred: 1, total: null });
      return new Promise((done) => {
        resolve = done;
      });
    });
    const { start, cancel, phase } = useDragOut('s1', 'web-01');
    const pending = start([entry]);
    await flushPromises();
    expect(phase.value).toBe('transferring');
    cancel();
    expect(ssh.sftpTransferCancel).toHaveBeenCalledTimes(1);
    resolve?.({
      status: 'canceled',
      bytes: 0,
      saved: 0,
      failed: [],
    });
    await pending;
  });

  it('ignores empty entries', async () => {
    const { start } = useDragOut('s1', 'web-01');
    await start([]);
    expect(ssh.startDragOut).not.toHaveBeenCalled();
    expect(ssh.prepareDragOut).not.toHaveBeenCalled();
  });

  it('creates a task only after the first transfer progress', async () => {
    let emit!: (event: { type: 'progress'; transferred: number; total: number | null }) => void;
    let resolve!: (value: DragOutResult) => void;
    vi.mocked(ssh.startDragOut).mockImplementationOnce((input) => {
      emit = input.onEvent;
      return new Promise((done) => {
        resolve = done;
      });
    });
    const { start, phase } = useDragOut('s1', 'web-01');
    const pending = start([entry]);
    await flushPromises();
    expect(transferStore.tasks.value).toHaveLength(0);
    emit({ type: 'progress', transferred: 1, total: 8 });
    expect(transferStore.active.value[0]).toMatchObject({
      direction: 'drag-out',
      status: 'running',
      transferred: 1,
      total: 8,
    });
    resolve({ status: 'canceled', bytes: 0, saved: 0, failed: [] });
    await pending;
    expect(transferStore.history.value[0].status).toBe('canceled');
    expect(phase.value).toBe('idle');
  });

  it('marks partial drag-out as an error with counts', async () => {
    vi.mocked(ssh.startDragOut).mockImplementationOnce(async (input) => {
      input.onEvent({ type: 'progress', transferred: 1, total: 2 });
      return {
        status: 'partial',
        bytes: 1,
        saved: 1,
        failed: [{ name: 'b.txt', message: '拒绝访问' }],
      };
    });
    const { start } = useDragOut('s1', 'web-01');
    await start([entry, { path: '/b.txt', kind: 'file' }]);
    expect(transferStore.history.value[0]).toMatchObject({
      status: 'error',
      message: '部分复制完成：1 项成功，1 项失败',
    });
  });
});