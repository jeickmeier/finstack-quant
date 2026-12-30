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
