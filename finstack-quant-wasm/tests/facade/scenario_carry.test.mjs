import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { scenarios } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('carry retains repeated slots and excludes failed rows in every currency', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL('../../../finstack-quant/scenarios/tests/data/roll_inventory.json', import.meta.url)
    )
  );
  const result = scenarios.applyScenario(
    JSON.stringify(fixture.scenario),
    JSON.stringify(fixture.market),
    fixture.as_of,
    undefined,
    JSON.stringify([fixture.deposit, fixture.unpriced, fixture.deposit])
  );
  const { coverage, total_carry } = result.report.time_roll;
  assert.equal(coverage.status, 'incomplete');
  assert.deepEqual([coverage.requested, coverage.successful, coverage.failed], [3, 2, 1]);
  const [first, failed, last] = coverage.rows;
  assert.deepEqual([first.slot, failed.slot, last.slot], [0, 1, 2]);
  assert.equal(first.instrument_id, 'DEP-A');
  assert.equal(last.instrument_id, 'DEP-A');
  assert.equal(failed.instrument_id, 'DEP-B');
  assert.equal(failed.failure, 'opening_price');
  assert.deepEqual(failed.carry, {});
  assert.deepEqual(first.cash, { USD: { amount: '-100000', currency: 'USD' } });
  // Decimal D(n)=0.96^(n/365). USD 101137.50 at 93 days vs 86 days after the roll.
  // Draw is still in opening PV. 1e-8 USD covers discounting and six-figure cancellation.
  assert.ok(Math.abs(Number(first.opening.amount) - Number('113.36415558389296')) < 1e-8);
  assert.ok(Math.abs(Number(last.closing.amount) - 100169.38912060982) < 1e-8);
  assert.deepEqual(Object.keys(total_carry), ['USD']);
  assert.ok(Math.abs(Number(total_carry.USD.amount) - 112.04993005183884) < 1e-8);
  assert.equal(scenarios.applicationReportWarningCount(result.report), 1);
  assert.throws(
    () => scenarios.applicationReportWarningCount({ ...result.report, warnings: [] }),
    /action evidence/
  );
});
