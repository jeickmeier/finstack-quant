/** Goldens for the `portfolio` namespace. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { core, portfolio } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

test('deposit books roll up into their parents', () => {
  const { portfolio: spec, opening } = load('portfolio/book_rollup.json');
  const book = portfolio.Portfolio.fromSpec(spec);
  const market = new core.MarketContext();
  const curves = [
    core.DiscountCurve.flat('USD-OIS', spec.as_of, opening.ois, 'act_365f'),
    core.DiscountCurve.flat('USD-SOFR', spec.as_of, opening.sofr, 'act_365f'),
  ];
  try {
    for (const curve of curves) market.insert(curve);
    const totals = portfolio.aggregateByBook(
      portfolio.valuePortfolio(book, market, undefined, []),
      book
    );
    assert.deepEqual(Object.keys(totals).sort(), Object.keys(opening.books).sort());
    for (const [id, expected] of Object.entries(opening.books)) {
      assert.equal(totals[id].currency, 'USD');
      assert.ok(
        Math.abs(Number(totals[id].amount) - expected) < 1e-6,
        `${id}: ${totals[id].amount}`
      );
    }
  } finally {
    for (const handle of [book, market, ...curves]) handle.free();
  }
});

const near = (actual, expected, tolerance, label) =>
  assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: ${actual} vs ${expected}`);

test('linked sector effects match a decimal calculation', () => {
  const { periods, expected, tolerance } = load('portfolio/brinson_link.json');
  const { linked_sectors: sectors, ...totals } = expected;
  const linked = portfolio.brinsonLinked(periods);
  for (const [name, value] of Object.entries(totals)) near(linked[name], value, tolerance, name);
  assert.equal(linked.linked_sectors.length, sectors.length);
  sectors.forEach(({ sector, ...effects }, i) => {
    assert.equal(linked.linked_sectors[i].sector, sector);
    for (const [name, value] of Object.entries(effects))
      near(linked.linked_sectors[i][name], value, tolerance, `${sector} ${name}`);
  });
});

test('zero-coupon spread risk in native and base currency', () => {
  const {
    portfolio: spec,
    market: state,
    expected,
    tolerance,
  } = load('portfolio/zero_spread_risk.json');
  const book = portfolio.Portfolio.fromSpec(spec);
  const market = core.MarketContext.fromJson(JSON.stringify(state));
  try {
    const metrics = portfolio.aggregateMetrics(
      portfolio.valuePortfolio(book, market, undefined, ['cs01'])
    );
    for (const [id, { native, usd }] of Object.entries(expected)) {
      const key = `cs01::${id.replace('POS', 'ZERO')}`;
      near(metrics.by_position[id].metrics[key], native, tolerance, `${key} native`);
      near(metrics.aggregated[key].total, usd, tolerance, `${key} USD`);
    }
  } finally {
    book.free();
    market.free();
  }
});
