/** Goldens for valuation functions that do not price an instrument fixture. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { valuations } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const { expectedPoolLoss, poolLossDistribution, priceInstrument } = valuations.instruments;

const pool = ({ n, pd, recovery, correlation }) => ({
  num_constituents: n,
  default_probability: pd,
  recovery_rate: recovery,
  correlation,
  copula: { type: 'gaussian' },
});

for (const c of load('valuations/production_tranche_loss_reference.json').cases) {
  test(`expectedPoolLoss matches SciPy: n=${c.n} pd=${c.pd} rho=${c.correlation} cap=${c.cap}`, () => {
    const actual = expectedPoolLoss(pool(c), c.cap);
    // Twice the pricer's absolute integration budget, as a fraction of pool notional.
    assert.ok(Math.abs(actual - c.expected_loss) < 2e-10, `${actual} vs ${c.expected_loss}`);
  });
}

const distribution = load('valuations/pool_loss_distribution.json');
for (const c of distribution.cases) {
  test(`poolLossDistribution matches SciPy: n=${c.n} pd=${c.pd} rho=${c.correlation}`, () => {
    const actual = poolLossDistribution(pool(c));
    for (const field of ['losses', 'probabilities']) {
      assert.equal(actual[field].length, c.n + 1);
      actual[field].forEach((value, defaults) => {
        assert.ok(
          Math.abs(value - c[field][defaults]) < distribution.tolerance[field],
          `${field} after ${defaults} defaults: ${value} vs ${c[field][defaults]}`
        );
      });
    }
  });
}

test('the priced tranche reports the SciPy loss of a 125-name pool, in dollars', () => {
  const inputs = JSON.parse(
    readFileSync(
      new URL(
        '../../finstack-quant/valuations/tests/fixtures/production_credit_tranche.json',
        import.meta.url
      ),
      'utf8'
    )
  );
  const result = priceInstrument(
    JSON.stringify(inputs.instrument),
    JSON.stringify(inputs.market),
    inputs.as_of,
    'hazard_rate',
    ['expected_loss']
  );
  // The first reference case, 0.004849053828078889, on USD 1 million of pool notional.
  assert.ok(Math.abs(result.measures.expected_loss - 4849.053828078889) < 2e-4);
});
