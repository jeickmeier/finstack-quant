import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init from '../../index.js';
import { runQuarterlyBorrower } from '../../examples/quarterly-borrower.mjs';

const fixture = new URL(
  '../../../finstack-quant/econ/examples/quarterly_borrower.json',
  import.meta.url
);
const binary = new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url);
await init({ module_or_path: readFileSync(binary) });

test('Juniper borrower forecast keeps scenarios, guidance and published outcomes distinct', () => {
  const spec = JSON.parse(readFileSync(fixture, 'utf8'));
  const report = runQuarterlyBorrower(spec);
  assert.deepEqual(report.first_errors_usd, { management: 6e6, seasonal: 8e6, supplied: 2e6 });
  assert.deepEqual(report.revised_errors_usd, { management: 7e6, seasonal: 9e6, supplied: 3e6 });
  assert.equal(report.guidance_change, -2e6);
  assert.equal(report.prescribed_weights.unattributed, 5.2e6);
  assert.equal(report.prescribed_weights.revision, 1e6);
  const { peers } = report.ebitda_margin_peers;
  assert.ok(peers.length > 0 && !peers.includes(report.issuer));
  const dynamic = report.fcf_outlook_usd.filter((r) => r.model === 'dynamic' && r.horizon === 1);
  const base = dynamic.find((r) => r.scenario === 'base');
  const stressed = dynamic.find((r) => r.scenario === 'downside');
  assert.ok(Number.isFinite(base.forecast));
  assert.ok(Number.isFinite(stressed.forecast));
  assert.equal(stressed.change_from_base, stressed.forecast - base.forecast);
  assert.ok(Number.isFinite(base.p10) && base.p10 <= base.p50 && base.p50 <= base.p90);
  assert.ok(base.negative_frequency >= 0 && base.negative_frequency <= 1);
  assert.deepEqual(
    report.q4_fcf_updates.map((r) => r.decision).filter((d) => d >= 20361),
    [20361, 20364, 20396, 20452, 20469]
  );
});
