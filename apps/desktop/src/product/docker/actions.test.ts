import { describe, expect, it } from 'vitest';
import { containerActions, writeConfirmLabel, writeTitle } from './actions';

describe('docker container actions', () => {
  it('offers stop, restart, terminal and remove for active containers', () => {
    expect(containerActions('running').map((option) => option.kind)).toEqual([
      'container.stop',
      'container.restart',
      'container.terminal',
      'container.remove',
    ]);
    expect(containerActions('paused').map((option) => option.kind)).toContain('container.terminal');
    expect(containerActions('running').at(-1)?.danger).toBe(true);
  });

  it('offers start and remove for stopped containers', () => {
    const options = containerActions('exited');
    expect(options.map((option) => option.kind)).toEqual(['container.start', 'container.remove']);
    expect(options[1].danger).toBe(true);
  });

  it('hides actions while the container is being removed', () => {
    expect(containerActions('removing')).toEqual([]);
  });

  it('maps write kinds to dialog titles and confirm labels', () => {
    expect(writeTitle('container.remove')).toBe('删除容器');
    expect(writeTitle('image.pull')).toBe('拉取镜像');
    expect(writeTitle('unknown.kind')).toBe('Docker 操作');
    expect(writeConfirmLabel('image.prune')).toBe('清理');
    expect(writeConfirmLabel('volume.remove')).toBe('删除');
  });
});
