import { onBeforeUnmount, onMounted, ref, type Ref } from 'vue';
import { ssh } from '../../ssh';
import { isTauriRuntime } from '../../ssh/tauri';

/** 拖入上传：监听原生拖放，把本地路径分类后分发给文件 / 目录上传入口。 */
export function useDragUpload(opts: {
  active: Ref<boolean>;
  dir: Ref<string>;
  serverId: string;
  onFiles: (paths: string[]) => void;
  onDirs: (paths: string[]) => void;
  onError?: (message: string) => void;
}) {
  const dragOver = ref(false);
  let unlisten: (() => void) | null = null;

  async function handleDrop(paths: string[]) {
    if (!opts.active.value || !paths.length) return;
    try {
      const items = await ssh.classifyDragPaths(paths);
      const files = items.filter((i) => !i.isDir).map((i) => i.path);
      const dirs = items.filter((i) => i.isDir).map((i) => i.path);
      // 混合拖入：先目录批次后文件批次，由调用方按顺序弹窗。
      if (dirs.length) opts.onDirs(dirs);
      if (files.length) opts.onFiles(files);
    } catch (caught) {
      opts.onError?.(String(caught));
    }
  }

  onMounted(async () => {
    if (!isTauriRuntime()) return;
    const { getCurrentWebview } = await import('@tauri-apps/api/webview');
    unlisten = await getCurrentWebview().onDragDropEvent((event) => {
      const payload = event.payload;
      if (payload.type === 'enter' || payload.type === 'over') {
        dragOver.value = opts.active.value;
      } else if (payload.type === 'leave') {
        dragOver.value = false;
      } else if (payload.type === 'drop') {
        dragOver.value = false;
        void handleDrop(payload.paths);
      }
    });
  });
  onBeforeUnmount(() => {
    unlisten?.();
    unlisten = null;
  });

  return { dragOver, handleDrop };
}