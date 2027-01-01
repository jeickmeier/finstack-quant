import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { attribution } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});
const input = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/valuations/tests/fixtures/production_convertible.json',
      import.meta.url
    )
  )
);

test('Taylor and metrics attribution count risky discount moves only as credit', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/attribution/tests/fixtures/production_convertible_credit.json',
        import.meta.url
      )
    )
  );
  // Independent exact-dated daily jump-to-default CRR. ACT/360 piecewise hazards
  // and ACT/365F risk-free factors use the supplied endpoint knots. Linear
  // interpolation of hazard moves estimates the 150bp par-spread tangent
  // at T0 (metrics) and T1 (rolled Taylor). Allow one cent for rebootstrap.
  for (const [method, credit, residual] of [
    ['metrics_based', -63.47630955138, 2.98184857942],
    [{ taylor: {} }, -63.4484732405, 2.95401226853],
  ]) {
    const params = {
      market_t0: fixture.market_t0,
      market_t1: fixture.market_t1,
      as_of_t0: fixture.as_of_t0,
      as_of_t1: fixture.as_of_t1,
      method,
      full_cross_attribution: false,
    };
    const result = attribution.attributePnl(fixture.instrument, params);
    // Rolled-forward rate moves leave only float noise on unchanged rates.
    assert.ok(Math.abs(Number(result.rates_curves_pnl.amount)) < 1e-6);
    assert.ok(
      Math.abs(Number(result.credit_curves_pnl.amount) - credit) < 0.01,
      result.credit_curves_pnl.amount
    );
    assert.ok(
      Math.abs(Number(result.total_pnl.amount) - -60.39317670223) < 1e-6,
      result.total_pnl.amount
    );
    // The frozen opening hazards add USD 0.101284 of carry over the day.
    // The remaining curvature reconciles exact and first-order credit.
    assert.ok(Math.abs(Number(result.residual.amount) - residual) < 0.01);
  }
});

test('metrics attribution reports gross carry and a separate funding overlay', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/attribution/tests/fixtures/production_gross_carry.json',
        import.meta.url
      )
    )
  );
  const bond = fixture.instrument;
  const market = fixture.market;
  const params = {
    market_t0: market,
    market_t1: market,
    as_of_t0: '2025-06-17',
    as_of_t1: '2025-06-18',
    method: 'metrics_based',
    metrics: ['theta', 'carry_total', 'coupon_income', 'pull_to_par', 'roll_down', 'funding_cost'],
    tolerance_abs: 0.01,
    tolerance_pct: 0.001,
    full_cross_attribution: false,
  };
  const result = attribution.attributePnl(bond, params);
  assert.deepEqual(JSON.parse(attribution.attributePnlJson(bond, params)), result);
  assert.throws(
    () => attribution.attributePnl(bond, JSON.stringify(params)),
    (error) => error.kind === 'invalid_type'
  );
  assert.throws(
    () =>
      attribution.attributePnl(bond, {
        market_t0: market,
        market_t1: market,
        as_of_t0: '2025-06-17',
        as_of_t1: '2025-06-18',
        method: 'nope',
      }),
    (error) => error.kind === 'validation' && /unknown variant/.test(error.message)
  );
  // USD 1,018,250.696060391 dirty DCF. Ten remaining semiannual coupons,
  // 5% OIS, 3% repo. Under Rec 02 & Wave 13A #26 (`horizon_constant_yield_value`),
  // settlement on USNY skips Juneteenth (2025-06-19 -> 2025-06-20), splitting
  // the unchanged USD 139.50 gross carry into constant-yield pull_to_par and
  // roll_down. Allow a cent.
  const detail = result.carry_detail;
  for (const [money, expected] of [
    [result.total_pnl, 139.495951019655],
    [result.carry, 139.495951019655],
    [detail.total, 139.495951019655],
    [detail.coupon_income.total, 0],
    [detail.pull_to_par, 199.6271812543273],
    [detail.roll_down.total, -60.1312302346723],
    [detail.funding_cost, 83.6952775171968],
    [result.residual, 0],
  ]) {
    assert.equal(money.currency, 'USD');
    assert.ok(
      Math.abs(Number(money.amount) - expected) < 0.01,
      [money.amount, expected].join(' vs ')
    );
  }
});

test('scalar volatility moves stay out of generic scalar attribution', () => {
  const instrument = structuredClone(input.instrument);
  instrument.instrument.spec.call_put = null;
  instrument.instrument.spec.conversion.ratio = 10;
  const opening = structuredClone(input.market);
  opening.prices.AAPL = { unitless: 80 };
  opening.prices['AAPL-VOL'] = { unitless: 0.25 };
  const closing = structuredClone(opening);
  closing.prices['AAPL-VOL'] = { unitless: 0.26 };
  for (const method of [
    'parallel',
    { waterfall: attribution.defaultWaterfallOrder() },
    { taylor: {} },
  ]) {
    const params = {
      market_t0: opening,
      market_t1: closing,
      as_of_t0: input.as_of,
      as_of_t1: input.as_of,
      method,
      full_cross_attribution: false,
    };
    const result = attribution.attributePnl(instrument, params);
    // Independent 200-step CRR with a zero-mean exercise kink correction,
    // USD 800 conversion value and 275 days remaining. Allow a cent.
    assert.ok(
      Math.abs(Number(result.total_pnl.amount) - 1.854895813879) < 0.01,
      result.total_pnl.amount
    );
    assert.ok(
      Math.abs(Number(result.vol_pnl.amount) - 1.854895813879) < 0.01,
      result.vol_pnl.amount
    );
    assert.ok(Math.abs(Number(result.market_scalars_pnl.amount)) < 0.01);
  }
});

test('attributePnlEnvelope returns the typed twin of attributePnlEnvelopeJson', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/attribution/tests/fixtures/production_convertible_credit.json',
        import.meta.url
      )
    )
  );
  const envelope = {
    schema: 'finstack_quant.attribution/1',
    attribution: {
      instrument: fixture.instrument.instrument,
      market_t0: fixture.market_t0,
      market_t1: fixture.market_t1,
      as_of_t0: fixture.as_of_t0,
      as_of_t1: fixture.as_of_t1,
      method: 'metrics_based',
    },
  };
  const typed = attribution.attributePnlEnvelope(envelope);
  assert.equal(typed.schema, 'finstack_quant.attribution/1');
  assert.ok(typed.result.results_meta);
  assert.deepEqual(typed, JSON.parse(attribution.attributePnlEnvelopeJson(envelope)));
  assert.throws(() => attribution.attributePnlEnvelope({}), /missing field/);
  assert.throws(
    () => attribution.attributePnlEnvelope(JSON.stringify(envelope)),
    /expected an AttributionEnvelope object/
  );
});
