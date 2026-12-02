import { beforeEach, describe, expect, it } from 'vitest';
import { resetTransferStore, transferStore } from '../../transfers/store';
import {
  beginWriteTransfer,
  failWriteTransfer,
  finishWriteTransfer,
  updateWriteTransfer,
} from './writeTransfer';

beforeEach(() => resetTransferStore());

function begin() {
  return beginWriteTransfer({
    direction: 'upload',
    serverId: 's1',
    serverName: 'web-01',
    name: 'a.txt',
    kind: 'file',
    filesTotal: 2,
    targetPath: '/data',
    cancel: () => {},
  });
}

describe('writeTransfer', () => {
  it('maps write progress to files and bytes', () => {
    const id = begin();
    updateWriteTransfer(
      id,
      {
        fileIndex: 0,
        fileName: 'a.txt',
        transferred: 4,
        total: 10,
        done: 1,
        failed: 0,
      },
      2,
    );

    expect(transferStore.active.value[0]).toMatchObject({
      direction: 'upload',
      status: 'running',
      transferred: 4,
      total: 10,
      filesDone: 1,
      filesTotal: 2,
      message: '上传中 · 第 1 个 · 已完成 1/2',
    });
  });

  it('includes failed file count in the progress message', () => {
    const id = begin();
    updateWriteTransfer(
      id,
      {
        fileIndex: 1,
        fileName: 'b.txt',
        transferred: 3,
        total: 3,
        done: 1,
        failed: 1,
      },
      2,
    );
    expect(transferStore.active.value[0].message).toBe(
      '上传中 · 第 2 个 · 已完成 1/2 · 失败 1',
    );
  });

  it('finishes saved and failed tasks', () => {
    const saved = begin();
    finishWriteTransfer(saved, { auditId: 1, path: '/data/a.txt' });
    expect(transferStore.history.value[0]).toMatchObject({
      status: 'saved',
      targetPath: '/data/a.txt',
      message: '已上传',
    });

    const failed = begin();
    failWriteTransfer(failed, '磁盘已满');
    expect(transferStore.history.value[0]).toMatchObject({
      status: 'error',
      message: '磁盘已满',
    });
  });
});