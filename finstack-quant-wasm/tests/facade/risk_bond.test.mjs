// Public quotes against the 160-digit Decimal controls documented in quote_engine.rs.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const { instruments } = valuations;
const data = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/valuations/fixed-income/tests/bond/metrics/bond_quote_controls.json',
      import.meta.url
    ),
    'utf8'
  )
);

test('single principal quotes retain tiny premiums and discounts under both yield conventions', () => {
  const bond = instruments.Bond.fromJson(JSON.stringify(data.bond));
  try {
    assert.equal(data.yield_cases.length, 5);
    for (const row of data.yield_cases) {
      const quotes = instruments.computeQuotes(bond, data.market, data.as_of, {
        dirty_price_currency: row.dirty,
      });
      assert.equal(typeof quotes.ytm, 'number');
      assert.equal(typeof quotes.moosmuller_ytm, 'number');
      assert.ok(Math.abs(quotes.ytm - row.street) < row.limit, String(row.dirty));
      assert.ok(Math.abs(quotes.moosmuller_ytm - row.moosmuller) < row.limit, String(row.dirty));
    }
  } finally {
    bond.free();
  }
});

test('I-spread restates annual SOFR swaps to semiannual before interpolation', () => {
  const bond = instruments.Bond.fromJson(JSON.stringify(data.bond));
  try {
    assert.equal(data.spread_cases.length, 3);
    for (const row of data.spread_cases) {
      const market = structuredClone(data.market);
      const curve = market.curves[0];
      curve.knot_points = row.knots;
      curve.rate_calibration.quotes[0].swap.rate = row.one_year;
      curve.rate_calibration.quotes[1].swap.rate = row.three_year;
      const quotes = instruments.computeQuotes(bond, market, data.as_of, { clean_price_pct: 100 });
      assert.equal(quotes.ytm, 0);
      assert.equal(typeof quotes.i_spread, 'number');
      assert.ok(Math.abs(quotes.i_spread - row.expected) < row.limit, String(row.one_year));
      const price = instruments.computeQuotes(bond, market, data.as_of, {
        i_spread: row.input_spread,
      });
      assert.ok(Math.abs(price.clean_price_pct - row.clean_pct) < 8e-14, String(row.input_spread));
    }
  } finally {
    bond.free();
  }
});

test('invalid annual swap rate fails the I-spread quote', () => {
  const bond = instruments.Bond.fromJson(JSON.stringify(data.bond));
  try {
    const market = structuredClone(data.market);
    market.curves[0].rate_calibration.quotes[0].swap.rate = -1.1;
    assert.throws(
      () => instruments.computeQuotes(bond, market, data.as_of, { clean_price_pct: 100 }),
      (error) => error.kind === 'validation' && /i_spread.*at least -1/.test(error.message)
    );
  } finally {
    bond.free();
  }
});
