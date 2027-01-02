import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { attribution, core, scenarios, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const PARALLEL_HORIZON = {
  method: 'parallel',
  execution_policy: 'parallel',
  full_cross_attribution: false,
  residual_abs: 1,
  residual_fraction: 0.001,
};

// Every attribution method in its AttributionMethod wire form.
function horizonMethods() {
  return [
    ['parallel', 'parallel', 1, 0.001],
    ['waterfall', { waterfall: attribution.defaultWaterfallOrder() }, 0.01, 0.00001],
    ['metrics_based', 'metrics_based', 10, 0.01],
    ['taylor', { taylor: {} }, 10, 0.05],
  ];
}

function depositFixture() {
  return {
    instrument: JSON.stringify({
      schema: 'finstack_quant.instrument/1',
      instrument: {
        type: 'deposit',
        spec: {
          id: 'DEP-0',
          notional: { amount: '1000000', currency: 'USD' },
          start_date: '2025-01-15',
          maturity: '2025-07-15',
          day_count: 'act_360',
          business_day_convention: 'modified_following',
          fixed_rate: '0.04',
          discount_curve_id: 'USD-OIS',
          attributes: {},
        },
      },
    }),
    market: JSON.stringify({
      schema_version: 1,
      curves: [
        {
          type: 'discount',
          id: 'USD-OIS',
          base: '2025-01-15',
          day_count: 'act_365f',
          knot_points: [
            [0, 1],
            [0.5, 0.98],
            [1, 0.96],
            [2, 0.92],
          ],
          interp_style: 'log_linear',
          extrapolation: 'extend',
          rate_calibration: null,
          fx_policy: null,
        },
      ],
      fx: null,
      surfaces: [],
      prices: {},
      series: [],
      inflation_indices: [],
      dividends: [],
      credit_indices: [],
      fx_delta_vol_surfaces: [],
      vol_cubes: [],
      hierarchy: null,
    }),
  };
}

test('scenario metadata uses nullable serialized names and descriptions', () => {
  const built = scenarios.parseScenarioSpec({ id: 'metadata', operations: [] });
  assert.equal(built.name, null);
  assert.equal(built.description, null);
  const parsed = scenarios.parseScenarioSpec(JSON.stringify(built));
  assert.deepEqual(parsed, built);
});

test('scenario and attribution entry points share strict market admission', () => {
  const { instrument, market } = depositFixture();
  const spec = { id: 'market-admission', operations: [] };
  const asOf = '2025-01-15';
  const duplicate = market.replace(
    '"prices":{}',
    '"prices":{"quote":{"unitless":1},"quote":{"unitless":2}}'
  );
  assert.notEqual(duplicate, market);
  for (const load of [
    () => core.MarketContext.fromJson(duplicate).free(),
    () => scenarios.applyScenario(spec, duplicate, asOf),
    () => scenarios.computeHorizonReturn(instrument, duplicate, asOf, spec, PARALLEL_HORIZON),
    () => attribution.pnlBridge(instrument, market, duplicate, asOf, asOf, 'USD').free(),
  ]) {
    assert.throws(
      load,
      (error) =>
        error.kind === 'validation' &&
        error.code === 'report' &&
        error.report.diagnostics[0].pointer === '/prices/quote' &&
        /duplicate JSON object key/.test(error.message)
    );
  }
  const quotes = { ...JSON.parse(market), prices: { quote: { unitless: 2 } } };
  assert.deepEqual(scenarios.applyScenario(spec, quotes, asOf).market.prices, quotes.prices);
});

test('date-range overflow is a validation error in engine and horizon APIs', () => {
  const { instrument, market } = depositFixture();
  const isDateRangeError = (error) =>
    error instanceof Error &&
    error.name === 'FinstackError' &&
    error.kind === 'validation' &&
    /supported date range/.test(error.message);
  for (const mode of ['calendar_days', 'weekends_only_modified_following']) {
    const spec = JSON.stringify(
      scenarios.parseScenarioSpec({
        id: `date-range-${mode}`,
        operations: [
          {
            kind: 'time_roll_forward',
            period: '1D',
            apply_shocks: false,
            roll_mode: mode,
            policy: { fixings: 'project', volatility: 'preserve', carry: false, hazard_rolls: [] },
          },
        ],
      })
    );
    assert.throws(() => scenarios.applyScenario(spec, market, '9999-12-31'), isDateRangeError);
    assert.throws(
      () =>
        scenarios.computeHorizonReturn(instrument, market, '9999-12-31', spec, PARALLEL_HORIZON),
      isDateRangeError
    );
  }
});

test('horizon facade includes Rust-computed returns and factor contributions', () => {
  const { instrument, market } = depositFixture();
  const spec = JSON.stringify(
    scenarios.parseScenarioSpec({
      id: 'hold-one-month',
      operations: [
        {
          kind: 'time_roll_forward',
          period: '1M',
          apply_shocks: true,
          roll_mode: 'calendar_days',
          policy: { fixings: 'project', volatility: 'preserve', carry: false, hazard_rolls: [] },
        },
      ],
    })
  );
  const result = scenarios.computeHorizonReturn(
    instrument,
    market,
    '2025-01-15',
    spec,
    PARALLEL_HORIZON
  );
  // Offline decimal DCF. The deposit pays 4% for 181 ACT/360 days. The
  // log-linear 0.98 six-month factor rolls forward 31 ACT/365F days.
  assert.equal(result.initial_value.currency, 'USD');
  assert.equal(result.horizon_days, 31);
  assert.ok(Math.abs(Number(result.initial_value.amount) - 999874.9039821686) < 1e-8);
  assert.ok(Math.abs(Number(result.terminal_value.amount) - 1003312.0617023663) < 1e-8);
  assert.ok(Math.abs(Number(result.attribution.total_pnl.amount) - 3437.15772019767) < 1e-8);
  assert.equal(typeof result.summary.total_return, 'number');
  assert.ok(Math.abs(result.summary.total_return - 0.003437587748735985) < 1e-12);
  assert.ok(Math.abs(result.summary.annualized_return - 0.04123281965847563) < 1e-12);
  assert.deepEqual(Object.keys(result.summary.factor_contributions).sort(), [
    'carry',
    'correlations',
    'credit_curves',
    'fx',
    'inflation_curves',
    'market_scalars',
    'model_parameters',
    'rates_curves',
    'volatility',
  ]);
  assert.ok(Math.abs(Number(result.attribution.carry.amount) - 3437.15772019767) < 1e-8);
  assert.ok(Math.abs(result.summary.factor_contributions.carry - 0.003437587748735985) < 1e-12);
  assert.equal(result.scenario_report.user_operations, 1);
});

test('horizon facade uses null for undefined returns', () => {
  const { instrument, market } = depositFixture();
  const spec = JSON.stringify(scenarios.parseScenarioSpec({ id: 'no-roll', operations: [] }));
  const live = scenarios.computeHorizonReturn(
    instrument,
    market,
    '2025-01-15',
    spec,
    PARALLEL_HORIZON
  );
  assert.equal(live.horizon_days, null);
  assert.equal(live.summary.total_return, 0);
  assert.equal(live.summary.annualized_return, null);
  const matured = scenarios.computeHorizonReturn(
    instrument,
    market,
    '2025-08-15',
    spec,
    PARALLEL_HORIZON
  );
  assert.equal(Number(matured.initial_value.amount), 0);
  assert.equal(matured.summary.total_return, null);
  assert.equal(matured.summary.annualized_return, null);
  assert.ok(Object.values(matured.summary.factor_contributions).every((value) => value === null));
});

for (const [name, method, residual_abs, residual_fraction] of horizonMethods()) {
  test(`horizon ${name} supports standard fixed-income instruments`, () => {
    const { instrument, market } = depositFixture();
    const bond = valuations.instruments.Bond.builder()
      .id('HORIZON-BOND')
      .notional(new core.Money(100, new core.Currency('USD')))
      .issueDate('2024-01-01')
      .maturity('2034-01-01')
      .cashflowSpec({
        fixed: {
          coupon_type: 'cash',
          rate: '0.05',
          schedule: {
            frequency: { count: 6, unit: 'months' },
            day_count: '30_360',
            business_day_convention: 'modified_following',
            calendar_id: 'usny',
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
        settlement_days: 1,
        settlement_calendar_id: 'usny',
        ex_coupon_days: 0,
      })
      .build();
    const spec = JSON.stringify(
      scenarios.parseScenarioSpec({
        id: 'rates-up',
        operations: [
          { kind: 'curve_parallel_bp', curve_kind: 'discount', curve_id: 'USD-OIS', bp: 25 },
        ],
      })
    );
    // Decimal log-linear discounting before and after a parallel 25 bp shift.
    // QuantLib US Settlement Modified Following, 18 remaining 30/360 coupons.
    // Tangent from the time-weighted discounted cashflows. The metrics
    // case adds street convexity for the bond. Deposits publish DV01 only.
    // A one-bp finite difference has truncation error relative to the analytic derivative.
    for (const [input, initial, terminal, totalReturn, rates] of [
      [
        instrument,
        999874.9039821686,
        998636.1010863188,
        -0.0012389578845474428,
        {
          parallel: -0.0012389578845474428,
          waterfall: -0.0012389578845474428,
          taylor: -0.0012397260273972603,
          metrics_based: -0.0012397260273972603,
        },
      ],
      [
        bond.toJson(),
        105.48354059440277,
        103.55901656664784,
        -0.01824478034118101,
        {
          parallel: -0.01824478034118101,
          waterfall: -0.01824478034118101,
          taylor: -0.018435404907605504,
          metrics_based: -0.01824085272725701,
        },
      ],
    ]) {
      const result = scenarios.computeHorizonReturn(input, market, '2025-01-15', spec, {
        method,
        execution_policy: 'parallel',
        full_cross_attribution: false,
        residual_abs,
        residual_fraction,
      });
      assert.ok(Math.abs(Number(result.initial_value.amount) - initial) < 1e-8);
      assert.ok(Math.abs(Number(result.terminal_value.amount) - terminal) < 1e-8);
      assert.equal(result.initial_value.currency, 'USD');
      assert.ok(Math.abs(result.summary.total_return - totalReturn) < 1e-12);
      assert.equal(result.summary.annualized_return, null);
      const factors = result.summary.factor_contributions;
      assert.ok(
        Math.abs(factors.rates_curves - rates[name]) < 1e-8,
        [name, factors.rates_curves, rates[name]].join(' ')
      );
      for (const factor of [
        'carry',
        'correlations',
        'credit_curves',
        'fx',
        'inflation_curves',
        'market_scalars',
        'model_parameters',
        'volatility',
      ]) {
        assert.ok(Math.abs(factors[factor]) < 1e-12, factor);
      }
    }
  });
}

test('floating horizons preserve opening-day and crossed fixings for every method', () => {
  const origin = '2025-01-02';
  const state = JSON.parse(depositFixture().market);
  Object.assign(state.curves[0], {
    base: origin,
    knot_points: [
      [0, 1],
      [1, 0.95],
      [2, 0.9],
    ],
    interp_style: 'monotone_convex',
  });
  state.curves.push({
    type: 'forward',
    id: 'USD-SOFR-3M',
    base: origin,
    day_count: 'act_360',
    index_tenor: { count: 3, unit: 'months' },
    // ACT/360 projection factors for a flat 3% continuous forward.
    knot_points: [
      [0, 1],
      [1, 0.9704455335485082],
      [2, 0.9417645335842487],
    ],
    interp_style: 'log_linear',
    extrapolation: 'extend',
    rate_calibration: null,
    fx_policy: null,
  });
  const originalMarket = JSON.stringify(state);
  const spec = JSON.stringify(
    scenarios.parseScenarioSpec({
      id: 'crossed-reset',
      operations: [
        {
          kind: 'time_roll_forward',
          period: '4D',
          apply_shocks: false,
          roll_mode: 'calendar_days',
          policy: { fixings: 'project', volatility: 'preserve', carry: false, hazard_rolls: [] },
        },
      ],
    })
  );
  // Offline Decimal FRN worksheet. Simple ACT/360 term fixings use 91 days
  // on Jan 2 and 90 on Jan 3 and Jan 6. Discount the short-front coupon
  // schedule on the Hagan-West curve. The Jan 2 one-day stub pays before roll.
  for (const [issueDate, afterRelease, reset, initial, terminal, totalReturn] of [
    [
      origin,
      false,
      0.03011403808066794,
      994014.0807485277,
      994440.0648004062,
      0.0005546207392854718,
    ],
    [
      '2025-01-03',
      false,
      0.030112781778135755,
      993888.7813474961,
      994440.0648004062,
      0.0005546731820060824,
    ],
    [origin, true, 0.075, 994138.7466924888, 994440.0648004062, 0.0005545685748107321],
    ['2025-01-06', false, undefined, 993517.5582920077, 994068.6358374443, 0.0005546731820060824],
    [
      '2025-01-06',
      true,
      0.030112781778135755,
      993517.5582920077,
      994068.6358374443,
      0.0005546731820060824,
    ],
  ]) {
    const snapshot = structuredClone(state);
    if (afterRelease) {
      snapshot.published_fixings = { 'USD-SOFR-3M': origin };
    }
    const history = afterRelease ? [[origin, 0.075]] : [];
    snapshot.series.push({
      id: 'FIXING:USD-SOFR-3M',
      currency: 'USD',
      observations: history,
      interpolation: 'step',
      extrapolation: 'error',
    });
    const market = JSON.stringify(snapshot);
    const bond = valuations.instruments.Bond.floatingWithConvention(
      {
        id: 'HORIZON-FRN',
        notional: { amount: '1000000', currency: 'USD' },
        forward_curve_id: 'USD-SOFR-3M',
        spread_bp: '150',
        issue_date: issueDate,
        maturity: '2026-01-03',
        frequency: { count: 3, unit: 'months' },
        day_count: 'act_360',
        quote_compounding: { periodic: 4 },
        discount_curve_id: 'USD-OIS',
      },
      'us_corporate'
    );
    const original = bond.toJson();
    const envelope = JSON.parse(original);
    envelope.instrument.spec.cashflow_spec.floating.rate_spec.reset_lag_days = 0;
    if (issueDate === '2025-01-06') {
      envelope.instrument.spec.settlement_days = 2;
    }
    const instrument = JSON.stringify(envelope);
    const opening = valuations.instruments.priceInstrument(instrument, market, origin).value;
    const rolled = scenarios.applyScenario(
      spec,
      market,
      origin,
      undefined,
      JSON.stringify([envelope])
    );
    const rolledSeries = rolled.market.series.find((series) => series.id === 'FIXING:USD-SOFR-3M');
    assert.deepEqual(rolledSeries.observations, history);
    const projected = rolledSeries.model_fixings ?? [];
    for (const row of projected) {
      assert.equal(row.index_id, 'USD-SOFR-3M');
      assert.equal(row.source, 'USD-SOFR-3M');
      assert.equal(row.as_of, origin);
      assert.ok(!history.some(([date]) => date === row.date));
    }
    const fixing = [...history, ...projected.map(({ date, value }) => [date, value])].find(
      ([date]) => date === issueDate
    );
    if (reset === undefined) {
      assert.equal(fixing, undefined);
    } else {
      assert.ok(Math.abs(fixing[1] - reset) < 1e-14);
    }
    assert.equal(rolled.report.time_roll.new_date, '2025-01-06');
    const closing = valuations.instruments.priceInstrument(
      JSON.stringify(rolled.instruments[0]),
      JSON.stringify(rolled.market),
      rolled.report.time_roll.new_date
    ).value;
    assert.ok(Math.abs(Number(opening.amount) - initial) < 1e-8);
    assert.ok(Math.abs(Number(closing.amount) - terminal) < 1e-8);
    for (const [name, method, residual_abs, residual_fraction] of horizonMethods()) {
      const result = scenarios.computeHorizonReturn(instrument, market, origin, spec, {
        method,
        execution_policy: 'parallel',
        full_cross_attribution: false,
        residual_abs,
        residual_fraction,
      });
      assert.ok(Math.abs(Number(result.initial_value.amount) - initial) < 1e-8);
      assert.ok(Math.abs(Number(result.terminal_value.amount) - terminal) < 1e-8);
      assert.deepEqual(result.initial_value, opening, `${issueDate} ${name} opening`);
      assert.deepEqual(result.terminal_value, closing, `${issueDate} ${name} closing`);
      assert.equal(result.horizon_days, 4);
      assert.ok(Math.abs(result.summary.total_return - totalReturn) < 1e-12, issueDate);
      assert.deepEqual(result.scenario_report.warnings, []);
      assert.ok(
        !result.attribution.meta.notes.some((note) => note.includes('theta factor failed'))
      );
    }
    assert.equal(bond.toJson(), original);
    assert.equal(JSON.stringify(envelope), instrument);
  }
  assert.equal(JSON.stringify(state), originalMarket);
});

test('scenario facade returns reusable shocked instrument copies', () => {
  const bond = valuations.instruments.Bond.builder()
    .id('BOND')
    .notional(new core.Money(100, new core.Currency('USD')))
    .issueDate('2024-01-01')
    .maturity('2034-01-01')
    .cashflowSpec({
      fixed: {
        coupon_type: 'cash',
        rate: '0.05',
        schedule: {
          frequency: { count: 6, unit: 'months' },
          day_count: '30_360',
          business_day_convention: 'modified_following',
          calendar_id: 'usny',
          stub: 'none',
          grid: 'natural',
          payment_lag_days: 0,
          adjust_accrual_dates: false,
        },
      },
    })
    .quoteCompounding({ periodic: 2 })
    .discountCurveId('USD-OIS')
    .settlementConvention({ settlement_days: 1, ex_coupon_days: 0 })
    .build();
  const original = bond.toJson();
  const inventory = JSON.stringify([JSON.parse(original)]);
  const market = JSON.stringify({
    schema_version: 1,
    curves: [],
    fx: null,
    surfaces: [],
    prices: {},
    series: [],
    inflation_indices: [],
    dividends: [],
    credit_indices: [],
    fx_delta_vol_surfaces: [],
    vol_cubes: [],
    hierarchy: null,
  });
  const op = { kind: 'instrument_price_pct_by_type', instrument_types: ['bond'], pct: -60 };
  const spec = JSON.stringify(scenarios.parseScenarioSpec({ id: 'losses', operations: [op, op] }));
  assert.throws(
    () => scenarios.applyScenario(spec, market, '2025-01-15'),
    (error) => error.kind === 'validation' && /no instruments were supplied/.test(error.message)
  );
  const result = scenarios.applyScenario(spec, market, '2025-01-15', undefined, inventory);
  assert.equal(bond.toJson(), original);
  assert.equal(result.instruments.length, 1);
  const shock =
    result.instruments[0].instrument.spec.scenario_pricing_overrides.scenario_price_shock_decimal;
  // Two 60% losses leave 16% of the opening mark. A further 50% loss leaves 8%.
  assert.ok(Math.abs(shock - -0.84) < 1e-14);
  const [first, second] = result.report.applied_shocks;
  assert.deepEqual(first.applies_to.overrides, [
    {
      root_index: 0,
      root_id: 'BOND',
      leg_path: [],
      parameter: 'price_decimal',
      before: null,
      after: -0.6,
    },
  ]);
  assert.equal(second.applies_to.overrides.length, 1);
  assert.equal(second.applies_to.overrides[0].before, -0.6);
  assert.ok(Math.abs(second.applies_to.overrides[0].after - -0.84) < 1e-14);
  const merged = structuredClone(result.report);
  merged.actions.pop();
  Object.assign(merged.actions[0], { shock_count: 2, changed_effects: 2 });
  Object.assign(merged, { user_operations: 1, expanded_operations: 1, changed_actions: 1 });
  assert.throws(() => scenarios.applicationReportWarningCount(merged), /action or effect evidence/);
  const priced = scenarios.applyMarketScenario(spec, market, '2025-01-15', original);
  assert.deepEqual(priced.report, result.report);
  assert.equal(priced.asOf, '2025-01-15');
  assert.equal(priced.instrumentJson, JSON.stringify(result.instruments[0]));
  const restored = valuations.instruments.Bond.fromJson(JSON.stringify(result.instruments[0]));
  assert.equal(restored.id, 'BOND');
  const half = JSON.stringify(
    scenarios.parseScenarioSpec({ id: 'half', operations: [{ ...op, pct: -50 }] })
  );
  const next = scenarios.applyScenario(
    half,
    market,
    '2025-01-15',
    undefined,
    JSON.stringify(result.instruments)
  );
  const nextShock =
    next.instruments[0].instrument.spec.scenario_pricing_overrides.scenario_price_shock_decimal;
  assert.ok(Math.abs(nextShock - -0.92) < 1e-14);
});

const AS_OF = '2025-01-15';
// Same market and deposit as finstack-quant-py/tests/test_scenarios_engine_parity.py.
const OIS_MARKET = {
  schema_version: 1,
  curves: [
    {
      type: 'discount',
      id: 'USD-OIS',
      base: AS_OF,
      day_count: 'act_365f',
      knot_points: [
        [0.0, 1.0],
        [0.5, 0.98],
        [1.0, 0.96],
        [2.0, 0.92],
      ],
      interp_style: 'monotone_convex',
      extrapolation: 'extend',
      rate_calibration: null,
      fx_policy: null,
    },
  ],
  fx: null,
  surfaces: [],
  prices: {},
  series: [],
  inflation_indices: [],
  dividends: [],
  credit_indices: [],
  fx_delta_vol_surfaces: [],
  vol_cubes: [],
  hierarchy: null,
};
const DEPOSIT = {
  schema: 'finstack_quant.instrument/1',
  instrument: {
    type: 'deposit',
    spec: {
      id: 'DEP-0',
      notional: { amount: '1000000', currency: 'USD' },
      start_date: AS_OF,
      maturity: '2025-07-15',
      day_count: 'act_360',
      business_day_convention: 'modified_following',
      fixed_rate: '0.04',
      discount_curve_id: 'USD-OIS',
      attributes: {},
    },
  },
};
const UP_25 = { kind: 'curve_parallel_bp', curve_kind: 'discount', curve_id: 'USD-OIS', bp: 25 };
const HOLD_1M_UP_25 = scenarios.parseScenarioSpec({
  id: 'hold_1m_up25',
  operations: [
    {
      kind: 'time_roll_forward',
      period: '1M',
      apply_shocks: true,
      roll_mode: 'calendar_days',
      policy: { fixings: 'project', volatility: 'preserve', carry: false, hazard_rolls: [] },
    },
    UP_25,
  ],
});

test('applyMarketScenario routes the instrument only as needed and returns canonical market text', () => {
  const marketOnly = { id: 'up25', operations: [UP_25] };
  const marketOnlyResult = scenarios.applyMarketScenario(marketOnly, OIS_MARKET, AS_OF, 'unread');
  assert.equal(marketOnlyResult.instrumentJson, 'unread');
  assert.equal(marketOnlyResult.asOf, AS_OF);

  const supplied = `\n${JSON.stringify(DEPOSIT, null, 2)}\n`;
  const rolled = scenarios.applyMarketScenario(HOLD_1M_UP_25, OIS_MARKET, AS_OF, supplied);
  const prior = scenarios.applyScenario(HOLD_1M_UP_25, OIS_MARKET, AS_OF, undefined, [DEPOSIT]);
  assert.deepEqual(rolled.report, prior.report);
  assert.equal(rolled.asOf, prior.report.time_roll.new_date);
  assert.equal(rolled.instrumentJson, supplied);
  const market = core.MarketContext.fromJson(prior.market);
  try {
    assert.equal(rolled.marketJson, market.toJson());
  } finally {
    market.free();
  }
});

test('applyMarketScenario checks the scenario, strict market and date before a required instrument', () => {
  const market = '{"schema_version":1,"prices":{"DUP":{"unitless":1},"DUP":{"unitless":2}}}';
  const invalid = { id: '', operations: [] };
  assert.throws(
    () => scenarios.applyMarketScenario(invalid, market, 'invalid', '{'),
    /Scenario ID cannot be empty/
  );
  assert.throws(
    () => scenarios.applyMarketScenario(HOLD_1M_UP_25, market, 'invalid', '{'),
    (error) =>
      error.name === 'ContractValidationError' && /duplicate JSON object key/.test(error.message)
  );
  assert.throws(
    () => scenarios.applyMarketScenario(HOLD_1M_UP_25, OIS_MARKET, 'invalid', '{'),
    (error) => error.kind === 'validation' && /date/i.test(error.message)
  );
  assert.throws(
    () => scenarios.applyMarketScenario(HOLD_1M_UP_25, OIS_MARKET, AS_OF, '{'),
    /invalid instrument envelope JSON/
  );
  assert.throws(
    () => scenarios.applyMarketScenario(HOLD_1M_UP_25, OIS_MARKET, AS_OF, undefined),
    (error) => error.kind === 'invalid_type' && /instrumentJson/.test(error.message)
  );
});

function withRounding(mode) {
  return JSON.stringify({
    rounding: { mode, ingest_scale: { overrides: {} }, output_scale: { overrides: {} } },
  });
}

test('applyScenario stamps the caller configuration into meta', () => {
  const spec = scenarios.parseScenarioSpec({ id: 'up25', operations: [UP_25] });
  const fallback = scenarios.applyScenario(spec, OIS_MARKET, AS_OF);
  assert.equal(fallback.report.meta.rounding_applied, undefined);
  const floor = scenarios.applyScenario(
    spec,
    OIS_MARKET,
    AS_OF,
    undefined,
    undefined,
    withRounding('floor')
  );
  assert.equal(floor.report.meta.rounding_applied, undefined);
  const model = {
    schema_version: 1,
    id: 'm',
    periods: {
      calendar: 'gregorian',
      periods: [{ id: '2025Q1', start: '2025-01-01', end: '2025-04-01', is_actual: false }],
    },
    nodes: { x: { node_id: 'x', node_type: 'value', value_type: { type: 'scalar' } } },
  };
  const withModel = scenarios.applyScenario(
    spec,
    OIS_MARKET,
    AS_OF,
    model,
    undefined,
    withRounding('midpoint_away_from_zero')
  );
  assert.equal(withModel.report.meta.rounding_applied, undefined);
  assert.throws(
    () => scenarios.applyScenario(spec, OIS_MARKET, AS_OF, undefined, undefined, '{not json'),
    (error) => error.kind === 'validation'
  );
});

test('setHierarchy lets one tag filter shock every matching curve of an existing market', () => {
  const tagged = (name, kind, currency) => ({
    name,
    node: { tags: { currency }, targets: [{ kind, id: name }] },
  });
  const hierarchy = {
    roots: [
      {
        name: 'Rates',
        node: {
          children: [
            tagged('USD-OIS', 'discount_curve', 'USD'),
            tagged('USD-SOFR', 'forward_curve', 'USD'),
            tagged('EUR-OIS', 'discount_curve', 'EUR'),
          ],
        },
      },
    ],
  };
  const target = {
    path: ['Rates'],
    tag_filter: { predicates: [{ equals: { key: 'currency', value: 'USD' } }] },
  };
  const usdUp50 = {
    id: 'usd-up-50',
    operations: ['discount', 'forward'].map((curve_kind) => ({
      kind: 'hierarchy_curve_parallel_bp',
      curve_kind,
      target,
      bp: 50,
    })),
  };
  const market = new core.MarketContext();
  const ois = core.DiscountCurve.flat('USD-OIS', AS_OF, 0.04, 'act_365f');
  market.insert(ois);
  market.insert(core.ForwardCurve.fromDiscountCurve('USD-SOFR', ois));
  market.insert(core.DiscountCurve.flat('EUR-OIS', AS_OF, 0.04, 'act_365f'));
  assert.equal(market.hierarchy, undefined);
  assert.throws(
    () => scenarios.applyScenario(usdUp50, market.toJson(), AS_OF),
    /no hierarchy attached/
  );

  assert.equal(market.setHierarchy(hierarchy), market);
  assert.deepEqual(market.hierarchy, hierarchy);
  const result = scenarios.applyScenario(usdUp50, market.toJson(), AS_OF);
  const shocked = core.MarketContext.fromJson(result.market);
  // One-year factors at 4.5% and 4% continuously compounded: exp(-0.045) and exp(-0.04).
  for (const [curve, factor] of [
    [shocked.getDiscount('USD-OIS'), 0.9559974818331],
    [shocked.getForward('USD-SOFR'), 0.9559974818331],
    [shocked.getDiscount('EUR-OIS'), 0.9607894391523232],
  ]) {
    assert.ok(Math.abs(curve.df(1) - factor) < 1e-12);
    curve.free();
  }
  assert.deepEqual(shocked.hierarchy, hierarchy);

  for (const [invalid, kind] of [
    [undefined, 'invalid_type'],
    [null, 'invalid_type'],
    [{ roots: [], extra: 1 }, 'validation'],
    [{ roots: [hierarchy.roots[0], hierarchy.roots[0]] }, 'validation'],
  ]) {
    assert.throws(
      () => market.setHierarchy(invalid),
      (error) => error.kind === kind
    );
    assert.deepEqual(market.hierarchy, hierarchy);
  }
  assert.deepEqual(market.setHierarchy('{"roots":[]}').hierarchy, { roots: [] });
  shocked.free();
  market.free();
});

test('scenario errors surface before market errors and match Python text', () => {
  assert.throws(
    () => scenarios.applyScenario({ id: '', operations: [] }, { curves: 5 }, AS_OF),
    /Scenario ID cannot be empty/
  );
  assert.throws(
    () => scenarios.parseScenarioSpec({ id: '', operations: [] }),
    (error) => error.kind === 'validation' && /Scenario ID cannot be empty/.test(error.message)
  );
  assert.throws(
    () => scenarios.validateScenarioSpecJson(HOLD_1M_UP_25),
    (error) => error.kind === 'invalid_type'
  );
  const invalid = scenarios.validateScenarioSpecJson(JSON.stringify({ id: '', operations: [] }));
  assert.equal(invalid.valid, false);
  assert.match(invalid.errors[0], /Scenario ID cannot be empty/);
  assert.deepEqual(scenarios.validateScenarioSpecJson(JSON.stringify(HOLD_1M_UP_25)), {
    valid: true,
    errors: [],
    requires_instruments: true,
    mutates_instruments: false,
    operation_count: HOLD_1M_UP_25.operations.length,
  });
  assert.deepEqual(scenarios.parseScenarioSpec(JSON.stringify(HOLD_1M_UP_25)), HOLD_1M_UP_25);
});

test('applyScenario rejects a statement model that fails semantic validation', () => {
  const spec = scenarios.parseScenarioSpec({ id: 'up25', operations: [UP_25] });
  const model = {
    schema_version: 1,
    id: 'm',
    periods: { calendar: 'gregorian', periods: [] },
    nodes: {},
  };
  assert.throws(
    () => scenarios.applyScenario(spec, OIS_MARKET, AS_OF, model),
    /at least one period/
  );
});

test('applyScenario preserves the statement model node declaration order', () => {
  const model = {
    schema_version: 1,
    id: 'statement',
    periods: {
      calendar: 'gregorian',
      periods: [{ id: '2025Q1', start: '2025-01-01', end: '2025-04-01', is_actual: false }],
    },
    nodes: {
      z: { node_id: 'z', node_type: 'value', value_type: { type: 'scalar' } },
      a: { node_id: 'a', node_type: 'value', value_type: { type: 'scalar' } },
    },
  };
  const result = scenarios.applyScenario({ id: 'noop', operations: [] }, OIS_MARKET, AS_OF, model);
  assert.deepEqual(Object.keys(result.model.nodes), ['z', 'a']);
});

test('instrument inventories use the shared Rust envelope loader', () => {
  const spec = scenarios.parseScenarioSpec({ id: 'up25', operations: [UP_25] });
  assert.throws(
    () => scenarios.applyScenario(spec, OIS_MARKET, AS_OF, undefined, [DEPOSIT.instrument]),
    /invalid instrument envelope JSON/
  );
  assert.throws(
    () =>
      scenarios.computeHorizonReturn(DEPOSIT.instrument, OIS_MARKET, AS_OF, spec, PARALLEL_HORIZON),
    /invalid instrument envelope JSON/
  );
});

test('composeScenarios validates every input spec in Rust', () => {
  const valid = scenarios.parseScenarioSpec({ id: 'a', operations: [UP_25] });
  assert.throws(
    () => scenarios.composeScenarios('composite', [valid, { id: '', operations: [] }]),
    (error) =>
      error.kind === 'validation' && /specs\[1\].*Scenario ID cannot be empty/.test(error.message)
  );
  assert.throws(
    () =>
      scenarios.composeScenarios('composite', [
        valid,
        {
          id: 'roll',
          operations: [
            {
              kind: 'time_roll_forward',
              period: 'bogus',
              apply_shocks: true,
              roll_mode: 'calendar_days',
              policy: {
                fixings: 'project',
                volatility: 'preserve',
                carry: false,
                hazard_rolls: [],
              },
            },
          ],
        },
      ]),
    /specs\[1\].*(?:Invalid period|bogus)/i
  );
  assert.equal(scenarios.composeScenarios('a+b', [valid, { ...valid, id: 'b' }]).id, 'a+b');
});

test('composeScenarios reads scenario JSON directly and preserves composition order', () => {
  const late = '{"id":"late","priority":1,"operations":[]}';
  const first = { id: 'first', operations: [] };
  const second = '{"id":"second","operations":[]}';
  assert.equal(
    scenarios.composeScenarios('first+second+late', [late, first, second]).id,
    'first+second+late'
  );
  assert.throws(
    () =>
      scenarios.composeScenarios('composite', [
        first,
        '{"id":"first","id":"second","operations":[]}',
      ]),
    (error) =>
      error.kind === 'validation' &&
      /specs\[1\].*duplicate JSON object key "id"/.test(error.message)
  );
  assert.throws(
    () => scenarios.composeScenarios('composite', [first, '{"id":"bad","operations":[}']),
    (error) => error.kind === 'validation' && /specs\[1\]/.test(error.message)
  );
  assert.throws(
    () => scenarios.composeScenarios('composite', [first, '{"id":"","operations":[]}']),
    /specs\[1\].*Scenario ID cannot be empty/
  );
});

test('built-in templates round-trip through build, component and validate', () => {
  const templates = scenarios.listBuiltinTemplateMetadata();
  assert.deepEqual(
    templates.map(({ id }) => id),
    ['gfc_2008', 'covid_2020', 'rate_shock_2022', 'svb_2023', 'ltcm_1998']
  );
  for (const { id, components, classification } of templates) {
    assert.equal(classification, 'stylized_event_inspired');
    assert.equal(components.length, 5);
    const spec = scenarios.buildFromTemplate(id);
    assert.equal(spec.template_lineage[0].classification, 'stylized_event_inspired');
    assert.deepEqual(spec.template_lineage[0].components, components);
    assert.equal(spec.id, id);
    assert.equal(scenarios.validateScenarioSpecJson(JSON.stringify(spec)).valid, true);
    for (const component of components) {
      assert.equal(scenarios.buildTemplateComponent(id, component).id, component);
    }
  }
  const isNotFound = (error) =>
    error instanceof Error && error.name === 'FinstackError' && error.kind === 'not_found';
  assert.throws(() => scenarios.buildFromTemplate('no-such-template'), isNotFound);
  assert.throws(
    () => scenarios.buildTemplateComponent('gfc_2008', 'no-such-component'),
    isNotFound
  );
});

test('scenarioSpecRetarget binds template placeholders and keeps unbound ones', () => {
  const template = scenarios.buildTemplateComponent('gfc_2008', 'gfc_2008_credit');
  const bound = scenarios.scenarioSpecRetarget(template, {
    'USD-HY': 'ACME-HZD',
    'USD-SOFR': 'USD-OIS',
    'NOT-IN-TEMPLATE': 'X',
  });
  assert.deepEqual(
    bound.operations.map((op) => [op.curve_id, op.discount_curve_id]),
    [
      ['USD-IG', 'USD-OIS'],
      ['ACME-HZD', 'USD-OIS'],
    ]
  );
  assert.equal(bound.id, template.id);
  assert.deepEqual(bound.template_lineage[0].bindings, {
    'USD-SOFR': 'USD-OIS',
    'USD-IG': 'USD-IG',
    'USD-HY': 'ACME-HZD',
  });
  const stripped = structuredClone(bound);
  delete stripped.template_lineage;
  assert.throws(() => scenarios.parseScenarioSpec(stripped), /distinct scenario ID/);
  const tampered = structuredClone(bound);
  tampered.operations[0].bp = 150;
  assert.throws(() => scenarios.parseScenarioSpec(tampered), /template lineage/);
  assert.throws(() => scenarios.scenarioSpecRetarget(template, { 'USD-SOFR': ' ' }));
});

test('horizon pricing requires explicit attribution elections', () => {
  const spec = scenarios.parseScenarioSpec({ id: 'up25', operations: [UP_25] });
  const args = [DEPOSIT, OIS_MARKET, AS_OF, spec];
  for (const controls of [PARALLEL_HORIZON, JSON.stringify(PARALLEL_HORIZON)]) {
    const result = scenarios.computeHorizonReturn(...args, controls);
    // Independent 70-digit Decimal exp(-0.0025 × 181/365) - 1.
    // 1e-12 covers binary64 discount interpolation and the Money ratio.
    assert.ok(Math.abs(result.summary.total_return + 0.001238957884547443) < 1e-12);
    assert.equal(result.controls.method, 'parallel');
    assert.equal(result.controls.execution_policy, 'parallel');
    assert.equal(result.controls.full_cross_attribution, false);
    assert.equal(result.controls.residual_abs, 1);
    assert.equal(result.controls.residual_fraction, 0.001);
  }
  assert.throws(
    () => scenarios.computeHorizonReturn(...args),
    (error) => error.kind === 'invalid_type' && /controls/.test(error.message)
  );
  assert.throws(
    () => scenarios.computeHorizonReturn(...args, null),
    (error) => error.kind === 'invalid_type' && /controls/.test(error.message)
  );
  for (const field of [
    'method',
    'execution_policy',
    'full_cross_attribution',
    'residual_abs',
    'residual_fraction',
  ]) {
    const absent = { ...PARALLEL_HORIZON };
    delete absent[field];
    assert.throws(
      () => scenarios.computeHorizonReturn(...args, absent),
      (error) => error.kind === 'validation' && error.message.includes(field)
    );
    assert.throws(
      () => scenarios.computeHorizonReturn(...args, { ...absent, [field]: null }),
      (error) => error.kind === 'validation' && /controls/.test(error.message)
    );
  }
});

test('computeHorizonReturn includes the Rust summary, explanation, and bucket shares', () => {
  const result = scenarios.computeHorizonReturn(
    DEPOSIT,
    OIS_MARKET,
    AS_OF,
    HOLD_1M_UP_25,
    PARALLEL_HORIZON
  );
  assert.deepEqual(Object.keys(result).sort(), [
    'attribution',
    'attributionBuckets',
    'controls',
    'explain',
    'horizon_days',
    'initial_value',
    'scenario_report',
    'settlement_cash',
    'summary',
    'terminal_value',
  ]);
  assert.equal(result.explain, scenarios.horizonResultExplainText(result));
  assert.deepEqual(
    result.attributionBuckets,
    attribution.pnlAttributionPctOfTotalByBucket(result.attribution)
  );
  assert.equal(result.horizon_days, 31);
  assert.equal(result.summary.currency, 'USD');
  // Offline decimal DCF with monotone-convex discount interpolation,
  // 31 elapsed days and a 25 bp shift on the remaining 150 ACT/365F days.
  assert.ok(Math.abs(Number(result.initial_value.amount) - 999876.5946955216) < 1e-8);
  assert.ok(Math.abs(Number(result.terminal_value.amount) - 1002266.2667288688) < 1e-8);
  assert.ok(Math.abs(Number(result.attribution.total_pnl.amount) - 2389.67203334715) < 1e-8);
  assert.ok(Math.abs(result.summary.total_return - 0.002389966967948527) < 1e-12);
  assert.ok(Math.abs(result.summary.annualized_return - 0.02850507079527969) < 1e-12);
  assert.ok(Math.abs(result.summary.factor_contributions.carry - 0.003420348888884268) < 1e-12);
  assert.equal(Object.keys(result.summary.factor_contributions).length, 9);

  const explicit = scenarios.computeHorizonReturn(
    DEPOSIT,
    OIS_MARKET,
    AS_OF,
    HOLD_1M_UP_25,
    JSON.stringify(PARALLEL_HORIZON)
  );
  assert.ok(Math.abs(explicit.summary.total_return - 0.002389966967948527) < 1e-12);
  assert.deepEqual(explicit.summary, result.summary);
  assert.throws(
    () =>
      scenarios.computeHorizonReturn(DEPOSIT, OIS_MARKET, AS_OF, HOLD_1M_UP_25, {
        method: 'bogus',
        execution_policy: 'parallel',
        full_cross_attribution: false,
        residual_abs: 1,
        residual_fraction: 0.001,
      }),
    (error) => error.kind === 'validation' && /unknown variant `bogus`/.test(error.message)
  );
  assert.throws(
    () =>
      scenarios.computeHorizonReturn(DEPOSIT, OIS_MARKET, AS_OF, HOLD_1M_UP_25, {
        method: 'parallel',
        execution_policy: 'parallel',
        full_cross_attribution: false,
        residual_abs: 1,
        residual_fraction: 0.001,
        calendar_id: 'not-a-calendar',
      }),
    (error) => error.kind === 'not_found'
  );
  const shock = scenarios.parseScenarioSpec({
    id: 'px',
    operations: [{ kind: 'instrument_price_pct_by_type', instrument_types: ['bond'], pct: -5 }],
  });
  assert.throws(
    () => scenarios.computeHorizonReturn(DEPOSIT, OIS_MARKET, AS_OF, shock, PARALLEL_HORIZON),
    /HorizonAnalysis/
  );
});

test('detachment selectors distinguish booleans from whole basis points', () => {
  const validate = (detachment_bp) =>
    scenarios.validateScenarioSpecJson(
      JSON.stringify({
        id: 'selectors',
        operations: [{ kind: 'base_corr_bucket_pts', surface_id: 'CDX', points: 0, detachment_bp }],
      })
    );
  assert.throws(() => validate([true]));
  assert.throws(() => validate([false]));
  assert.throws(() => validate([700, true]));
  assert.equal(validate([1]).valid, true);
});

test('700 bp selects the 7 percent detachment and invalid shocks preserve the market', () => {
  const curve = {
    type: 'base_correlation',
    id: 'CDX',
    detachment_points: [0.07, 3, 7, 10],
    correlations: [0.2, 0.25, 0.45, 0.98],
  };
  const market = { ...OIS_MARKET, curves: [curve] };
  const apply = (detachment_bp, points) =>
    scenarios.applyScenario(
      {
        id: 'shock',
        operations: [{ kind: 'base_corr_bucket_pts', surface_id: 'CDX', detachment_bp, points }],
      },
      market,
      AS_OF
    );
  assert.throws(() => apply([700], 0.05), /no qualified tranche binding/);
  const binding = {
    series: 42,
    index_version: 1,
    maturity: '2029-12-20',
    market_origin: AS_OF,
    curve_id: 'CDX',
    quote_ids: [],
    copula_fingerprint: 'sha256:6f738c110539bf59e97053345fcb0c241ab4a8213c4144ea52bd9477c065014f',
  };
  market.curves.push({
    type: 'hazard',
    id: 'CDX-HZ',
    base: AS_OF,
    day_count: 'act_365f',
    recovery_rate: 0.4,
    knot_points: [[1, 0.01]],
    hazard_calibration: null,
    currency: null,
    issuer: null,
    seniority: null,
    fx_policy: null,
  });
  market.credit_indices = [
    {
      id: 'CDX-42',
      composition: { mode: 'homogeneous', num_constituents: 125, recovery_rate: 0.4 },
      index_credit_curve_id: 'CDX-HZ',
      base_correlation_curve_id: 'CDX',
      correlation_bindings: [binding],
    },
  ];
  const delivered = apply([700], 0.05).report.applied_shocks[0].shock;
  assert.deepEqual(delivered.levels, [{ detachment_pct: 7, before: 0.45, after: 0.5 }]);
  assert.deepEqual(delivered.bindings, [binding]);
  assert.equal(apply([], 0.05).report.operations_applied, 0);
  assert.deepEqual(
    apply([700], 0.05).market.curves.find((entry) => entry.id === 'CDX').correlations,
    [0.2, 0.25, 0.5, 0.98]
  );
  assert.deepEqual(
    apply([], 0.05).market.curves.find((entry) => entry.id === 'CDX').correlations,
    [0.2, 0.25, 0.45, 0.98]
  );
  assert.throws(() => apply([700, 700], 0));
  assert.throws(() => apply([10001], 0));
  assert.throws(() => apply([700, 800], 0.01));
  assert.throws(() => apply([1000], 0.1));
  assert.deepEqual(curve.correlations, [0.2, 0.25, 0.45, 0.98]);
});

test('scenario adapters retain every metadata predicate and its c2 identity', () => {
  const raw =
    '{"id":"A","operations":[{"kind":"instrument_price_pct_by_attr","attrs":{"__proto__":"credit","desk":"rates"},"pct":-5}]}';
  const attrs = { ['__proto__']: 'credit', desk: 'rates' };
  // Offline shasum -a 256 of "finstack-canon/c2", NUL, then this compact UTF-8 preimage:
  // ["finstack_quant.scenario/1",{"description":null,"id":"A","name":null,"operations":[{"attrs":{"__proto__":"credit","desk":"rates"},"kind":"instrument_price_pct_by_attr","pct":-5.0}],"priority":0,"resolution_mode":"most_specific_wins"}]
  // Composition alone fills the missing name with "A".
  const originalId = 'sha256:cb69e80b8343b6f901d586df63e2db9595c83d14aad1b0220c8c09a8568fb94e';
  const composedId = 'sha256:8da33f9fbda7502474f43116976c58fa9369e2097acf5433cd654ed8af77c5e6';
  assert.equal(scenarios.scenarioSpecSpecificationIdText(raw), originalId);
  const { market, instrument } = depositFixture();
  const selected = JSON.parse(instrument);
  selected.instrument.spec.attributes = { meta: attrs };
  const other = JSON.parse(instrument);
  other.instrument.spec.id = 'DEP-1';
  other.instrument.spec.attributes = { meta: { desk: 'rates' } };
  const inventory = [selected, other];
  for (const [spec, expectedId] of [
    [scenarios.parseScenarioSpec(raw), originalId],
    [scenarios.composeScenarios('A', [raw]), composedId],
    [scenarios.scenarioSpecRetarget(raw, {}), originalId],
  ]) {
    const predicates = spec.operations[0].attrs;
    assert.equal(Object.hasOwn(predicates, '__proto__'), true);
    assert.equal(Object.getPrototypeOf(predicates), Object.prototype);
    assert.deepEqual(predicates, attrs);
    assert.equal(scenarios.scenarioSpecSpecificationIdText(spec), expectedId);
    const result = scenarios.applyScenario(spec, market, '2025-01-15', undefined, inventory);
    assert.equal(result.specification_id, expectedId);
    assert.deepEqual(result.scenario.operations[0].attrs, attrs);
    assert.deepEqual(result.instruments[0].instrument.spec.attributes.meta, attrs);
    // Both deposits match the desk. Only DEP-0 matches the second predicate,
    // so the -5 percent shock (-0.05 decimal) must leave DEP-1 unmodified.
    assert.deepEqual(result.report.applied_shocks[0].applies_to.indices, [0]);
    assert.equal(
      result.instruments[0].instrument.spec.scenario_pricing_overrides.scenario_price_shock_decimal,
      -0.05
    );
    assert.equal(result.instruments[1].instrument.spec.scenario_pricing_overrides, undefined);
  }
});

test('scenario market and snapshot maps preserve literal __proto__ quote IDs', () => {
  const market = JSON.parse(depositFixture().market);
  market.prices = { ['__proto__']: { price: { amount: '100', currency: 'USD' } } };
  const spec = {
    id: 'SPX',
    operations: [{ kind: 'equity_price_pct', ids: ['__proto__'], pct: 10 }],
  };
  const text = scenarios.applyScenarioJson(spec, market, '2025-01-15');
  for (const result of [
    scenarios.applyScenario(spec, market, '2025-01-15'),
    JSON.parse(text),
    scenarios.parseApplicationResult(text),
  ]) {
    const prices = result.market.prices;
    assert.equal(Object.getPrototypeOf(prices), Object.prototype);
    assert.equal(Object.hasOwn(prices, '__proto__'), true);
    // A 10 percent increase on USD 100 adds USD 10.
    assert.deepEqual(prices, { ['__proto__']: { price: { amount: '110', currency: 'USD' } } });
    assert.equal(result.report.applied_shocks[0].applies_to.target.spot_id, '__proto__');
  }
  assert.deepEqual(market.prices, { ['__proto__']: { price: { amount: '100', currency: 'USD' } } });
});

test('composeScenarios rejects duplicate keys in raw JSON attrs maps', () => {
  const duplicateAttrs =
    '{"id":"dup","operations":[{"kind":"instrument_price_pct_by_attr","attrs":{"desk":"rates","desk":"credit"},"pct":-5}]}';
  assert.throws(
    () => scenarios.composeScenarios('composite', [duplicateAttrs]),
    (error) => error.kind === 'validation' && /duplicate/i.test(error.message)
  );
});

test('annual sigma shocks select native tenors and preserve unselected zeros', () => {
  const market = JSON.parse(depositFixture().market);
  market.surfaces = [
    {
      id: 'SWPN',
      expiries: [0.25, 0.5],
      secondary_values: [2, 5],
      secondary_axis: 'tenor',
      quote_type: 'normal',
      interpolation_mode: 'total_variance',
      vols_row_major: [0.2, 0.3, 0, 0.4],
    },
  ];
  const op = {
    kind: 'vol_surface_bucket_pct',
    vol_surface_id: 'SWPN',
    expiries: ['time:0.25'],
    secondary: { axis: 'tenor', values: [5] },
    pct: -100,
  };
  const result = scenarios.applyScenario({ id: 'wipe', operations: [op] }, market, '2025-01-15');
  // SCENARIOS-009 selects only row 1, column 2. The other three quotes stay unchanged.
  assert.deepEqual(result.report.warnings, []);
  assert.deepEqual(result.market.surfaces[0].vols_row_major, [0.2, 0, 0, 0.4]);
  assert.deepEqual(result.report.applied_shocks[0].shock.cells, [
    { expiry_years: 0.25, secondary_value: 5, before: 0.3, after: 0 },
  ]);
  const wrong = { ...op, pct: 0, expiries: [], secondary: { axis: 'strike', values: [] } };
  assert.throws(
    () => scenarios.applyScenario({ id: 'reject', operations: [op, wrong] }, market, '2025-01-15'),
    (error) => error.kind === 'validation' && /secondary axis/.test(error.message)
  );
  assert.deepEqual(market.surfaces[0].vols_row_major, [0.2, 0.3, 0, 0.4]);
});

test('roll calendars are explicit and exact dates remain unadjusted', () => {
  const { market } = depositFixture();
  const policy = { fixings: 'preserve', volatility: 'preserve', carry: false, hazard_rolls: [] };
  const exact = {
    id: 'absolute',
    operations: [scenarios.operationSpecTimeRollForward('2025-07-05', false, 'exact_date', policy)],
  };
  const following = {
    id: 'holiday',
    operations: [scenarios.operationSpecTimeRollForward('1D', false, 'following', policy)],
  };
  // July 4, 2025 was a Friday NYSE holiday. An exact Saturday is never adjusted.
  assert.throws(() => scenarios.applyScenario(following, market, '2025-07-03'), /calendar/);
  const options = { calendar_id: 'nyse' };
  const adjusted = scenarios.applyScenario(
    following,
    market,
    '2025-07-03',
    undefined,
    undefined,
    undefined,
    options
  );
  assert.equal(adjusted.report.time_roll.new_date, '2025-07-07');
  assert.equal(adjusted.report.time_roll.days, 4);
  assert.equal(adjusted.report.time_roll.calendar_id, 'nyse');
  assert.equal(adjusted.report.time_roll.coverage.status, 'skipped');
  assert.deepEqual(adjusted.report.time_roll.hazard_replays, []);
  const absolute = scenarios.applyScenario(
    exact,
    market,
    '2025-07-03',
    undefined,
    undefined,
    undefined,
    options
  );
  assert.equal(absolute.report.time_roll.new_date, '2025-07-05');
  assert.equal(absolute.report.time_roll.days, 2);
  assert.equal(absolute.report.time_roll.calendar_id, undefined);
  assert.throws(() => scenarios.applyScenario(exact, market, '2025-07-07'), /backward/);
});

test('an equity quote shock reaches the share position', () => {
  const equity = valuations.instruments.Equity.example();
  const market = new core.MarketContext();
  try {
    market.insertEquityQuote('AAPL-SPOT', 100, 'USD');
    const scenario = {
      id: 'selloff',
      operations: [{ kind: 'equity_price_pct', ids: ['AAPL-SPOT'], pct: -20 }],
    };
    const asOf = '2025-01-15';
    const result = scenarios.applyScenario(scenario, market.toJson(), asOf);
    assert.deepEqual(result.market.prices['AAPL-SPOT'], {
      equity_quote: { value: 80, currency: 'USD' },
    });

    // The example holds 100 AAPL shares at USD 100 before the selloff and USD 80 after.
    const { priceInstrument } = valuations.instruments;
    assert.deepEqual(priceInstrument(equity.toJson(), market.toJson(), asOf).value, {
      amount: '10000',
      currency: 'USD',
    });
    assert.deepEqual(priceInstrument(equity.toJson(), JSON.stringify(result.market), asOf).value, {
      amount: '8000',
      currency: 'USD',
    });
  } finally {
    equity.free();
    market.free();
  }
});

test('selected GFC equity requires both quotes and records their bindings', () => {
  // SCENARIOS-016 GFC: USD 100 less 50%, USD 80 less 55%.
  // All four integral levels are exactly representable.
  const spec = scenarios.scenarioSpecRetarget(
    scenarios.buildTemplateComponent('gfc_2008', 'gfc_2008_equity'),
    { SPX: 'SPX-SPOT', RTY: 'RTY-SPOT' }
  );
  const market = new core.MarketContext();
  try {
    market.insertEquityQuote('SPX-SPOT', 100, 'USD');
    assert.throws(
      () => scenarios.applyScenario(spec, market.toJson(), '2025-01-15'),
      (error) => error.kind === 'not_found' && error.message.includes('RTY-SPOT')
    );
    assert.deepEqual(market.getPrice('SPX-SPOT'), {
      equity_quote: { value: 100, currency: 'USD' },
    });
    market.insertEquityQuote('RTY-SPOT', 80, 'USD');
    const result = scenarios.applyScenario(
      spec,
      market.toJson(),
      '2025-01-15',
      undefined,
      undefined,
      undefined,
      { replay_build_id: 'stress-2027-01' }
    );
    const replay = scenarios.applicationResultReplay(result, 'stress-2027-01');
    assert.deepEqual(replay.report.template_lineage[0].components, ['gfc_2008_equity']);
    assert.deepEqual(replay.market.prices['SPX-SPOT'], {
      equity_quote: { value: 50, currency: 'USD' },
    });
    assert.deepEqual(replay.market.prices['RTY-SPOT'], {
      equity_quote: { value: 36, currency: 'USD' },
    });
    assert.deepEqual(result.market.prices['SPX-SPOT'], {
      equity_quote: { value: 50, currency: 'USD' },
    });
    assert.deepEqual(result.market.prices['RTY-SPOT'], {
      equity_quote: { value: 36, currency: 'USD' },
    });
    assert.equal(result.report.scenario_id, 'gfc_2008_equity');
    const source = result.report.template_lineage[0];
    assert.deepEqual(source.components, ['gfc_2008_equity']);
    assert.deepEqual(source.bindings, { SPX: 'SPX-SPOT', RTY: 'RTY-SPOT' });
  } finally {
    market.free();
  }
});

test('Exact selectors resolve on the original factor clock without year aliases', () => {
  const operation = {
    kind: 'curve_node_bp',
    curve_kind: 'discount',
    curve_id: 'USD-OIS',
    nodes: [
      ['time:0.5', 50],
      ['2025-01-15+2Y', 25],
    ],
    match_mode: 'exact',
  };
  // 181 days on ACT/365F. Even an identity must target a real pillar.
  const missing = { id: 'missing', operations: [{ ...operation, nodes: [['6M', 0]] }] };
  assert.throws(() => scenarios.applyScenario(missing, OIS_MARKET, AS_OF), /6M/);
  const result = scenarios.applyScenario(
    { id: 'mixed', operations: [operation] },
    OIS_MARKET,
    AS_OF
  );
  const market = core.MarketContext.fromJson(result.market);
  const curve = market.getDiscount('USD-OIS');
  assert.deepEqual(Array.from(curve.bucketTimes), [0, 0.5, 1, 2]);
  // Fifty-digit Decimal D exp(-t s) for decimal rates. The tolerance covers
  // binary64 interpolation and exponential rounding.
  assert.ok(Math.abs(curve.df(0.5) - 0.9775530599495109) < 1e-14);
  assert.ok(Math.abs(curve.df(1) - 0.96) < 1e-14);
  assert.ok(Math.abs(curve.df(2) - Number('0.9154114808572677')) < 1e-14);
  curve.free();
  market.free();
});

test('CPI exact nodes change annual growth and preserve the source anchor', () => {
  const market = {
    ...OIS_MARKET,
    curves: [
      {
        type: 'inflation',
        id: 'US-CPI',
        base_date: AS_OF,
        series: {
          series_id: 'US-CPI-U',
          reference_base: 'fixture=100',
          seasonally_adjusted: false,
          currency: 'USD',
          selection: 'first',
        },
        day_count: 'act_365f',
        interp_style: 'log_linear',
        extrapolation: 'flat',
        knot_points: [
          [0, 100],
          [1, 102],
          [2, 104.04],
        ],
      },
    ],
  };
  const op = {
    kind: 'curve_node_bp',
    curve_kind: 'inflation',
    curve_id: 'US-CPI',
    match_mode: 'exact',
  };
  const anchor = { id: 'anchor', operations: [{ ...op, nodes: [['time:0', 0]] }] };
  assert.throws(() => scenarios.applyScenario(anchor, market, AS_OF), /time:0/);
  const result = scenarios.applyScenario(
    { id: 'growth', operations: [{ ...op, nodes: [['2027-01-15', 100]] }] },
    market,
    AS_OF
  );
  // Two years at 3% on a base of 100, with a few ulps for annualization.
  const cpi = result.market.curves[0];
  assert.equal(cpi.series.series_id, 'US-CPI-U');
  assert.deepEqual(cpi.knot_points.slice(0, 2), [
    [0, 100],
    [1, 102],
  ]);
  assert.ok(Math.abs(cpi.knot_points[2][1] - 106.09) < 1e-13);
});

test('Level actions retain signed commodity and zero volatility-index parameters', () => {
  const source = {
    type: 'price',
    base: AS_OF,
    day_count: 'act_365f',
    interp_style: 'linear',
    extrapolation: 'flat',
  };
  const market = {
    ...OIS_MARKET,
    curves: [
      {
        ...source,
        level_kind: 'price',
        id: 'WTI',
        knot_points: [
          [0, -10],
          [1, 17],
        ],
      },
      {
        ...source,
        level_kind: 'vol_index',
        id: 'VIX',
        knot_points: [
          [0, 15],
          [1, 20],
        ],
      },
    ],
  };
  const result = scenarios.applyScenario(
    {
      id: 'levels',
      operations: [
        {
          kind: 'commodity_curve_node_pct',
          curve_id: 'WTI',
          nodes: [
            ['time:0', -150],
            ['2026-01-15', -100],
          ],
          match_mode: 'exact',
        },
        {
          kind: 'vol_index_node_pts',
          curve_id: 'VIX',
          nodes: [['2025-01-15', -15]],
          match_mode: 'interpolate',
        },
      ],
    },
    market,
    AS_OF
  );
  // SCENARIOS-008 controls, including flat delivery of a single shape point.
  const wti = result.market.curves.find((c) => c.id === 'WTI');
  const vix = result.market.curves.find((c) => c.id === 'VIX');
  assert.deepEqual(wti.knot_points, [
    [0, 5],
    [1, 0],
  ]);
  assert.deepEqual(vix.knot_points, [
    [0, 0],
    [1, 5],
  ]);
  assert.deepEqual(result.report.actions[0].curve.before.knot_points, [
    [0, -10],
    [1, 17],
  ]);
  assert.deepEqual(result.report.actions[1].curve.after.knot_points, [
    [0, 0],
    [1, 5],
  ]);
});

test('asset correlation reaches the selected stochastic default copula only', () => {
  const example = valuations.instruments.StructuredCredit.example();
  const spec = example.toDict();
  example.free();
  const envelope = (deal) => ({
    schema: 'finstack_quant.instrument/1',
    instrument: { type: 'structured_credit', spec: deal },
  });
  const scenario = {
    id: 'copula',
    operations: [
      { kind: 'asset_correlation_pts', instrument_ids: ['CLO-EXAMPLE'], delta_pts: 0.05 },
    ],
  };
  const active = envelope({
    ...spec,
    stochastic_default_spec: {
      model: 'copula',
      copula_spec: { type: 'gaussian' },
      base_cdr: 0.02,
      correlation: 0.2,
    },
    instrument_pricing_overrides: {
      model_config: { structured_credit_pool_granularity: 'per_name' },
    },
  });
  const result = scenarios.applyScenario(scenario, OIS_MARKET, AS_OF, undefined, [active]);
  assert.equal(result.instruments[0].instrument.spec.stochastic_default_spec.correlation, 0.25);
  assert.deepEqual(result.report.applied_shocks[0].applies_to.overrides, [
    {
      root_index: 0,
      root_id: 'CLO-EXAMPLE',
      leg_path: [],
      parameter: 'default_copula',
      before: 0.2,
      after: 0.25,
    },
  ]);
  assert.throws(
    () => scenarios.applyScenario(scenario, OIS_MARKET, AS_OF, undefined, [envelope(spec)]),
    /asset correlation shock/
  );
});

test('collateral assumptions distinguish changed and repeated models', () => {
  const example = valuations.instruments.StructuredCredit.example();
  const spec = example.toDict();
  example.free();
  const instrument = {
    schema: 'finstack_quant.instrument/1',
    instrument: {
      type: 'structured_credit',
      spec: { ...spec, default_spec: { curve: 'constant', cdr: 0.025 } },
    },
  };
  const operation = {
    kind: 'structured_credit_assumptions',
    default_spec: { curve: 'constant', cdr: 0.05 },
  };
  const scenario = { id: 'credit', operations: [operation, operation] };
  const applied = scenarios.applyScenario(scenario, OIS_MARKET, AS_OF, undefined, [instrument]);
  assert.equal(applied.report.operations_applied, 1);
  const [first, repeated] = applied.report.applied_shocks;
  const [change] = first.shock.changes;
  assert.equal(change.root_id, 'CLO-EXAMPLE');
  assert.deepEqual(change.before.default, { curve: 'constant', cdr: 0.025 });
  assert.deepEqual(change.after.default, { curve: 'constant', cdr: 0.05 });
  assert.deepEqual(repeated.applies_to.indices, []);
  assert.deepEqual(repeated.shock.changes[0].before.default, { curve: 'constant', cdr: 0.05 });
  assert.throws(
    () => scenarios.applyScenario(scenario, OIS_MARKET, AS_OF, undefined, []),
    /structured-credit deal or note/
  );
});
