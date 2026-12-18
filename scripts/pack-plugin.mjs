// Packs the DSH plugin (and only the plugin runtime files) into a reproducible tgz.
// Usage: node scripts/pack-plugin.mjs [--out-dir dist]
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const manifest = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
const outDir = path.join(root, 'dist');
fs.mkdirSync(outDir, { recursive: true });
for (const name of fs.readdirSync(outDir)) {
  if (/^dsh-reader.*\.tgz$/.test(name)) fs.rmSync(path.join(outDir, name));
}
const npmCli = process.env.npm_execpath && /npm-cli\.js$/.test(process.env.npm_execpath)
  ? process.env.npm_execpath
  : path.join(path.dirname(process.execPath), 'node_modules', 'npm', 'bin', 'npm-cli.js');
const args = ['pack', '--json', '--pack-destination', outDir, '--ignore-scripts'];
const result = fs.existsSync(npmCli)
  ? spawnSync(process.execPath, [npmCli, ...args], {
      cwd: root,
      encoding: 'utf8',
      env: { ...process.env, npm_config_update_notifier: 'false' },
    })
  : spawnSync(`npm ${args.join(' ')}`, {
  cwd: root,
  shell: true,
  encoding: 'utf8',
  env: { ...process.env, npm_config_update_notifier: 'false' },
});
if (result.status !== 0) {
  console.error(result.stdout || '');
  console.error(result.stderr || '');
  process.exit(result.status ?? 1);
}
const info = JSON.parse(result.stdout)[0];
const packedName = info.filename;
const target = `dsh-reader-${manifest.version}.tgz`;
fs.renameSync(path.join(outDir, packedName), path.join(outDir, target));
console.log(`packed ${manifest.name}@${manifest.version} -> dist/${target}`);
console.log(`bytes=${fs.statSync(path.join(outDir, target)).size} files=${info.entryCount}`);
for (const f of info.files.map((f) => f.path).sort()) console.log('  ' + f);
