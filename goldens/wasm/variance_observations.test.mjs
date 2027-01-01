/** Goldens for variance swaps on published and pending closes. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { valuations } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const { priceInstrument, instrumentCashflows } = valuations.instruments;
const { terms, market, expected, live } = load('valuations/variance_observations.json');
const liveMarket = { ...market, ...live.market };

const near = (actual, reference, tolerance, label) =>
  assert.ok(
    Math.abs(Number(actual) - reference) < tolerance,
    `${label}: ${actual} vs ${reference}`
  );

function contractOf(kind, ...overrides) {
  const contract = JSON.parse(
    readFileSync(
      new URL(
        `../../finstack-quant/valuations/tests/instruments/json_examples/${kind}.json`,
        import.meta.url
      )
    )
  );
  Object.assign(contract.instrument.spec, terms, ...overrides);
  return contract;
}

for (const kind of ['variance_swap', 'fx_variance_swap']) {
  test(`${kind} released variance and its unpaid cash`, () => {
    const contract = contractOf(kind);
    const result = priceInstrument(contract, market, '2025-01-08', 'discounting', [
      'variance_expected',
      'variance_realized',
      'dv01',
      'bucketed_dv01',
    ]);
    near(result.value.amount, expected.pv, 1e-8, 'pv');
    near(result.measures.variance_expected, expected.variance, 1e-15, 'expected variance');
    near(result.measures.variance_realized, expected.variance, 1e-15, 'realized variance');
    for (const key of ['dv01', 'bucketed_dv01', 'bucketed_dv01::USD-OIS::1y']) {
      near(result.measures[key], expected.dv01, 1e-9, key);
    }
    const { flows } = instrumentCashflows(contract, market, '2025-01-08', 'discounting');
    assert.equal(flows.length, 1);
    near(flows[0].amount, expected.cash, 1e-8, 'cash');
    near(flows[0].native_pv.amount, expected.pv, 1e-8, 'cash pv');
    assert.deepEqual(flows[0].settlement_source, expected.source);
    const due = priceInstrument(contract, market, '2026-01-08', 'discounting', []);
    near(due.value.amount, expected.cash, 1e-8, 'due');
  });

  test(`${kind} one projected day, then the official close`, () => {
    const contract = contractOf(kind, live.terms);
    const result = priceInstrument(contract, liveMarket, '2025-01-07', 'discounting', [
      'variance_expected',
      'variance_realized',
      'variance_vega',
      'theta',
    ]);
    near(result.value.amount, live.pv, 1e-6, 'pv');
    near(result.measures.theta, live.theta, 1e-6, 'theta');
    near(result.measures.variance_realized, live.realized, 1e-15, 'realized variance');
    near(result.measures.variance_expected, live.variance, 1e-12, 'expected variance');
    near(result.measures.variance_vega, live.variance_vega, 1e-8, 'variance vega');
    contract.instrument.spec.publication = terms.publication;
    const settled = priceInstrument(contract, liveMarket, '2025-01-08', 'discounting', []);
    near(settled.value.amount, expected.cash, 1e-8, 'settled');
  });

  for (const [phase, variance] of Object.entries(live.opening_variance)) {
    test(`${kind} opening variance when ${phase}`, () => {
      const contract = contractOf(kind, live.terms, {
        start_date: '2025-01-07',
        publication: { ...live.terms.publication, phase },
      });
      const result = priceInstrument(contract, liveMarket, '2025-01-07', 'discounting', [
        'variance_expected',
      ]);
      near(result.measures.variance_expected, variance, 1e-12, phase);
    });
  }
}

const strips = load('valuations/variance_strips.json');
for (const c of strips.cases) {
  test(`projected days match QuantLib option strips: ${c.id}`, () => {
    const { first, last, unit } = c.strikes;
    const strikes = Array.isArray(c.strikes)
      ? c.strikes
      : Array.from({ length: last - first + 1 }, (_, i) => (first + i) * unit);
    const quotes = {
      secondary_values: strikes,
      vols_row_major: Array(2 * strikes.length).fill(c.volatility),
    };
    const quoted = { ...c.market, surfaces: [{ ...c.market.surfaces[0], ...quotes }] };
    const { value } = priceInstrument(c.instrument, quoted, c.as_of, 'discounting', []);
    assert.equal(value.currency, 'USD');
    near(value.amount, c.pv, strips.meta.extra.tolerance.pv, c.id);
  });
}
