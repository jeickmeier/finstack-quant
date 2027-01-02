import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, scenarios } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

// SCENARIOS-015. See test_horizon_normalization.py for 80-digit bc references
// and the explicit 36,500-day near-wipeout and 366-day ACT/365F intervals.
const cases = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/fixtures/horizon_returns.json', import.meta.url)
  )
);

for (const { name, opening, pnl, start, end, total, annual } of cases) {
  test(`normalizeHorizonReturn ${name}`, () => {
    const usd = new core.Currency('USD');
    const mark = core.Money.fromDecimalStr(opening, usd);
    const change = core.Money.fromDecimalStr(pnl, usd);
    try {
      const result = scenarios.normalizeHorizonReturn(mark, change, start, end);
      assert.equal(result.total_return, total);
      if (annual === null || annual === -1) {
        assert.equal(result.annualized_return, annual);
      } else {
        assert.ok(Math.abs(result.annualized_return - annual) <= 1e-15);
      }
    } finally {
      mark.free();
      change.free();
      usd.free();
    }
  });
}

test('normalizeHorizonReturn rejects invalid currency, dates and false wipeout', () => {
  const usd = new core.Currency('USD');
  const eur = new core.Currency('EUR');
  const zero = new core.Money(0, usd);
  const mark = new core.Money(1, usd);
  const foreign = new core.Money(5, eur);
  const gain = new core.Money(9, usd);
  const near = core.Money.fromDecimalStr('-0.9999999999999999999999999999', usd);
  try {
    assert.throws(
      () => scenarios.normalizeHorizonReturn(zero, foreign, '2025-01-01', '2026-01-01'),
      (error) => error.kind === 'validation' && /Currency mismatch/.test(error.message)
    );
    assert.throws(
      () => scenarios.normalizeHorizonReturn(mark, near, '2026-01-01', '2025-01-01'),
      (error) => error.kind === 'validation' && /precedes/.test(error.message)
    );
    assert.throws(
      () => scenarios.normalizeHorizonReturn(mark, near, '2025-01-01', '2026-01-01'),
      (error) => error.kind === 'computation' && /annualized/.test(error.message)
    );
    // Tenfold ending capital in one day implies 10^365 annual growth, beyond binary64.
    assert.throws(
      () => scenarios.normalizeHorizonReturn(mark, gain, '2025-01-01', '2025-01-02'),
      (error) => error.kind === 'computation' && /annualized/.test(error.message)
    );
  } finally {
    gain.free();
    zero.free();
    mark.free();
    near.free();
    foreign.free();
    usd.free();
    eur.free();
  }
});
