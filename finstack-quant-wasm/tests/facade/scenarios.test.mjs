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
  for (const mode of ['approximate', 'calendar_days', 'business_days']) {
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
  const initial = Number(result.initial_value.amount);
  const totalPnl = Number(result.attribution.total_pnl.amount);
  assert.equal(result.initial_value.currency, 'USD');
  assert.equal(result.horizon_days, 31);
  assert.equal(typeof result.summary.total_return, 'number');
  assert.ok(Math.abs(result.summary.total_return - totalPnl / initial) < 1e-12);
  assert.ok(
    Math.abs(
      result.summary.annualized_return - ((1 + result.summary.total_return) ** (365 / 31) - 1)
    ) < 1e-12
  );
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
  assert.ok(
    Math.abs(
      result.summary.factor_contributions.carry - Number(result.attribution.carry.amount) / initial
    ) < 1e-12
  );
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
    const bond = valuations.instruments.Bond.fixed(
      'HORIZON-BOND',
      new core.Money(100, new core.Currency('USD')),
      new core.Rate(0.05),
      '2024-01-01',
      '2034-01-01',
      'none',
      'USD-OIS'
    );
    const spec = JSON.stringify(
      scenarios.parseScenarioSpec({
        id: 'rates-up',
        operations: [
          { kind: 'curve_parallel_bp', curve_kind: 'discount', curve_id: 'USD-OIS', bp: 25 },
        ],
      })
    );
    for (const input of [instrument, bond.toJson()]) {
      const result = scenarios.computeHorizonReturn(input, market, '2025-01-15', spec, method);
      assert.ok(Number(result.initial_value.amount) > 0);
      assert.ok(Number(result.terminal_value.amount) > 0);
      assert.equal(result.initial_value.currency, 'USD');
      assert.ok(Number.isFinite(result.summary.total_return));
      assert.equal(result.summary.annualized_return, null);
      assert.ok(Object.values(result.summary.factor_contributions).every(Number.isFinite));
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
    knot_points: [0, 1, 2].map((t) => [t, Math.exp(-0.03 * t)]),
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
  for (const [issueDate, afterRelease] of [
    [origin, false],
    ['2025-01-03', false],
    [origin, true],
    ['2025-01-06', false],
    ['2025-01-06', true],
  ]) {
    const snapshot = structuredClone(state);
    if (afterRelease) {
      snapshot.published_fixings = { 'USD-SOFR-3M': origin };
      snapshot.series.push({
        id: 'FIXING:USD-SOFR-3M',
        currency: 'USD',
        observations: [[origin, 0.075]],
        interpolation: 'step',
        extrapolation: 'error',
      });
    }
    const market = JSON.stringify(snapshot);
    const bond = valuations.instruments.Bond.floating({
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
    });
    const original = bond.toJson();
    const envelope = JSON.parse(original);
    envelope.instrument.spec.cashflow_spec.floating.rate_spec.reset_lag_days = 0;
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
    const fixing = rolledSeries?.observations.find(([date]) => date === issueDate);
    assert.equal(Boolean(fixing), issueDate < rolled.report.time_roll.new_date || afterRelease);
    if (afterRelease && issueDate === origin) {
      assert.equal(fixing[1], 0.075);
    } else if (fixing) {
      assert.ok(fixing[1] > 0.029 && fixing[1] < 0.031, 'crossed reset uses the 3% forward');
    }
    const closing = valuations.instruments.priceInstrument(
      JSON.stringify(rolled.instruments[0]),
      JSON.stringify(rolled.market),
      rolled.report.time_roll.new_date
    ).value;
    for (const [name, method] of horizonMethods()) {
      const result = scenarios.computeHorizonReturn(instrument, market, origin, spec, method);
      assert.ok(Number.isFinite(Number(result.initial_value.amount)));
      assert.ok(Number.isFinite(Number(result.terminal_value.amount)));
      assert.deepEqual(result.initial_value, opening, `${issueDate} ${name} opening`);
      assert.deepEqual(result.terminal_value, closing, `${issueDate} ${name} closing`);
      assert.equal(result.horizon_days, 4);
      assert.ok(Number.isFinite(result.summary.total_return));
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
  const bond = valuations.instruments.Bond.fixed(
    'BOND',
    new core.Money(100, new core.Currency('USD')),
    new core.Rate(0.05),
    '2024-01-01',
    '2034-01-01',
    'none',
    'USD-OIS'
  );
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
  assert.ok(Math.abs(100 * (1 + shock) - 16) < 1e-12);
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
  assert.ok(Math.abs(100 * (1 + nextShock) - 8) < 1e-12);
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
  assert.equal(fallback.report.meta.rounding.mode, undefined);
  const floor = scenarios.applyScenario(
    spec,
    OIS_MARKET,
    AS_OF,
    undefined,
    undefined,
    withRounding('floor')
  );
  assert.equal(floor.report.meta.rounding.mode, 'floor');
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
  assert.equal(withModel.report.meta.rounding.mode, 'midpoint_away_from_zero');
  assert.throws(
    () => scenarios.applyScenario(spec, OIS_MARKET, AS_OF, undefined, undefined, '{not json'),
    (error) => error.kind === 'validation'
  );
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
      error.kind === 'validation' &&
      /Cannot compose scenario ''.*Scenario ID cannot be empty/.test(error.message)
  );
  assert.throws(
    () =>
      scenarios.composeScenarios([
        valid,
        { id: 'roll', operations: [{ kind: 'time_roll_forward', period: 'bogus' }] },
      ]),
    /Cannot compose scenario 'roll'/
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
    (error) => error.kind === 'validation' && /specs\[1\].*duplicate field `id`/.test(error.message)
  );
  assert.throws(
    () => scenarios.composeScenarios([first, '{"id":"bad","operations":[}']),
    (error) => error.kind === 'validation' && /specs\[1\]/.test(error.message)
  );
  assert.throws(
    () => scenarios.composeScenarios([first, '{"id":"","operations":[]}']),
    /Cannot compose scenario ''.*Scenario ID cannot be empty/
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
  assert.throws(() => scenarios.buildFromTemplate('no-such-template'));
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
  // Python: compute_horizon_return(...).total_return / annualized_return /
  // factor_contribution("carry") on the same inputs.
  assert.ok(Math.abs(result.summary.total_return - 0.0023899669679482228) < 1e-12);
  assert.ok(Math.abs(result.summary.annualized_return - 0.028505070795274978) < 1e-12);
  assert.ok(Math.abs(result.summary.factor_contributions.carry - 0.0034203488888837974) < 1e-12);
  assert.equal(Object.keys(result.summary.factor_contributions).length, 9);
  const ratio = Number(result.attribution.total_pnl.amount) / Number(result.initial_value.amount);
  assert.ok(Math.abs(result.summary.total_return - ratio) < 1e-12);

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
