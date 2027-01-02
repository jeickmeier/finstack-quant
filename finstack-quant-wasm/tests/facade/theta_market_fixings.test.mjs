/**
 * Theta holds market-held fixings at their as-of projections. The SOFR
 * swap in `sofr_swap_inputs.json` is valued on its effective date, so a one-day
 * theta crosses the SOFR fixing dated the valuation date. Rust owns the
 * convention; the same case runs in `finstack-quant-py/tests/test_theta_market_fixings.py`.
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import init, { calibration, core, scenarios, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const inputs = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/valuations/tests/fixtures/sofr_swap_inputs.json',
      import.meta.url
    )
  )
);
inputs.instrument.instrument.spec.fixed_leg.business_day_convention = 'modified_following';
inputs.instrument.instrument.spec.float_leg.business_day_convention = 'modified_following';
const AS_OF = '2026-05-04';
const ROLLED = '2026-05-05';
const INSTRUMENT = JSON.stringify(inputs.instrument);
const calibrationMarket = core.MarketContext.fromJson(
  calibration.calibrate(JSON.stringify(inputs.envelope)).result.final_market
);
const postReleaseMarket = calibrationMarket.withPublishedFixings(AS_OF, ['USD-SOFR']);
const series = new core.ScalarTimeSeries('FIXING:USD-SOFR', [], 'step', 'error', 'USD');
postReleaseMarket.insertSeries(series);
series.free();
const MARKET = postReleaseMarket.toJson();
postReleaseMarket.free();
calibrationMarket.free();

function pv(marketJson, asOf) {
  return Number(
    valuations.instruments.priceInstrument(INSTRUMENT, marketJson, asOf, null, []).value.amount
  );
}

test('OIS theta, opening and closing marks and the crossed fixing match the reference', () => {
  const theta = valuations.instruments.priceInstrument(INSTRUMENT, MARKET, AS_OF, null, ['theta'])
    .measures.theta;
  assert.ok(Number.isFinite(theta), `theta ${theta}`);

  // A scenario time roll materializes the same crossed fixing (as-of
  // projection) and rolls the curves, so it rebuilds theta's rolled market.
  const spec = {
    id: 'theta-1d',
    operations: [
      {
        kind: 'time_roll_forward',
        period: '1D',
        apply_shocks: false,
        roll_mode: 'calendar_days',
        policy: { fixings: 'project', volatility: 'preserve', carry: true, hazard_rolls: [] },
      },
    ],
  };
  const rolled = scenarios.applyScenario(
    JSON.stringify(spec),
    MARKET,
    AS_OF,
    undefined,
    JSON.stringify([inputs.instrument])
  );
  assert.deepEqual(rolled.report.time_roll.failed_instruments, []);
  const fixing = rolled.market.series.find((series) => series.id === 'FIXING:USD-SOFR');
  assert.deepEqual(fixing.observations, []);
  const observed = fixing.model_fixings.find(({ date }) => date === AS_OF);
  assert.equal(observed.as_of, AS_OF);
  assert.equal(observed.index_id, 'USD-SOFR');
  // Offline NumPy 26-quote Curve 490 solve. Natural cubic log DFs, QuantLib
  // 1.43 US settlement and SOFR calendars, annual ACT/360, one-day cutoff,
  // two-day pay lag. Allow solver error in USD and the annualized rate.
  assert.ok(Math.abs(observed.value - 0.0362744934084791) < 1e-12);
  assert.ok(Math.abs(theta - -9.203105660475558) < 1e-6);
  assert.ok(Math.abs(pv(MARKET, AS_OF) - -91334.64664727062) < 1e-6);
  assert.ok(Math.abs(pv(JSON.stringify(rolled.market), ROLLED) - -91343.8497529311) < 1e-6);
});

test('rolled OIS pricing still requires the SOFR fixing', () => {
  const spec = {
    id: 'curves-only',
    operations: [
      {
        kind: 'time_roll_forward',
        period: '1D',
        apply_shocks: false,
        roll_mode: 'calendar_days',
        policy: { fixings: 'project', volatility: 'preserve', carry: false, hazard_rolls: [] },
      },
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
  // Independent one-year discount factors for flat continuous 4% and 7%.
  for (const [replacement, oneYearFactor] of [
    [market.getDiscount('OIS'), 0.9607894391523232],
    [core.DiscountCurve.flat('OIS', AS_OF, 0.07, 'act_365f'), 0.9323938199059483],
  ]) {
    market.insert(replacement);
    assert.deepEqual(market.curveIds().sort(), ['OIS', 'PROJ']);
    const forward = market.getForward('PROJ');
    assert.ok(Math.abs(forward.df(1) - oneYearFactor) < 1e-14);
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
