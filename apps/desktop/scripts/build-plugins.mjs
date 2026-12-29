import { mkdir, readdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { crc32 } from 'node:zlib';
import { build } from 'vite';
import vue from '@vitejs/plugin-vue';

const appRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const workspaceRoot = path.resolve(appRoot, '..', '..');
const pluginsRoot = path.join(appRoot, 'plugins');
const buildRoot = path.join(appRoot, 'dist-plugins');
const resourcesRoot = path.join(appRoot, 'src-tauri', 'resources', 'plugins');

const aliases = [
  {
    find: '@lightguard/lightui/styles.css',
    replacement: path.join(workspaceRoot, 'packages', 'lightui', 'src', 'styles', 'index.css'),
  },
  {
    find: '@lightguard/plugin-sdk',
    replacement: path.join(workspaceRoot, 'packages', 'plugin-sdk', 'src', 'index.ts'),
  },
  {
    find: '@lightguard/lightui',
    replacement: path.join(workspaceRoot, 'packages', 'lightui', 'src', 'index.ts'),
  },
];

async function collectFiles(dir, base = dir, out = []) {
  const entries = await readdir(dir, { withFileTypes: true });
  entries.sort((a, b) => a.name.localeCompare(b.name));
  for (const entry of entries) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) await collectFiles(full, base, out);
    else out.push({ name: path.relative(base, full).split(path.sep).join('/'), path: full });
  }
  return out;
}

function makeZip(files) {
  const chunks = [];
  const central = [];
  let offset = 0;
  const now = new Date();
  const dosTime = (now.getHours() << 11) | (now.getMinutes() << 5) | Math.floor(now.getSeconds() / 2);
  const dosDate = ((now.getFullYear() - 1980) << 9) | ((now.getMonth() + 1) << 5) | now.getDate();

  for (const file of files) {
    const name = Buffer.from(file.name, 'utf8');
    const data = file.data;
    const crc = crc32(data) >>> 0;
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0x0800, 6);
    local.writeUInt16LE(0, 8);
    local.writeUInt16LE(dosTime, 10);
    local.writeUInt16LE(dosDate, 12);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(name.length, 26);
    local.writeUInt16LE(0, 28);
    chunks.push(local, name, data);

    const cd = Buffer.alloc(46);
    cd.writeUInt32LE(0x02014b50, 0);
    cd.writeUInt16LE(20, 4);
    cd.writeUInt16LE(20, 6);
    cd.writeUInt16LE(0x0800, 8);
    cd.writeUInt16LE(0, 10);
    cd.writeUInt16LE(dosTime, 12);
    cd.writeUInt16LE(dosDate, 14);
    cd.writeUInt32LE(crc, 16);
    cd.writeUInt32LE(data.length, 20);
    cd.writeUInt32LE(data.length, 24);
    cd.writeUInt16LE(name.length, 28);
    cd.writeUInt16LE(0, 30);
    cd.writeUInt16LE(0, 32);
    cd.writeUInt16LE(0, 34);
    cd.writeUInt16LE(0, 36);
    cd.writeUInt32LE(0, 38);
    cd.writeUInt32LE(offset, 42);
    central.push(cd, name);
    offset += local.length + name.length + data.length;
  }

  const centralSize = central.reduce((sum, item) => sum + item.length, 0);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(0, 4);
  end.writeUInt16LE(0, 6);
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(centralSize, 12);
  end.writeUInt32LE(offset, 16);
  end.writeUInt16LE(0, 20);
  return Buffer.concat([...chunks, ...central, end]);
}

async function main() {
  await mkdir(buildRoot, { recursive: true });
  await mkdir(resourcesRoot, { recursive: true });
  for (const name of await readdir(resourcesRoot)) {
    if (name.endsWith('.lgp')) await rm(path.join(resourcesRoot, name));
  }
  const entries = await readdir(pluginsRoot, { withFileTypes: true });
  const pluginDirs = [];
  for (const entry of entries) {
    if (!entry.isDirectory() || entry.name === 'shared') continue;
    const manifestPath = path.join(pluginsRoot, entry.name, 'manifest.json');
    try {
      await stat(manifestPath);
      pluginDirs.push(entry.name);
    } catch {
      /* skip non-plugin directories */
    }
  }
  pluginDirs.sort();
  for (const id of pluginDirs) {
    const root = path.join(pluginsRoot, id);
    const manifest = JSON.parse(await readFile(path.join(root, 'manifest.json'), 'utf8'));
    if (manifest.id !== id) {
      throw new Error(`插件目录 ${id} 与 manifest.id ${manifest.id} 不一致`);
    }
    const outDir = path.join(buildRoot, manifest.id);
    await rm(outDir, { recursive: true, force: true });
    await build({
      configFile: false,
      root,
      base: './',
      publicDir: false,
      logLevel: 'warn',
      plugins: [vue()],
      resolve: { alias: aliases },
      build: {
        outDir,
        emptyOutDir: true,
        target: 'es2022',
        minify: true,
        sourcemap: false,
      },
    });
    await writeFile(path.join(outDir, 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`);
    const files = await collectFiles(outDir);
    const payload = [];
    for (const file of files) {
      payload.push({ name: file.name, data: await readFile(file.path) });
    }
    const zip = makeZip(payload);
    const target = path.join(resourcesRoot, `${manifest.id}.lgp`);
    await writeFile(target, zip);
    console.log(
      `[plugins] ${manifest.id}@${manifest.version} -> ${path.relative(appRoot, target)} (${payload.length} files, ${zip.length} bytes)`,
    );
  }
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
