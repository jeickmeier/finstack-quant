/** Independent pricing controls alongside the original vendor comparisons. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { calibration, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const root = new URL('../../../finstack-quant/valuations/tests/', import.meta.url);
const load = (path) => JSON.parse(readFileSync(new URL(path, root), 'utf8'));
const ticket = (name) => load(`golden/data/pricing/${name}.json`);
const bond = 'bloomberg/bond/bhccn_10_2032_callable_bloomberg';
const cap = 'bloomberg/cap_floor/usd_cap_5y_atm_black';
const payer = 'bloomberg/swaption/usd_swaption_1y_into_5y_payer_5pct_20261216';
const spx = 'quantlib/variance_swap/spx_variance_swap_1y_skew_quantlib';

function request({ instrument, market, metadata, valuation_date, model }) {
  const data =
    market.kind === 'envelope'
      ? calibration.calibrate(market.envelope).result.final_market
      : market.kind === 'snapshot'
        ? market.data
        : market;
  const date = metadata?.valuation_date ?? valuation_date;
  return (metrics) =>
    valuations.instruments.priceInstrument(instrument, data, date, model, metrics);
}

function close(actual, expected, tolerance) {
  assert.ok(
    Number.isFinite(actual) && Math.abs(actual - expected) <= tolerance,
    `${actual} vs ${expected} ± ${tolerance}`
  );
}

// Equality across requests tests routing only. Each case has separate numerical targets.
function bundle(fixture, metrics, singles) {
  const price = request(fixture);
  const result = price(metrics);
  assert.equal(result.value.currency, 'USD');
  assert.ok(Number.isFinite(Number(result.value.amount)));
  assert.deepEqual(price().value, result.value);
  const reverse = price([...metrics].reverse());
  assert.deepEqual(reverse.value, result.value);
  for (const key of metrics) {
    assert.ok(Number.isFinite(result.measures[key]), key);
    assert.equal(reverse.measures[key], result.measures[key], key);
  }
  for (const key of singles) assert.equal(price([key]).measures[key], result.measures[key], key);
  return result;
}

test('One-call bond, independent tree holder value and Street yield', () => {
  const fixture = load('fixtures/vendor_bond.json');
  const options = ['embedded_option_value', 'option_free_ytm'];
  const result = bundle(fixture, options, options);
  close(Number(result.value.amount), fixture.expected.npv, fixture.tolerances.npv.abs);
  for (const key of options)
    close(result.measures[key], fixture.expected[key], fixture.tolerances[key].abs);
});

// The Rust and Python golden runners compare the unresolved metrics with the screen and bound each gap.
test('BHCCN callable quote, order invariance for the unresolved OAS and option metrics', () => {
  const fixture = ticket(bond);
  const options = ['embedded_option_value', 'option_free_ytm'];
  const quotes = ['clean_price', 'dirty_price', 'ytm'];
  const result = bundle(fixture, [...quotes, 'oas', ...options], options);
  for (const key of quotes)
    close(result.measures[key], fixture.expected[key], fixture.tolerances[key].abs);
});

// DV01 is an order check only. The golden runners compare it with SWPM and bound the gap.
test('SOFR cap, scalar HW1F PV and model vega independent of SWPM calibration', () => {
  const fixture = ticket(cap);
  const result = bundle(fixture, ['hw_sigma_vega', 'dv01'], ['hw_sigma_vega']);
  // Offline scalar control in cap_floor/RECONCILIATION.md. USD and USD per 0.01 sigma.
  close(Number(result.value.amount), 257834.9977767918, 1e-6);
  close(
    result.measures.hw_sigma_vega,
    fixture.expected.hw_sigma_vega,
    fixture.tolerances.hw_sigma_vega.abs
  );
});

test('SWPM payer, independent QuantLib Bachelier derivative and cash NPV', () => {
  const fixture = ticket(payer);
  const { payer: expected, tolerances } = load('fixtures/vendor_swaption.json');
  const greeks = ['vega', 'delta', 'gamma'];
  const result = bundle(fixture, [...greeks, 'dv01'], ['vega']);
  close(Number(result.value.amount), expected.npv, tolerances.npv);
  for (const key of greeks) close(result.measures[key], expected[key], tolerances[key]);
  close(result.measures.dv01, fixture.expected.dv01, fixture.tolerances.dv01.abs);
});

test('SPX discrete close-to-close variance across 251 intervals', () => {
  const fixture = ticket(spx);
  const result = bundle(
    fixture,
    ['variance_notional', 'variance_expected', 'variance_strike_vol'],
    ['variance_expected']
  );
  assert.equal(result.measures.variance_notional, 1_000_000);
  assert.equal(result.measures.variance_strike_vol, 0.2);
  close(
    result.measures.variance_expected,
    fixture.expected.variance_expected,
    fixture.tolerances.variance_expected.abs
  );
});

test('Both BHCCN option metrics require the selected S23 curve', () => {
  const fixture = ticket(bond);
  fixture.instrument.instrument.spec.instrument_pricing_overrides.model_config.tree_discount_curve_id =
    'S23-MISSING';
  const price = request(fixture);
  for (const key of ['embedded_option_value', 'option_free_ytm']) {
    assert.throws(() => price([key]), {
      kind: 'not_found',
      message: /Curve not found: S23-MISSING/,
    });
  }
});

test('Partial HW1F cap settings fail at the pricing boundary', () => {
  const fixture = ticket(cap);
  delete fixture.instrument.instrument.spec.instrument_pricing_overrides.model_config.hw1f_sigma;
  assert.throws(request(fixture), {
    kind: 'validation',
    message: /requires hw1f_mean_reversion with either hw1f_sigma or hw1f_sigma_schedule/,
  });
});

test('The cap schedule must replace the scalar volatility', () => {
  const fixture = ticket(cap);
  const config = fixture.instrument.instrument.spec.instrument_pricing_overrides.model_config;
  config.hw1f_sigma_schedule = { times: [0], values: [0.0102198114667328] };
  const price = request(fixture);
  assert.throws(price, {
    kind: 'validation',
    message: /supplies both hw1f_sigma and hw1f_sigma_schedule/,
  });
  delete config.hw1f_sigma;
  // Same constant short-rate volatility as the archived analytical cap.
  close(Number(price().value.amount), 257834.9977767918, 1e-6);
});

for (const [name, metric, message] of [
  [cap, 'vega', /use hw_sigma_vega/],
  [payer, 'hw_sigma_vega', /hw_sigma_vega requires HullWhite1F/],
]) {
  test(`Vendor pricing rejects mismatched ${metric} shocks`, () => {
    const price = request(ticket(name));
    assert.throws(() => price([metric]), { kind: 'validation', message });
  });
}

for (const [name, fields, kind, message] of [
  [payer, { expiry: '2030-12-20' }, 'validation', /swaption expiry/],
  [payer, { notional: { amount: '10000000', currency: 'USDX' } }, 'validation', /USDX/],
  [
    spx,
    { settlement_date: '2027-04-29' },
    'validation',
    /settlement date precedes final observation/,
  ],
  [spx, { trading_days_per_year: NaN }, 'invalid_type', /NaN/],
  [
    spx,
    { notional: { amount: '1.000000000000000000000000000001', currency: 'USD' } },
    'validation',
    /exactly representable/,
  ],
]) {
  test(`Vendor pricing rejects ${message.source}`, () => {
    const fixture = ticket(name);
    Object.assign(fixture.instrument.instrument.spec, fields);
    assert.throws(request(fixture), { kind, message });
  });
}
