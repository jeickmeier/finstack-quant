/** Independent inflation calibration, stub pricing and Fisher breakeven controls. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { attribution, calibration, core, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

function rpiEnvelope(rate, method, lag = 'none') {
  const step = calibration.calibrationStep('UK-RPI', {
    kind: 'inflation',
    curve_id: 'UK-RPI',
    currency: 'GBP',
    base_date: '2025-01-15',
    discount_curve_id: 'GBP-SONIA',
    index: 'UK-RPI',
    observation_lag: lag,
    base_cpi: 100,
    source_base_date: '2025-01-01',
    source_base_cpi: 100,
    day_count: 'act_365f',
    calendar_id: null,
    method,
    interpolation: 'linear',
    extrapolation: 'flat',
  });
  const quote = calibration.inflationQuoteInflationSwap(
    'ZC1Y',
    '2026-01-15',
    rate,
    'UK-RPI',
    'UK-RPI'
  );
  const index = new core.InflationIndex(
    'UK-RPI',
    [],
    {
      series_id: 'UK-RPI',
      reference_base: 'fixture=100',
      seasonally_adjusted: false,
      currency: 'GBP',
      selection: 'first',
    },
    '2025-01-15'
  ).withExpectedReleases([
    { reference_month: '2026-01-01', expected_release: '2026-02-15', known_on: '2025-01-15' },
  ]);
  const discount = core.DiscountCurve.flat('GBP-SONIA', '2025-01-15', 0, 'act_365f');
  return {
    schema: 'finstack_quant.calibration/1',
    plan: { id: 'rpi', quote_sets: { 'UK-RPI': ['ZC1Y'] }, steps: [step] },
    market_data: [
      { kind: 'inflation_quote', ...quote },
      { kind: 'inflation_fixings', ...JSON.parse(index.toJson()) },
    ],
    prior_market: [{ kind: 'discount_curve', ...JSON.parse(discount.toJson()) }],
  };
}

// One UK-RPI year, January step fixing, unit DF. CPI 100 ± 1e-15 rounds
// to 100, leaving the signed coupon in the per-unit calibration residual.
for (const [method, solver] of [
  ['bootstrap', 'sequential_bootstrap'],
  [{ global_solve: { use_analytical_jacobian: false } }, 'global_fit_lm_weighted_lsq'],
]) {
  for (const [rate, endpoint, residual] of [
    [0.02, 102, 0],
    [-0.01, 99, 0],
    [1e-17, 100, -1e-17],
    [-1e-17, 100, 1e-17],
  ]) {
    test(`UK-RPI endpoint and quote residual for ${solver} at ${rate}`, () => {
      const result = calibration.calibrate(rpiEnvelope(rate, method));
      const report = calibration.calibrationResultStepReport(result, 'UK-RPI');
      assert.equal(result.result.report.success, true);
      assert.equal(report.success, true);
      assert.equal(report.solver_method, solver);
      assert.equal(report.residual_units, 'pv_per_unit_notional');
      assert.deepEqual(Object.keys(report.residuals), ['ZC1Y']);
      assert.equal(report.residuals.ZC1Y, residual);
      const market = core.MarketContext.fromJson(JSON.stringify(result.result.final_market));
      const curve = market.getInflationCurve('UK-RPI');
      assert.equal(curve.getSeries().series_id, 'UK-RPI');
      assert.equal(curve.getSeries().selection, 'first');
      assert.equal(curve.baseDate, '2025-01-01');
      assert.deepEqual(Array.from(curve.knots), [0, 1]);
      assert.equal(curve.cpi('2025-01-01'), 100);
      assert.equal(curve.cpi('2026-01-01'), endpoint);
    });
  }
}

test('UK-RPI calibration rejects day-based lags', () => {
  assert.throws(
    () => calibration.calibrate(rpiEnvelope(0.02, 'bootstrap', '60D')),
    (error) =>
      error.name === 'CalibrationEnvelopeError' && /day-based observation lags/.test(error.message)
  );
});

function stub(base) {
  return valuations.instruments.InflationSwap.fromJson({
    schema: 'finstack_quant.instrument/1',
    instrument: {
      type: 'inflation_swap',
      spec: {
        id: 'ADJ',
        notional: { amount: '1000000000000000', currency: 'USD' },
        start_date: '2025-01-01',
        maturity: '2025-04-01',
        fixed_rate: '0',
        inflation_index_id: 'US-CPI-U',
        inflation_series: {
          series_id: 'US-CPI-U',
          reference_base: 'fixture=100',
          seasonally_adjusted: false,
          currency: 'USD',
          selection: 'first',
        },
        discount_curve_id: 'USD-OIS',
        day_count: 'act_365f',
        business_day_convention: 'unadjusted',
        side: 'pay',
        lag: { months: 3 },
        interpolation: 'step',
        base_cpi: base,
        attributes: {},
      },
    },
  });
}

test('A revised CPI print cannot satisfy a first-release swap', () => {
  const market = new core.MarketContext();
  market.insert(core.DiscountCurve.flat('USD-OIS', '2025-01-31', 0, 'act_365f'));
  const contract = stub(80);
  const index = new core.InflationIndex(
    'US-CPI-U',
    [{ reference_month: '2025-01-01', value: 101, available_on: '2025-01-31' }],
    { ...contract.inflationSeries, selection: 'revision-1' },
    '2025-01-31'
  );
  assert.equal(index.getSeries().selection, 'revision-1');
  market.insertInflationIndex(index);
  assert.throws(
    () => contract.price(market.toJson(), '2025-01-31', null, []),
    /series or release selection/
  );
});

// 120-digit Decimal worksheet, also in rates/tests/inflation_swap/pricing.rs.
// January CPI 100, unit DF, 90/365 year. Par annualizes the exact CPI ratio.
for (const [base, pv, par, parTolerance] of [
  [80, 250_000_000_000_000, 1.4718604091701963, 1e-15],
  [100.00000000000001, -0.14210854715202, -5.763291078943033e-16, 3e-31],
  [99.99999999999999, 0.14210854715202006, 5.763291078943036e-16, 3e-31],
]) {
  test(`Published CPI on a 90-day stub from base ${base}`, () => {
    const market = new core.MarketContext();
    market.insert(core.DiscountCurve.flat('USD-OIS', '2025-01-31', 0, 'act_365f'));
    market.insertInflationIndex(
      new core.InflationIndex(
        'US-CPI-U',
        [{ reference_month: '2025-01-01', value: 100, available_on: '2025-01-31' }],
        {
          series_id: 'US-CPI-U',
          reference_base: 'fixture=100',
          seasonally_adjusted: false,
          currency: 'USD',
          selection: 'first',
        },
        '2025-01-31'
      )
    );
    const result = stub(base).price(market.toJson(), '2025-01-31', null, [
      'par_rate',
      'pv_inflation',
    ]);
    assert.ok(Math.abs(result.measures.par_rate - par) < parTolerance);
    assert.ok(Math.abs(result.measures.pv_inflation - pv) < 1.2e-16);
    assert.ok(Math.abs(Number(result.value.amount) - pv) < 1.2e-16);
    assert.equal(result.value.currency, 'USD');
  });
}

test('A zero base CPI fails instrument validation', () => {
  assert.throws(
    () => stub(0),
    (error) => error.kind === 'validation' && /Values must be positive/.test(error.message)
  );
});

function linker(maturity, frequency, knots) {
  const bond = valuations.instruments.InflationLinkedBond.builder()
    .id('CPI-BOND')
    .notional(new core.Money(1_000_000, new core.Currency('USD')))
    .issueDate('2025-01-01')
    .maturity(maturity)
    .realCoupon('0.04')
    .frequency(core.Tenor.parse(frequency))
    .dayCount('30_360')
    .baseDate('2025-01-01')
    .baseCpi(100)
    .indexationMethod('tips')
    .lag('none')
    .deflationProtection('none')
    .businessDayConvention('unadjusted')
    .stub('none')
    .discountCurveId('USD-OIS')
    .inflationIndexId('US-CPI')
    .inflationSeries({
      series_id: 'US-CPI-U',
      reference_base: 'fixture=100',
      seasonally_adjusted: false,
      currency: 'USD',
      selection: 'first',
    })
    .instrumentPricingOverrides({ market_quotes: { quoted_clean_price_pct: 100 } })
    .attributes({})
    .build();
  const market = new core.MarketContext();
  market.insert(
    new core.DiscountCurve({
      id: 'USD-OIS',
      baseDate: '2025-01-01',
      knots,
      dayCount: 'act_365f',
      interp: 'log_linear',
      extrapolation: 'extend',
    })
  );
  market.insert(
    new core.InflationCurve({
      series: {
        series_id: 'US-CPI-U',
        reference_base: 'fixture=100',
        seasonally_adjusted: false,
        currency: 'USD',
        selection: 'first',
      },
      id: 'US-CPI',
      baseDate: '2025-01-01',
      knots: [0, 100, 2, 100],
      dayCount: 'act_365f',
      interp: 'linear',
      extrapolation: 'flat',
    })
  );
  market.insertInflationIndex(
    new core.InflationIndex(
      'US-CPI',
      [{ reference_month: '2025-01-01', value: 100, available_on: '2025-01-01' }],
      {
        series_id: 'US-CPI-U',
        reference_base: 'fixture=100',
        seasonally_adjusted: false,
        currency: 'USD',
        selection: 'first',
      },
      '2025-01-01'
    ).withExpectedReleases([
      { reference_month: '2025-02-01', expected_release: '2025-03-15', known_on: '2025-01-01' },
      { reference_month: '2025-03-01', expected_release: '2025-04-15', known_on: '2025-01-01' },
      { reference_month: '2025-07-01', expected_release: '2025-08-15', known_on: '2025-01-01' },
      { reference_month: '2025-08-01', expected_release: '2025-09-15', known_on: '2025-01-01' },
      { reference_month: '2026-01-01', expected_release: '2026-02-15', known_on: '2025-01-01' },
      { reference_month: '2026-02-01', expected_release: '2026-03-15', known_on: '2025-01-01' },
    ])
  );
  return { bond, market };
}

test('Linker breakeven_inflation rejects missing nominal_benchmark_bond and matches Fisher vs par nominal bond', () => {
  const { bond, market } = linker(
    '2026-01-01',
    '6M',
    [0, 1, 0.5, 0.9950371902099892, 1, 0.970873786407767]
  );
  const marketJson = market.toJson();
  assert.throws(
    () => bond.price(marketJson, '2025-01-01', null, ['breakeven_inflation']),
    (error) => error.kind === 'validation' && /nominal_benchmark_bond/.test(error.message)
  );
  // Comparable 1Y semi-annual par nominal bond at 5% coupon -> nominal effective annual yield = 1.025^2 - 1 = 0.050625.
  // Par 4% semi-annual linker -> real effective annual yield = 1.02^2 - 1 = 0.0404.
  // Exact Fisher breakeven = (1.050625 / 1.0404) - 1 = 0.009827950788158401.
  const nominal = valuations.instruments.Bond.builder()
    .id('NOM-1Y')
    .notional(new core.Money(1_000_000, new core.Currency('USD')))
    .issueDate('2025-01-01')
    .maturity('2026-01-01')
    .cashflowSpec({
      fixed: {
        coupon_type: 'cash',
        rate: '0.05',
        schedule: {
          frequency: { count: 6, unit: 'months' },
          day_count: '30_360',
          business_day_convention: 'unadjusted',
          calendar_id: 'weekends_only',
          stub: 'none',
          grid: 'natural',
          payment_lag_days: 0,
          adjust_accrual_dates: false,
        },
      },
    })
    .quoteCompounding({ periodic: 2 })
    .discountCurveId('USD-OIS')
    .settlementConvention({
      settlement_days: 0,
      settlement_calendar_id: 'weekends_only',
      ex_coupon_days: 0,
    })
    .build();
  try {
    const bei = bond.breakevenInflationVsBond(nominal, 100.0, marketJson, '2025-01-01');
    assert.ok(Math.abs(bei - 0.009827950788158402) < 1e-12, `got ${bei}`);
  } finally {
    nominal.free();
    bond.free();
    market.free();
  }
});

function cpiMarket(oneYear, twoYear, unrelated) {
  const market = new core.MarketContext();
  market.insert(core.DiscountCurve.flat('USD-OIS', '2025-01-01', 0, 'act_365f'));
  market.insertInflationIndex(
    new core.InflationIndex(
      'US-CPI',
      [],
      {
        series_id: 'US-CPI-U',
        reference_base: 'fixture=100',
        seasonally_adjusted: false,
        currency: 'USD',
        selection: 'first',
      },
      '2025-01-01'
    ).withExpectedReleases([
      { reference_month: '2026-01-01', expected_release: '2026-02-12', known_on: '2025-01-01' },
    ])
  );
  market.insert(
    new core.InflationCurve({
      series: {
        series_id: 'US-CPI-U',
        reference_base: 'fixture=100',
        seasonally_adjusted: false,
        currency: 'USD',
        selection: 'first',
      },
      id: 'US-CPI',
      baseDate: '2025-01-01',
      knots: [0, 100, 0.5, 100, 1, oneYear, 2, twoYear, 3, 100, 30, 100],
      dayCount: 'act_365f',
      interp: 'linear',
      extrapolation: 'flat',
    })
  );
  market.insert(
    new core.InflationCurve({
      series: {
        series_id: 'EU-HICP',
        reference_base: 'fixture=100',
        seasonally_adjusted: false,
        currency: 'EUR',
        selection: 'first',
      },
      id: 'EU-HICP',
      baseDate: '2025-01-01',
      knots: [0, 100, 30, unrelated],
      dayCount: 'act_365f',
      interp: 'linear',
      extrapolation: 'flat',
    })
  );
  return JSON.parse(market.toJson());
}

// Independent 120-digit Decimal. Average the one-year growth change,
// the two-year square-root growth change and seven zeros in bp.
// Unit discount gives USD 1e11 per bp. The 1bp finite difference
// amplifies CPI rounding by about 1e4, hence 2e-12 relative on P&L.
for (const [oneYear, twoYear, shiftBp, pnl] of [
  [100.00000000000001, 100, 1.578983857244667e-13, 0.01578983857244667],
  [99.99999999999999, 100, -1.578983857244667e-13, -0.01578983857244667],
  [101, 99, 5.541596785133283, 554159678513.3282],
]) {
  test(`CPI metric attribution with one-year level ${oneYear} and two-year level ${twoYear}`, () => {
    const trade = valuations.instruments.InflationSwap.builder()
      .id('CPI-ATTR')
      .notional(new core.Money(1e15, new core.Currency('USD')))
      .startDate('2025-01-01')
      .maturity('2026-01-01')
      .fixedRate('0')
      .baseCpi(100)
      .inflationIndexId('US-CPI')
      .inflationSeries({
        series_id: 'US-CPI-U',
        reference_base: 'fixture=100',
        seasonally_adjusted: false,
        currency: 'USD',
        selection: 'first',
      })
      .discountCurveId('USD-OIS')
      .dayCount(core.DayCount.act365f())
      .businessDayConvention('unadjusted')
      .side('pay')
      .lag('none')
      .interpolation('step')
      .attributes({})
      .build();
    const result = attribution.attributePnl(JSON.parse(trade.toJson()), {
      market_t0: cpiMarket(100, 100, 100),
      market_t1: cpiMarket(oneYear, twoYear, 180),
      as_of_t0: '2025-01-01',
      as_of_t1: '2025-01-01',
      method: 'metrics_based',
      metrics: ['inflation01'],
      full_cross_attribution: false,
    });
    assert.equal(result.result_invalid, false);
    assert.equal(result.sensitivity_steps.length, 1);
    const [step] = result.sensitivity_steps;
    assert.equal(step.factor, 'Inflation');
    assert.equal(step.move_unit, 'basis_point');
    assert.ok(Math.abs(step.market_move - shiftBp) <= Math.abs(shiftBp) * 2e-15);
    assert.ok(Math.abs(Number(result.inflation_curves_pnl.amount) - pnl) <= Math.abs(pnl) * 2e-12);
  });
}
