import { nextTick } from 'vue';
import { isTauriRuntime } from './ssh/tauri';

let signaled = false;

export async function signalAppReady(): Promise<void> {
  if (signaled || !isTauriRuntime()) return;
  signaled = true;
  await nextTick();
  // 窗口仍隐藏时 rAF 与定时器会被节流，直接等 Vue 落盘和主题底色同步后发信号。
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('app_ready');
  } catch (error) {
    console.warn('[lightguard] app ready signal failed', error);
  }
}
