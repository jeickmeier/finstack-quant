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
  for (const method of ['metrics_based', { taylor: {} }]) {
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
    assert.ok(Number(result.credit_curves_pnl.amount) < 0);
    assert.ok(
      Math.abs(Number(result.credit_curves_pnl.amount)) >
        5 * Math.abs(Number(result.residual.amount))
    );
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
  const amount = (m) => Number(m.amount);
  const detail = result.carry_detail;
  assert.ok(amount(detail.funding_cost) > 0);
  assert.ok(Math.abs(amount(result.carry) - amount(result.total_pnl)) < 0.01);
  assert.ok(Math.abs(amount(result.residual)) < 0.01);
  assert.ok(
    Math.abs(
      amount(detail.total) -
        amount(detail.coupon_income.total) -
        amount(detail.pull_to_par) -
        amount(detail.roll_down.total)
    ) < 0.01
  );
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
    assert.ok(Number(result.total_pnl.amount) > 0.01);
    assert.ok(Math.abs(Number(result.vol_pnl.amount) - Number(result.total_pnl.amount)) < 0.01);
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
