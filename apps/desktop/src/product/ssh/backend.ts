import type { Channel } from '@tauri-apps/api/core';
import type { AuthKind } from '../types';

export type BackendAuth = Extract<AuthKind, 'password' | 'key'>;

export type HostKeyState = 'new' | 'known';

export interface SnapshotDisk {
  mount: string;
  fs: string;
  kind: string;
  totalGb: number;
  usedGb: number;
  inodePercent: number;
}

export interface SnapshotInterface {
  name: string;
  ip: string;
  mac: string;
  speed: string;
  rxTotalGb: number;
  txTotalGb: number;
  downMbps: number;
  upMbps: number;
}

export interface SnapshotProcess {
  pid: number;
  name: string;
  user: string;
  cpu: number;
  mem: number;
  state: string;
}

export interface EncryptionInfo {
  cipher: string;
  kex: string;
  mac: string;
}

export interface ServerSnapshot {
  hostname: string;
  os: string;
  kernel: string;
  arch: string;
  timezone: string;
  uptimeSeconds: number;
  bootTime: string;
  cpuModel: string;
  cpuCores: number;
  cpuFreq: string;
  cpuPercent: number;
  cpuCoresLoad: number[];
  load: [number, number, number];
  tempC: number;
  memTotalGb: number;
  memAvailableGb: number;
  memPercent: number;
  swapTotalGb: number;
  swapUsedGb: number;
  diskTotalGb: number;
  diskPercent: number;
  disks: SnapshotDisk[];
  downMbps: number;
  upMbps: number;
  interfaces: SnapshotInterface[];
  gateway: string;
  dns: string;
  publicIp: string;
  mtu: string;
  processes: SnapshotProcess[];
  processCount: number;
  sampledAt: string;
}

export interface ElevateConfig {
  enabled: boolean;
  collect: boolean;
  terminal: boolean;
  files: boolean;
  docker: boolean;
}

export interface ElevateStatus {
  requested: boolean;
  base: boolean;
  collect: boolean;
  terminal: boolean;
  files: string | null;
  docker: string | null;
  reasons: string[];
}

export interface ConnectInput {
  serverId: string;
  host: string;
  port: number;
  user: string;
  auth: BackendAuth;
  secret: string;
  passphrase?: string;
  remember: boolean;
  verifyHostKey: boolean;
  elevate?: ElevateConfig;
}

export interface ConnectResult {
  sessionId: string;
  startedAt: string;
  fingerprint: string;
  hostKeyState: HostKeyState;
  authLabel: string;
  latencyMs: number;
  snapshot: ServerSnapshot;
  encryption?: EncryptionInfo;
  elevation?: ElevateStatus;
}

export interface ReconnectInput {
  serverId: string;
  host: string;
  port: number;
  user: string;
  verifyHostKey: boolean;
  elevate?: ElevateConfig;
}

export interface CredentialStatus {
  saved: boolean;
  auth: BackendAuth | null;
}

export interface SessionStatus {
  connected: boolean;
  sessionId?: string;
}

export type TerminalEvent =
  | { type: 'data'; data: string }
  | { type: 'title'; title: string }
  | { type: 'exit'; code: number | null }
  | { type: 'closed'; reason: string };

export interface TerminalOpenInput {
  serverId: string;
  cols: number;
  rows: number;
  onEvent: (event: TerminalEvent) => void;
}

export interface StatusEvent {
  serverId: string;
  state: 'closed' | 'auth-failed' | 'reconnected';
  code?: string;
  message?: string;
}

export type FileKind = 'file' | 'dir' | 'symlink' | 'other';

export interface FileEntry {
  name: string;
  path: string;
  kind: FileKind;
  size: number;
  mtime: number | null;
  mode: number;
  modeText: string;
  uid: number | null;
  gid: number | null;
  symlinkTarget?: string;
  targetKind?: FileKind;
}

export interface FileListing {
  path: string;
  canonicalPath: string;
  entries: FileEntry[];
  truncated: boolean;
}

export interface SearchResult {
  entries: FileEntry[];
  truncated: boolean;
}

export interface SearchInput {
  serverId: string;
  root: string;
  query: string;
}

export interface TextPreview {
  content: string;
  encoding: 'utf-8' | 'gb18030';
  bytes: number;
  truncated: boolean;
}

export interface ImagePreview {
  mime: string;
  base64: string;
  bytes: number;
}

export interface TransferProgress {
  type: 'progress';
  transferred: number;
  total: number | null;
}

export interface DownloadResult {
  status: 'saved' | 'canceled';
  targetPath?: string;
  bytes: number;
}

export interface DownloadInput {
  serverId: string;
  path: string;
  kind: FileKind;
  transferId: string;
  onEvent: (event: TransferProgress) => void;
}

export interface DownloadToInput extends DownloadInput {
  targetDir: string;
}

export interface PermitStatus {
  serverId: string;
  locked: boolean;
  minutes: number;
  expiresAtMs: number;
  writeActive: boolean;
}

// 后端 `ssh://permit` 直接序列化完整的 `PermitStatus`，所以事件里也带 `writeActive`。
export interface PermitEvent {
  serverId: string;
  locked: boolean;
  minutes: number;
  expiresAtMs: number;
  writeActive: boolean;
}

export interface WriteEvent {
  serverId: string;
  active: boolean;
}

export type WriteKind = 'mkdir' | 'upload' | 'upload-dir' | 'rename' | 'delete' | 'chmod';

export interface WritePreviewInput {
  serverId: string;
  kind: WriteKind;
  payload: Record<string, unknown>;
}

export interface WritePreview {
  previewId: string;
  kind: WriteKind;
  path: string;
  operation: string;
  target: string;
  impact: string;
  rollback: string;
  irreversible: boolean;
  expiresAtMs: number;
  details: Record<string, unknown>;
}

export interface WriteResult {
  auditId: number;
  path: string;
}

export interface UploadSource {
  path: string;
  name: string;
  size: number;
}

export interface ArchiveReport {
  fileCount: number;
  totalBytes: number;
  entries: string[];
}

export interface DragUploadItem {
  path: string;
  name: string;
  size: number;
  isDir: boolean;
  fileCount: number;
}

export interface DragOutEntry {
  path: string;
  kind: FileKind;
}

export interface DragOutReady {
  transferId: string;
  localPaths: string[];
  fellBackToArchive: boolean;
}

export interface PrepareUploadDirResult {
  archivePath: string;
  transferId: string;
  report: ArchiveReport;
}

export interface PrepareDragOutInput {
  serverId: string;
  entries: DragOutEntry[];
  onEvent: (event: TransferProgress) => void;
}

export type DragOutStatus = 'saved' | 'canceled' | 'unsupported' | 'partial';

export interface DragOutFailure {
  name: string;
  message: string;
}

export interface DragOutResult {
  status: DragOutStatus;
  destination?: string;
  bytes: number;
  saved: number;
  failed: DragOutFailure[];
}

export interface DragOutCapabilities {
  shellHook: 'ready' | 'missing' | 'stale';
  protocol: number;
}

export interface StartDragOutInput {
  serverId: string;
  entries: DragOutEntry[];
  transferId: string;
  onEvent: (event: TransferProgress) => void;
}

export interface WriteProgress {
  fileIndex: number;
  fileName: string;
  transferred: number;
  total: number | null;
  done: number;
  failed: number;
}

export type AuditResult = 'success' | 'failed' | 'unknown';

export interface AuditEntry {
  id: number;
  atMs: number;
  serverId: string;
  serverName: string;
  op: string;
  params: string;
  result: AuditResult;
  durationMs: number;
  permitSource: string;
  rollbackOf: number | null;
}

export type AlertSeverity = 'critical' | 'warning' | 'info';
export type AlertStatus = 'active' | 'resolved' | 'ignored';
export type AlertFilterName = 'open' | 'handled' | 'all';

export interface AlertItem {
  id: number;
  serverId: string;
  serverName: string;
  ruleId: string;
  severity: AlertSeverity;
  status: AlertStatus;
  title: string;
  detail: string;
  firstSeenAt: number;
  lastSeenAt: number;
  resolvedAt: number | null;
  ignoreReason: string;
  ignoredUntil: number | null;
}

export interface LoginMonitor {
  serverId: string;
  available: boolean;
  reason: string;
}

export interface AlertsListResult {
  items: AlertItem[];
  activeCount: number;
  loginMonitor: LoginMonitor[];
}

export interface AlertsChangedEvent {
  activeCount: number;
}

export type CommandErrorCode =
  | 'INVALID_INPUT'
  | 'HOST_UNREACHABLE'
  | 'TIMEOUT'
  | 'HANDSHAKE_FAILED'
  | 'HOST_KEY_MISMATCH'
  | 'AUTH_FAILED'
  | 'SESSION_NOT_FOUND'
  | 'SESSION_CLOSED'
  | 'COLLECT_FAILED'
  | 'TERMINAL_FAILED'
  | 'CREDENTIAL_ERROR'
  | 'INTERNAL'
  | 'UNSUPPORTED'
  | 'SFTP_FAILED'
  | 'PATH_INVALID'
  | 'FILE_NOT_FOUND'
  | 'PERMISSION_DENIED'
  | 'FILE_TOO_LARGE'
  | 'FILE_BINARY'
  | 'TRANSFER_FAILED'
  | 'PERMIT_REQUIRED'
  | 'WRITE_BUSY'
  | 'PREVIEW_EXPIRED'
  | 'PREVIEW_FAILED'
  | 'WRITE_FAILED'
  | 'DB_UNAVAILABLE'
  | 'DOCKER_UNAVAILABLE'
  | 'DOCKER_PERMISSION'
  | 'DOCKER_FAILED'
  | 'SUDO_REQUIRED'
  | 'SUDO_FAILED'
  | 'DAEMON_INVALID'
  | 'REGISTRY_FAILED';

export type ConnectStage = 'resolve' | 'tcp' | 'handshake' | 'hostKey' | 'auth' | 'collect';

export type CommandStage = ConnectStage | 'sftp' | 'transfer';

export class SshCommandError extends Error {
  readonly code: CommandErrorCode;
  readonly hint: string;
  readonly stage?: CommandStage;

  constructor(code: CommandErrorCode, message: string, hint = '', stage?: CommandStage) {
    super(message);
    this.name = 'SshCommandError';
    this.code = code;
    this.hint = hint;
    this.stage = stage;
  }
}

const CODES = new Set<string>([
  'INVALID_INPUT',
  'HOST_UNREACHABLE',
  'TIMEOUT',
  'HANDSHAKE_FAILED',
  'HOST_KEY_MISMATCH',
  'AUTH_FAILED',
  'SESSION_NOT_FOUND',
  'SESSION_CLOSED',
  'COLLECT_FAILED',
  'TERMINAL_FAILED',
  'CREDENTIAL_ERROR',
  'INTERNAL',
  'UNSUPPORTED',
  'SFTP_FAILED',
  'PATH_INVALID',
  'FILE_NOT_FOUND',
  'PERMISSION_DENIED',
  'FILE_TOO_LARGE',
  'FILE_BINARY',
  'TRANSFER_FAILED',
  'PERMIT_REQUIRED',
  'WRITE_BUSY',
  'PREVIEW_EXPIRED',
  'PREVIEW_FAILED',
  'WRITE_FAILED',
  'DB_UNAVAILABLE',
  'DOCKER_UNAVAILABLE',
  'DOCKER_PERMISSION',
  'DOCKER_FAILED',
  'SUDO_REQUIRED',
  'SUDO_FAILED',
  'DAEMON_INVALID',
  'REGISTRY_FAILED',
]);

const STAGES = new Set<string>([
  'resolve',
  'tcp',
  'handshake',
  'hostKey',
  'auth',
  'collect',
  'sftp',
  'transfer',
]);

export function toSshError(error: unknown): SshCommandError {
  if (error instanceof SshCommandError) return error;
  if (error && typeof error === 'object') {
    const raw = error as Record<string, unknown>;
    const code = typeof raw.code === 'string' && CODES.has(raw.code) ? (raw.code as CommandErrorCode) : 'INTERNAL';
    const message = typeof raw.message === 'string' && raw.message ? raw.message : '操作失败';
    const hint = typeof raw.hint === 'string' ? raw.hint : '';
    const stage =
      typeof raw.stage === 'string' && STAGES.has(raw.stage) ? (raw.stage as CommandStage) : undefined;
    return new SshCommandError(code, message, hint, stage);
  }
  if (typeof error === 'string' && error) {
    return new SshCommandError('INTERNAL', error);
  }
  return new SshCommandError('INTERNAL', '操作失败');
}

export const UNSUPPORTED_MESSAGE = '真实 SSH 仅桌面版可用';
export const UNSUPPORTED_HINT = '请在 LightGuard 桌面客户端中连接服务器。';

export interface SshBackend {
  readonly available: boolean;
  connect(input: ConnectInput): Promise<ConnectResult>;
  reconnect(input: ReconnectInput): Promise<ConnectResult>;
  snapshot(serverId: string): Promise<ServerSnapshot>;
  sessionStatus(serverId: string): Promise<SessionStatus>;
  disconnect(serverId: string): Promise<void>;
  saveCredentials(serverId: string, auth: BackendAuth, secret: string, passphrase?: string): Promise<void>;
  credentialStatus(serverId: string): Promise<CredentialStatus>;
  forgetCredentials(serverId: string): Promise<void>;
  forgetHostKey(host: string, port: number): Promise<void>;
  terminalOpen(input: TerminalOpenInput): Promise<{ terminalId: string; title: string }>;
  terminalWrite(serverId: string, terminalId: string, data: string): Promise<void>;
  terminalResize(serverId: string, terminalId: string, cols: number, rows: number): Promise<void>;
  terminalClose(serverId: string, terminalId: string): Promise<void>;
  sftpHome(serverId: string): Promise<string>;
  sftpList(serverId: string, path: string): Promise<FileListing>;
  sftpSearch(input: SearchInput): Promise<SearchResult>;
  sftpStat(serverId: string, path: string): Promise<FileEntry>;
  sftpPreviewText(serverId: string, path: string): Promise<TextPreview>;
  sftpPreviewImage(serverId: string, path: string): Promise<ImagePreview>;
  sftpDownload(input: DownloadInput): Promise<DownloadResult>;
  sftpDownloadTo(input: DownloadToInput): Promise<DownloadResult>;
  pickDownloadDir(): Promise<string | null>;
  sftpTransferCancel(transferId: string): Promise<void>;
  resetLocalData(): Promise<void>;
  permitStatus(serverId: string): Promise<PermitStatus>;
  permitUnlock(serverId: string, minutes: number): Promise<PermitStatus>;
  permitLock(serverId: string): Promise<PermitStatus>;
  writePreview(input: WritePreviewInput): Promise<WritePreview>;
  writeExecute(previewId: string, onEvent?: Channel<WriteProgress>): Promise<WriteResult>;
  writeRollback(auditId: number): Promise<WriteResult>;
  pickUploadPaths(): Promise<UploadSource[]>;
  classifyDragPaths(paths: string[]): Promise<DragUploadItem[]>;
  prepareUploadDir(dirs: string[]): Promise<PrepareUploadDirResult>;
  prepareDragOut(input: PrepareDragOutInput): Promise<DragOutReady>;
  dragOutFiles(transferId: string, paths: string[]): Promise<string>;
  cleanupDragDir(transferId: string): Promise<void>;
  dragOutCapabilities(): Promise<DragOutCapabilities>;
  startDragOut(input: StartDragOutInput): Promise<DragOutResult>;
  cleanupDragHandoff(requestId: string): Promise<void>;
  auditList(limit: number, offset: number): Promise<AuditEntry[]>;
  alertsList(filter: AlertFilterName, limit: number, offset: number): Promise<AlertsListResult>;
  alertsIgnore(alertId: number, reason: string, untilMs: number): Promise<void>;
  alertsMute(serverId: string, ruleId: string | null, untilMs: number): Promise<void>;
  testNotification(): Promise<boolean>;
  onStatus(handler: (event: StatusEvent) => void): () => void;
  onPermit(handler: (event: PermitEvent) => void): () => void;
  onWrite(handler: (event: WriteEvent) => void): () => void;
  onAlertsChanged(handler: (event: AlertsChangedEvent) => void): () => void;
}
