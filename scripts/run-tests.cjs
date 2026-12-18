// Runs the zero-dependency plugin regression suite. `npm test` from the repo root.
const { spawnSync } = require('node:child_process');
const path = require('node:path');
const fs = require('node:fs');

const root = path.resolve(__dirname, '..');
if (!process.env.EPUB_FIXTURE) {
  process.env.EPUB_FIXTURE = path.join(root, 'dev-tools', 'fixtures', 'sample.epub');
}
if (!process.env.PDF_FIXTURE && fs.existsSync(path.join(root, 'dev-tools', 'fixtures', 'sample.pdf'))) {
  process.env.PDF_FIXTURE = path.join(root, 'dev-tools', 'fixtures', 'sample.pdf');
}

const tests = ['test-registration.cjs', 'test-zip.cjs', 'test-formats.cjs', 'test-regression.cjs'];
let failed = 0;
for (const test of tests) {
  console.log(`\n=== ${test} ===`);
  const result = spawnSync(process.execPath, [path.join(root, 'dev-tools', test)], { stdio: 'inherit', env: process.env });
  if (result.status !== 0) failed++;
}
console.log(`\n${tests.length - failed}/${tests.length} plugin test scripts passed.`);
process.exit(failed ? 1 : 0);
