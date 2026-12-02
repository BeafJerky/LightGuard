import { computed, ref } from 'vue';
import {
  ssh,
  type DragOutEntry,
  type DragOutResult,
  type TransferProgress,
} from '../../ssh';
import { isTauriRuntime } from '../../ssh/tauri';
import { toast } from '../../ui';

export type DragOutPhase = 'idle' | 'dragging' | 'transferring' | 'legacy-preparing';

function makeTransferId(): string {
  return `d${Date.now().toString(36)}${Math.random().toString(36).slice(2, 10)}`;
}

function reportResult(result: DragOutResult) {
  if (result.status === 'unsupported') {
    toast({
      title: '拖出仅支持资源管理器',
      message: '请拖到资源管理器文件夹或桌面',
      tone: 'warning',
    });
    return;
  }
  if (result.status === 'partial') {
    toast({
      title: '部分复制完成',
      message: `${result.saved} 项成功，${result.failed.length} 项失败`,
      tone: 'warning',
    });
    return;
  }
  if (result.status === 'saved') {
    toast({
      title: '已复制',
      message: result.destination ? `已复制到 ${result.destination}` : '已完成',
      tone: 'success',
    });
  }
}

/** 拖出下载：CopyHook 目标确认后直接传输；能力缺失时显式回退旧临时副本路径。 */
export function useDragOut(serverId: string) {
  const phase = ref<DragOutPhase>('idle');
  const progress = ref<TransferProgress | null>(null);
  const transferId = ref('');
  const busy = computed(() => phase.value !== 'idle');
  const preparing = computed(() => phase.value === 'legacy-preparing');

  async function legacyStart(entries: DragOutEntry[]) {
    phase.value = 'legacy-preparing';
    progress.value = null;
    let legacyId = '';
    try {
      const ready = await ssh.prepareDragOut({
        serverId,
        entries,
        onEvent: (event) => {
          progress.value = event;
        },
      });
      legacyId = ready.transferId;
      if (ready.fellBackToArchive) {
        toast({
          title: '目录解压失败',
          message: '已改为拖出压缩包',
          tone: 'warning',
        });
      }
      await ssh.dragOutFiles(ready.transferId, ready.localPaths);
    } catch (caught) {
      toast({ title: '拖出失败', message: String(caught), tone: 'error' });
      if (legacyId) await ssh.cleanupDragDir(legacyId);
    } finally {
      phase.value = 'idle';
      progress.value = null;
    }
  }

  async function start(entries: DragOutEntry[]) {
    if (!isTauriRuntime() || busy.value || !entries.length) return;
    phase.value = 'dragging';
    progress.value = null;
    transferId.value = makeTransferId();
    try {
      const capabilities = await ssh.dragOutCapabilities();
      if (capabilities.shellHook !== 'ready') {
        toast({
          title: '拖出增强组件未加载',
          message: '请重启资源管理器或重新安装 LightGuard',
          tone: 'warning',
        });
        await legacyStart(entries);
        return;
      }
      const result = await ssh.startDragOut({
        serverId,
        entries,
        transferId: transferId.value,
        onEvent: (event) => {
          progress.value = event;
          if (event.type === 'progress') {
            phase.value = 'transferring';
          }
        },
      });
      reportResult(result);
    } catch (caught) {
      toast({ title: '拖出失败', message: String(caught), tone: 'error' });
    } finally {
      transferId.value = '';
      phase.value = 'idle';
      progress.value = null;
    }
  }

  function cancel() {
    if (phase.value === 'transferring' && transferId.value) {
      void ssh.sftpTransferCancel(transferId.value).catch(() => {});
    }
  }

  return { phase, progress, transferId, busy, preparing, start, cancel };
}