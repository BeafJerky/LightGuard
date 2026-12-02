import type { WriteProgress, WriteResult } from '../../ssh';
import { transferStore, type TransferDirection } from '../../transfers/store';

function writeTaskId(): string {
  return `w${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
}

export function beginWriteTransfer(input: {
  direction: Extract<TransferDirection, 'upload' | 'drag-in'>;
  serverId: string;
  serverName: string;
  name: string;
  kind: 'file' | 'dir';
  filesTotal: number;
  targetPath: string;
  cancel: () => void;
}): string {
  const id = writeTaskId();
  transferStore.begin({
    id,
    ...input,
    total: null,
    status: 'waiting',
    message: '等待上传',
  });
  return id;
}

export function updateWriteTransfer(
  id: string,
  event: WriteProgress,
  filesTotal: number,
): void {
  transferStore.progress(id, {
    transferred: event.transferred,
    total: event.total,
    filesDone: event.done,
    filesTotal,
    message: `上传中 · 第 ${event.fileIndex + 1} 个 · 已完成 ${event.done}/${filesTotal}${
      event.failed ? ` · 失败 ${event.failed}` : ''
    }`,
  });
}

export function finishWriteTransfer(id: string, result: WriteResult): void {
  transferStore.succeed(id, { targetPath: result.path, message: '已上传' });
}

export function failWriteTransfer(id: string, message: string): void {
  transferStore.fail(id, message);
}