/**
 * Facade tests for the Rust computations that used to be reachable from
 * Python only (remediation slice S21).
 *
 * Expected values are the Python outputs for the same inputs, so each case
 * is a cross-host fixture: both hosts call the same Rust entry point.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, {
  attribution,
  calibration,
  cashflows,
  core,
  portfolio,
  statements,
  statements_analytics,
  valuations,
} from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const repoFile = (path) => readFileSync(new URL(`../../../${path}`, import.meta.url), 'utf8');
const close = (actual, expected, tol, label) =>
  assert.ok(Math.abs(actual - expected) <= tol, `${label}: ${actual} vs ${expected}`);

const EMPTY_MARKET_FIELDS = {
  prices: {},
  series: [],
  inflation_indices: [],
  dividends: [],
  credit_indices: [],
  fx_delta_vol_surfaces: [],
  vol_cubes: [],
  hierarchy: null,
};

// Continuous EUR 2% and USD 4% annual discount factors on the ACT/365F grid.
const EUR_FACTORS = [
  [0, 1],
  [1, 0.9801986733067553],
  [5, 0.9048374180359595],
  [10, 0.8187307530779818],
];
const USD_FACTORS = [
  [0, 1],
  [1, 0.9607894391523232],
  [5, 0.8187307530779818],
  [10, 0.6703200460356393],
];
const UNIT_FACTORS = [
  [0, 1],
  [1, 1],
  [5, 1],
  [10, 1],
];
const discountCurve = (id, base, knot_points) => ({
  type: 'discount',
  id,
  base,
  day_count: 'act_365f',
  knot_points,
  interp_style: 'monotone_convex',
  extrapolation: 'extend',
  rate_calibration: null,
  fx_policy: null,
});

// Python `MarketContext().insert(DiscountCurve.flat("USD-OIS", 2024-01-15, 0.04))`.
const FLAT_USD_MARKET = JSON.stringify({
  schema_version: 1,
  curves: [
    {
      type: 'discount',
      id: 'USD-OIS',
      base: '2024-01-15',
      day_count: 'act_365f',
      knot_points: [
        [0.0, 1.0],
        [1.0, 0.9607894391523232],
      ],
      interp_style: 'log_linear',
      extrapolation: 'extend',
      rate_calibration: null,
      fx_policy: null,
    },
  ],
  fx: null,
  surfaces: [],
  ...EMPTY_MARKET_FIELDS,
});

// USD-OIS 4% / EUR-OIS 2%, EURUSD 1.10 spot and a flat 10% EURUSD vol surface
// (the `_fx_market()` of finstack-quant-py/tests/test_valuations_credit_equity_fx.py).
const FX_MARKET = JSON.stringify({
  schema_version: 1,
  curves: [
    discountCurve('EUR-OIS', '2025-01-15', EUR_FACTORS),
    discountCurve('USD-OIS', '2025-01-15', USD_FACTORS),
  ],
  fx: {
    config: { pivot_currency: 'USD', cache_capacity: 256 },
    quotes: [['EUR', 'USD', 1.1]],
    provider_quotes: [],
    provider_pinned_quotes: [],
    pinned_quotes: [],
  },
  surfaces: [
    {
      id: 'EURUSD-VOL',
      expiries: [0.25, 1.0, 2.0],
      secondary_values: [1.0, 1.12, 1.3],
      secondary_axis: 'strike',
      quote_type: 'black_lognormal',
      interpolation_mode: 'vol',
      vols_row_major: [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1],
    },
  ],
  ...EMPTY_MARKET_FIELDS,
});

const usd = () => new core.Currency('USD');

// ---------------------------------------------------------------- cashflows

// Same fixture as finstack-quant-py/tests/test_cashflows.py::_cashflow_spec().
const CASHFLOW_SPEC = JSON.stringify({
  notional: {
    initial: { amount: '1000000', currency: 'USD' },
    amort: 'none',
    opening_date: '2024-08-31',
  },
  principal_exchange: 'initial_and_final',
  issue_date: '2024-08-31',
  maturity: '2025-08-31',
  coupon_program: [
    {
      kind: 'fixed',
      spec: {
        coupon_type: 'cash',
        rate: '0.06',
        schedule: {
          frequency: { count: 12, unit: 'months' },
          day_count: '30_360',
          business_day_convention: 'following',
          calendar_id: 'weekends_only',
          stub: 'none',
          grid: 'natural',
          payment_lag_days: 0,
          adjust_accrual_dates: false,
        },
      },
    },
  ],
});

test('cashflows.absToSmm matches the Rust ABS kernel', () => {
  assert.equal(cashflows.absToSmm(0.015, 1), 0.015);
  assert.equal(cashflows.absToSmm(0.015, 11), 0.01764705882352941);
  assert.throws(
    () => cashflows.absToSmm(1.5, 1),
    (e) => e.kind === 'validation'
  );
  assert.throws(
    () => cashflows.absToSmm(0.015, 1.5),
    (e) => e.kind === 'invalid_type'
  );
});

test('cashflows schedule analytics match the typed Python CashFlowSchedule methods', () => {
  const schedule = cashflows.buildCashflowSchedule(CASHFLOW_SPEC);
  // The path lists principal balance dates only; the lagged coupon payment
  // moves no principal (record CORE-CONVENTIONS-015 #6).
  const balances = schedule.outstandingByDate();
  assert.deepEqual(
    balances.map((row) => [row.date, Number(row.amount.amount)]),
    [
      ['2024-08-31', 1000000],
      ['2025-08-31', 0],
    ]
  );
  assert.deepEqual(
    schedule.calendarYearLadder().map((row) => [row.year, Number(row.principal_cash.amount)]),
    [
      [2024, -1000000],
      [2025, 1000000],
    ]
  );
});

// ------------------------------------------------------------------ bonds

test('Bond presets, zeroCoupon and return floors construct validated bonds', () => {
  const { Bond, TermLoan } = valuations.instruments;
  assert.equal(Bond.example().id, 'US912828XG33');
  for (const preset of [Bond.exampleFloating(), Bond.exampleCallable(), Bond.exampleAmortizing()]) {
    assert.equal(JSON.parse(preset.toJson()).instrument.type, 'bond');
  }
  const zc = Bond.zeroCoupon(
    'ZC',
    new core.Money(1_000_000, usd()),
    '2024-01-15',
    '2029-01-15',
    { periodic: 1 },
    'USD-OIS'
  );
  assert.equal(
    JSON.parse(zc.toJson()).instrument.spec.cashflow_spec.zero_coupon.day_count,
    'act_365f'
  );
  const callableZc = zc
    .toBuilder()
    .callPut({
      calls: [
        { start: '2026-01-15', end: '2026-01-15', price_pct_of_par: 100.0, make_whole: null },
      ],
      puts: [],
    })
    .build();
  const floored = callableZc
    .toBuilder()
    .returnFloor({ kind: { moic: 1.3 }, issue_price: 'par', window: 'full' })
    .build();
  assert.notEqual(floored.toJson(), callableZc.toJson());
  assert.notEqual(
    callableZc
      .toBuilder()
      .returnFloor({ kind: { xirr: 0.12 }, issue_price: 'par', window: 'full' })
      .build()
      .toJson(),
    callableZc.toJson()
  );
  callableZc.free();
  const frnParams = {
    id: 'FRN',
    notional: { amount: '1000000', currency: 'USD' },
    forward_curve_id: 'USD-SOFR-3M',
    spread_bp: '150',
    issue_date: '2024-01-15',
    maturity: '2029-01-15',
    frequency: { count: 3, unit: 'months' },
    day_count: 'act_360',
    quote_compounding: { periodic: 4 },
    discount_curve_id: 'USD-OIS',
  };
  const frn = Bond.floatingWithConvention(frnParams, 'us_corporate');
  assert.equal(frn.id, 'FRN');
  assert.throws(
    () => Bond.floatingWithConvention(frnParams, 'not_a_convention'),
    (e) => e.kind === 'validation'
  );
  assert.equal(JSON.parse(TermLoan.exampleCallable().toJson()).instrument.type, 'term_loan');
  assert.equal(
    JSON.parse(TermLoan.exampleFloatingWithDdtl().toJson()).instrument.type,
    'term_loan'
  );
});

test('instrumentCashflows and prepared cashflows agree', () => {
  const zc = valuations.instruments.Bond.zeroCoupon(
    'ZC',
    new core.Money(1_000_000, usd()),
    '2024-01-15',
    '2029-01-15',
    { periodic: 1 },
    'USD-OIS'
  );
  const args = [zc.toJson(), FLAT_USD_MARKET, '2024-01-15', 'discounting'];
  const envelope = valuations.instruments.instrumentCashflows(...args);
  assert.equal(typeof envelope, 'object');
  const market = core.MarketContext.fromJson(FLAT_USD_MARKET);
  const instrument = new valuations.instruments.ParsedInstrument(zc.toJson());
  try {
    assert.deepEqual(instrument.cashflows(market, '2024-01-15', 'discounting'), envelope);
  } finally {
    instrument.free();
    market.free();
    zc.free();
  }

  // The success-path content: dated flows whose PVs sum to the priced value.
  assert.equal(typeof envelope.total_pv, 'number');
  assert.ok(Array.isArray(envelope.flows) && envelope.flows.length > 0);
  assert.equal(envelope.reconciles_with_base_value, true);
  const priced = valuations.instruments.priceInstrument(...args);
  assert.ok(Math.abs(envelope.total_pv - Number(priced.value.amount)) < 0.01);
});

test('listModelsGrouped maps each instrument type to its registered models', () => {
  const grouped = valuations.instruments.listModelsGrouped();
  assert.equal(Object.getPrototypeOf(grouped), Object.prototype);
  for (const model of ['discounting', 'hazard_rate', 'tree', 'rates_credit']) {
    assert.ok(grouped.bond.includes(model), `bond prices under ${model}`);
  }
  assert.ok(Object.values(grouped).every((models) => models.every((m) => typeof m === 'string')));
});

test('valuationResultMetricSeries decodes composite metric keys', () => {
  const zc = valuations.instruments.Bond.zeroCoupon(
    'ZC',
    new core.Money(1_000_000, usd()),
    '2024-01-15',
    '2029-01-15',
    { periodic: 1 },
    'USD-OIS'
  );
  const result = valuations.instruments.priceInstrument(
    zc.toJson(),
    FLAT_USD_MARKET,
    '2024-01-15',
    'discounting',
    ['bucketed_dv01']
  );
  const series = valuations.valuationResultMetricSeries(result, 'bucketed_dv01');
  assert.ok(series.length > 0);
  for (const [components, value] of series) {
    assert.equal(components[0], 'USD-OIS');
    assert.equal(typeof value, 'number');
  }
  assert.throws(() => valuations.valuationResultMetricSeries(result, 'bucketed_dv01::'));
});

// ------------------------------------------------------- facilities / loans

test('AssetBackedFacility exposes undrawn, revolving end, projection and IRR', () => {
  const facility = valuations.instruments.AssetBackedFacility.example();
  assert.equal(facility.undrawn.toString(), 'USD 10000000.00');
  assert.equal(facility.effectiveRevolvingEnd, '2026-01-15');
  const projection = facility.project(FLAT_USD_MARKET, '2024-01-15');
  assert.equal(projection.commitment_fees.length, 8);
  // Offline 60-digit Decimal XIRR (ACT/365F) on the non-reinvesting quarterly
  // facility schedule (70M drawn, 80M commitment, 6% fixed ACT/360, 50bp
  // undrawn fee through 2026-01-15, 20% CPR / 2% CDR / 60% 12m recovery lag,
  // 24m term-out par liquidation on NYSE-adjusted 2028-01-18): 0.06412482229625.
  close(facility.facilityIrr(FLAT_USD_MARKET, '2024-01-15'), 0.06412482229620677, 1e-12, 'IRR');
  const dealJson = facility.synthesizedDealJson();
  const deal = JSON.parse(dealJson);
  assert.equal(deal.schema, 'finstack_quant.instrument/1');
  assert.equal(deal.instrument.type, 'structured_credit');
  assert.equal(deal.instrument.spec.tranches.tranches.length, 2);
  const typedDeal = facility.synthesizedDeal();
  try {
    assert.equal(typedDeal.toJson(), dealJson);
    assert.equal(typedDeal.id, deal.instrument.spec.id);
    assert.equal(typedDeal.tranches.tranches.length, 2);
  } finally {
    typedDeal.free();
  }
});

test('RevolvingCredit exposes isStochastic and the expected cashflow schedule', () => {
  const { RevolvingCredit } = valuations.instruments;
  const envelope = JSON.parse(RevolvingCredit.example().toJson());
  envelope.instrument.spec.rate = { fixed: { rate: '0.06' } };
  const facility = RevolvingCredit.fromJson(JSON.stringify(envelope));
  assert.equal(facility.isStochastic, false);
  const schedule = facility.rawCashflowSchedule(FLAT_USD_MARKET, '2024-01-15');
  assert.ok(schedule.flows.length > 0);
  assert.equal(schedule.opening.balance.currency, 'USD');
});

// --------------------------------------------------------------------- FX

test('FxForward presets and the CIP market forward match Python', () => {
  const { FxForward } = valuations.instruments;
  const forward = FxForward.example();
  close(forward.marketForwardRate(FX_MARKET, '2025-01-15'), 1.109139126165159, 1e-12, 'fwd');
  close(
    forward.price(FX_MARKET, '2025-01-15', null, ['dv01']).measures.dv01,
    0.44193883896969055,
    1e-9,
    'dv01'
  );
  const forwardParams = {
    id: 'EURUSD-3M',
    base_currency: 'EUR',
    quote_currency: 'USD',
    trade_date: '2025-01-15',
    tenor: { count: 3, unit: 'months' },
    notional: { amount: '1000000', currency: 'EUR' },
    contract_rate: 1.1,
    domestic_discount_curve_id: 'USD-OIS',
    foreign_discount_curve_id: 'EUR-OIS',
    base_calendar_id: 'weekends_only',
    quote_calendar_id: 'weekends_only',
    settlement_days: 2,
    business_day_convention: 'modified_following',
    preserve_business_eom: false,
  };
  const traded = FxForward.fromTradeDate(forwardParams);
  assert.equal(JSON.parse(traded.toJson()).instrument.spec.maturity, '2025-04-17');
  for (const key of ['settlement_days', 'base_calendar_id', 'business_day_convention']) {
    const missing = { ...forwardParams };
    delete missing[key];
    assert.throws(() => FxForward.fromTradeDate(missing), new RegExp(key));
  }
  assert.throws(() => FxForward.fromTradeDate({ ...forwardParams, settlement_lag: 2 }));
  const withPoints = traded.withForwardPoints(1.1, 0.0025);
  assert.equal(JSON.parse(withPoints.toJson()).instrument.spec.contract_rate, 1.1025);
  const withPips = traded.withForwardPips(1.1, 25, new core.FxPairConvention('EUR', 'USD', 0.0001));
  close(JSON.parse(withPips.toJson()).instrument.spec.contract_rate, 1.1025, 1e-12, 'pips');
  assert.throws(
    () => traded.withForwardPoints(-1, 0),
    (e) => e.kind === 'validation'
  );
});

test('FxOption.european and impliedVol recover the surface vol', () => {
  const { FxOption } = valuations.instruments;
  assert.equal(JSON.parse(FxOption.example().toJson()).instrument.type, 'fx_option');
  const optionParams = {
    id: 'EURUSD-CALL',
    base_currency: 'EUR',
    quote_currency: 'USD',
    strike: 1.12,
    expiry: '2025-06-15',
    notional: { amount: '1000000', currency: 'EUR' },
    domestic_discount_curve_id: 'USD-OIS',
    foreign_discount_curve_id: 'EUR-OIS',
    vol_surface_id: 'EURUSD-VOL',
    option_type: 'call',
    spot_basis: { type: 'cash' },
    delivery: { type: 'cash_at_expiry' },
    delta_convention: { premium_currency: 'USD' },
  };
  const option = FxOption.european(optionParams);
  const price = Number(option.price(FX_MARKET, '2025-01-15').value.amount);
  close(price, 23106.07324729069, 1e-6, 'price');
  close(
    option.impliedVol(FX_MARKET, '2025-01-15', price, {
      max_vol: 5.0,
      vol_tol: 1e-12,
      max_iterations: 100,
      price_abs_tol: 1e-8,
      price_rel_tol: 1e-12,
    }),
    0.1,
    1e-9,
    'iv'
  );
  close(
    option.price(FX_MARKET, '2025-01-15', null, ['delta']).measures.delta,
    448773.4593981477,
    1e-6,
    'delta'
  );
  assert.throws(
    () =>
      FxOption.european({
        ...optionParams,
        spot_basis: { type: 'cash' },
        delivery: { type: 'cash_at_expiry' },
        delta_convention: { premium_currency: 'USD', kind: 'forward' },
      }),
    (e) => e.kind === 'validation'
  );
});

// --------------------------------------------------------------- portfolio

test('FxSwap, Ndf, CmsSwap and Repo convention constructors match Rust', () => {
  const { CmsSwap, FxSwap, Ndf, Repo } = valuations.instruments;
  const spec = (instrument) => JSON.parse(instrument.toJson()).instrument.spec;

  const swapParams = {
    id: 'EURUSD-SWAP-6M',
    base_currency: 'EUR',
    quote_currency: 'USD',
    trade_date: '2025-01-15',
    far_tenor: { count: 6, unit: 'months' },
    notional: { amount: '1000000', currency: 'EUR' },
    near_rate: 1.1,
    far_rate: 1.11,
    domestic_discount_curve_id: 'USD-OIS',
    foreign_discount_curve_id: 'EUR-OIS',
    base_calendar_id: 'target2',
    quote_calendar_id: 'usny',
    settlement_days: 2,
    business_day_convention: 'modified_following',
    preserve_business_eom: false,
  };
  const swap = spec(FxSwap.fromTradeDate(swapParams));
  assert.deepEqual([swap.near_date, swap.far_date], ['2025-01-17', '2025-07-17']);
  assert.throws(() => FxSwap.fromTradeDate({ ...swapParams, far_tenorr: 1 }), /far_tenorr/);
  assert.throws(
    () => FxSwap.fromTradeDate({ ...swapParams, base_calendar_id: 'nowhere' }),
    (e) => e.kind === 'not_found'
  );

  const ndfParams = {
    id: 'USDCNY-NDF-3M',
    base_currency: 'CNY',
    settlement_currency: 'USD',
    trade_date: '2025-01-15',
    tenor: { count: 3, unit: 'months' },
    notional: { amount: '10000000', currency: 'CNY' },
    contract_rate: 7.25,
    quote_convention: 'base_per_settlement',
    domestic_discount_curve_id: 'USD-OIS',
    base_calendar_id: 'weekends_only',
    settlement_calendar_id: 'usny',
    settlement_days: 2,
    fixing_offset_days: 2,
    business_day_convention: 'modified_following',
    preserve_business_eom: false,
  };
  const ndf = spec(Ndf.fromTradeDate(ndfParams));
  assert.deepEqual([ndf.fixing_date, ndf.maturity], ['2025-04-15', '2025-04-17']);
  assert.equal(ndf.quote_convention, 'base_per_settlement');
  const missingQuoteConvention = { ...ndfParams };
  delete missingQuoteConvention.quote_convention;
  assert.throws(() => Ndf.fromTradeDate(missingQuoteConvention));

  const cms = spec(
    CmsSwap.fromSchedule({
      id: 'CMS10Y-USD-5Y',
      start_date: '2025-03-20',
      maturity: '2030-03-20',
      cms_frequency: { count: 3, unit: 'months' },
      cms_tenor: { count: 10, unit: 'years' },
      cms_spread_bp: '0',
      funding_leg: { type: 'fixed', rate: '0.03', day_count: '30_360' },
      notional: { amount: '10000000', currency: 'USD' },
      day_count: 'act_360',
      index_id: 'USD-SOFR-OIS',
      side: 'pay',
      discount_curve_id: 'USD-OIS',
      forward_curve_id: 'USD-SOFR-OIS',
      vol_surface_id: 'USD-SWPNVOL',
    })
  );
  assert.equal(cms.payment_dates.length, 20);

  const cash = { amount: '10000000', currency: 'USD' };
  const collateral = {
    collateral_type: 'general',
    instrument_id: 'UST-10Y',
    quantity: 10000,
    market_value_id: 'UST_10Y_PRICE',
  };
  // A Saturday start rolls to Monday; the overnight maturity is the next business day.
  const overnight = spec(
    Repo.overnight({
      id: 'REPO-ON',
      cash_amount: cash,
      collateral,
      repo_rate: 0.0525,
      start_date: '2024-01-06',
      haircut: 0.02,
      day_count: 'act_360',
      business_day_convention: 'following',
      calendar_id: 'usny',
      discount_curve_id: 'USD-OIS',
    })
  );
  assert.deepEqual([overnight.start_date, overnight.maturity], ['2024-01-08', '2024-01-09']);
  const term = Repo.term({
    id: 'REPO-GC-7D',
    cash_amount: cash,
    collateral,
    repo_rate: 0.0525,
    start_date: '2024-01-02',
    maturity: '2024-01-09',
    haircut: 0.02,
    day_count: 'act_360',
    business_day_convention: 'following',
    calendar_id: 'usny',
    discount_curve_id: 'USD-OIS',
  });
  assert.equal(term.toJson(), Repo.example().toJson());
  assert.throws(
    () =>
      Repo.term({
        id: 'R',
        cash_amount: cash,
        collateral: { instrument_id: 'UST-10Y' },
        repo_rate: 0.0525,
        start_date: '2024-01-02',
        maturity: '2024-01-09',
        haircut: 0.02,
        day_count: 'act_360',
        business_day_convention: 'following',
        calendar_id: 'usny',
        discount_curve_id: 'USD-OIS',
      }),
    (e) => e.kind === 'validation'
  );
  assert.throws(
    () =>
      Repo.overnight({
        id: 'R',
        cash_amount: cash,
        collateral,
        repo_rate: 0.0525,
        start_date: '2024-01-05',
        haircut: 0.02,
        day_count: 'act_360',
        business_day_convention: 'following',
        calendar_id: 'nowhere',
        discount_curve_id: 'USD-OIS',
      }),
    (e) => e.kind === 'not_found'
  );
});

const zeroCouponSpec = (id, notional, maturity) =>
  JSON.parse(
    valuations.instruments.Bond.zeroCoupon(
      id,
      new core.Money(notional, usd()),
      '2024-01-15',
      maturity,
      { periodic: 1 },
      'USD-OIS'
    ).toJson()
  ).instrument;

const BOOK = {
  id: 'book',
  name: 'Book',
  base_currency: 'USD',
  as_of: '2024-01-15',
  entities: { E: { id: 'E', name: null } },
  positions: [
    {
      position_id: 'A',
      entity_id: 'E',
      instrument_id: 'ZC-A',
      instrument_spec: zeroCouponSpec('ZC-A', 1_000_000, '2029-01-15'),
      quantity: 1,
      unit: 'units',
    },
    {
      position_id: 'B',
      entity_id: 'E',
      instrument_id: 'ZC-B',
      instrument_spec: zeroCouponSpec('ZC-B', 500_000, '2027-01-15'),
      quantity: 1,
      unit: 'units',
    },
  ],
  tags: { desk: 'rates' },
  meta: { owner: 's21' },
};

test('Portfolio getters project the Rust fields', () => {
  const book = portfolio.Portfolio.fromSpec(BOOK);
  assert.equal(book.name, 'Book');
  assert.deepEqual(book.tags, { desk: 'rates' });
  assert.deepEqual(book.meta, { owner: 's21' });
  assert.deepEqual(book.entityIds, ['E']);
  assert.deepEqual(book.positionIds, ['A', 'B']);
  book.free();
});

test('portfolio cashflow readers net and collapse the Rust ladder', () => {
  const ladder = portfolio.aggregateFullCashflows(
    portfolio.Portfolio.fromSpec(BOOK),
    core.MarketContext.fromJson(FLAT_USD_MARKET),
    BOOK.as_of,
    true
  );
  assert.deepEqual(portfolio.netInCurrencyByDate(ladder, 'USD'), [
    ['2024-01-15', -1500000],
    ['2027-01-15', 500000],
    ['2029-01-15', 1000000],
  ]);
  const remaining = portfolio.aggregateFullCashflows(
    portfolio.Portfolio.fromSpec(BOOK),
    core.MarketContext.fromJson(FLAT_USD_MARKET),
    '2028-01-17',
    false
  );
  assert.deepEqual(portfolio.netInCurrencyByDate(remaining, 'USD'), [['2029-01-15', 1000000]]);
  assert.equal(remaining.position_summaries.B.event_count, 0);
  assert.equal(remaining.position_summaries.B.representation, 'contractual');
  const mislabeled = structuredClone(ladder);
  mislabeled.by_date['2024-01-15'].EUR = { fixed: { amount: '7', currency: 'GBP' } };
  assert.throws(
    () => portfolio.netInCurrencyByDate(mislabeled, 'USD'),
    (error) =>
      error.kind === 'validation' && error.message.includes('has currency GBP, expected EUR')
  );
  assert.throws(() => portfolio.netInCurrencyByDate(JSON.stringify(ladder), 'USD'), TypeError);
  const collapsed = portfolio.collapseToBaseByDateKind(
    ladder,
    core.MarketContext.fromJson(FLAT_USD_MARKET),
    'USD',
    '2024-01-15',
    { USD: 'USD-OIS' }
  );
  assert.deepEqual(collapsed['2027-01-15'].notional, { amount: '500000', currency: 'USD' });
  assert.throws(() =>
    portfolio.collapseToBaseByDateKind(
      ladder,
      core.MarketContext.fromJson(FLAT_USD_MARKET),
      'USD',
      '2024-01-15'
    )
  );
  assert.throws(
    () => portfolio.netInCurrencyByDate(ladder, 'XYZ'),
    (e) => e.kind === 'validation'
  );
});

test('portfolioMetricsSeries decodes bucketed metrics', () => {
  const valuation = portfolio.valuePortfolio(
    portfolio.Portfolio.fromSpec(BOOK),
    core.MarketContext.fromJson(FLAT_USD_MARKET),
    false,
    ['bucketed_dv01']
  );
  const metrics = portfolio.aggregateMetrics(JSON.stringify(valuation));
  const series = portfolio.portfolioMetricsSeries(metrics, 'bucketed_dv01');
  assert.equal(series.length, 11);
  assert.deepEqual(series[0].components, ['USD-OIS', '10y']);
  assert.deepEqual(Object.keys(series[0].by_entity), ['E']);
  assert.deepEqual(series[0].basis, { aggregation: 'native_money', shock: 'direct_rate' });
  assert.equal(series[0].complete, true);
  assert.deepEqual(series[0].missing_positions, []);
  assert.equal(series[0].currency, 'USD');
});

test('rebalanceFromSpec applies the optimizer solution to the spec portfolio', () => {
  const spec = JSON.stringify({
    portfolio: BOOK,
    objective: { maximize: { weighted_sum: { metric: { constant: 1.0 } } } },
    constraints: [{ budget: { rhs: 1.0 } }],
    weighting: 'notional_weight',
    missing_metric_policy: 'zero',
    label: null,
  });
  const result = portfolio.optimizePortfolio(spec, FLAT_USD_MARKET);
  const rebalanced = portfolio.rebalanceFromSpec(spec, result);
  const positions = JSON.parse(rebalanced.toJson()).positions;
  assert.deepEqual(
    positions.map((p) => [p.position_id, p.quantity]),
    [
      ['A', 0],
      ['B', 3],
    ]
  );
  rebalanced.free();
  // A NaN slack (an undefined average) is a JavaScript number in the result;
  // passing the result back must still read.
  const undefinedSlack = structuredClone(result);
  undefinedSlack.constraint_slacks.budget = NaN;
  portfolio.rebalanceFromSpec(spec, undefinedSlack).free();
  const foreign = structuredClone(result);
  foreign.implied_quantities.ZZZ = 1;
  assert.throws(
    () => portfolio.rebalanceFromSpec(spec, foreign),
    (e) => e.kind === 'validation' && /ZZZ/.test(e.message)
  );
});

test('optimizePortfolio returns an infeasible solve as NaN numbers, as Python does', () => {
  // Two positions each held at weight >= 0.6 cannot sum to a budget of 1.
  const spec = JSON.stringify({
    portfolio: BOOK,
    objective: { maximize: { weighted_sum: { metric: { constant: 1.0 } } } },
    constraints: [
      { budget: { rhs: 1.0 } },
      { weight_bounds: { label: null, filter: 'all', min: 0.6, max: 1.0 } },
    ],
    weighting: 'notional_weight',
    missing_metric_policy: 'zero',
    label: null,
  });
  const result = portfolio.optimizePortfolio(spec, FLAT_USD_MARKET);
  assert.equal(result.status, 'infeasible');
  assert.equal(typeof result.objective_value, 'number');
  assert.ok(Number.isNaN(result.objective_value));
  assert.ok(Number.isNaN(result.turnover));
  // Passed back, it is rejected for being infeasible, not for its NaNs.
  assert.throws(
    () => portfolio.rebalanceFromSpec(spec, result),
    (e) => e.kind === 'validation' && /infeasible/i.test(e.message)
  );
});

// -------------------------------------------------------------- statements

const MODEL = JSON.stringify({
  id: 'facade-model',
  periods: {
    calendar: 'gregorian',
    periods: [{ id: '2025Q1', start: '2025-01-01', end: '2025-04-01', is_actual: false }],
  },
  nodes: {
    revenue: { node_id: 'revenue', node_type: 'value', values: { '2025Q1': 100000.0 } },
  },
  schema_version: 1,
});

test('nodeToDatedSchedule applies the Rust period-date convention', () => {
  const result = new statements.Evaluator().evaluate(MODEL);
  const cell = { status: 'value', value: 100000, source: 'value' };
  assert.deepEqual(statements.nodeToDatedSchedule(result, 'revenue', 'end'), [
    { date: '2025-03-31', period_id: '2025Q1', cell },
  ]);
  assert.deepEqual(statements.nodeToDatedSchedule(result, 'revenue', 'start'), [
    { date: '2025-01-01', period_id: '2025Q1', cell },
  ]);
  assert.throws(
    () => statements.nodeToDatedSchedule(result, 'ebitda', 'end'),
    (e) => e.kind === 'not_found'
  );
  assert.throws(
    () => statements.nodeToDatedSchedule(result, 'revenue', 'middle'),
    (e) => e.kind === 'validation'
  );
  assert.throws(() => statements.nodeToDatedSchedule(result, 'revenue'), TypeError);
});

test('nodeToPricingFlows negates an outflow magnitude once and requires every period', () => {
  const model = JSON.parse(MODEL);
  model.periods.periods.push({
    id: '2025Q2',
    start: '2025-04-01',
    end: '2025-07-01',
    is_actual: false,
  });
  model.nodes.capex = {
    node_id: 'capex',
    node_type: 'value',
    values: { '2025Q1': { amount: '125.01', currency: 'USD' } },
  };
  const result = new statements.Evaluator().evaluate(JSON.stringify(model));
  const selection = {
    node_id: 'capex',
    currency: 'USD',
    sign: 'outflow_magnitude',
    periods: ['2025Q1'],
    date_convention: 'end',
  };
  assert.deepEqual(statements.nodeToPricingFlows(result, selection), [
    ['2025-03-31', { amount: '-125.01', currency: 'USD' }],
  ]);
  assert.throws(
    () => statements.nodeToPricingFlows(result, { ...selection, periods: ['2025Q1', '2025Q2'] }),
    (e) => e.kind === 'validation' && /2025Q2/.test(e.message) && /missing/.test(e.message)
  );
  assert.throws(
    () => statements.nodeToPricingFlows(result, { ...selection, currency: 'EUR' }),
    (e) => e.kind === 'validation'
  );
  assert.throws(
    () => statements.nodeToPricingFlows(result, { ...selection, node_id: 'ebitda' }),
    (e) => e.kind === 'not_found'
  );
});

test('financialModelContentHash matches the Python/Rust hash', () => {
  assert.equal(
    statements.financialModelContentHash(MODEL),
    'sha256:5d8f9b944f73668fc8590bceef25885b8181c55c1274ca4f77b83f0f313542af'
  );
});

test('canonical model identity preserves signed zero and exact integer text', () => {
  const hash = statements.financialModelContentHash;
  const model = JSON.parse(MODEL);
  assert.equal(
    hash({ ...model, meta: { n: -0 } }),
    'sha256:4aa1c3f8acee0bddfea697b2b4b21278c924345200a73707bce4c67c5f1239ad'
  );
  assert.equal(
    hash({ ...model, meta: { n: 0 } }),
    'sha256:7c73a673e5eff651cf6456b1d09402b0dd838d2fd77d2358a7c4b58522992926'
  );
  const raw = (token) => `{"meta":{"n":${token}},${MODEL.slice(1)}`;
  assert.equal(
    hash(raw('18446744073709551615')),
    'sha256:508d4da7631ed84501858058e26d9481efc58b315e74f3a93b81a303e3e4d3ab'
  );
  assert.throws(() => hash(raw('18446744073709551616')));
  assert.throws(() => hash(raw('1,"n":2')));
});

test('monteCarloBreachProbability reads the serialized path table', () => {
  const model = JSON.stringify({
    id: 'mc',
    periods: {
      calendar: 'gregorian',
      periods: [
        { id: '2025Q1', start: '2025-01-01', end: '2025-04-01', is_actual: true },
        { id: '2025Q2', start: '2025-04-01', end: '2025-07-01', is_actual: false },
        { id: '2025Q3', start: '2025-07-01', end: '2025-10-01', is_actual: false },
        { id: '2025Q4', start: '2025-10-01', end: '2026-01-01', is_actual: false },
      ],
    },
    nodes: {
      revenue: {
        node_id: 'revenue',
        node_type: 'mixed',
        values: { '2025Q1': 100.0 },
        forecast: { method: 'normal', params: { mean: 100.0, std_dev: 10.0, seed: '7' } },
        value_type: { type: 'scalar' },
      },
    },
    schema_version: 1,
  });
  const config = {
    n_paths: 200,
    seed: '42',
    metrics: ['revenue'],
    percentiles: [0.05, 0.5, 0.95],
  };
  const withPaths = new statements.Evaluator().evaluateMonteCarlo(model, {
    ...config,
    include_path_data: true,
  });
  assert.equal(statements.monteCarloBreachProbability(withPaths, 'revenue', 410), 0.28);
  assert.equal(statements.monteCarloBreachProbability(withPaths, 'missing', 410), undefined);
  const withoutPaths = new statements.Evaluator().evaluateMonteCarlo(model, {
    ...config,
    include_path_data: false,
  });
  assert.equal(statements.monteCarloBreachProbability(withoutPaths, 'revenue', 410), undefined);

  const median = statements.monteCarloPercentileByPeriod(withPaths, 'revenue', 0.5);
  assert.deepEqual(Object.keys(median), ['2025Q2', '2025Q3', '2025Q4']);
  const pair = withPaths.percentile_results.revenue.values['2025Q2'].find(([q]) => q === 0.5);
  assert.equal(median['2025Q2'], pair[1]);
  assert.equal(statements.monteCarloPercentileByPeriod(withPaths, 'revenue', 0.25), undefined);
  assert.equal(statements.monteCarloPercentileByPeriod(withPaths, 'missing', 0.5), undefined);
});

test('statementResultToTableLong/Wide export the Rust table envelopes', () => {
  const result = new statements.Evaluator().evaluate(MODEL);
  const long = statements.statementResultToTableLong(result);
  assert.deepEqual(
    long.columns.map((column) => column.name),
    [
      'node_id',
      'period_id',
      'status',
      'value',
      'amount',
      'currency',
      'value_type',
      'reason',
      'source',
    ]
  );
  const wide = statements.statementResultToTableWide(JSON.stringify(result));
  assert.deepEqual(
    wide.columns.map((column) => column.name),
    ['period_id', 'revenue']
  );
  assert.equal(JSON.stringify(wide).includes('100000'), true);
  assert.throws(
    () => statements.statementResultToTableLong('{'),
    (e) => e.kind === 'validation'
  );
});

test('scenarioComparisonTable and percentage sensitivity parameters run the Rust helpers', () => {
  const results = statements_analytics.evaluateScenarioSet(MODEL, {
    scenarios: {
      low: { parent: null, period_overrides: {}, overrides: { revenue: 1.0 } },
      high: { parent: null, period_overrides: {}, overrides: { revenue: 4.0 } },
    },
  });
  const table = statements_analytics.scenarioComparisonTable(results, ['revenue']);
  const names = table.columns.map((column) => column.name);
  assert.deepEqual(names, ['period', 'metric', 'low', 'high', 'high_vs_low_frac']);
  const frac = table.columns.find((column) => column.name === 'high_vs_low_frac');
  assert.deepEqual(frac.data, { type: 'nullable_float64', values: [3] });
  assert.throws(() => statements_analytics.scenarioComparisonTable(results, []));

  // Keep the range on the configuration so rerunning it can verify the base again.
  const sensitivity = statements_analytics.runSensitivity(MODEL, {
    mode: 'diagonal',
    parameters: [
      {
        target: { kind: 'cell', node_id: 'revenue', period_id: '2025Q1' },
        base_value: 100000,
        pct_range: [-10, 0, 10],
      },
    ],
    target_metrics: ['revenue'],
  });
  assert.deepEqual(sensitivity.config.parameters[0].pct_range, [-10, 0, 10]);
  // Decimal 10% shocks on 100,000. Allow only floating-point multiplication noise.
  assert.equal(sensitivity.scenarios.length, 3);
  [90000, 100000, 110000].forEach((expected, i) => {
    const value = sensitivity.scenarios[i].parameter_values['revenue@2025Q1'];
    assert.ok(Math.abs(value - expected) < 1e-10);
  });
  assert.throws(() =>
    statements_analytics.runSensitivity(MODEL, {
      ...sensitivity.config,
      parameters: [{ ...sensitivity.config.parameters[0], base_value: 90000 }],
    })
  );
  assert.throws(
    () =>
      statements_analytics.runSensitivity(MODEL, {
        mode: 'diagonal',
        parameters: [
          {
            target: { kind: 'cell', node_id: 'revenue', period_id: '2025Q1' },
            base_value: 100000,
            perturbations: [90000],
            pct_range: [-10],
          },
        ],
        target_metrics: ['revenue'],
      }),
    (e) => e.kind === 'validation'
  );
});

// ------------------------------------------------------------- calibration

test('calibration content hashes match the Python/Rust hashes', () => {
  const envelope = repoFile(
    'finstack-quant/calibration/examples/market_bootstrap/01_usd_discount.json'
  );
  const envelopeHash = calibration.calibrationEnvelopeContentHash(envelope);
  assert.equal(
    envelopeHash,
    'sha256:95469c265d65ba456ee189439e258700d7a8484611cf8f63de4835bee511ed61'
  );
  const bumped = JSON.parse(envelope);
  bumped.market_data[0].rate += 0.0001;
  assert.notEqual(calibration.calibrationEnvelopeContentHash(bumped), envelopeHash);
  // The solved residuals differ from the native build in the last bits
  // (wasm32 libm), so the result hash is pinned against its own JSON text:
  // the typed load normalises number spelling and key order.
  const result = calibration.calibrate(envelope);
  const hash = calibration.calibrationResultContentHash(result);
  assert.match(hash, /^sha256:[0-9a-f]{64}$/);
  assert.equal(calibration.calibrationResultContentHash(JSON.stringify(result)), hash);
  assert.throws(() => calibration.calibrationEnvelopeContentHash('{ not json'));
});

// ------------------------------------------------------------- attribution

const CONVERTIBLE = JSON.parse(
  repoFile('finstack-quant/attribution/tests/fixtures/production_convertible_credit.json')
);

test('pnlBridge and attributePnlMany run the Rust attribution entry points', () => {
  const bridge = attribution.pnlBridge(
    CONVERTIBLE.instrument,
    CONVERTIBLE.market_t0,
    CONVERTIBLE.market_t1,
    CONVERTIBLE.as_of_t0,
    CONVERTIBLE.as_of_t1,
    'USD'
  );
  assert.equal(bridge.toString(), 'USD -60.39');

  const options = {
    as_of_t0: CONVERTIBLE.as_of_t0,
    as_of_t1: CONVERTIBLE.as_of_t1,
    method: 'parallel',
    full_cross_attribution: false,
  };
  const params = {
    ...options,
    market_t0: CONVERTIBLE.market_t0,
    market_t1: CONVERTIBLE.market_t1,
  };
  const single = attribution.attributePnl(CONVERTIBLE.instrument, params);
  const instruments = [CONVERTIBLE.instrument, JSON.stringify(CONVERTIBLE.instrument)];
  const many = attribution.attributePnlMany(params, instruments);
  assert.equal(many.length, 2);
  assert.deepEqual(many[1].total_pnl, single.total_pnl);
  assert.deepEqual(attribution.attributePnlMany(params, []), []);
  assert.deepEqual(many[0].total_pnl, single.total_pnl);
  const opening = core.MarketContext.fromJson(JSON.stringify(params.market_t0));
  const closing = core.MarketContext.fromJson(JSON.stringify(params.market_t1));
  try {
    assert.deepEqual(
      attribution.attributePnlManyWithReport(options, opening, closing, instruments),
      many.map((pnl) => ({
        attribution: pnl,
        explain: attribution.pnlAttributionExplainText(pnl),
        residualWithinTolerance: attribution.pnlAttributionResidualWithinTolerance(pnl),
        buckets: attribution.pnlAttributionPctOfTotalByBucket(pnl),
      }))
    );
    assert.deepEqual(attribution.attributePnlManyWithReport(options, opening, closing, []), []);
  } finally {
    opening.free();
    closing.free();
  }

  assert.match(attribution.pnlAttributionExplainText(single), /Total P&L/);
  assert.ok(
    attribution.pnlAttributionExplainText(single, true).length >=
      attribution.pnlAttributionExplainText(single).length
  );
  assert.equal(
    attribution.pnlAttributionResidualWithinTolerance(single),
    attribution.pnlAttributionResidualWithinTolerance(
      single,
      single.meta.tolerance_pct,
      single.meta.tolerance_abs
    )
  );
  const total = Number(single.total_pnl.amount);
  assert.equal(attribution.pnlAttributionPctOfTotal(single, total), 100);
  const zeroTotal = { ...single, total_pnl: { ...single.total_pnl, amount: '0' } };
  assert.equal(attribution.pnlAttributionPctOfTotal(zeroTotal, 5), undefined);
  attribution.pnlAttributionValidateCurrencies(single);
  assert.deepEqual(attribution.pnlAttributionRequiredMetrics(single), []);
});

test('attributeReturnContribution runs the Rust return-contribution engine', () => {
  const spec = { positions: [{ id: 'A', market_value: 100.0, return: 0.02 }] };
  assert.equal(attribution.attributeReturnContribution(spec).portfolio_return, 0.02);
  assert.throws(
    () => attribution.attributeReturnContribution({ positions: [] }),
    (e) => e.kind === 'validation'
  );
});

test('hazard bond cashflows pay recovery only after funding', () => {
  const origin = '2024-04-02';
  const issue = '2025-04-02';
  const market = JSON.parse(FLAT_USD_MARKET);
  market.curves = [
    discountCurve('USD-OIS', origin, UNIT_FACTORS),
    {
      type: 'hazard',
      id: 'ISSUER',
      base: origin,
      day_count: 'act_365f',
      recovery_rate: 0.4,
      knot_points: [[3, 0.22314355131420976]],
    },
  ];
  const bond = valuations.instruments.Bond.zeroCoupon(
    'FUNDED',
    new core.Money(100, usd()),
    issue,
    '2026-04-02',
    'continuous',
    'USD-OIS'
  );
  const instrument = JSON.parse(bond.toJson());
  bond.free();
  instrument.instrument.spec.credit_curve_id = 'ISSUER';
  // First and last daily exponential default masses for 80% annual
  // survival and USD 40 recovery. Exposure starts on the issue date.
  for (const [asOf, first, last, redemption, price] of [
    [origin, 0.019557291446545833, 0.01565540119610631, 64, 70.4],
    [issue, 0.02444661430817785, 0.01956925149513289, 80, 88],
  ]) {
    const args = [JSON.stringify(instrument), JSON.stringify(market), asOf, 'hazard_rate'];
    const envelope = valuations.instruments.instrumentCashflows(...args);
    assert.ok(envelope.recovery.every((item) => item.date > issue));
    assert.equal(envelope.recovery.length, 365);
    close(Number(envelope.recovery[0].native_pv.amount), first, 1e-12, 'first recovery');
    close(Number(envelope.recovery.at(-1).native_pv.amount), last, 1e-12, 'last recovery');
    close(envelope.total_pv, price, 1e-8, 'claim');
    const result = valuations.instruments.priceInstrument(...args, null, { explain: true });
    const { entries, truncated } = result.explanation;
    assert.ok(!truncated);
    const payments = entries.filter((entry) => entry.kind === 'cashflow_pv');
    const defaults = entries.filter((entry) => entry.name === 'default_recovery_pv');
    assert.equal(payments.length + defaults.length, entries.length);
    assert.equal(defaults.length, envelope.recovery.length);
    assert.ok(defaults.every((entry) => entry.metadata.interval_end > issue));
    for (const [index, entry] of defaults.entries()) {
      close(
        entry.metadata.pv_amount,
        Number(envelope.recovery[index].native_pv.amount),
        1e-12,
        'recovery'
      );
    }
    assert.equal(payments.length, 2);
    close(payments[0].pv_amount, 0, 1e-8, 'funding');
    close(payments[1].pv_amount, redemption, 1e-8, 'redemption');
    close(Number(result.value.amount), price, 1e-8, 'model');
  }
  const encoded = JSON.stringify(instrument);
  const long = new portfolio.Position('LONG', encoded, 1);
  const short = new portfolio.Position('SHORT', encoded, -1);
  const book = portfolio.Portfolio.builder('SIGNED', 'USD', issue)
    .position(long)
    .position(short)
    .build();
  const context = core.MarketContext.fromJson(JSON.stringify(market));
  try {
    const values = portfolio.valuePortfolio(book, context, false).position_values;
    close(Number(values.LONG.value_native.amount), 88, 1e-8, 'long');
    close(Number(values.SHORT.value_native.amount), -88, 1e-8, 'short');
  } finally {
    for (const handle of [long, short, book, context]) handle.free();
  }
});

test('native period values use the discount curve of each FX leg', () => {
  const origin = '2024-01-01';
  const market = JSON.parse(FX_MARKET);
  market.curves = [
    discountCurve('USD-OIS', origin, [
      [0, 1],
      [1, 0.95],
      [5, 0.7737809374999998],
      [10, 0.5987369392383787],
    ]),
    discountCurve('EUR-OIS', origin, [
      [0, 1],
      [1, 0.98],
      [5, 0.9039207967999999],
      [10, 0.8170728068875467],
    ]),
  ];
  const swap = valuations.instruments.FxSwap.example();
  const instrument = JSON.parse(swap.toJson());
  swap.free();
  Object.assign(instrument.instrument.spec, {
    far_date: '2024-12-31',
    far_rate: 1,
    notional: { amount: '100000000', currency: 'EUR' },
  });
  const args = [JSON.stringify(instrument), JSON.stringify(market), origin, 'discounting'];
  const envelope = valuations.instruments.instrumentCashflows(...args);
  const report = valuations.instruments.nativePvByPeriod(envelope, core.buildPeriods('2024Q4..Q4'));
  const result = cashflows.periodAggregationGetPeriod(report, '2024Q4');
  close(Number(result.USD.amount), 95_000_000, 1e-6, 'USD');
  close(Number(result.EUR.amount), -98_000_000, 1e-6, 'EUR');
  close(
    envelope.total_pv,
    Number(valuations.instruments.priceInstrument(...args).value.amount),
    1e-6,
    'reported price'
  );
});

test('agency WAL dates the outstanding May principal at its June remittance', () => {
  const origin = '2025-06-02';
  const pool = valuations.instruments.AgencyMbsPassthrough.example();
  const instrument = JSON.parse(pool.toJson());
  pool.free();
  Object.assign(instrument.instrument.spec, {
    issue_date: '2025-01-01',
    maturity: '2025-05-31',
    wam_months: 1,
    last_paid_accrual_end: '2025-04-30',
    factor_vintage: { effective_year: 2025, effective_month: 5 },
  });
  const market = JSON.parse(FLAT_USD_MARKET);
  market.curves = [
    discountCurve(instrument.instrument.spec.discount_curve_id, origin, UNIT_FACTORS),
  ];
  const result = valuations.instruments.priceInstrument(
    JSON.stringify(instrument),
    JSON.stringify(market),
    origin,
    'discounting',
    ['wal']
  );
  close(result.measures.wal, 0.06388888888888888, 1e-12, 'SIFMA WAL');
});
