import { describe, expect, it, vi } from 'vitest';
import { createTransferStore, type TransferStorage } from './store';

function memoryStorage(seed?: string): TransferStorage & { value: string | null } {
  return {
    value: seed ?? null,
    getItem() {
      return this.value;
    },
    setItem(_key, value) {
      this.value = value;
    },
    removeItem() {
      this.value = null;
    },
  };
}

function download(id: string) {
  return {
    id,
    direction: 'download' as const,
    serverId: 's1',
    serverName: 'web-01',
    name: `${id}.txt`,
    kind: 'file' as const,
  };
}

describe('transfer store', () => {
  it('moves a task from waiting to running to saved and persists history', () => {
    const storage = memoryStorage();
    const store = createTransferStore({ storage, now: () => 100 });
    store.begin(download('t1'));

    expect(store.active.value[0].status).toBe('waiting');
    store.progress('t1', { transferred: 4, total: 10 });
    expect(store.active.value[0].status).toBe('running');
    store.succeed('t1', { targetPath: 'C:/tmp/a.txt' });

    expect(store.history.value[0]).toMatchObject({
      status: 'saved',
      targetPath: 'C:/tmp/a.txt',
      message: '已保存到 C:/tmp/a.txt',
    });
    expect(storage.value).toContain('"id":"t1"');
  });

  it('marks persisted running tasks as interrupted on reload', () => {
    const storage = memoryStorage(
      JSON.stringify([
        {
          id: 't1',
          direction: 'upload',
          serverId: 's1',
          serverName: 'web-01',
          name: 'a.txt',
          kind: 'file',
          transferred: 3,
          total: 9,
          status: 'running',
          message: '上传中',
          startedAt: 1,
        },
      ]),
    );
    const store = createTransferStore({ storage, now: () => 50 });
    expect(store.history.value[0]).toMatchObject({
      status: 'interrupted',
      message: '应用已退出，任务已中断',
      finishedAt: 50,
    });
  });

  it('caps history at 200 terminal tasks', () => {
    const storage = memoryStorage();
    const store = createTransferStore({ storage, now: () => 1 });
    for (let index = 0; index < 205; index += 1) {
      const id = `t${index}`;
      store.begin(download(id));
      store.succeed(id);
    }
    expect(store.history.value).toHaveLength(200);
    expect(store.history.value[0].id).toBe('t204');
  });

  it('ignores corrupted storage and calls cancel once', () => {
    const storage = memoryStorage('{not-json');
    const cancel = vi.fn();
    const store = createTransferStore({ storage });
    expect(store.tasks.value).toHaveLength(0);

    store.begin({
      id: 't1',
      direction: 'drag-out',
      serverId: 's1',
      serverName: 'web-01',
      name: 'a.txt',
      kind: 'file',
      cancel,
    });
    store.cancelTask('t1');
    store.cancelTask('t1');
    expect(cancel).toHaveBeenCalledTimes(1);
    expect(store.tasks.value[0].message).toBe('正在取消');
  });

  it('clears finished tasks but keeps active ones', () => {
    const store = createTransferStore({ storage: memoryStorage() });
    store.begin(download('a'));
    store.succeed('a');
    store.begin({
      id: 'b',
      direction: 'upload',
      serverId: 's',
      serverName: 's',
      name: 'b',
      kind: 'file',
    });
    store.clearFinished();
    expect(store.tasks.value.map((task) => task.id)).toEqual(['b']);
  });

  it('samples transfer speed from adjacent progress events', () => {
    let clock = 1_000;
    const store = createTransferStore({ storage: memoryStorage(), now: () => clock });
    store.begin(download('t1'));

    store.progress('t1', { transferred: 100, total: 10_000 });
    expect(store.active.value[0].speed).toBe(0);

    clock = 2_000;
    store.progress('t1', { transferred: 1_000_100 });
    expect(store.active.value[0].speed).toBe(1_000_000);

    clock = 3_000;
    store.progress('t1', { transferred: 500_000 });
    expect(store.active.value[0].speed).toBe(0);
  });

  it('clears speed when a task finishes', () => {
    let clock = 1_000;
    const store = createTransferStore({ storage: memoryStorage(), now: () => clock });
    store.begin(download('t1'));
    store.progress('t1', { transferred: 0, total: 10 });
    clock = 2_000;
    store.progress('t1', { transferred: 1_000 });
    expect(store.active.value[0].speed).toBe(1_000);
    store.succeed('t1');
    expect(store.history.value[0].speed).toBe(0);
  });
});