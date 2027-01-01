import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { attribution, core, scenarios, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

// Every attribution method in its AttributionMethod wire form.
function horizonMethods() {
  return [
    ['parallel', 'parallel'],
    ['waterfall', { waterfall: attribution.defaultWaterfallOrder() }],
    ['metrics_based', 'metrics_based'],
    ['taylor', { taylor: {} }],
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
    () => scenarios.computeHorizonReturn(instrument, duplicate, asOf, spec),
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
  for (const mode of ['calendar_days', 'business_days']) {
    const spec = JSON.stringify(
      scenarios.parseScenarioSpec({
        id: `date-range-${mode}`,
        operations: [
          { kind: 'time_roll_forward', period: '1D', apply_shocks: false, roll_mode: mode },
        ],
      })
    );
    assert.throws(() => scenarios.applyScenario(spec, market, '9999-12-31'), isDateRangeError);
    assert.throws(
      () => scenarios.computeHorizonReturn(instrument, market, '9999-12-31', spec),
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
        },
      ],
    })
  );
  const result = scenarios.computeHorizonReturn(instrument, market, '2025-01-15', spec);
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
  const live = scenarios.computeHorizonReturn(instrument, market, '2025-01-15', spec);
  assert.equal(live.horizon_days, null);
  assert.equal(live.summary.total_return, 0);
  assert.equal(live.summary.annualized_return, null);
  const matured = scenarios.computeHorizonReturn(instrument, market, '2025-08-15', spec);
  assert.equal(Number(matured.initial_value.amount), 0);
  assert.equal(matured.summary.total_return, null);
  assert.equal(matured.summary.annualized_return, null);
  assert.ok(Object.values(matured.summary.factor_contributions).every((value) => value === null));
});

for (const [name, method] of horizonMethods()) {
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
      const result = scenarios.computeHorizonReturn(input, market, '2025-01-15', spec, method);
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
    for (const [name, method] of horizonMethods()) {
      const result = scenarios.computeHorizonReturn(instrument, market, origin, spec, method);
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
    { kind: 'time_roll_forward', period: '1M', apply_shocks: true, roll_mode: 'calendar_days' },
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
    () => scenarios.computeHorizonReturn(DEPOSIT.instrument, OIS_MARKET, AS_OF, spec),
    /invalid instrument envelope JSON/
  );
});

test('composeScenarios validates every input spec in Rust', () => {
  const valid = scenarios.parseScenarioSpec({ id: 'a', operations: [UP_25] });
  assert.throws(
    () => scenarios.composeScenarios([valid, { id: '', operations: [] }]),
    (error) =>
      error.kind === 'validation' && /specs\[1\].*Scenario ID cannot be empty/.test(error.message)
  );
  assert.throws(
    () =>
      scenarios.composeScenarios([
        valid,
        { id: 'roll', operations: [{ kind: 'time_roll_forward', period: 'bogus' }] },
      ]),
    /specs\[1\].*(?:Invalid period|bogus)/i
  );
  assert.equal(scenarios.composeScenarios([valid, { ...valid, id: 'b' }]).id, 'a+b');
});

test('composeScenarios reads scenario JSON directly and preserves composition order', () => {
  const late = '{"id":"late","priority":1,"operations":[]}';
  const first = { id: 'first', operations: [] };
  const second = '{"id":"second","operations":[]}';
  assert.equal(scenarios.composeScenarios([late, first, second]).id, 'first+second+late');
  assert.throws(
    () => scenarios.composeScenarios([first, '{"id":"first","id":"second","operations":[]}']),
    (error) =>
      error.kind === 'validation' &&
      /specs\[1\].*duplicate JSON object key "id"/.test(error.message)
  );
  assert.throws(
    () => scenarios.composeScenarios([first, '{"id":"bad","operations":[}']),
    (error) => error.kind === 'validation' && /specs\[1\]/.test(error.message)
  );
  assert.throws(
    () => scenarios.composeScenarios([first, '{"id":"","operations":[]}']),
    /specs\[1\].*Scenario ID cannot be empty/
  );
});

test('built-in templates round-trip through build, component and validate', () => {
  const templates = scenarios.listBuiltinTemplateMetadata();
  assert.deepEqual(
    templates.map(({ id }) => id),
    ['gfc_2008', 'covid_2020', 'rate_shock_2022', 'svb_2023', 'ltcm_1998']
  );
  for (const { id, components } of templates) {
    assert.equal(components.length, 5);
    const spec = scenarios.buildFromTemplate(id);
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
  assert.throws(() => scenarios.scenarioSpecRetarget(template, { 'USD-SOFR': ' ' }));
});

test('computeHorizonReturn includes the Rust summary, explanation, and bucket shares', () => {
  const result = scenarios.computeHorizonReturn(DEPOSIT, OIS_MARKET, AS_OF, HOLD_1M_UP_25);
  assert.deepEqual(Object.keys(result).sort(), [
    'attribution',
    'attributionBuckets',
    'explain',
    'horizon_days',
    'initial_value',
    'scenario_report',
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
    'parallel'
  );
  assert.deepEqual(explicit.summary, result.summary);
  assert.throws(
    () => scenarios.computeHorizonReturn(DEPOSIT, OIS_MARKET, AS_OF, HOLD_1M_UP_25, 'bogus'),
    (error) => error.kind === 'validation' && /unknown variant `bogus`/.test(error.message)
  );
  assert.throws(
    () =>
      scenarios.computeHorizonReturn(
        DEPOSIT,
        OIS_MARKET,
        AS_OF,
        HOLD_1M_UP_25,
        undefined,
        undefined,
        'not-a-calendar'
      ),
    (error) => error.kind === 'not_found'
  );
  const shock = scenarios.parseScenarioSpec({
    id: 'px',
    operations: [{ kind: 'instrument_price_pct_by_type', instrument_types: ['bond'], pct: -5 }],
  });
  assert.throws(
    () => scenarios.computeHorizonReturn(DEPOSIT, OIS_MARKET, AS_OF, shock),
    /HorizonAnalysis/
  );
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
  assert.deepEqual(apply([700], 0.05).market.curves[0].correlations, [0.2, 0.25, 0.5, 0.98]);
  assert.deepEqual(apply([], 0.05).market.curves[0].correlations, [0.2, 0.25, 0.45, 0.98]);
  assert.throws(() => apply([700, 700], 0));
  assert.throws(() => apply([10001], 0));
  assert.throws(() => apply([700, 800], 0.01));
  assert.throws(() => apply([1000], 0.1));
  assert.deepEqual(curve.correlations, [0.2, 0.25, 0.45, 0.98]);
});

test('composeScenarios rejects duplicate keys in raw JSON attrs maps', () => {
  const duplicateAttrs =
    '{"id":"dup","operations":[{"kind":"instrument_price_pct_by_attr","attrs":{"desk":"rates","desk":"credit"},"pct":-5}]}';
  assert.throws(
    () => scenarios.composeScenarios([duplicateAttrs]),
    (error) => error.kind === 'validation' && /duplicate/i.test(error.message)
  );
});
