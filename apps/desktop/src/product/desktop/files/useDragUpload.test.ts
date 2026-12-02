import { describe, expect, it, vi } from 'vitest';
import { mount } from '@vue/test-utils';
import { defineComponent, ref } from 'vue';
import { useDragUpload } from './useDragUpload';
import { ssh } from '../../ssh';

vi.mock('../../ssh', () => ({
  ssh: {
    classifyDragPaths: vi.fn(async (paths: string[]) =>
      paths.map((p) => ({ path: p, name: p, size: 1, isDir: p.endsWith('/'), fileCount: 1 })),
    ),
  },
}));
vi.mock('../../ssh/tauri', () => ({ isTauriRuntime: () => false }));

function harness(active: boolean, onFiles: (p: string[]) => void, onDirs: (p: string[]) => void) {
  return mount(
    defineComponent({
      setup() {
        return useDragUpload({ active: ref(active), dir: ref('/home'), serverId: 's1', onFiles, onDirs });
      },
      template: '<div />',
    }),
  );
}

describe('useDragUpload', () => {
  it('routes files and dirs separately', async () => {
    const onFiles = vi.fn();
    const onDirs = vi.fn();
    const wrapper = harness(true, onFiles, onDirs);
    await (wrapper.vm as unknown as { handleDrop: (p: string[]) => Promise<void> }).handleDrop(['/a.txt', '/b/']);
    expect(onDirs).toHaveBeenCalledWith(['/b/']);
    expect(onFiles).toHaveBeenCalledWith(['/a.txt']);
  });

  it('ignores drop when inactive', async () => {
    const onFiles = vi.fn();
    const onDirs = vi.fn();
    const wrapper = harness(false, onFiles, onDirs);
    await (wrapper.vm as unknown as { handleDrop: (p: string[]) => Promise<void> }).handleDrop(['/a.txt']);
    expect(onFiles).not.toHaveBeenCalled();
    expect(onDirs).not.toHaveBeenCalled();
  });

  it('reports classify errors', async () => {
    (ssh.classifyDragPaths as ReturnType<typeof vi.fn>).mockRejectedValueOnce(new Error('boom'));
    const onError = vi.fn();
    const wrapper = mount(
      defineComponent({
        setup() {
          return useDragUpload({ active: ref(true), dir: ref('/home'), serverId: 's1', onFiles: vi.fn(), onDirs: vi.fn(), onError });
        },
        template: '<div />',
      }),
    );
    await (wrapper.vm as unknown as { handleDrop: (p: string[]) => Promise<void> }).handleDrop(['/a.txt']);
    expect(onError).toHaveBeenCalled();
  });
});