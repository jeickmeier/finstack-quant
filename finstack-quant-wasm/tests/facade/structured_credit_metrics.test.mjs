import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

function fixture() {
  const f = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_structured_credit.json',
        import.meta.url
      )
    )
  );
  const spec = f.instrument.instrument.spec;
  spec.loss_recognition = 'at_liquidation';
  spec.loss_allocation = 'par_preserving';
  spec.prepayment_spec = { cpr: 0, curve: 'constant' };
  spec.default_spec = { cdr: 0, curve: 'constant' };
  return f;
}

test('Cox pool pricing distinguishes annual intensities above one', () => {
  const f = fixture();
  const spec = f.instrument.instrument.spec;
  const maturity = '2024-02-01';
  Object.assign(spec, {
    frequency: { unit: 'months', count: 1 },
    first_payment_date: maturity,
    maturity,
    recovery_spec: { curve: 'constant', rate: 0, lag_months: 0 },
    stochastic_seed: 42,
  });
  Object.assign(spec.pool.assets[0], { maturity, rate: 0 });
  Object.assign(spec.tranches.tranches[0], { maturity, coupon: { fixed: { rate: '0' } } });
  // Exponential survival at 1/12 year on USD 100m face, calculated offline.
  // USD 0.0001 is one trillionth of face.
  for (const [baseHazard, expected] of [
    [1, 7995558.537067675],
    [2, 15351827.510938592],
    [12, 63212055.882855766],
  ]) {
    spec.stochastic_default_spec = {
      model: 'lognormal_intensity',
      base_hazard: baseHazard,
      log_loading: 0,
      mean_reversion: 0,
    };
    const deal = valuations.instruments.StructuredCredit.fromJson(JSON.stringify(f.instrument));
    try {
      const loss = Number(deal.priceStochastic(f.market, f.as_of, 8, true).expected_loss.amount);
      assert.ok(Math.abs(loss - expected) < 1e-4, `Cox loss at ${baseHazard}`);
    } finally {
      deal.free();
    }
  }
});

for (const cdr of [0, 0.9]) {
  test(`seasoned accrued uses opening face before ${cdr} projected defaults`, () => {
    const f = fixture();
    f.instrument.instrument.spec.default_spec.cdr = cdr;
    const result = valuations.instruments.priceInstrument(
      JSON.stringify(f.instrument),
      JSON.stringify(f.market),
      '2024-02-15',
      'discounting',
      ['accrued']
    );
    assert.ok(Math.abs(result.measures.accrued - 750_000) < 1e-6);
  });
}

// The continuous spread c is bisected offline at a clean 99.25, which settles at par
// on 2024-02-15. On this flat 3% curve the spread compounded n times a year is
// n(e^((r+c)/n) - e^(r/n)): quarterly on the CLO, annual on a European deal.
test('a deal quotes its spreads on its own compounding', () => {
  const f = fixture();
  const { StructuredCredit, trancheMetrics } = valuations.instruments;
  const deal = StructuredCredit.fromJson(JSON.stringify(f.instrument));
  const european = deal.toBuilder().quoteCompounding({ periodic: 1 }).build();
  try {
    assert.deepEqual(deal.quoteCompounding, { periodic: 4 });
    assert.deepEqual(european.quoteCompounding, { periodic: 1 });
    const id = f.instrument.instrument.spec.tranches.tranches[0].id;
    for (const [quoted, expected] of [
      [deal, 317.0494274489677],
      [european, 328.1104877405139],
    ]) {
      const metrics = trancheMetrics(quoted, id, JSON.stringify(f.market), '2024-02-15', 99.25);
      assert.ok(Math.abs(metrics.z_spread_bp - expected) < 1e-5, String(metrics.z_spread_bp));
    }
  } finally {
    deal.free();
    european.free();
  }
});

test('effective CPR/CDR use the configured model', () => {
  const f = fixture();
  const spec = f.instrument.instrument.spec;
  spec.prepayment_spec.cpr = 0.36;
  spec.default_spec.cdr = 0.07;
  const result = valuations.instruments.priceInstrument(
    JSON.stringify(f.instrument),
    JSON.stringify(f.market),
    f.as_of,
    'discounting',
    ['cpr', 'cdr']
  );
  assert.ok(Math.abs(result.measures.cpr - 0.36) < 1e-12);
  assert.ok(Math.abs(result.measures.cdr - 0.07) < 1e-12);
});

test('recovery sensitivity bumps the credit-model recovery', () => {
  const f = fixture();
  const spec = f.instrument.instrument.spec;
  spec.default_spec.cdr = 0.03;
  spec.recovery_spec.rate = 0.55;
  const recovery01 = valuations.instruments.priceInstrument(
    JSON.stringify(f.instrument),
    JSON.stringify(f.market),
    f.as_of,
    'discounting',
    ['recovery01']
  ).measures.recovery01;
  assert.ok(Math.abs(recovery01) > 1);
});

test('a deal call adds the to-call twins next to the to-maturity metrics', () => {
  const f = fixture();
  const spec = f.instrument.instrument.spec;
  const asOf = '2024-02-15';
  const id = spec.tranches.tranches[0].id;
  const maturityDeal = valuations.instruments.StructuredCredit.fromJson(
    JSON.stringify(f.instrument)
  );
  let toMaturity;
  try {
    toMaturity = valuations.instruments.trancheMetrics(
      maturityDeal,
      id,
      JSON.stringify(f.market),
      asOf
    );
  } finally {
    maturityDeal.free();
  }
  assert.equal(toMaturity.wal_to_call, undefined);
  assert.equal(toMaturity.z_spread_to_call_bp, undefined);

  spec.call_assumption = { date: '2026-02-15', price_pct: 100.0, scope: 'deal' };
  spec.liquidation_price_pct = 100.0;
  const callDeal = valuations.instruments.StructuredCredit.fromJson(JSON.stringify(f.instrument));
  try {
    const toCall = valuations.instruments.trancheMetrics(
      callDeal,
      id,
      JSON.stringify(f.market),
      asOf
    );
    // The to-maturity figures are projected without the call and stay put.
    assert.ok(Math.abs(toCall.wal - toMaturity.wal) < 1e-9);
    assert.equal(typeof toCall.wal_to_call, 'number');
    assert.ok(toCall.wal_to_call < toCall.wal);
    assert.equal(typeof toCall.z_spread_to_call_bp, 'number');
    assert.ok(Number.isFinite(toCall.z_spread_to_call_bp));
  } finally {
    callDeal.free();
  }
});

test('clean and dirty targets share coupon-crossing settlement', () => {
  const f = fixture();
  const spec = f.instrument.instrument.spec;
  spec.quote_settlement_date = '2024-05-15';
  const asOf = '2024-02-15';
  const result = valuations.instruments.priceInstrument(
    JSON.stringify(f.instrument),
    JSON.stringify(f.market),
    asOf,
    'discounting',
    ['accrued', 'clean_price', 'dirty_price', 'clean_price_pct', 'dirty_price_pct']
  );
  // Offline ACT/360 quarterly coupons on USD 100m, 44 days accrued.
  // QuantLib 1.43 NYSE Following payment dates discounted from 15 May
  // on a flat ACT/365F 3% curve. CS01 is the +1bp spread change.
  const accrued = 733333.3333333333;
  const clean = 125.60037000793791;
  const dirty = 126333703.34127124;
  assert.ok(Math.abs(result.measures.accrued - accrued) < 1e-6);
  assert.ok(Math.abs(result.measures.clean_price - 125600370.00793791) < 1e-6);
  assert.ok(Math.abs(result.measures.dirty_price - dirty) < 1e-6);
  assert.ok(Math.abs(result.measures.clean_price_pct - clean) < 1e-12);
  assert.ok(Math.abs(result.measures.dirty_price_pct - 126.33370334127125) < 1e-10);
  const id = spec.tranches.tranches[0].id;
  const deal = valuations.instruments.StructuredCredit.fromJson(JSON.stringify(f.instrument));
  try {
    const metrics = valuations.instruments.trancheMetrics(
      deal,
      id,
      JSON.stringify(f.market),
      asOf,
      clean
    );
    assert.ok(Math.abs(metrics.z_spread_bp) < 1e-6);
    assert.ok(Math.abs(metrics.cs01 + 95366.685535621) < 1e-6);
    assert.ok(Math.abs(metrics.spread_duration - 7.548792049418742) < 1e-10);
    assert.ok(Math.abs(metrics.accrued - accrued) < 1e-6);
    assert.equal(typeof metrics.ytm, 'number');
    assert.equal(metrics.metrics, undefined);
    const withRegistry = valuations.instruments.trancheMetrics(
      deal,
      id,
      JSON.stringify(f.market),
      asOf,
      clean,
      ['dv01']
    );
    assert.deepEqual(Object.keys(withRegistry.metrics), ['dv01']);
    assert.ok(Number.isFinite(withRegistry.metrics.dv01));
    const config = {
      num_paths: 1,
      stochastic_rates: false,
      stochastic_credit: false,
      hw1f_mean_reversion: 0.05,
      hw1f_sigma: 0.01,
      prepay_beta: 7,
      credit_loading: 0.3,
      seed: '42',
      tolerance: 1e-12,
    };
    const oas = valuations.instruments.trancheOas(
      deal,
      id,
      JSON.stringify(f.market),
      asOf,
      clean,
      JSON.stringify(config)
    );
    assert.ok(Math.abs(oas.oas) < 1e-8);
    assert.ok(Math.abs(oas.model_price - clean) < 1e-8);
    const breakeven = valuations.instruments.trancheBreakevenCdr(
      deal,
      id,
      JSON.stringify(f.market),
      asOf,
      {
        loss_threshold: { amount: '1', currency: 'USD' },
        min_cdr: 0.0,
        max_cdr: 0.5,
        tolerance: 1e-4,
        max_iterations: 40,
      }
    );
    assert.ok(
      breakeven.status === 'cdr' &&
        Number.isFinite(breakeven.cdr) &&
        breakeven.cdr >= 0 &&
        Number.isFinite(breakeven.safe_cdr) &&
        Number.isFinite(breakeven.breached_cdr)
    );
    // A discount margin exists for floating-rate tranches only; this one is fixed.
    assert.throws(
      () =>
        valuations.instruments.trancheDiscountMargin(
          deal,
          id,
          JSON.stringify(f.market),
          asOf,
          clean
        ),
      (e) => e.kind === 'validation' && /floating-rate/.test(e.message)
    );
  } finally {
    deal.free();
  }
  for (const quote of [{ quoted_clean_price_pct: clean }, { quoted_dirty_price_currency: dirty }]) {
    spec.instrument_pricing_overrides = { market_quotes: quote };
    const priced = valuations.instruments.priceInstrument(
      JSON.stringify(f.instrument),
      JSON.stringify(f.market),
      asOf,
      'discounting',
      ['z_spread', 'cs01', 'spread_duration']
    );
    assert.ok(Math.abs(priced.measures.z_spread) < 1e-8);
    assert.ok(Math.abs(priced.measures.cs01 + 95366.685535621) < 1e-6);
    assert.ok(Math.abs(priced.measures.spread_duration - 7.548792049418742) < 1e-10);
  }
});

test('structured credit errors preserve typed classification', () => {
  const f = fixture();
  const tranche = f.instrument.instrument.spec.tranches.tranches[0].id;
  const grid = JSON.stringify({ cprs: [0], cdrs: [0], severities: [0.4] });
  const check = (kind) => (error) => {
    assert.equal(error.name, 'FinstackError');
    assert.equal(error.kind, kind);
    assert.equal(typeof error.message, 'string');
    return true;
  };
  assert.throws(() => valuations.instruments.StructuredCredit.fromJson('{'), check('validation'));
  const deal = valuations.instruments.StructuredCredit.fromJson(JSON.stringify(f.instrument));
  try {
    assert.throws(
      () =>
        valuations.instruments.trancheScenarioTable(
          deal,
          tranche,
          JSON.stringify({ ...f.market, curves: [] }),
          f.as_of,
          grid
        ),
      check('not_found')
    );
  } finally {
    deal.free();
  }
});

test('tranche analytics borrow a reusable deal across successful and failed calls', () => {
  const f = fixture();
  const tranche = f.instrument.instrument.spec.tranches.tranches[0].id;
  const market = JSON.stringify(f.market);
  const grid = JSON.stringify({ cprs: [0], cdrs: [0], severities: [0.4] });
  const deal = valuations.instruments.StructuredCredit.fromJson(JSON.stringify(f.instrument));
  try {
    const id = deal.id;
    const before = deal.toJson();
    const first = valuations.instruments.trancheScenarioTable(deal, tranche, market, f.as_of, grid);
    assert.equal(first.cells.length, 1);
    assert.equal(deal.id, id);
    assert.equal(deal.toJson(), before);

    assert.throws(
      () => valuations.instruments.trancheScenarioTable(deal, 'missing', market, f.as_of, grid),
      (error) => {
        assert.equal(error.name, 'FinstackError');
        assert.equal(error.kind, 'not_found');
        return true;
      }
    );
    assert.equal(deal.id, id);
    assert.equal(deal.toJson(), before);
    assert.deepEqual(
      valuations.instruments.trancheScenarioTable(deal, tranche, market, f.as_of, grid),
      first
    );
  } finally {
    deal.free();
  }
});

test('a paid-down note keeps its cash with null quotes', () => {
  const f = fixture();
  const note = f.instrument.instrument.spec.tranches.tranches[0];
  note.current_balance.amount = '0';
  const deal = valuations.instruments.StructuredCredit.fromJson(JSON.stringify(f.instrument));
  try {
    const metrics = valuations.instruments.trancheMetrics(
      deal,
      note.id,
      JSON.stringify(f.market),
      f.as_of
    );
    assert.ok(Number.isFinite(metrics.pv));
    assert.equal(metrics.clean_price_pct, null);
    assert.equal(metrics.dirty_price_pct, null);
    assert.equal(metrics.target_price_pct, null);
  } finally {
    deal.free();
  }
});
