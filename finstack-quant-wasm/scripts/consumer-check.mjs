// Install a packed finstack-quant-wasm tarball into a fresh project and import
// it by package name, as a dependent application does. A tarball that omits a
// file its `exports` name, or a dependency the codec needs, fails here. The
// installed package then takes the shared borrower case from filings to ticket.
//
// Usage: node scripts/consumer-check.mjs <tarball>
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const tarball = process.argv[2] && resolve(process.argv[2]);
if (!tarball || !existsSync(tarball)) {
  console.error('usage: consumer-check.mjs <tarball>');
  process.exit(2);
}

// What the consumer runs: the facade, the codec, and the two together on the
// engine's own schema and example.
const PROBE = `
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import init, * as facade from 'finstack-quant-wasm';
import { createWireCodec } from 'finstack-quant-wasm/codec';
import { checkCreditReview } from './credit_review_cases.mjs';

await init({
  module_or_path: readFileSync(
    new URL(import.meta.resolve('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm'))
  ),
});
const bundled = facade.schema.get('valuation_result.schema.json', 'bundled');
const codec = createWireCodec(bundled);
assert.ok(bundled.examples.length > 0, 'the schema carries an example');
for (const example of bundled.examples) {
  const text = JSON.stringify(example);
  assert.equal(codec.stringify(codec.parse(text)), text);
}
const seed = createWireCodec({ type: 'string', pattern: '^(?:0|[1-9][0-9]{0,19})$' });
assert.equal(seed.parse('"18446744073709551615"'), '18446744073709551615');
assert.throws(() => seed.parse('18446744073709551615'));
console.log('consumer check: facade and codec import and agree');
const review = checkCreditReview(facade, JSON.parse(readFileSync('credit_review.json', 'utf8')));
console.log('consumer check: borrower to ticket', review.facility, review.amount);
`;

// The borrower case that the facade, browser and Rust tests check.
const CASE = [
  '../tests/facade/credit_review_cases.mjs',
  '../../finstack-quant/tests/fixtures/credit_review.json',
];

function run(command, args, cwd) {
  const result = spawnSync(command, args, { cwd, stdio: 'inherit' });
  assert.equal(result.status, 0, `${command} ${args.join(' ')} failed`);
}

const dir = mkdtempSync(join(tmpdir(), 'fq-consumer-'));
try {
  writeFileSync(
    join(dir, 'package.json'),
    JSON.stringify({ name: 'consumer', private: true, type: 'module' })
  );
  run('npm', ['install', '--ignore-scripts', '--no-audit', '--no-fund', tarball], dir);
  writeFileSync(join(dir, 'probe.mjs'), PROBE);
  for (const file of CASE) {
    copyFileSync(
      fileURLToPath(new URL(file, import.meta.url)),
      join(dir, file.slice(file.lastIndexOf('/') + 1))
    );
  }
  run(process.execPath, ['probe.mjs'], dir);
} finally {
  rmSync(dir, { recursive: true, force: true });
}
