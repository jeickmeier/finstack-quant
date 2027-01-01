import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { models } from '../../index.js';
import { pricingReport, trajectories } from '../../examples/pricing-capture.ts';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('the trajectory renderer displays a single observed instant as a point', () => {
  const data = {
    factors: [{ name: 'spot' }],
    paths: [
      { path_id: 7, times: [0], states: [95], events: [{ kind: 'exercise', step: 0, time: 0 }] },
    ],
  };
  const figure = trajectories(data, 'spot', 'Spot (USD)');
  assert.doesNotMatch(figure, /NaN|Infinity|undefined/);
  assert.match(figure, /<circle cx="296" cy="108" r="3"/);
  assert.match(figure, /Path 7 • Exercise at 0.00 years/);
});

test('the trajectory renderer can plot twelve paths of 16,384 steps', () => {
  const pricer = new models.monteCarlo.EuropeanPricer(12, '11', false, false);
  const result = pricer.priceGbm(
    {
      spot: 100,
      strike: 100,
      rate: 0.03,
      dividend_yield: 0.01,
      volatility: 0.2,
      time_to_expiry: 1,
      option_type: 'call',
    },
    { type: 'uniform', expiry: 1, num_steps: 16384 },
    'USD',
    { mode: 'all' }
  );
  pricer.free();
  assert.equal(result.capture.error, null);
  const paths = result.capture.paths;
  assert.equal(paths.paths[0].times.length, 16385);
  const figure = trajectories(paths, 'spot', 'Spot (USD)');
  assert.equal(figure.match(/<polyline/g).length, 12);
  assert.doesNotMatch(figure, /NaN|Infinity|undefined/);
});

test('the TypeScript report prices and renders its four examples', () => {
  const report = pricingReport();
  assert.doesNotMatch(report, /NaN|Infinity|undefined/);
  assert.match(report, /Annualized variance/);
  assert.match(report, /Discounted call payoff/);
  assert.match(report, /Exercise at/);
  assert.match(report, /Draw spread attribution/);
  assert.match(report, /American put · Three-step tree/);
  assert.match(report, /<line x1=/);
});
