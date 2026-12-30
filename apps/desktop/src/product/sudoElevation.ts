import { reactive } from 'vue';
import { findServer, setServerElevation } from './store';
import { ssh, toSshError, type SshCommandError } from './ssh';
import { toast } from './ui';
import type { ElevateStatus } from './types';

export const sudoDialog = reactive({
  open: false,
  serverId: '',
  serverName: '',
  message: '',
  error: '',
  busy: false,
});

export const DEFAULT_SUDO_MESSAGE =
  '输入服务器账号的 sudo 密码，提权后当前会话的采集、终端、文件与 Docker 操作将自动以管理员权限执行。';

let pending: Array<(status: ElevateStatus | null) => void> = [];

function settleSudoDialog(status: ElevateStatus | null) {
  const resolvers = pending;
  pending = [];
  sudoDialog.open = false;
  sudoDialog.busy = false;
  sudoDialog.error = '';
  resolvers.forEach((resolve) => resolve(status));
}

function notifyElevation(status: ElevateStatus) {
  const reasons = status.reasons.filter(Boolean);
  if (reasons.length > 0) {
    toast({
      title: '已开启 sudo 提权',
      message: reasons.join('；'),
      tone: 'warning',
      duration: 6000,
    });
    return;
  }
  toast({
    title: '已开启 sudo 提权',
    message: status.passwordless
      ? '服务器支持免密 sudo，当前会话的操作将自动提权。'
      : '当前会话的采集、终端、文件与 Docker 操作将自动提权。',
    tone: 'success',
  });
}

function applyElevation(serverId: string, status: ElevateStatus) {
  setServerElevation(serverId, status);
  notifyElevation(status);
}

export function askSudoPassword(serverId: string, message = DEFAULT_SUDO_MESSAGE): Promise<ElevateStatus | null> {
  if (sudoDialog.open) settleSudoDialog(null);
  const server = findServer(serverId);
  sudoDialog.open = true;
  sudoDialog.serverId = serverId;
  sudoDialog.serverName = server?.name ?? serverId;
  sudoDialog.message = message;
  sudoDialog.error = '';
  sudoDialog.busy = false;
  return new Promise((resolve) => {
    pending.push(resolve);
  });
}

export function cancelSudoDialog() {
  if (sudoDialog.busy) return;
  settleSudoDialog(null);
}

export async function submitSudoPassword(password: string): Promise<boolean> {
  if (!sudoDialog.open || sudoDialog.busy) return false;
  if (!password) {
    sudoDialog.error = '请输入 sudo 密码';
    return false;
  }
  const serverId = sudoDialog.serverId;
  sudoDialog.busy = true;
  sudoDialog.error = '';
  try {
    const status = await ssh.elevate(serverId, password);
    applyElevation(serverId, status);
    settleSudoDialog(status);
    return true;
  } catch (raw) {
    const error = toSshError(raw);
    sudoDialog.error = error.message;
    sudoDialog.busy = false;
    return false;
  }
}

/**
 * 确保当前会话已开启 sudo 提权：先尝试免密，需要密码时弹出全局密码框。
 * 返回 null 表示用户取消了提权；失败时抛出 SshCommandError 由调用方展示。
 */
export async function ensureSudoElevation(
  serverId: string,
  message = DEFAULT_SUDO_MESSAGE,
): Promise<ElevateStatus | null> {
  const existing = findServer(serverId)?.elevation;
  if (existing?.active) return existing;
  try {
    const status = await ssh.elevate(serverId);
    applyElevation(serverId, status);
    return status;
  } catch (raw) {
    const error = toSshError(raw);
    if (error.code === 'SUDO_REQUIRED') {
      return askSudoPassword(serverId, message);
    }
    throw error;
  }
}

export async function requestSudoElevation(
  serverId: string,
  message = DEFAULT_SUDO_MESSAGE,
): Promise<ElevateStatus | null> {
  try {
    return await ensureSudoElevation(serverId, message);
  } catch (raw) {
    const error: SshCommandError = toSshError(raw);
    toast({ title: '无法开启 sudo 提权', message: error.message, tone: 'error', duration: 5000 });
    return null;
  }
}

export async function dropSudoElevation(serverId: string): Promise<boolean> {
  try {
    const status = await ssh.dropElevation(serverId);
    setServerElevation(serverId, status);
    toast({ title: '已退出 sudo 提权', message: '后续操作将恢复为当前登录账号。', tone: 'success' });
    return true;
  } catch (raw) {
    const error = toSshError(raw);
    toast({ title: '无法退出 sudo 提权', message: error.message, tone: 'error', duration: 5000 });
    return false;
  }
}
