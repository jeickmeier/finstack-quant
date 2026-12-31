/**
 * Cross-host fixtures for the `core` surface bound in both hosts (parity slice P1).
 *
 * The read-only cross-host snapshot checks serialization and API parity.
 * Independent Decimal references below check the financial results.
 * Every case is computed by Rust. The same case names, inputs and expected
 * values are asserted by `finstack-quant-py/tests/test_core_wasm_parity.py`
 * against the shared fixture `finstack-quant-py/tests/data/core_wasm_parity.json`.
 * Dates are compared as ISO strings: the `core` date utilities return epoch
 * days here and `datetime.date` in Python, and each test converts.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, models } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const PARITY = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/data/core_wasm_parity.json', import.meta.url),
    'utf8'
  )
);

const references = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/data/core_independent.json', import.meta.url),
    'utf8'
  )
);

const ep = (iso) => core.daysSinceEpoch(iso);
const iso = (days) => {
  if (days === undefined) return null;
  const [year, month, day] = core.dateFromEpochDays(days);
  return `${year}-${String(month).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
};
const isos = (days) => Array.from(days, iso);

const discount = () =>
  core.DiscountCurve.fromZeroRates(
    'USD-OIS',
    '2025-01-02',
    [0.5, 0.04, 1.0, 0.042, 5.0, 0.045],
    'semi_annual',
    'act_365f',
    'monotone_convex',
    'extend'
  );
const inflation = () =>
  new core.InflationCurve({
    series: {
      series_id: 'US-CPI-U',
      reference_base: 'fixture=100',
      seasonally_adjusted: false,
      currency: 'USD',
      selection: 'first',
    },
    id: 'US-CPI',
    baseDate: '2025-01-02',
    knots: [0.0, 300.0, 5.0, 331.2],
    dayCount: 'act_365f',
    interp: 'log_linear',
    extrapolation: 'flat',
  });
const price = () =>
  new core.PriceCurve({
    id: 'WTI',
    baseDate: '2025-01-02',
    knots: [0.0, 72.0, 1.0, 70.5],
    kind: 'price',
    dayCount: 'act_365f',
    interp: 'linear',
    extrapolation: 'flat',
  });
test('price curve percent bumps preserve pillars and the source curve', () => {
  const curve = price();
  const bumped = curve.bumpParallelPct(-2.5);
  assert.deepEqual(Array.from(bumped.knots), Array.from(curve.knots));
  assert.ok(Math.abs(bumped.price(0) - 70.2) < 1e-12);
  assert.equal(curve.price(0), 72.0);
  assert.throws(() => curve.bumpParallelPct(Number.NaN), /finite/);
});

const baseCorrelation = () => new core.BaseCorrelationCurve('CDX-IG', [3.0, 0.25, 7.0, 0.45]);
const surface = () =>
  new core.VolSurface(
    'SPX-VOL',
    [0.5, 1.0],
    [90.0, 100.0, 110.0],
    [0.24, 0.2, 0.22, 0.23, 0.21, 0.22],
    {
      secondaryAxis: 'strike',
      quoteType: 'black_lognormal',
      interpolationMode: 'vol',
    }
  );
const shiftedSurface = () =>
  new core.VolSurface(
    'SPX-VOL',
    [0.5, 1.0],
    [90.0, 100.0, 110.0],
    [0.24, 0.2, 0.22, 0.23, 0.21, 0.22],
    {
      secondaryAxis: 'strike',
      quoteType: 'shifted_black_lognormal',
      interpolationMode: 'vol',
      displacements: [0.01, 0.015],
    }
  );
const expirySlice = (quoteType = 'black_lognormal', displacements) =>
  new core.VolCubeExpirySlice(
    'USD-SWAPTION-1Y',
    1.0,
    [2.0, 5.0],
    [0.02, 0.03, 0.04],
    [0.3, 0.25, 0.27, 0.28, 0.24, 0.26],
    quoteType,
    displacements
  );
const numbers = (values) => (values === undefined ? null : Array.from(values));
const EXPECTED_RELEASES = [
  { reference_month: '2024-10-01', expected_release: '2024-11-13', known_on: '2024-10-01' },
  { reference_month: '2024-11-01', expected_release: '2024-12-11', known_on: '2024-11-01' },
];
const series = () =>
  new core.ScalarTimeSeries(
    'SOFR-FIXINGS',
    [
      ['2025-01-02', 0.0431],
      ['2025-01-06', 0.0433],
    ],
    'linear',
    'flat'
  );
const index = () =>
  new core.InflationIndex(
    'US-CPI-U',
    [
      { reference_month: '2024-10-01', value: 315.664, available_on: '2024-11-13' },
      { reference_month: '2024-11-01', value: 315.493, available_on: '2024-12-11' },
      { reference_month: '2024-12-01', value: 315.605, available_on: '2025-01-15' },
    ],
    {
      series_id: 'US-CPI-U',
      reference_base: 'fixture=100',
      seasonally_adjusted: false,
      currency: 'USD',
      selection: 'first',
    },
    '2025-01-15'
  );

test('inflation sources enforce explicit clocks and fixing knowledge cutoffs', () => {
  assert.throws(
    () =>
      new core.InflationCurve({
        series: {
          series_id: 'US-CPI-U',
          reference_base: 'fixture=100',
          seasonally_adjusted: false,
          currency: 'USD',
          selection: 'first',
        },
        id: 'CPI',
        baseDate: '2025-01-01',
        knots: [0, 300, 1, 306],
      })
  );
  const curve = new core.InflationCurve({
    series: {
      series_id: 'US-CPI-U',
      reference_base: 'fixture=100',
      seasonally_adjusted: false,
      currency: 'USD',
      selection: 'first',
    },
    id: 'CPI',
    baseDate: '2025-01-01',
    knots: [0, 300, 1, 306],
    dayCount: 'act_365f',
    interp: 'log_linear',
    extrapolation: 'error',
  });
  for (const t of [-1, NaN, Infinity, 2]) {
    assert.throws(() => curve.cpi(t));
  }
  const snapshot = index();
  assert.equal(snapshot.getObservation('2024-10-01').available_on, '2024-11-13');
  assert.throws(() => snapshot.getObservation('2024-10-15'));
  assert.throws(() => snapshot.getObservation('2024-09-01'));
  assert.throws(() => snapshot.qualifiedMonthlyObservation(2024, 10, '2024-11-12'));
  assert.equal(snapshot.qualifiedMonthlyObservation(2024, 10, '2024-11-13'), 315.664);
  assert.throws(() => snapshot.qualifiedMonthlyObservation(2024, 10, '2025-01-16'));
  assert.throws(() =>
    snapshot.withExpectedReleases([
      { reference_month: '2025-01-01', expected_release: '2025-02-12', known_on: '2025-01-16' },
    ])
  );
  const scheduled = snapshot.withExpectedReleases(EXPECTED_RELEASES);
  assert.equal(scheduled.getExpectedRelease('2024-10-01').known_on, '2024-10-01');
  assert.equal(snapshot.getExpectedRelease('2024-10-01'), null);
  assert.deepEqual(scheduled.getExpectedReleases(), EXPECTED_RELEASES);
});

const fx = () => {
  const matrix = new core.FxMatrix(null);
  matrix.setQuotes([
    ['EUR', 'USD', 1.1],
    ['GBP', 'USD', 1.27],
  ]);
  return matrix;
};
const market = () => {
  const context = new core.MarketContext();
  context.insert(core.DiscountCurve.flat('USD-OIS', '2025-01-02', 0.04, 'act_365f'));
  context.insert(inflation());
  context.insert(price());
  context.insert(baseCorrelation());
  context.insert(surface());
  context.insertFx(fx());
  context.insertPrice('SPX', 5900.0);
  context.insertPrice('ACME', 12.5, 'USD');
  context.insertSeries(series());
  context.insertInflationIndex(index());
  // A credit index is persisted by reference, so its curves are stored too.
  const hazard = core.HazardCurve.flat('CDX-IG-HZD', '2025-01-02', 0.01, 0.4, 'act_365f');
  context.insert(hazard);
  context.insertCreditIndex(
    'CDX-IG-43',
    new core.CreditIndexData(125, 0.4, hazard, baseCorrelation(), [])
  );
  return context;
};
const schedule = () =>
  core.Schedule.builder(ep('2025-01-15'), ep('2026-01-15'))
    .frequency('3M')
    .stubRule('none')
    .grid('natural')
    .adjustWith('modified_following', 'nyse')
    .paymentLagDays(2)
    .build();
const config = () => {
  const cfg = new core.FinstackConfig('midpoint_away_from_zero').withOutputScale('JPY', 2);
  cfg.setExtension('core.example.v1', { flag: true, levels: [1, 2] });
  return cfg;
};
const attributes = () => {
  const value = new core.Attributes();
  value.addTag('energy');
  value.setMeta('sector', 'utilities');
  return value;
};

const usFederal = new core.FiscalConfig(10, 1);
const nyse = new core.HolidayCalendar('nyse');
const registry = core.RatingScaleRegistry.fromJson(
  readFileSync(
    new URL(
      '../../../finstack-quant-py/tests/data/agency_style_rating_scales.json',
      import.meta.url
    ),
    'utf8'
  )
);
const SERIES = [100.0, 101.5, 99.75, 102.25, 103.0];
const money = (amount, code) => new core.Money(amount, new core.Currency(code));

const CASES = {
  rating_level_try_new: () => core.ratingLevelTryNew('AAA', 95, 90),
  scorecard_scale_try_new: () =>
    core.scorecardScaleTryNew(
      'custom',
      [core.ratingLevelTryNew('A', 90, 85), core.ratingLevelTryNew('B', 70, 0)],
      'fixture'
    ),
  sabr_parameter_data_new: () => [
    core.sabrParameterDataNew(0.2, 1, 0, -0.5),
    core.sabrParameterDataNew(0.2, 0.5, 0.4, -0.3, -0.01),
  ],
  // --- dates: IMM, CDS and option rules ---------------------------------------
  third_wednesday: () => iso(core.thirdWednesday(3, 2025)),
  third_friday: () => iso(core.thirdFriday(3, 2025)),
  next_imm: () => iso(core.nextImm(ep('2025-03-20'))),
  is_imm_date: () => [core.isImmDate(ep('2025-03-19')), core.isImmDate(ep('2025-03-20'))],
  is_cds_date: () => [core.isCdsDate(ep('2025-03-20')), core.isCdsDate(ep('2025-03-19'))],
  next_cds_date: () => iso(core.nextCdsDate(ep('2025-03-20'))),
  prev_cds_date: () => iso(core.prevCdsDate(ep('2025-03-20'))),
  prev_cds_semiannual_roll: () => iso(core.prevCdsSemiannualRoll(ep('2024-02-14'))),
  next_semiannual_cds_maturity: () => iso(core.nextSemiannualCdsMaturity(ep('2028-09-20'))),
  next_third_friday: () => iso(core.nextThirdFriday(ep('2025-03-21'))),
  // --- dates: SIFMA ---------------------------------------------------------------
  sifma_settlement_date: () =>
    iso(core.sifmaSettlementDate(3, 2027, core.SifmaSettlementClass.a())),
  sifma_settlement_date_class_b: () =>
    iso(core.sifmaSettlementDate(1, 2026, core.SifmaSettlementClass.b())),
  next_sifma_settlement: () =>
    iso(core.nextSifmaSettlement(ep('2027-03-16'), core.SifmaSettlementClass.a())),
  // --- dates: DateExt, calendars, day counts --------------------------------------
  add_business_days: () => iso(core.addBusinessDays(ep('2025-06-27'), 3, 'target2')),
  add_weekdays: () => iso(core.addWeekdays(ep('2025-06-27'), -3)),
  add_months: () => iso(core.addMonths(ep('2024-01-31'), 1)),
  end_of_month: () => iso(core.endOfMonth(ep('2024-02-15'))),
  is_weekend: () => [core.isWeekend(ep('2025-01-04')), core.isWeekend(ep('2025-01-06'))],
  quarter: () => core.quarter(ep('2025-08-15')),
  fiscal_year: () => [
    core.fiscalYear(ep('2024-11-15'), usFederal),
    core.fiscalYear(ep('2024-09-30'), usFederal),
  ],
  months_until: () => core.monthsUntil(ep('2020-01-15'), ep('2022-03-10')),
  days_since_epoch: () => core.daysSinceEpoch('2025-01-02'),
  thirty_360_day_counts: () => [
    ...['30_360', '30_360_isda', '30e_360', '30_360_it'].map((name) =>
      core.DayCount.fromName(name).yearFraction(ep('2025-01-31'), ep('2025-03-31'))
    ),
    ...[false, true].map((flag) =>
      core.DayCount.thirtyE360Isda().yearFraction(
        ep('2025-01-31'),
        ep('2025-02-28'),
        new core.DayCountContext(null, null, null, null, flag)
      )
    ),
  ],
  holiday_calendar: () => ({
    code: new core.HolidayCalendar('NYSE + gblo').toString(),
    is_holiday: nyse.isHoliday(ep('2025-01-01')),
    is_business_day: nyse.isBusinessDay(ep('2025-01-06')),
    count_business_days: nyse.countBusinessDays(ep('2025-01-01'), ep('2025-02-01')),
    metadata_id: nyse.metadata.id,
  }),
  // --- dates: periods and schedules ---------------------------------------------
  period_id: () => [
    core.PeriodId.parse('2025M12').shift(1, 'gregorian').toString(),
    core.PeriodId.quarter(2025, 1).shift(-1, 'gregorian').toString(),
    core.PeriodId.parse('FY2025Q4')
      .shift(1, { fiscal: { start_month: 10, start_day: 1 } })
      .toString(),
    core.PeriodId.week(2025, 5).kind.annualizationFactor,
    core.PeriodId.week(2025, 5).kind.slotsPerYear ?? null,
  ],
  build_periods: () => core.buildPeriods('2025Q1..Q4', '2025Q2'),
  build_fiscal_periods: () => core.buildFiscalPeriods('FY2025Q1..Q2', usFederal),
  schedule: () => JSON.parse(schedule().toJson()),
  schedule_dates: () => isos(schedule().paymentDates),
  schedule_cds_imm: () =>
    isos(
      core.Schedule.builder(ep('2025-03-20'), ep('2026-03-20'))
        .grid('natural')
        .unadjusted()
        .frequency('3M')
        .stubRule('short_back')
        .build().dates
    ),
  // --- math -----------------------------------------------------------------------
  symmetric_eigen: () => Array.from(core.symmetricEigen([2.0, 0.0, 0.0, 5.0], 2, 1e-15, 1000)[0]),
  ledoit_wolf_shrinkage: () => {
    const [covariance, shrinkage] = core.ledoitWolfShrinkage(
      [1.0, 1.0, -1.0, -1.0, 2.0, -2.0, -2.0, 2.0],
      4,
      2
    );
    return { covariance: Array.from(covariance), shrinkage };
  },
  mean_var: () => Array.from(core.meanVar(SERIES)),
  stats_summary: () => [
    core.mean(SERIES),
    core.variance(SERIES),
    core.stdDev(SERIES),
    core.median(SERIES),
    core.quantile(SERIES, 0.3),
    core.finiteMin(SERIES),
    core.finiteMax(SERIES),
  ],
  stats_missing_is_none: () => [
    core.mean([]) === undefined,
    core.variance([1.0]) === undefined,
    core.stdDev([1.0]) === undefined,
    core.median([]) === undefined,
    core.finiteMin([NaN]) === undefined,
  ],
  finite_count: () => core.finiteCount([1.0, NaN, Infinity, 2.0]),
  log_returns: () => Array.from(core.logReturns(SERIES)),
  norm_with_params: () => [
    core.normCdfWithParams(1.5, 1.0, 2.0),
    core.normPdfWithParams(1.5, 1.0, 2.0),
  ],
  student_t: () => [core.studentTCdf(1.2, 5.0), core.studentTInvCdf(0.975, 5.0)],
  // --- config, rating scales, types, money ------------------------------------------
  finstack_config: () => JSON.parse(config().toJson()),
  finstack_config_scales: () => [
    config().getOutputScale('JPY'),
    config().getOutputScale('USD'),
    config().getIngestScale('USD') ?? null,
    config().getRoundingMode().toString(),
    config().extensionKeys(),
  ],
  rating_registry: () => ({
    scale_ids: registry.scaleIds(),
    known: registry.isKnownRatingScale(' SP '),
    scale: registry.ratingScale('sp'),
    source: registry.entry('moodys').source,
    classify: core.scorecardScaleClassify(registry.ratingScale('sp'), 77.5).name,
    level_position: core.scorecardScaleLevelPosition(registry.ratingScale('sp'), ' bbb '),
    extension_key: core.ratingScalesExtensionKey(),
    from_config: (() => {
      const cfg = new core.FinstackConfig();
      cfg.setExtension(core.ratingScalesExtensionKey(), JSON.parse(registry.toJson()));
      return core.registryFromConfig(cfg).scaleIds();
    })(),
  }),
  credit_rating: () => [
    core.CreditRating.fromName('Baa3').toString(),
    core.CreditRating.bbb().notchesTo('BB'),
    core.CreditRating.aaPlus().toMoodysString(),
    core.CreditRating.bbPlus().isInvestmentGrade(),
    core.CreditRating.nr().isSpeculativeGrade(),
    core.CreditRating.d().isDefault(),
    core.CreditRating.bbbMinus().toJson(),
  ],
  attributes: () => ({
    json: JSON.parse(attributes().toJson()),
    matches: [
      attributes().matchesSelector('tag:energy'),
      attributes().matchesSelector('meta:sector=tech'),
    ],
    items: attributes().items(),
  }),
  rate_zero: () => [core.Rate.zero().asDecimal, core.Bps.zero().asBp],
  money: () => [
    JSON.parse(core.Money.zero(core.Currency.usd()).toJson()),
    [money(12.5, 'EUR').amount, money(12.5, 'EUR').currency.toString()],
  ],
  currency: () => [
    core.Currency.fromNumeric(840).toString(),
    core.Currency.jpy().decimals,
    core.Currency.try().numeric,
  ],
  // --- market data ------------------------------------------------------------------
  discount_curve: () => JSON.parse(discount().toJson()),
  discount_curve_queries: () => [
    discount().zeroRate(2.0, 'continuous'),
    discount().zeroRate(2.0, 'periodic(1)'),
    discount().zeroRate(2.0, 'semi_annual'),
    discount().zeroRate('2027-01-02', 'quarterly'),
    discount().df('2027-01-02'),
    discount().dfBetweenDates('2026-01-02', '2027-01-02'),
    core.ForwardCurve.fromDiscountCurve('USD-FWD', discount(), '3M').rateBetween(1.0, 1.25, 0.25),
    discount().dayCount,
    discount().interpStyle,
    discount().extrapolation,
    Array.from(discount().knots),
    Array.from(discount().dfs),
  ],
  discount_curve_from_dates: () =>
    JSON.parse(
      core.DiscountCurve.fromDates(
        'USD-OIS',
        '2025-01-02',
        [
          ['2026-01-02', 0.96],
          ['2030-01-02', 0.8],
        ],
        'act_365f',
        'monotone_convex',
        'extend'
      ).toJson()
    ),
  inflation_curve: () => JSON.parse(inflation().toJson()),
  inflation_curve_queries: () => [
    inflation().cpi(2.5),
    inflation().cpi('2027-07-02'),
    inflation().inflationRate(0.0, 5.0),
  ],
  price_curve: () => JSON.parse(price().toJson()),
  price_curve_queries: () => [price().price(0.5), price().price('2025-07-02'), price().kind],
  base_correlation_curve: () => JSON.parse(baseCorrelation().toJson()),
  base_correlation: () => baseCorrelation().getCorrelation(5.0),
  vol_surface: () => JSON.parse(surface().toJson()),
  vol_surface_queries: () => [
    models.volatility.getSurfaceVol(surface(), 0.75, 100.0),
    numbers(surface().secondaryValues),
    Array.from(surface().gridShape),
    surface().secondaryAxis,
    surface().quoteType,
    surface().interpolationMode,
    surface().expiryClock ?? null,
  ],
  vol_surface_displacements: () => [
    numbers(surface().displacements),
    numbers(shiftedSurface().displacements),
    shiftedSurface().quoteType,
    JSON.parse(shiftedSurface().toJson()),
    new core.VolSurface(
      'SPX-VOL',
      [0.5, 1.0],
      [90.0, 100.0, 110.0],
      [0.24, 0.2, 0.22, 0.23, 0.21, 0.22],
      {
        secondaryAxis: 'strike',
        quoteType: 'shifted_black_lognormal',
        interpolationMode: 'vol',
        displacements: [0.01, 0.015],
      }
    ).toJson() === shiftedSurface().toJson(),
  ],
  vol_cube_expiry_slice: () => JSON.parse(expirySlice().toJson()),
  vol_cube_expiry_slice_queries: () => [
    expirySlice().id,
    expirySlice().expiry,
    numbers(expirySlice().tenors),
    numbers(expirySlice().strikes),
    numbers(expirySlice().vols),
    expirySlice().quoteType,
    numbers(expirySlice().displacements),
    numbers(expirySlice().gridShape),
    numbers(expirySlice('shifted_black_lognormal', [0.01, 0.02]).displacements),
    expirySlice('normal').quoteType,
    JSON.parse(core.VolCubeExpirySlice.fromJson(JSON.parse(expirySlice().toJson())).toJson()),
  ],
  scalar_time_series: () => JSON.parse(series().toJson()),
  scalar_time_series_queries: () => [
    series().getValue('2025-01-04'),
    series().getValueExact('2025-01-06'),
    series().firstDate ?? null,
    series().lastDate ?? null,
  ],
  inflation_index: () => JSON.parse(index().toJson()),
  inflation_index_queries: () => [
    index().getObservation('2024-10-01').value,
    index().qualifiedMonthlyObservation(2024, 11, '2024-12-11'),
    index().dateRange(),
    index().knowledgeDate,
  ],
  inflation_index_expected_releases: () => [
    index().getExpectedReleases(),
    index().getExpectedRelease('2024-10-01'),
    JSON.parse(index().withExpectedReleases(EXPECTED_RELEASES).toJson()),
  ],
  fx_matrix: () => [
    fx().rate('EUR', 'USD', '2025-01-02', core.FxConversionPolicy.cashflowDate()).rate,
    fx().rate('USD', 'GBP', '2025-01-02', core.FxConversionPolicy.cashflowDate()).rate,
  ],
  market_context: () => JSON.parse(market().toJson()),
  market_context_queries: () => ({
    curve_ids: market().curveIds(),
    stats: market().stats(),
    contains: [market().contains('USD-OIS'), market().contains('missing')],
    is_empty: [market().isEmpty(), new core.MarketContext().isEmpty()],
    df: market().getDiscount('USD-OIS').df(1.0),
    vol: models.volatility.getSurfaceVol(market().getSurface('SPX-VOL'), 0.75, 100.0),
    series: market().getSeries('SOFR-FIXINGS').getValue('2025-01-06'),
    index_knowledge_date: market().getInflationIndex('US-CPI-U').knowledgeDate,
    credit_index: market().getCreditIndex('CDX-IG-43').numConstituents,
    fx_rate: market()
      .fxRequired()
      .rate('EUR', 'USD', '2025-01-02', core.FxConversionPolicy.cashflowDate()).rate,
    converted: [
      market().convertMoney(
        money(100.0, 'EUR'),
        new core.Currency('USD'),
        '2025-01-02',
        core.FxConversionPolicy.cashflowDate()
      ).amount.amount,
      market()
        .convertMoney(
          money(100.0, 'EUR'),
          new core.Currency('USD'),
          '2025-01-02',
          core.FxConversionPolicy.cashflowDate()
        )
        .amount.currency.toString(),
      market().convertMoney(
        money(100.0, 'EUR'),
        new core.Currency('USD'),
        '2025-01-02',
        core.FxConversionPolicy.cashflowDate()
      ).rate.rate,
      market().convertMoney(
        money(100.0, 'EUR'),
        new core.Currency('USD'),
        '2025-01-02',
        core.FxConversionPolicy.cashflowDate()
      ).rate.triangulated,
      market().convertMoney(
        money(100.0, 'USD'),
        new core.Currency('USD'),
        '2025-01-02',
        core.FxConversionPolicy.cashflowDate()
      ).rate === undefined,
    ],
    rolled_base_date: market().condition('2025-02-01').getDiscount('USD-OIS').baseDate,
    round_trip: core.MarketContext.fromJson(market().toJson()).toJson() === market().toJson(),
  }),
};

/** Deep comparison with a relative tolerance on numbers (native vs wasm32 libm). */
function close(actual, expected, path) {
  if (typeof expected === 'number') {
    assert.equal(typeof actual, 'number', `${path}: expected a number, got ${typeof actual}`);
    const scale = Math.max(1, Math.abs(expected));
    assert.ok(Math.abs(actual - expected) <= 1e-12 * scale, `${path}: ${actual} != ${expected}`);
  } else if (Array.isArray(expected)) {
    assert.ok(Array.isArray(actual), `${path}: expected an array`);
    assert.equal(actual.length, expected.length, `${path}: length`);
    expected.forEach((value, i) => close(actual[i], value, `${path}[${i}]`));
  } else if (expected !== null && typeof expected === 'object') {
    assert.ok(actual !== null && typeof actual === 'object', `${path}: expected an object`);
    assert.deepEqual(Object.keys(actual).sort(), Object.keys(expected).sort(), `${path}: keys`);
    for (const [key, value] of Object.entries(expected))
      close(actual[key], value, `${path}.${key}`);
  } else {
    assert.equal(actual, expected, path);
  }
}

// The independent fixture records the method used for each family of
// values. The full cross-host baseline below also checks serialized inputs.
for (const [name, expected] of Object.entries(references.expected)) {
  test(`core independent reference: ${name}`, () => close(CASES[name](), expected, name));
}

test('market context and rating registry preserve the independently quoted inputs', () => {
  // Continuously compounded 4% discount for one year (Decimal), midpoint
  // volatility and direct EUR/USD. The credit index contains 125 names.
  const context = CASES.market_context_queries();
  close(context.df, 0.9607894391523232, 'market discount');
  close(context.vol, 0.205, 'market volatility');
  close(context.converted, [110, 'USD', 1.1, false, true], 'market conversion');
  close(context.fx_rate, 1.1, 'market FX');
  close(context.series, 0.0433, 'published series');
  assert.equal(context.credit_index, 125);
  assert.equal(context.rolled_base_date, '2025-02-01');
  // The test-owned S&P-style table puts 77.5 in the A+ band and BBB
  // ninth in descending order.
  const rating = CASES.rating_registry();
  assert.equal(rating.classify, 'A+');
  assert.equal(rating.level_position, 8);
});

test('the fixture lists exactly these cases', () => {
  assert.deepEqual(Object.keys(PARITY).sort(), Object.keys(CASES).sort());
});

for (const [name, run] of Object.entries(CASES)) {
  test(`core parity: ${name}`, () => close(run(), PARITY[name], name));
}

const kind = (expected, pattern) => (error) => {
  assert.ok(error instanceof Error, `expected an Error, got ${typeof error}: ${error}`);
  assert.equal(error.kind, expected, `kind of: ${error.message}`);
  if (pattern) assert.match(error.message, pattern);
  return true;
};

test('unitless insertPrice rejects non-finite values in Rust (MarketScalar::unitless)', () => {
  for (const bad of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
    const context = new core.MarketContext();
    assert.throws(
      () => context.insertPrice('P', bad),
      kind('validation', /MarketScalar unitless value must be finite/)
    );
    assert.throws(() => context.getPrice('P'), kind('not_found'));
  }
});

test('Rate unit views are single binary64 scalings', () => {
  assert.equal(new core.Rate(0.00625).asBp, 62.5);
  assert.equal(new core.Rate(0.0029).asBp, 28.999999999999996);
  assert.equal(core.Rate.fromPercent(1.1).asDecimal, 0.011000000000000001);
  assert.equal(core.Rate.fromBp(62.5).asDecimal, 0.00625);
  // Text quotes are converted exactly before one rounding.
  assert.equal(core.Rate.parse('1.1%').asDecimal, 0.011);
  assert.throws(() => core.Rate.fromBp(Number.MIN_VALUE));
  assert.throws(() => new core.Rate(Number.MAX_VALUE).asPercent);
  // Decimal conversion of exact binary64 inputs, rounded once to binary64.
  for (const [value, bp] of [
    [1e-30, 1e-26],
    [-1e-30, -1e-26],
    [1e-300, 1e-296],
    [Number.MIN_VALUE, 4.9407e-320],
  ]) {
    const rate = new core.Rate(value);
    try {
      assert.equal(rate.asBp, bp);
    } finally {
      rate.free();
    }
  }
});

test('F350: FX quotes are validated atomically by Rust in both hosts', () => {
  const matrix = new core.FxMatrix(null);
  matrix.setQuotes([
    ['EUR', 'USD', 1.1],
    ['GBP', 'USD', 1.27],
  ]);
  assert.equal(
    matrix.rate('EUR', 'USD', '2025-01-02', core.FxConversionPolicy.cashflowDate()).rate,
    1.1
  );
  // A bad batch is atomic: nothing is applied.
  assert.throws(
    () =>
      matrix.setQuotes([
        ['USD', 'JPY', 150.0],
        ['USD', 'CHF', -1.0],
      ]),
    kind('validation')
  );
  assert.throws(
    () => matrix.rate('USD', 'JPY', '2025-01-02', core.FxConversionPolicy.cashflowDate()),
    kind('not_found')
  );
});

test('unknown names carry the Rust error kind', () => {
  assert.throws(() => new core.HolidayCalendar('not-a-calendar'), kind('not_found'));
  assert.throws(() => market().getDiscount('missing'), kind('not_found'));
  assert.throws(
    () =>
      new core.PriceCurve({
        id: 'X',
        baseDate: '2025-01-02',
        knots: [0, 1, 1, 2],
        kind: 'Price',
        dayCount: 'act_365f',
        interp: 'linear',
        extrapolation: 'flat',
      }),
    kind('validation', /price curve kind/)
  );
  assert.throws(() => core.PeriodId.month(2025, 13), kind('validation'));
  assert.throws(() => core.normCdfWithParams(0.0, 0.0, -1.0), kind('validation'));
  assert.throws(() => core.normCdfWithParams(Number.NaN, 0.0, 1.0), kind('validation'));
  assert.throws(() => core.studentTInvCdf(-0.1, 5.0), kind('validation'));
  assert.throws(() => core.studentTInvCdf(1.1, 5.0), kind('validation'));
  assert.equal(core.studentTInvCdf(0.0, 5.0), -Infinity);
  assert.equal(core.studentTInvCdf(1.0, 5.0), Infinity);
  assert.throws(() => core.standardNormalInvCdf(-0.1), kind('validation'));
  assert.throws(() => core.choleskyDecomposition([1.0, 0.5, 0.4, 1.0], 2), kind('validation'));
  assert.throws(
    () => core.symmetricEigen([1.0, 0.5, 0.4, 1.0], 2, 1e-15, 1000),
    kind('validation')
  );
  assert.throws(() => core.thirdWednesday(13, 2025), kind('validation'));
  assert.throws(() => core.thirdWednesday(3, 1e9), kind('validation'));
});

test('arguments of the wrong type are TypeErrors', () => {
  assert.throws(() => core.nextImm('2025-03-20'), kind('invalid_type'));
  for (const fn of [core.thirdWednesday, core.thirdFriday]) {
    for (const bad of [3.5, Number.NaN, Number.POSITIVE_INFINITY, true, '3', null]) {
      assert.throws(() => fn(bad, 2025), kind('invalid_type'));
      assert.throws(() => fn(3, bad), kind('invalid_type'));
    }
  }
  assert.throws(() => core.daysSinceEpoch(20089), kind('invalid_type'));
  assert.throws(() => new core.MarketContext().insert({}), kind('invalid_type'));
  assert.throws(() => new core.MarketContext().insertPrice('X', '1'), kind('invalid_type'));
  assert.throws(() => new core.FinstackConfig(3), kind('invalid_type'));
});

test('enum classes expose every Rust variant and round-trip their names', () => {
  const families = [
    [core.PeriodKind, ['daily', 'weekly', 'monthly', 'quarterly', 'semiAnnual', 'annual']],
    [core.RoundingMode, ['bankers', 'midpointAwayFromZero', 'towardZero', 'floor', 'ceil']],
  ];
  for (const [family, factories] of families) {
    const names = factories.map((factory) => family[factory]().toString());
    assert.equal(new Set(names).size, names.length);
    for (const name of names) assert.equal(family.fromName(name).toString(), name);
  }
  assert.deepEqual(
    ['days', 'weeks', 'months', 'years'].map((unit) => core.TenorUnit[unit]().toString()),
    ['D', 'W', 'M', 'Y']
  );
  assert.equal(core.TenorUnit.fromName('y').toString(), 'Y');
  assert.throws(() => core.TenorUnit.fromName('MM'), kind('validation'));
  assert.deepEqual(
    ['a', 'b', 'c', 'd'].map((cls) => core.SifmaSettlementClass[cls]().toString()),
    ['a', 'b', 'c', 'd']
  );
  assert.equal(core.RoundingMode.fromJson(core.RoundingMode.floor().toJson()).toString(), 'floor');
});

test('every ISO-4217 currency has a Currency static', () => {
  const statics = Object.getOwnPropertyNames(core.Currency).filter(
    (name) => /^[a-z]{3}$/.test(name) && typeof core.Currency[name] === 'function'
  );
  assert.equal(statics.length, 161); // data/iso_4217.csv rows, incl. XCG and ZWG
  for (const name of statics) assert.equal(core.Currency[name]().toString(), name.toUpperCase());
});

test('handles round-trip through their JSON wire form', () => {
  const roundTrips = [
    [core.DiscountCurve, discount()],
    [core.InflationCurve, inflation()],
    [core.PriceCurve, price()],
    [core.BaseCorrelationCurve, baseCorrelation()],
    [core.VolSurface, surface()],
    [core.ScalarTimeSeries, series()],
    [core.InflationIndex, index()],
    [core.Schedule, schedule()],
    [core.FinstackConfig, config()],
    [core.Attributes, attributes()],
    [core.RatingScaleRegistry, registry],
    [core.MarketContext, market()],
  ];
  for (const [handle, value] of roundTrips) {
    const json = value.toJson();
    assert.equal(handle.fromJson(json).toJson(), json);
    assert.equal(handle.fromJson(JSON.parse(json)).toJson(), json);
  }
  assert.equal(
    core.CreditRating.fromJson(core.CreditRating.bbbMinus().toJson()).toString(),
    'BBB-'
  );
});

test('base-correlation lookup rejects detachments outside the financial domain', () => {
  const curve = baseCorrelation();
  for (const invalid of [-1, 300, NaN, Infinity]) {
    assert.throws(() => curve.getCorrelation(invalid), /detachment/i);
  }
});

test('ScheduleBuilder setters update the builder in place and round-trip its spec', () => {
  const base = core.Schedule.builder(ep('2025-01-15'), ep('2025-07-15'));
  // Record CORE-CONVENTIONS-008 #2: every financial choice is explicit.
  assert.throws(() => base.toSpec(), /frequency, stub, grid, payment convention/);
  const quarterly = base.frequency('3M').stubRule('none').grid('natural').unadjusted();
  assert.equal(quarterly, base);
  assert.deepEqual(base.toSpec().frequency, { count: 3, unit: 'months' });
  assert.equal(quarterly.build().dates.length, 3);
  assert.equal(core.Schedule.fromSpec(quarterly.toSpec()).toJson(), quarterly.build().toJson());
  // Record CORE-CONVENTIONS-008: no generic CDS mode.
  assert.equal('cdsImm' in base, false);
});

test('an IMM grid spec records its frequency, stub and grid', () => {
  const imm = core.Schedule.builder(ep('2025-03-19'), ep('2026-03-18'))
    .frequency('6M')
    .stubRule('short_back')
    .unadjusted()
    .grid('quarterly_imm')
    .toSpec();
  assert.deepEqual(
    [imm.frequency, imm.stub, imm.grid],
    [{ count: 6, unit: 'months' }, 'short_back', 'quarterly_imm']
  );
});

test('MarketContext.len counts the FX matrix', () => {
  assert.equal(new core.MarketContext().len(), 0);
  const fxOnly = new core.MarketContext();
  fxOnly.insertFx(fx());
  assert.deepEqual([fxOnly.len(), fxOnly.isEmpty()], [1, false]);
});

test('numeric correlation source has an exact law and contract', () => {
  // Independent SHA-256 vectors for the c2 domain and compact key-sorted JSON.
  const gaussian = 'sha256:6f738c110539bf59e97053345fcb0c241ab4a8213c4144ea52bd9477c065014f';
  const student = 'sha256:25724f7828056f42f989b1dc217a65c40699e7e69291e0b0244c0aca6582b3b8';
  assert.equal(models.correlation.CopulaSpec.gaussian().fingerprint(), gaussian);
  assert.equal(models.correlation.CopulaSpec.studentT(6).fingerprint(), student);
  const source = {
    series: 42,
    index_version: 1,
    maturity: '2029-12-20',
    market_origin: '2025-01-02',
    curve_id: 'CDX-IG',
    quote_ids: [],
    copula_fingerprint: gaussian,
  };
  const hazard = core.HazardCurve.flat('CDX-IG-HZD', '2025-01-02', 0.01, 0.4, 'act_365f');
  const data = new core.CreditIndexData(4, 0.4, hazard, baseCorrelation(), [source]);
  assert.deepEqual(data.correlationBindings, [source]);
  const context = new core.MarketContext();
  context.insert(hazard);
  context.insert(baseCorrelation());
  context.insertCreditIndex('POOL', data);
  const restored = core.MarketContext.fromJson(context.toJson());
  assert.deepEqual(restored.getCreditIndex('POOL').correlationBindings, [source]);
  assert.throws(
    () => new core.CreditIndexData(4, 0.4, hazard, baseCorrelation(), [source, source]),
    (error) => error.kind === 'validation' && /repeated/.test(error.message)
  );
});

test('CreditIndexData issuer accessors require a named pool member', () => {
  const hazard = core.HazardCurve.flat('CDX-IG-HZD', '2025-01-02', 0.01, 0.4, 'act_365f');
  const data = new core.CreditIndexData(4, 0.4, hazard, baseCorrelation(), []);
  assert.equal(data.hasIssuerCurves(), false);
  assert.deepEqual(data.issuerIds(), []);
  assert.equal(data.numConstituents, 4);
  assert.equal(data.recoveryRate, 0.4);
  assert.throws(() => data.getIssuerCurve('A'));
  assert.throws(() => data.getIssuerWeight(1), { name: 'TypeError' });

  const context = new core.MarketContext();
  context.insert(hazard);
  context.insert(core.HazardCurve.flat('A-HZD', '2025-01-02', 0.02, 0.3, 'act_365f'));
  context.insert(baseCorrelation());
  context.insertCreditIndex('CDX', new core.CreditIndexData(2, 0.4, hazard, baseCorrelation(), []));
  const state = JSON.parse(context.toJson());
  state.credit_indices[0].composition = {
    mode: 'named',
    members: [
      { issuer_id: 'A', credit_curve_id: 'A-HZD', recovery_rate: 0.3, weight: 0.9 },
      { issuer_id: 'B', credit_curve_id: 'CDX-IG-HZD', recovery_rate: 0.4, weight: 0.1 },
    ],
  };
  context.insertCreditIndexState(state.credit_indices[0]);
  assert.equal(context.getCreditIndex('CDX').recoveryRate, undefined);
  const loaded = core.MarketContext.fromJson(JSON.stringify(state)).getCreditIndex('CDX');
  assert.deepEqual(loaded.issuerIds(), ['A', 'B']);
  assert.equal(loaded.getIssuerCurve('A').id, 'A-HZD');
  assert.deepEqual([loaded.getIssuerRecovery('A'), loaded.getIssuerRecovery('B')], [0.3, 0.4]);
  assert.deepEqual([loaded.getIssuerWeight('A'), loaded.getIssuerWeight('B')], [0.9, 0.1]);
  for (const method of ['getIssuerWeight', 'getIssuerCurve', 'getIssuerRecovery'])
    assert.throws(() => loaded[method]('C'));
});

test('MarketContext inserts change the context in place and share curve data', () => {
  const context = new core.MarketContext();
  assert.equal(context.isEmpty(), true);
  assert.equal(context.fx, undefined);
  assert.throws(() => context.fxRequired(), kind('not_found'));
  const matrix = fx();
  context.insertFx(matrix);
  matrix.setQuotes([['USD', 'JPY', 150.0]]);
  assert.equal(
    context.fx.rate('USD', 'JPY', '2025-01-02', core.FxConversionPolicy.cashflowDate()).rate,
    150.0
  );
  assert.deepEqual(market().getPrice('SPX'), { unitless: 5900.0 });
  assert.deepEqual(market().getPrice('ACME'), { price: { amount: '12.5', currency: 'USD' } });
  assert.equal(market().getPriceCurve('WTI').price(0), 72.0);
  assert.equal(market().getInflationCurve('US-CPI').baseCpi, 300.0);
  assert.equal(
    market().getBaseCorrelation('CDX-IG').getCorrelation(5.0),
    baseCorrelation().getCorrelation(5.0)
  );
  assert.equal(market().getCreditIndex('CDX-IG-43').indexCreditCurve.id, 'CDX-IG-HZD');

  const exactMoney = core.Money.fromDecimalStr('9007199254740993.25', new core.Currency('EUR'));
  context
    .insertPrice('EXACT-STR', '9007199254740993.5', 'USD')
    .insertPrice('EXACT-MONEY', exactMoney)
    .insertPrice('MATCHING-CCY', exactMoney, 'EUR');
  assert.deepEqual(context.getPrice('EXACT-STR'), {
    price: { amount: '9007199254740993.5', currency: 'USD' },
  });
  assert.deepEqual(context.getPrice('EXACT-MONEY'), {
    price: { amount: '9007199254740993.25', currency: 'EUR' },
  });
  assert.throws(
    () => context.insertPrice('MISMATCH', exactMoney, 'USD'),
    kind('validation', /currency argument/)
  );
  const snapshot = new core.InflationIndex(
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
  );
  assert.equal(snapshot.knowledgeDate, '2025-01-01');
  assert.equal(snapshot.dateRange(), null);
});

test('MarketContext keeps volatility registries namespace-local, rejects cross-family curve replacement, and conditions curves', () => {
  const context = new core.MarketContext();
  context.insert(core.DiscountCurve.flat('SHARED', '2025-01-02', 0.04, 'act_365f'));
  context.insertPrice('SHARED', 100.0);
  context.insertSeries(new core.ScalarTimeSeries('SHARED', [['2025-01-02', 1.0]], 'step', 'flat'));
  context.insert(
    new core.VolSurface('SHARED', [1.0], [100.0], [0.2], {
      secondaryAxis: 'strike',
      quoteType: 'black_lognormal',
      interpolationMode: 'vol',
    })
  );
  assert.equal(context.getDiscount('SHARED').id, 'SHARED');
  assert.equal(context.getSeries('SHARED').id, 'SHARED');
  context.insert(
    new core.FxDeltaVolSurface('SHARED', 'EUR/USD', [1.0], [0.12], [0.01], [0.002], {})
  );
  assert.equal(context.getFxDeltaVolSurface('SHARED').id, 'SHARED');
  assert.throws(
    () => context.insert(core.ForwardCurve.flat('SHARED', '2025-01-02', 0.04, 'act_360')),
    kind('validation', /Cannot replace curve/)
  );
  const conditioned = context.condition('2025-07-02');
  assert.equal(conditioned.getDiscount('SHARED').baseDate, '2025-07-02');
  assert.throws(() => context.condition('not-a-date'), kind('validation', /.+/));
});

test('FinstackConfig derives scale policies and merges native JSON patches', () => {
  const source = new core.FinstackConfig();
  const rounded = source.withRoundingMode('bankers');
  const output = rounded.withOutputScale('JPY', 2);
  const configured = output.withIngestScale('JPY', 3);
  const key = 'core.example.v1';
  try {
    assert.equal(source.getOutputScale('JPY'), 0);
    assert.equal(output.getIngestScale('JPY'), undefined);
    assert.equal(configured.getIngestScale('JPY'), 3);
    assert.equal(configured.getOutputScale('JPY'), 2);
    configured.setExtension(key, { opts: { keep: 1, drop: 2 }, list: [1] });
    configured.patchExtension(key, { opts: { drop: null, add: 'null' }, list: [2] });
    assert.deepEqual(configured.getExtension(key), { opts: { keep: 1, add: 'null' }, list: [2] });
    assert.throws(() => configured.patchExtension(key, { invalid: Infinity }));
    assert.deepEqual(configured.getExtension(key), { opts: { keep: 1, add: 'null' }, list: [2] });
  } finally {
    configured.free();
    output.free();
    rounded.free();
    source.free();
  }
});

test('dated price curves preserve signed knots and year fractions', () => {
  const points = [
    ['2024-01-01', -25],
    ['2025-01-01', 10],
  ];
  const curve = core.PriceCurve.fromDates({
    id: 'WTI',
    baseDate: '2024-01-01',
    points,
    kind: 'price',
    dayCount: 'act_365f',
    interp: 'linear',
    extrapolation: 'flat',
  });
  try {
    assert.equal(curve.price('2024-01-01'), -25);
    assert.equal(curve.price('2025-01-01'), 10);
    assert.equal(curve.price(1.0027397260273974), 10);
    assert.throws(
      () =>
        core.PriceCurve.fromDates({
          id: 'WTI',
          baseDate: '2024-01-02',
          points,
          kind: 'price',
          dayCount: 'act_365f',
          interp: 'linear',
          extrapolation: 'flat',
        }),
      /precedes base date/
    );
  } finally {
    curve.free();
  }
});

test('FinstackConfig extensions hold JSON values, not JSON text', () => {
  const cfg = new core.FinstackConfig('bankers');
  cfg.setExtension('core.example.v1', '{"not":"parsed"}');
  assert.equal(cfg.getExtension('core.example.v1'), '{"not":"parsed"}');
  assert.equal(cfg.getExtension('core.other.v1'), undefined);
  assert.equal(cfg.removeExtension('core.example.v1'), true);
  assert.equal(cfg.removeExtension('core.example.v1'), false);
  assert.throws(() => cfg.setExtension('bad key', 1), kind('validation'));
  const scaled = cfg.withIngestScale('USD', 8);
  assert.deepEqual(scaled.ingestScaleOverrides(), { USD: 8 });
  scaled.free();
  assert.deepEqual(cfg.ingestScaleOverrides(), {});
  assert.deepEqual(cfg.outputScaleOverrides(), {});
});

test('following rolls respect exchange amendments and early closes', () => {
  for (const [calendar, start, expected] of [
    ['nse', '2026-01-15', '2026-01-16'],
    ['nyse', '2012-10-29', '2012-10-31'],
    ['sifma', '2021-12-31', '2021-12-31'],
  ]) {
    assert.equal(iso(core.adjust(ep(start), 'following', calendar)), expected);
  }
});

test('market restoration retains the published CPI series and reference base', () => {
  const series = {
    series_id: 'BLS:CUUR0000SA0',
    reference_base: '1982-84=100',
    seasonally_adjusted: false,
    currency: 'USD',
    selection: 'first',
  };
  const state = JSON.parse(new core.MarketContext().toJson());
  state.inflation_indices = [
    {
      id: 'US-CPI',
      knowledge_date: '2025-02-12',
      series,
      observations: [{ reference_month: '2025-01-01', available_on: '2025-02-12', value: 105 }],
    },
  ];
  const restored = core.MarketContext.fromJson(JSON.stringify(state));
  assert.deepEqual(JSON.parse(restored.toJson()).inflation_indices[0].series, series);
});

test('hazard market restoration rejects a 10Y risk quote attached to the 5Y source', () => {
  const market = new core.MarketContext();
  market.insert(core.HazardCurve.flat('ACME-HZD', '2025-01-01', 0.02, 0.4, 'act_365f'));
  const state = JSON.parse(market.toJson());
  const input = {
    quote: {
      type: 'cds_par_spread',
      id: 'ACME',
      entity: 'ACME',
      recovery_rate: 0.4,
      convention: { currency: 'USD', doc_clause: 'isda_na' },
      pillar: { date: '2030-01-01' },
      spread_bp: 120,
    },
    pillar_date: '2030-01-01',
    pillar_time: 5,
  };
  state.curves[0].hazard_calibration = {
    execution: 'benchmark',
    hazard_params: { curve_id: 'ACME-HZD' },
    calibration_config: {},
    calibration_inputs: [input],
    spread_risk_inputs: [structuredClone(input)],
  };
  assert.doesNotThrow(() => core.MarketContext.fromJson(JSON.stringify(state)));
  const risk = state.curves[0].hazard_calibration.spread_risk_inputs[0];
  risk.quote.pillar.date = risk.pillar_date = '2035-01-01';
  risk.pillar_time = 10;
  assert.throws(() => core.MarketContext.fromJson(JSON.stringify(state)));
});

test('mean preserves small terms after large values cancel', () => {
  // Exact thirds of the represented residuals after cancellation.
  for (const [residual, expected] of [
    [1e-20, 3.3333333333333333e-21],
    [-1e-12, -3.3333333333333334e-13],
    [4, 1.3333333333333333],
  ]) {
    for (const large of [1e308, -1e308]) {
      assert.equal(core.mean([large, -large, residual]), expected);
      assert.equal(core.mean([large, residual, -large]), expected);
      assert.equal(core.mean(new Float64Array([residual, large, -large])), expected);
    }
  }
  assert.equal(core.mean([1e308, 1e308]), 1e308);
});

test('expected shortfall weights the fractional boundary and leaves its sample unchanged', () => {
  const data = new Float64Array([1.0, -4.0, -1.0, 2.0]);
  assert.equal(core.expectedShortfall(data, 0.625), -3.0);
  assert.deepEqual(Array.from(data), [1.0, -4.0, -1.0, 2.0]);
  assert.throws(() => core.expectedShortfall([], 0.625), /nonempty/);
  assert.throws(() => core.expectedShortfall(data, 1.0), /confidence/);
});

test('OLS fits a non-square predictor panel in observation order', () => {
  const { coefficients, intercept, residuals } = core.ols(
    [
      [0, 0],
      [1, 0],
      [0, 1],
      [1, 1],
    ],
    [5, 7, 2, 4]
  );
  assert.ok(Math.abs(coefficients[0] - 2) < 1e-12);
  assert.ok(Math.abs(coefficients[1] + 3) < 1e-12);
  assert.ok(Math.abs(intercept - 5) < 1e-12);
  assert.ok(residuals.every((value) => Math.abs(value) < 1e-12));
  assert.throws(() => core.ols([[1], [2, 3], [4]], [1, 2, 3]), /rectangular/);
});

test('OLS rejects unrepresentable perfect fits in both scaling directions', () => {
  // Binary64 powers of two with exponents 600 and -600.
  for (const [x, y] of [
    [4.149515568880993e180, 2.409919865102884e-181],
    [2.409919865102884e-181, 4.149515568880993e180],
  ]) {
    assert.throws(() => core.ols([[x], [-x]], [y, -y], false), kind('computation', /represent/));
  }
});

test('dated hazard and inflation curves preserve distinct origins and quote units', () => {
  const origin = '2024-01-01';
  const pillar = '2025-01-01';
  const hazard = core.HazardCurve.fromDates('ABC', origin, [[pillar, 0.02]], 'act_365f', 0.4);
  const inflation = core.InflationCurve.fromDates(
    [
      'CPI',
      {
        series_id: 'US-CPI-U',
        reference_base: 'fixture=100',
        seasonally_adjusted: false,
        currency: 'USD',
        selection: 'first',
      },
    ],
    origin,
    [
      [origin, 300],
      [pillar, 306],
    ],
    'act_365f',
    'log_linear',
    'flat'
  );
  try {
    assert.ok(Math.abs(hazard.sp(pillar) - 0.9801449652618764) < 1e-14);
    assert.ok(Math.abs(inflation.cpi(pillar) - 306) < 1e-12);
    assert.throws(() =>
      core.HazardCurve.fromDates('ABC', origin, [[origin, 0.02]], 'act_365f', 0.4)
    );
  } finally {
    hazard.free();
    inflation.free();
  }
});

test('same-day fixing publication is date-specific and survives a market round trip', () => {
  const release = '2025-07-15';
  const market = new core.MarketContext();
  const marked = market.withPublishedFixings(release, ['USD-SOFR']);
  const cleared = marked.withPublishedFixings(release, []);
  const restored = core.MarketContext.fromJson(marked.toJson());
  assert.equal(market.getFixingPublished('USD-SOFR', release), false);
  assert.equal(marked.getFixingPublished('USD-SOFR', release), true);
  assert.equal(marked.getFixingPublished('USD-SOFR', '2025-07-16'), false);
  assert.equal(marked.getFixingPublished('GBP-SONIA', release), false);
  assert.equal(cleared.getFixingPublished('USD-SOFR', release), false);
  assert.equal(restored.getFixingPublished('USD-SOFR', release), true);
  assert.throws(() => marked.withPublishedFixings(release, ['FIXING:USD-SOFR']), /prefix/);
  for (const context of [market, marked, cleared, restored]) context.free();
});

test('symmetricEigen rejects non-finite output and preserves representable eigenpairs', () => {
  assert.throws(
    () => core.symmetricEigen([1e308, 9e307, 9e307, 1e308], 2, 1e-15, 1000),
    kind('computation', /non-finite eigenvalue/)
  );
  // Equal diagonals and a symmetric off-diagonal give the sum and
  // difference eigenvalues. Absolute bounds preserve 1e-14 of matrix scale.
  for (const [matrix, small, large, tolerance] of [
    [[1e-300, 9e-301, 9e-301, 1e-300], 1e-301, 1.9e-300, 1e-314],
    [[1, 0.9, 0.9, 1], 0.1, 1.9, 1e-14],
    [[1e307, 9e306, 9e306, 1e307], 1e306, 1.9e307, 1e293],
  ]) {
    const [values, vectors] = core.symmetricEigen(matrix, 2, 1e-15, 1000);
    assert.equal(values.length, 2);
    for (const expected of [small, large]) {
      assert.ok(values.some((value) => Math.abs(value - expected) < tolerance));
    }
    assert.ok(Array.from(vectors).every(Number.isFinite));
  }
});

test('flat discount and projection curves reject boolean rates without restricting real rates', () => {
  for (const Curve of [core.DiscountCurve, core.ForwardCurve]) {
    for (const rate of [true, false]) {
      assert.throws(() => Curve.flat('D', '2025-01-01', rate, 'act_365f'), kind('invalid_type'));
    }
    // Independent one-year factors at flat continuous rates, 60-digit Decimal.
    for (const [rate, expected] of [
      [-0.01, 1.010050167084168],
      [0, 1],
      [0.04, 0.9607894391523232],
      [2, 0.1353352832366127],
    ]) {
      const curve = Curve.flat('D', '2025-01-01', rate, 'act_365f');
      assert.ok(Math.abs(curve.df(1) - expected) < 1e-14 * expected);
    }
  }
});
