/**
 * Theta for seasoned FX barrier and touch options holds spot fixed: the roll
 * observes the as-of spot, so the barrier state over the roll is the one that
 * spot implies. Rust owns the convention; the same cases run in
 * `finstack-quant-py/tests/test_theta_observed_state.py`.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const inputs = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/valuations/tests/fixtures/fx_barrier_inputs.json',
      import.meta.url
    )
  )
);
inputs.market.surfaces[0].expiries[0] = 0.2;
const AS_OF = '2026-04-30';
const ROLLED = '2026-05-01';
const MARKET = JSON.stringify(inputs.market);

/** Theta of a typed option as of `AS_OF`, read off its `price` result. */
const thetaOf = (option, market) => option.price(market, AS_OF, null, ['theta']).measures.theta;

/** Copy of an instrument envelope with extra spec fields. */
function withSpec(envelope, fields) {
  const copy = structuredClone(envelope);
  Object.assign(copy.instrument.spec, fields);
  return JSON.stringify(copy);
}

/** Up one-touch on the same EURUSD market, monitored from the valuation date. */
function touchEnvelope(fields = {}) {
  return {
    schema: 'finstack_quant.instrument/1',
    instrument: {
      type: 'fx_touch_option',
      spec: {
        attributes: {},
        position: 'long',
        spot_basis: { type: 'cash' },
        barrier: 1.25,
        barrier_direction: 'up',
        base_currency: 'EUR',
        day_count: 'act_365f',
        domestic_discount_curve_id: 'USD-OIS',
        expiry: '2026-07-30',
        payment_date: '2026-07-30',
        foreign_discount_curve_id: 'EUR-OIS',
        id: 'FXTOUCH-EURUSD-UP-THETA',
        monitoring_start_date: AS_OF,
        payout_amount: { amount: '1000000', currency: 'USD' },
        payout_timing: 'at_expiry',
        quote_currency: 'USD',
        touch_type: 'one_touch',
        vol_surface_id: 'EURUSD-BARRIER-VOL-QL',
        ...fields,
      },
    },
  };
}

test('FxBarrierOption theta rolls the barrier state with spot held fixed', () => {
  const option = valuations.instruments.FxBarrierOption.fromJson(JSON.stringify(inputs.instrument));
  const theta = thetaOf(option, MARKET);
  // QuantLib 1.43 AnalyticBarrierEngine at 91 and 90 ACT/365F days.
  // USD subtraction tolerance for spot 1.10, 10% vol and USD/EUR 4%/2.5%.
  assert.ok(Math.abs(theta - -69.94057621322281) < 1e-9);
  assert.ok(theta < 0, `a long up-and-out call far from its barrier decays, got ${theta}`);

  // Spot 1.10 sits below the 1.25 barrier, so the roll observes no breach.
  const observed = valuations.instruments.FxBarrierOption.fromJson(
    withSpec(inputs.instrument, {
      barrier_observation: {
        status: 'not_breached',
        as_of: AS_OF,
        benchmark: 'WMR-4PM',
        cut: 'london_4pm',
      },
    })
  );
  assert.equal(theta, thetaOf(observed, MARKET));
  assert.equal(
    theta,
    valuations.instruments.priceInstrument(JSON.stringify(inputs.instrument), MARKET, AS_OF, null, [
      'theta',
    ]).measures.theta
  );
  // Ordinary seasoned pricing still requires the recorded state.
  assert.throws(() => option.price(MARKET, ROLLED), /barrier_observation/);
});

test('FxTouchOption theta rolls the touch state with spot held fixed', () => {
  const option = valuations.instruments.FxTouchOption.fromJson(JSON.stringify(touchEnvelope()));
  const theta = thetaOf(option, MARKET);
  // Offline lognormal first-passage quote on the same dates and curves.
  assert.ok(Math.abs(theta - -469.97376472822) < 1e-9);
  const observed = valuations.instruments.FxTouchOption.fromJson(
    JSON.stringify(
      touchEnvelope({
        barrier_observation: {
          status: 'not_breached',
          as_of: AS_OF,
          benchmark: 'WMR-4PM',
          cut: 'london_4pm',
        },
      })
    )
  );
  assert.equal(theta, thetaOf(observed, MARKET));
  assert.throws(() => option.price(MARKET, ROLLED), /barrier_observation/);
});

test('standard option Greeks include theta for an FX barrier quoted through fx_spot_id', () => {
  const market = structuredClone(inputs.market);
  market.prices['EURUSD-SPOT'] = { unitless: 1.1 };
  const option = valuations.instruments.FxBarrierOption.fromJson(
    withSpec(inputs.instrument, { fx_spot_id: 'EURUSD-SPOT' })
  );
  const marketJson = JSON.stringify(market);
  const greeks = valuations.instruments.standardOptionGreeks(option.toJson(), marketJson, AS_OF);
  assert.deepEqual(Object.keys(greeks), [
    'delta',
    'gamma',
    'vega',
    'theta',
    'rho',
    'foreign_rho',
    'vanna',
    'volga',
  ]);
  for (const [name, value] of Object.entries(greeks)) {
    assert.ok(Number.isFinite(value), `${name} must be finite`);
  }
  assert.equal(greeks.theta, thetaOf(option, marketJson));
});
