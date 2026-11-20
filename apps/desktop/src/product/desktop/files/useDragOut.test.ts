import { describe, expect, it, vi } from 'vitest';
import { useDragOut } from './useDragOut';
import { ssh } from '../../ssh';

vi.mock('../../ssh', () => ({
  ssh: {
    prepareDragOut: vi.fn(async () => ({
      transferId: 't1',
      localPaths: ['C:/x/a.txt'],
      fellBackToArchive: false,
    })),
    dragOutFiles: vi.fn(async () => 'Dropped'),
    cleanupDragDir: vi.fn(async () => {}),
  },
}));
vi.mock('../../ssh/tauri', () => ({ isTauriRuntime: () => true }));
vi.mock('../../ui', () => ({ toast: vi.fn() }));

describe('useDragOut', () => {
  it('prepares then drags then cleans', async () => {
    const { start } = useDragOut('s1');
    await start([{ path: '/a.txt', kind: 'file' }]);
    expect(ssh.prepareDragOut).toHaveBeenCalled();
    expect(ssh.dragOutFiles).toHaveBeenCalledWith('t1', ['C:/x/a.txt']);
    expect(ssh.cleanupDragDir).not.toHaveBeenCalled();
  });

  it('cleans up on failure', async () => {
    vi.mocked(ssh.dragOutFiles).mockRejectedValueOnce(new Error('boom'));
    const { start } = useDragOut('s1');
    await start([{ path: '/a.txt', kind: 'file' }]);
    expect(ssh.cleanupDragDir).toHaveBeenCalledWith('t1');
  });

  it('ignores empty entries', async () => {
    vi.mocked(ssh.prepareDragOut).mockClear();
    const { start } = useDragOut('s1');
    await start([]);
    expect(ssh.prepareDragOut).not.toHaveBeenCalled();
  });
});