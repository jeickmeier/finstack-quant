/** Composite-instrument facade runtime contract tests. */

import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const PKG_DIR = join(__dirname, '..', '..', 'pkg');
const WASM_BG = join(PKG_DIR, 'finstack_quant_wasm_bg.wasm');

if (!existsSync(WASM_BG)) {
  throw new Error(
    `finstack-quant-wasm web build not found at ${WASM_BG}. Generate it with: npm run build`
  );
}

const facade = await import('../../index.js');
await facade.default({ module_or_path: readFileSync(WASM_BG) });

const market = {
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
};

const equity = (id, price) => ({
  type: 'equity',
  spec: {
    id,
    ticker: id,
    currency: 'USD',
    quantity: 1,
    quoted_spot: price,
    spot_id: null,
    div_yield_id: null,
    discrete_dividends: [],
    discount_curve_id: 'USD',
    attributes: {},
  },
});

const spec = {
  id: 'A-B',
  reporting_currency: 'USD',
  capital: { amount: '100', currency: 'USD' },
  legs: [
    { instrument_id: 'A', instrument: equity('A', 100), score: 1 },
    { instrument_id: 'B', instrument: equity('B', 90), score: -1 },
  ],
  weighting_method: { kind: 'fixed_quantity' },
  rebalance_rule: { kind: 'manual' },
  attributes: {},
};

test('composite valuation preserves signed share deltas and their bases through JSON', () => {
  const state = {
    ...market,
    prices: {
      'A-SPOT': { price: { amount: '100', currency: 'EUR' } },
      'B-SPOT': { price: { amount: '90', currency: 'USD' } },
    },
    fx: {
      config: { pivot_currency: null },
      quotes: [['EUR', 'USD', 1.2]],
      provider_quotes: [],
      provider_pinned_quotes: [],
      pinned_quotes: [],
    },
  };
  const euro = equity('A', 100);
  euro.spec.currency = 'EUR';
  euro.spec.discount_curve_id = 'EUR';
  euro.spec.quoted_spot = null;
  euro.spec.spot_id = 'A-SPOT';
  const usdEq = equity('B', 90);
  usdEq.spec.quoted_spot = null;
  usdEq.spec.spot_id = 'B-SPOT';
  const basket = {
    ...spec,
    id: '2A-B',
    legs: [
      { instrument_id: 'A', instrument: euro, score: 2 },
      { instrument_id: 'B', instrument: usdEq, score: -1 },
    ],
  };
  const { instrument } = facade.valuations.composite.initialize(basket, state, '2025-01-01');
  const priced = facade.valuations.instruments.priceInstrument(
    instrument,
    state,
    '2025-01-02',
    'default',
    ['delta']
  );
  assert.equal(Number(priced.value.amount), 150);
  const shareBasis = { aggregation: 'factor_quantity', shock: 'none' };
  const persisted = JSON.parse(facade.valuations.valuationResultToJson(priced));
  for (const result of [priced, persisted]) {
    assert.deepEqual(result.measures, { 'delta::A-SPOT': 2, 'delta::B-SPOT': -1 });
    assert.deepEqual(result.details.data.metric_bases, {
      'delta::A-SPOT': shareBasis,
      'delta::B-SPOT': shareBasis,
    });
  }
  delete persisted.details.data.metric_bases;
  assert.throws(() => facade.valuations.valuationResultToJson(persisted), /metric_bases/);
});

test('composite facade initializes, decomposes, and reports flat history', () => {
  const initialized = facade.valuations.composite.initialize(spec, market, '2025-01-01');
  assert.equal(initialized.instrument.instrument.type, 'composite');
  assert.deepEqual(
    initialized.trades.map((trade) => [trade.instrument_id, trade.quantity_delta]),
    [
      ['A', 1],
      ['B', -1],
    ]
  );

  const exposures = facade.valuations.composite.primitiveExposures(
    initialized.instrument,
    market,
    '2025-01-02'
  );
  assert.deepEqual(
    exposures.aggregates.map((item) => [item.instrument_id, item.net_quantity]),
    [
      ['A', 1],
      ['B', -1],
    ]
  );

  const observations = ['2025-01-01', '2025-01-02', '2025-01-03'].map((date, idx) => ({
    date,
    state: market,
    ...(idx > 0 ? { settled_cashflows: { A: [], B: [] } } : {}),
  }));
  const history = facade.valuations.composite.historyFromSpec(spec, observations);
  assert.deepEqual(
    history.map((row) => row.return_index),
    [100, 100, 100]
  );
  assert.deepEqual(
    history.map((row) => Number(row.pnl.amount)),
    [0, 0, 0]
  );
});

test('composite exposes canonical instrument dependencies and model for both envelope forms', () => {
  const api = facade.valuations.composite;
  const { instrument } = api.initialize(spec, market, '2025-01-01');

  for (const input of [instrument, JSON.stringify(instrument)]) {
    assert.deepEqual(api.marketDependencies(input).curves.discount_curves, ['USD']);
    assert.equal(api.defaultModel(input), 'discounting');
  }

  const equityEnvelope = { ...instrument, instrument: equity('EQUITY', 100) };
  for (const read of [api.marketDependencies, api.defaultModel]) {
    assert.throws(
      () => read(equityEnvelope),
      (error) =>
        error.kind === 'validation' && /expected instrument type `composite`/.test(error.message)
    );
  }
});

test('composite metric requests reject obsolete wire spellings', () => {
  const initialized = facade.valuations.composite.initialize(spec, market, '2025-01-01');
  assert.throws(
    () =>
      facade.valuations.composite.primitiveExposures(initialized.instrument, market, '2025-01-01', [
        'pv01::USD_x2dOIS',
      ]),
    /noncanonical/
  );
});

test('composite errors preserve typed classification', () => {
  const initialized = facade.valuations.composite.initialize(spec, market, '2025-01-01');
  const wrongType = structuredClone(initialized.instrument);
  wrongType.instrument = equity('not found', 100);
  assert.throws(
    () => facade.valuations.composite.rebalance(wrongType, market, '2025-01-01'),
    (error) => {
      assert.equal(error.name, 'FinstackError');
      assert.equal(error.kind, 'validation');
      assert.match(error.message, /expected instrument type `composite`, got `equity`/);
      return true;
    }
  );
  assert.throws(
    () => facade.valuations.composite.rebalance('{', market, '2025-01-01'),
    (error) => {
      assert.equal(error.name, 'FinstackError');
      assert.equal(error.kind, 'validation');
      return true;
    }
  );
});

test('composite optional history, previous state, and warmup accept null like Python None', () => {
  const composite = facade.valuations.composite;
  const initialized = composite.initialize(spec, market, '2025-01-01', null);
  assert.equal(initialized.instrument.instrument.type, 'composite');
  const rebalanced = composite.rebalance(initialized.instrument, market, '2025-01-02', null);
  assert.equal(rebalanced.instrument.instrument.type, 'composite');
  assert.deepEqual(
    composite.executionTrades(initialized.instrument, null),
    composite.executionTrades(initialized.instrument)
  );
  const observations = ['2025-01-01', '2025-01-02'].map((date, idx) => ({
    date,
    state: market,
    ...(idx > 0 ? { settled_cashflows: { A: [], B: [] } } : {}),
  }));
  assert.equal(composite.historyFromSpec(spec, observations, null).length, 2);
});

test('portfolio.primitiveExposures nets composite legs against direct positions', () => {
  const initialized = facade.valuations.composite.initialize(spec, market, '2025-01-01');
  const book = facade.portfolio.Portfolio.fromSpec({
    id: 'PRIMITIVE',
    as_of: '2025-01-01',
    base_currency: 'USD',
    entities: { FUND: { id: 'FUND' } },
    positions: [
      {
        position_id: 'P-COMPOSITE',
        entity_id: 'FUND',
        instrument_id: 'A-B',
        instrument_spec: initialized.instrument.instrument,
        quantity: 2,
        unit: 'units',
      },
      {
        position_id: 'P-DIRECT',
        entity_id: 'FUND',
        instrument_id: 'A',
        instrument_spec: equity('A', 100),
        quantity: -2,
        unit: 'units',
      },
    ],
  });
  const ctx = facade.core.MarketContext.fromJson(market);
  try {
    const report = facade.portfolio.primitiveExposures(book, ctx, []);
    assert.equal(report.base_currency, 'USD');
    assert.equal(report.paths.length, 3);
    const byId = Object.fromEntries(report.aggregates.map((row) => [row.instrument_id, row]));
    assert.deepEqual(Object.keys(byId), ['A', 'B']);
    assert.equal(byId.A.net_quantity, 0);
    assert.equal(byId.A.gross_quantity, 4);
    assert.equal(Number(byId.A.gross_value.amount), 400);
    assert.equal(byId.B.net_quantity, -2);
    const cfg = new facade.core.FinstackConfig();
    try {
      const withCfg = facade.portfolio.primitiveExposures(book, ctx, [], cfg);
      assert.deepEqual(withCfg, report);
      assert.equal(cfg.getOutputScale('USD'), 2);
    } finally {
      cfg.free();
    }
    assert.deepEqual(facade.portfolio.primitiveExposures(book, ctx, [], null), report);
    assert.deepEqual(facade.portfolio.primitiveExposures(book, ctx, [], undefined), report);
    assert.throws(
      () => facade.portfolio.primitiveExposures(book, ctx, [], {}),
      (error) => error instanceof TypeError && error.kind === 'invalid_type'
    );
    const freedCfg = new facade.core.FinstackConfig();
    freedCfg.free();
    assert.throws(
      () => facade.portfolio.primitiveExposures(book, ctx, [], freedCfg),
      (error) => error instanceof TypeError && error.kind === 'invalid_type'
    );
    assert.throws(
      () => facade.portfolio.primitiveExposures(book, ctx, ['ytm']),
      (error) => error.name === 'FinstackError' && /non-additive/.test(error.message)
    );
  } finally {
    ctx.free();
    book.free();
  }
});

test('open-ended and partial-period calendar rules validate and rebalance on cadence', () => {
  const composite = facade.valuations.composite;
  const calendarRule = (end) => ({
    kind: 'calendar',
    start: '2024-01-02',
    ...(end === undefined ? {} : { end }),
    frequency: { count: 1, unit: 'months' },
    calendar_id: 'weekends_only',
    business_day_convention: 'following',
  });
  for (const end of [undefined, null, '2024-01-02', '2024-12-15']) {
    const ruled = { ...spec, rebalance_rule: calendarRule(end) };
    assert.equal(
      composite.initialize(ruled, market, '2024-01-02').instrument.instrument.type,
      'composite'
    );
  }
  const openEnded = {
    ...spec,
    weighting_method: {
      kind: 'notional_weighted',
      gross_notional: { amount: '100', currency: 'USD' },
    },
    rebalance_rule: calendarRule(undefined),
  };
  const observations = ['2024-01-02', '2024-01-20', '2024-02-02', '2024-02-15'].map(
    (date, idx) => ({
      date,
      state: market,
      ...(idx > 0 ? { settled_cashflows: { A: [], B: [] } } : {}),
    })
  );
  const rows = composite.historyFromSpec(openEnded, observations);
  assert.deepEqual(
    rows.filter((row) => row.next_state_effective_date !== null).map((row) => row.date),
    ['2024-02-02']
  );
});

test('composite exposures and history price cs01 like priceInstrument', () => {
  const { calibration, valuations } = facade;
  const base = '2024-06-20';
  const envelope = JSON.parse(
    readFileSync(
      join(
        __dirname,
        '..',
        '..',
        '..',
        'finstack-quant',
        'calibration',
        'examples',
        'market_bootstrap',
        '03_single_name_hazard.json'
      ),
      'utf8'
    )
  );
  delete envelope.$schema;
  for (const step of envelope.plan.steps) {
    step.base_date = base;
    if (step.kind === 'hazard') {
      Object.assign(step, { id: 'CORP-HAZARD', curve_id: 'CORP-HAZARD', entity: 'CORP' });
    }
  }
  for (const quote of envelope.market_data) {
    if (quote.kind === 'cds_quote') quote.entity = 'CORP';
  }
  const hazardMarket = calibration.calibrate(envelope).result.final_market;
  const cds = JSON.parse(valuations.instruments.CreditDefaultSwap.example().toJson()).instrument;
  const cdsB = structuredClone(cds);
  cdsB.spec.id = `${cds.spec.id}-B`;
  const cdsSpec = {
    ...spec,
    capital: { amount: '1000000', currency: 'USD' },
    legs: [
      { instrument_id: cds.spec.id, instrument: cds, score: 1 },
      { instrument_id: cdsB.spec.id, instrument: cdsB, score: -0.5 },
    ],
  };
  const composite = valuations.composite;
  const instrument = composite.initialize(cdsSpec, hazardMarket, base).instrument;
  const cs01 = valuations.instruments.priceInstrument(instrument, hazardMarket, base, 'default', [
    'cs01',
  ]).measures.cs01;
  // Independent USD/bp worksheet on USD-OIS. Bootstrap the 80/110/130 bp
  // quotes at +/-1 bp with daily ACT/360 accrual, four-point Gauss-Legendre
  // integration and the US Fed calendar. Absolute tolerance is USD 1e-9/bp.
  assert.ok(Math.abs(cs01 - 2035.311799079773) <= 1e-9);
  const checkExposures = ({ aggregates }) => {
    assert.deepEqual(
      aggregates.map((row) => row.instrument_id),
      ['CDS-CORP-5Y', 'CDS-CORP-5Y-B']
    );
    assert.ok(Math.abs(aggregates[0].net_measures.cs01 - 4070.623598159546) <= 1e-9);
    assert.ok(Math.abs(aggregates[1].net_measures.cs01 + 2035.311799079773) <= 1e-9);
  };
  checkExposures(composite.primitiveExposures(instrument, hazardMarket, base, ['cs01']));
  const observations = [{ date: base, state: hazardMarket }];
  for (const rows of [
    composite.history(instrument, observations, ['cs01']),
    composite.historyFromSpec(cdsSpec, observations, null, ['cs01']),
  ]) {
    assert.equal(rows.length, 1);
    checkExposures(rows[0].exposures);
  }
  const weighted = {
    ...cdsSpec,
    weighting_method: {
      kind: 'metric_weighted',
      metric: 'cs01',
      anchor_leg_id: cds.spec.id,
      anchor_quantity: 1,
      neutralize: false,
    },
  };
  const weightedInstrument = composite.initialize(weighted, hazardMarket, base).instrument;
  assert.equal(
    composite.rebalance(weightedInstrument, hazardMarket, base).instrument.instrument.type,
    'composite'
  );
});

test('an undefined spread rejects initial and replacement holdings', () => {
  const formula = structuredClone(spec);
  formula.weighting_method = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/composite_spread_quantity.json',
        import.meta.url
      ),
      'utf8'
    )
  );
  for (const leg of formula.legs)
    Object.assign(leg.instrument.spec, { spot_id: leg.instrument_id, quoted_spot: null });
  const prices = (a) => ({ ...market, prices: { A: { unitless: a }, B: { unitless: 100 } } });
  const api = facade.valuations.composite;
  assert.throws(() => api.initialize(formula, prices(100), '2025-01-01'), /by zero/);
  for (const [price, sign] of [
    [101, 1],
    [99, -1],
  ]) {
    const initialized = api.initialize(formula, prices(price), '2025-01-01');
    assert.equal(initialized.trades.find((t) => t.instrument_id === 'A').quantity_delta, sign);
    const original = structuredClone(initialized.instrument);
    assert.throws(
      () => api.rebalance(initialized.instrument, prices(100), '2025-01-02'),
      /by zero/
    );
    assert.deepEqual(initialized.instrument, original);
  }
});
