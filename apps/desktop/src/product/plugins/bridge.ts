import { listenEvent } from '../ssh/tauri';
import { findServer, refreshServer } from '../store';
import { toast, type ToastTone } from '../ui';
import { pluginApi } from './api';

interface PluginRpcRequest {
  requestId: string;
  instanceId: string;
  pluginId: string;
  serverId: string;
  method: string;
  params: unknown;
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

async function handleRequest(request: PluginRpcRequest): Promise<void> {
  try {
    if (request.method === 'session.refresh') {
      if (!findServer(request.serverId)) throw new Error('服务器不存在或已被移除');
      await refreshServer(request.serverId);
      await pluginApi.rpcRespond(request.requestId, true, null);
      return;
    }
    if (request.method === 'ui.toast') {
      const params = (request.params ?? {}) as Record<string, unknown>;
      const title = typeof params.title === 'string' ? params.title : '提示';
      const message = typeof params.message === 'string' ? params.message : undefined;
      const rawTone = typeof params.tone === 'string' ? params.tone : 'info';
      const tone: ToastTone =
        rawTone === 'success' || rawTone === 'warning' || rawTone === 'error'
          ? rawTone
          : 'info';
      const duration = typeof params.duration === 'number' ? params.duration : undefined;
      toast({ title, message, tone, duration });
      await pluginApi.rpcRespond(request.requestId, true, null);
      return;
    }
    if (request.method === 'ui.clipboard') {
      const params = (request.params ?? {}) as Record<string, unknown>;
      const text = typeof params.text === 'string' ? params.text : '';
      if (!text) throw new Error('没有可复制的内容');
      if (!navigator.clipboard?.writeText) throw new Error('当前环境不支持剪贴板');
      await navigator.clipboard.writeText(text);
      await pluginApi.rpcRespond(request.requestId, true, null);
      return;
    }
    throw new Error(`不支持的插件调用：${request.method}`);
  } catch (error) {
    await pluginApi
      .rpcRespond(request.requestId, false, null, errorText(error))
      .catch(() => undefined);
  }
}

export function startPluginBridge(): () => void {
  return listenEvent<PluginRpcRequest>('plugin://rpc-request', (payload) => {
    if (!payload?.requestId) return;
    void handleRequest(payload);
  });
}
