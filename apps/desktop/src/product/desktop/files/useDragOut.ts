import { ref } from 'vue';
import { ssh, type DragOutEntry, type TransferProgress } from '../../ssh';
import { isTauriRuntime } from '../../ssh/tauri';
import { toast } from '../../ui';

/** 拖出下载：准备本地临时文件后交给 Windows OLE 拖拽；仅 Windows 桌面可用。 */
export function useDragOut(serverId: string) {
  const preparing = ref(false);
  const progress = ref<TransferProgress | null>(null);

  async function start(entries: DragOutEntry[]) {
    if (!isTauriRuntime() || preparing.value || !entries.length) return;
    preparing.value = true;
    progress.value = null;
    let transferId = '';
    try {
      const ready = await ssh.prepareDragOut({
        serverId,
        entries,
        onEvent: (event) => {
          progress.value = event;
        },
      });
      transferId = ready.transferId;
      if (ready.fellBackToArchive) {
        toast({ title: '目录解压失败', message: '已改为拖出压缩包', tone: 'warning' });
      }
      await ssh.dragOutFiles(ready.transferId, ready.localPaths);
    } catch (caught) {
      toast({ title: '拖出失败', message: String(caught), tone: 'error' });
      if (transferId) await ssh.cleanupDragDir(transferId);
    } finally {
      preparing.value = false;
      progress.value = null;
    }
  }

  return { preparing, progress, start };
}