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
    const data = JSON.parse(readFileSync(url, 'utf8'));
    const day = data.decisions.find((d) => d.origin === 8102 && d.slot === 'close');
    const factor = {
      series: [
        ...['orders', 'inputs', 'fixing'].map((name) => ({ name, aggregation: 'monthly' })),
        ...data.drivers.map(({ name }) => ({ name, aggregation: 'average' })),
      ],
      factors: 1,
      max_iterations: 80,
      tolerance: 0.001,
    };
    const spec = {
      entity: 'macro',
      targets: ['output', 'cost', 'rate'],
      releases: data.releases,
      monthly: data.nowcast.monthly,
      rules: [],
      factor,
      calendar: data.calendar,
      first: day.origin,
      last: day.origin,
      period_end: day.period_end,
      cutoff: day.cutoff,
      previous_cutoff: 20320,
      min_history: data.nowcast.min_history,
      min_errors: data.nowcast.min_errors,
    };
    const full = econ.nowcast(spec);
    assert.equal(full.errors, 50);
    assert.ok(full.covariance);
    // Independent dense Gaussian conditioning in R (factors.R design),
    // three monthly indicators and three quarterly means. No revisions.
    const expected = [
      [0.007081143895319046, 0.00006211604876625761, -0.00003681693253176042, 0.007106443011553543],
      [0.007809125821652981, 0.00004280071225719068, -0.00002404673390715012, 0.007827879800003022],
      [0.04186064380922482, 0.00002225346507402082, -0.00001178169781199112, 0.04187111557648685],
    ];
    assert.equal(full.rows.length, expected.length);
    for (const [i, { update, update_reason: reason, value }] of full.rows.entries()) {
      const [prior, news, refit, current] = expected[i];
      assert.equal(reason, null);
      assert.ok(Math.abs(update.prior - prior) < 1e-12);
      assert.ok(Math.abs(update.news - news) < 1e-12);
      assert.ok(Math.abs(update.revision) < 1e-12);
      assert.ok(Math.abs(update.refit - refit) < 1e-12);
      assert.ok(Math.abs(update.current - current) < 1e-12);
      assert.ok(Math.abs(value - current) < 1e-12);
    }
    factor.max_iterations = 24;
    const limited = econ.nowcast(spec);
    assert.deepEqual(limited.means, full.means);
    assert.equal(limited.errors, 31);
    assert.equal(limited.attempts.length, 62);
    const failed = limited.attempts.filter((r) => r.status === 'convergence');
    assert.equal(failed.length, 19);
    assert.ok(failed.every((r) => r.reason && r.outcome_ids.length === 3));
    assert.ok(limited.attempts.some((r) => r.status === 'insufficient_history'));
    assert.equal(limited.covariance, null);
    assert.ok(limited.reason);
  }
);

test('econ: spliceDrivers appends one macro path in the fit driver order', () => {
  const path = {
    name: 'base',
    names: ['rate', 'output'],
    first: 10,
    mean: [0.045, 0.007, 0.044, 0.004, 0.043, 0.005],
    covariance: new Array(36).fill(0),
    lags: 1,
    spectral_radius: 0.5,
    coefficients: [],
    innovation_covariance: [],
    innovations: [],
    n_obs: 0,
    restrictions: [],
    fixed_parameters: true,
  };
  const rows = econ.spliceDrivers({
    names: ['output', 'rate'],
    drivers: [
      [8, [0.01, 0.047]],
      [9, [0.009, 0.046]],
    ],
    path,
    end: 11,
  });
  assert.deepEqual(rows, [
    [8, [0.01, 0.047]],
    [9, [0.009, 0.046]],
    [10, [0.007, 0.045]],
    [11, [0.004, 0.044]],
  ]);
  assert.throws(() => econ.spliceDrivers({ names: ['output'], path, end: 13 }), /end 13/);
});

test('econ: releasesAsOf returns the versions visible on the cutoff day', () => {
  const release = (id, name, period, available, value) => ({
    id,
    entity: 'macro',
    name,
    period,
    period_end: 91 * (period - 8000),
    available,
    value,
  });
  const releases = [
    release('b2', 'rate', 8001, 130, 0.05),
    release('a1-revised', 'output', 8001, 121, 0.03),
    release('a1', 'output', 8001, 120, 0.02),
  ];
  const at = (cutoff) =>
    econ.releasesAsOf({ releases, entity: 'macro', names: ['output', 'rate'], last: 8001, cutoff });
  assert.deepEqual(at(120), [
    { period: 8001, values: [0.02, null], ids: ['a1', null], available: [120, null] },
  ]);
  assert.deepEqual(at(130), [
    {
      period: 8001,
      values: [0.03, 0.05],
      ids: ['a1-revised', 'b2'],
      available: [121, 130],
    },
  ]);
  assert.throws(() => econ.releasesAsOf({ releases: [...releases, releases[0]] }), /names|field/);
});
