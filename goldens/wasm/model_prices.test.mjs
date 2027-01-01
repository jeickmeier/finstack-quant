/**
 * Model prices against closed forms, through the WASM API. The Rust suite reads
 * the same file and also covers the cases with no binding.
 */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { core, models } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const { cases } = load('models/model_prices.json');
const select = (model) => cases.filter((c) => c.model === model);

function assertWithin(actual, expected, tolerance, label) {
  assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: ${actual}, expected ${expected}`);
}

test('Hull-White cap and floor strips under scheduled volatility', () => {
  const { hullWhite } = models.rates;
  const [c, ...rest] = select('hull_white_cap_floor');
  assert.equal(rest.length, 0);
  const curve = new core.DiscountCurve({
    id: 'USD-OIS',
    baseDate: '2025-01-01',
    knots: c.discount_knots.flat(),
    interp: 'log_linear',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });
  const params = hullWhite.HullWhiteParams.piecewise(c.kappa, c.vol_times, c.vols);
  try {
    // Fixing, start, end and payment times, and the accrual.
    const periods = Array.from({ length: c.periods }, (_, i) => {
      const [start, end] = [(i + 1) * c.accrual, (i + 2) * c.accrual];
      return [start, start, end, end, c.accrual];
    });
    for (const name of ['cap', 'floor']) {
      const price = hullWhite.hw1fCapFloorPrice(
        params,
        periods,
        c.strike,
        name === 'cap',
        curve,
        curve
      );
      assertWithin(price, c[name], c.tolerance, name);
    }
  } finally {
    params.free();
    curve.free();
  }
});

test('variance gamma with an almost deterministic clock', () => {
  const selected = select('variance_gamma');
  assert.equal(selected.length, 2);
  for (const c of selected) {
    const contract = {
      spot: c.spot,
      strike: c.strike,
      rate: c.rate,
      dividend_yield: c.dividend_yield,
      time_to_expiry: c.expiry,
      option_type: 'call',
    };
    const config = { initial_terms: 64, initial_l: 10, price_abs_tol: 1e-8 };
    const price = models.vgCosPrice(contract, c.vol, c.theta, c.nu, config);
    assertWithin(price, c.expected, c.tolerance, `theta ${c.theta}`);
  }
});
