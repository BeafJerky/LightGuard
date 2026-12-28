import { state } from '../store';
import { terminalTabCount } from '../terminal/activity';

export interface UpdateGate {
  connections: number;
  terminals: number;
  total: number;
}

export function updateGate(): UpdateGate {
  const connections = state.servers.filter(
    (server) =>
      server.status === 'online' ||
      server.status === 'warning' ||
      server.status === 'connecting',
  ).length;
  const terminals = terminalTabCount.value;
  return { connections, terminals, total: connections + terminals };
}

export function gateMessage(gate: UpdateGate): string | null {
  if (gate.total === 0) return null;
  const parts: string[] = [];
  if (gate.connections) parts.push(`${gate.connections} 个服务器连接`);
  if (gate.terminals) parts.push(`${gate.terminals} 个终端标签`);
  return `更新将断开 ${parts.join('、')}，是否继续？`;
}
