/**
 * Theta holds market-held fixings at their as-of projections. The Bloomberg
 * SWPM SOFR OIS golden is valued on its effective date, so a one-day theta
 * crosses the SOFR fixing dated the valuation date. Rust owns the convention;
 * the same case runs in `finstack-quant-py/tests/test_theta_market_fixings.py`.
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import init, { calibration, core, scenarios, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const golden = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/valuations/tests/golden/data/pricing/bloomberg/irs/usd_sofr_5y_receive_fixed_swpm.json',
      import.meta.url
    )
  )
);
const AS_OF = '2026-05-04';
const ROLLED = '2026-05-05';
const INSTRUMENT = JSON.stringify(golden.instrument);
const calibrationMarket = core.MarketContext.fromJson(
  calibration.calibrate(JSON.stringify(golden.market.envelope)).result.final_market
);
const postReleaseMarket = calibrationMarket.withPublishedFixings(AS_OF, ['USD-SOFR']);
const MARKET = postReleaseMarket.toJson();
postReleaseMarket.free();
calibrationMarket.free();

function pv(marketJson, asOf) {
  return Number(
    valuations.instruments.priceInstrument(INSTRUMENT, marketJson, asOf, null, []).value.amount
  );
}

test('OIS theta equals the reprice on the one-day time-rolled market', () => {
  const theta = valuations.instruments.priceInstrument(INSTRUMENT, MARKET, AS_OF, null, ['theta'])
    .measures.theta;
  assert.ok(Number.isFinite(theta), `theta ${theta}`);

  // A scenario time roll materializes the same crossed fixing (as-of
  // projection) and rolls the curves, so it rebuilds theta's rolled market.
  const spec = {
    id: 'theta-1d',
    operations: [
      { kind: 'time_roll_forward', period: '1D', apply_shocks: false, roll_mode: 'calendar_days' },
    ],
  };
  const rolled = scenarios.applyScenario(
    JSON.stringify(spec),
    MARKET,
    AS_OF,
    undefined,
    JSON.stringify([golden.instrument])
  );
  assert.deepEqual(rolled.report.time_roll.failed_instruments, []);
  const fixing = rolled.market.series.find((series) => series.id === 'FIXING:USD-SOFR');
  assert.ok(
    fixing.observations.some(([date]) => date === AS_OF),
    'the fixing dated the valuation date is crossed'
  );

  const expected = pv(JSON.stringify(rolled.market), ROLLED) - pv(MARKET, AS_OF);
  assert.ok(Math.abs(theta - expected) < 1e-6, `theta ${theta} versus reprice ${expected}`);
});

test('rolled OIS pricing still requires the SOFR fixing', () => {
  const spec = {
    id: 'curves-only',
    operations: [
      { kind: 'time_roll_forward', period: '1D', apply_shocks: false, roll_mode: 'calendar_days' },
    ],
  };
  const rolled = scenarios.applyScenario(JSON.stringify(spec), MARKET, AS_OF);
  const market = core.MarketContext.fromJson(rolled.market);
  const published = market.withPublishedFixings(ROLLED, ['USD-SOFR']);
  assert.throws(() => pv(published.toJson(), ROLLED), /FIXING:USD-SOFR/);
  published.free();
  market.free();
});

test('replacing an overnight source preserves and refreshes its projection', () => {
  const curve = core.DiscountCurve.flat('OIS', AS_OF, 0.04, 'act_365f');
  const seed = new core.MarketContext();
  seed.insert(curve);
  const state = JSON.parse(seed.toJson());
  state.overnight_projections = { OIS: { index_id: 'SOFR', projection_curve_id: 'PROJ' } };
  const market = core.MarketContext.fromJson(JSON.stringify(state));
  for (const [replacement, rate] of [
    [market.getDiscount('OIS'), 0.04],
    [core.DiscountCurve.flat('OIS', AS_OF, 0.07, 'act_365f'), 0.07],
  ]) {
    market.insert(replacement);
    assert.deepEqual(market.curveIds().sort(), ['OIS', 'PROJ']);
    const forward = market.getForward('PROJ');
    assert.ok(Math.abs(forward.df(1) - Math.exp(-rate)) < 1e-14);
    assert.deepEqual(
      JSON.parse(market.toJson()).overnight_projections,
      state.overnight_projections
    );
    forward.free();
    replacement.free();
  }
  market.free();
  seed.free();
  curve.free();
});

test('insertDiscountWithProjection sets and clears the overnight role', () => {
  const curve = core.DiscountCurve.flat('OIS', AS_OF, 0.04, 'act_365f');
  const link = { index_id: 'SOFR', projection_curve_id: 'PROJ' };
  const market = new core.MarketContext();
  assert.equal(market.insertDiscountWithProjection(curve, link), market);
  assert.deepEqual(market.curveIds().sort(), ['OIS', 'PROJ']);
  assert.deepEqual(JSON.parse(market.toJson()).overnight_projections, { OIS: link });
  const before = market.toJson();
  for (const args of [[], [undefined]]) {
    assert.throws(() => market.insertDiscountWithProjection(curve, ...args), TypeError);
    assert.equal(market.toJson(), before);
  }
  market.insert(curve);
  assert.deepEqual(market.curveIds().sort(), ['OIS', 'PROJ']);
  market.insertDiscountWithProjection(curve, null);
  assert.deepEqual(market.curveIds(), ['OIS']);
  assert.ok(!JSON.parse(market.toJson()).overnight_projections);
  for (const invalid of [
    { index_id: 'FIXING:SOFR', projection_curve_id: 'PROJ' },
    { index_id: 'SOFR' },
  ]) {
    assert.throws(() => market.insertDiscountWithProjection(curve, invalid));
    assert.deepEqual(market.curveIds(), ['OIS']);
  }
  market.free();
  curve.free();
});
