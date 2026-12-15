import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test(
  'econ: distinguish insufficient factor history from failed comparable refits',
  { timeout: 60000 },
  () => {
    const url = new URL(
      '../../../finstack-quant/econ/examples/quarterly_borrower.json',
      import.meta.url
    );
    const spec = JSON.parse(readFileSync(url, 'utf8'));
    const day = spec.decisions.find((d) => d.origin === 8102 && d.slot === 'close');
    Object.assign(spec, {
      models: ['dynamic'],
      decisions: [{ ...day, horizons: [1], previous_cutoff: 20320 }],
      targets: spec.targets.filter((t) => t.name === 'fcf'),
      scenarios: [],
      combinations: [],
      simulation: null,
    });
    spec.nowcast.rules = [];
    spec.nowcast.factor = {
      series: [
        ...['orders', 'inputs', 'fixing'].map((name) => ({ name, aggregation: 'monthly' })),
        ...spec.drivers.map(({ name }) => ({ name, aggregation: 'average' })),
      ],
      factors: 1,
      max_iterations: 80,
      tolerance: 0.001,
    };
    const full = econ.forecast(spec).decisions[0].nowcast;
    assert.equal(full.errors, 50);
    assert.ok(full.covariance);
    for (const { update, update_reason: reason, value } of full.rows) {
      assert.equal(reason, null);
      assert.ok(
        Math.abs(update.prior + update.revision + update.news + update.refit - value) < 1e-12
      );
    }
    spec.nowcast.factor.max_iterations = 24;
    const decision = econ.forecast(spec).decisions[0];
    const limited = decision.nowcast;
    assert.deepEqual(limited.means, full.means);
    assert.equal(limited.errors, 31);
    assert.equal(limited.attempts.length, 62);
    const failed = limited.attempts.filter((r) => r.status === 'convergence');
    assert.equal(failed.length, 19);
    assert.ok(failed.every((r) => r.reason && r.outcome_ids.length === 3));
    assert.ok(limited.attempts.some((r) => r.status === 'insufficient_history'));
    assert.equal(limited.covariance, null);
    assert.ok(limited.reason);
    assert.equal(decision.paths.length, 0);
  }
);
