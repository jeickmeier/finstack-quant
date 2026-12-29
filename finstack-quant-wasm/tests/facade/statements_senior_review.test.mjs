import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { statements, statements_analytics } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('canonical registry name and compiled trailing-period function', () => {
  const registry = statements.Registry.withBuiltins();
  try {
    assert.equal(registry.dependencies, undefined);
    assert.ok(registry.getDependencies('fin.net_debt_to_ebitda').includes('fin.net_debt'));
  } finally {
    registry.free();
  }
  assert.doesNotThrow(() => statements.parseFormula('ltm(revenue)'));
  assert.throws(
    () => statements.parseAndCompile('ltm(revenue)'),
    /Function 'ltm' is not supported/
  );
  assert.equal(statements.parseAndCompile('ttm(revenue)'), undefined);
});

/** One-shot `Evaluator.evaluate`, the branch twin of the retired `evaluateModel`. */
function evaluateModel(input) {
  const evaluator = new statements.Evaluator();
  try {
    return evaluator.evaluate(input);
  } finally {
    evaluator.free();
  }
}

/** One-shot `Evaluator.evaluateWithMarket`, the twin of the retired `evaluateModelWithMarket`. */
function evaluateModelWithMarket(input, market, asOf) {
  const evaluator = new statements.Evaluator();
  try {
    return evaluator.evaluateWithMarket(input, market, asOf, 'full_snapshot');
  } finally {
    evaluator.free();
  }
}

function model(nodes) {
  return {
    id: 'senior-review',
    schema_version: 1,
    periods: {
      calendar: 'gregorian',
      periods: [1, 2, 3].map((q) => ({
        id: `2025Q${q}`,
        start: `2025-${String(q * 3 - 2).padStart(2, '0')}-01`,
        end: `2025-${String(q * 3 + 1).padStart(2, '0')}-01`,
        is_actual: false,
      })),
    },
    nodes,
  };
}

function values(id, amounts) {
  return {
    node_id: id,
    node_type: 'value',
    values: Object.fromEntries(amounts.map((amount, i) => [`2025Q${i + 1}`, amount])),
  };
}

function formula(id, expression) {
  return { node_id: id, node_type: 'calculated', formula_text: expression };
}

test('monetary quantile preserves USD through the published facade', () => {
  const input = model({
    cash: values(
      'cash',
      [100, 300, 200].map((amount) => ({ amount: String(amount), currency: 'USD' }))
    ),
    lower: formula('lower', 'quantile(cash, 0.25)'),
    combined: formula('combined', 'lower + cash'),
  });
  const result = evaluateModel(JSON.stringify(input));
  assert.deepEqual(result.cells.lower['2025Q3'].value, { amount: '150', currency: 'USD' });
  assert.deepEqual(result.cells.combined['2025Q3'].value, { amount: '350', currency: 'USD' });
  assert.equal(result.node_value_types.lower.currency, 'USD');
});

test('formula round preserves large integers and extreme decimal places', () => {
  const value = 7 * 2 ** 50 + 1;
  const input = model({
    balance: values('balance', [value, value, value]),
    tenths: formula('tenths', 'round(balance, 1)'),
    coarse: formula('coarse', 'round(balance, -324)'),
  });
  const result = evaluateModel(JSON.stringify(input));
  assert.equal(result.cells.tenths['2025Q3'].value, value);
  assert.equal(result.cells.coarse['2025Q3'].value, 0);
});

test('coalesce skips unavailable values and ranks honor direction', () => {
  const input = model({
    observation: values('observation', [20, 30, 10]),
    fallback: formula('fallback', 'coalesce(lag(observation, 9), 7)'),
    ascending: formula('ascending', 'rank(observation, 1)'),
    descending: formula('descending', 'rank(observation, 0)'),
  });
  const result = evaluateModel(JSON.stringify(input));
  assert.equal(result.cells.fallback['2025Q3'].value, 7);
  assert.equal(result.cells.ascending['2025Q3'].value, 1);
  assert.equal(result.cells.descending['2025Q3'].value, 3);
  input.nodes.ascending.formula_text = 'rank(observation, 1, 2)';
  assert.throws(() => evaluateModel(JSON.stringify(input)), /1 or 2 arguments/);
});

test('accounting identities reject numerically balanced incompatible currencies', () => {
  const input = model({
    assets: values('assets', [{ amount: '100', currency: 'USD' }]),
    liabilities: values('liabilities', [{ amount: '60', currency: 'EUR' }]),
    equity: values('equity', [{ amount: '40', currency: 'EUR' }]),
  });
  input.periods.periods = input.periods.periods.slice(0, 1);
  const suite = {
    name: 'currency-check',
    builtin_checks: [
      {
        type: 'balance_sheet_articulation',
        assets_nodes: ['assets'],
        liabilities_nodes: ['liabilities'],
        equity_nodes: ['equity'],
      },
    ],
  };
  assert.throws(
    () =>
      statements_analytics.runChecks(JSON.stringify(input), 'full_snapshot', JSON.stringify(suite)),
    /incompatible|currency|USD.*EUR/i
  );
  const stale = evaluateModel(JSON.stringify(input));
  for (const node of ['assets', 'liabilities', 'equity']) {
    stale.node_value_types[node] = { type: 'scalar' };
  }
  assert.throws(
    () =>
      statements_analytics.runChecks(
        JSON.stringify(input),
        'full_snapshot',
        JSON.stringify(suite),
        JSON.stringify(stale)
      ),
    /incompatible|units|currency/i
  );
});

test('suite validation and execution reject negative thresholds', () => {
  const suite = { name: 'invalid', config: { default_tolerance: -1 } };
  assert.throws(
    () => statements.validateCheckSuiteSpecJson(JSON.stringify(suite)),
    /default_tolerance/
  );
  assert.throws(
    () =>
      statements_analytics.runChecks(
        JSON.stringify(model({ x: values('x', [1]) })),
        'full_snapshot',
        JSON.stringify(suite)
      ),
    /default_tolerance/
  );
  assert.throws(
    () =>
      statements_analytics.runChecks('invalid model JSON', 'full_snapshot', JSON.stringify(suite)),
    /default_tolerance/
  );
  assert.throws(
    () =>
      statements_analytics.runChecks(
        'invalid model JSON',
        'full_snapshot',
        '{"name":"bad","extra":true}'
      ),
    /json: unknown field `extra`/
  );
});

test('waterfall validation requires funded prepayment and sweep priorities', () => {
  const waterfall = {
    available_cash_node: 'cash',
  };
  const defaults = JSON.parse(statements.validateWaterfallSpecJson(JSON.stringify(waterfall)));
  assert.deepEqual(defaults.priority_of_payments, ['fees', 'interest', 'amortization', 'equity']);
  waterfall.mandatory_prepayment = { amount: 'prepay', facilities: 'all_eligible' };
  assert.throws(
    () => statements.validateWaterfallSpecJson(JSON.stringify(waterfall)),
    /MandatoryPrepayment|mandatory_prepay/i
  );
  delete waterfall.mandatory_prepayment;
  waterfall.ecf_sweep = { sweep_fraction: 0.5, cash_measure: 'cash', facilities: 'all_eligible' };
  assert.throws(
    () => statements.validateWaterfallSpecJson(JSON.stringify(waterfall)),
    /Sweep|sweep/i
  );
  waterfall.priority_of_payments = ['fees', 'interest', 'amortization', 'sweep', 'equity'];
  assert.doesNotThrow(() => statements.validateWaterfallSpecJson(JSON.stringify(waterfall)));
  delete waterfall.ecf_sweep;
  assert.throws(
    () => statements.validateWaterfallSpecJson(JSON.stringify(waterfall)),
    /requires `ecf_sweep`/
  );
});

// ACT/360 projection factors for 1.25y at ±1% continuous. Only the July
// fixed coupon and the first three floating coupons pay inside calendar 2025.
// Index day counts 91, 91, 92 and contract accrual days 90, 91, 92.
for (const [name, side, fixedRate, discount, receipt] of [
  ['receive with negative floating', 'receive', '0.01', 1.0125784515406344, 1.2573721479570474],
  ['receive with zero fixed', 'receive', '0', 1.0125784515406344, 0.7573721479570475],
  ['pay with negative fixed', 'pay', '-0.01', 0.9875778004938814, 1.2592961459027867],
]) {
  test(`swap receipts: ${name}`, () => {
    const fixture = JSON.parse(
      readFileSync(new URL('./statements_negative_swap.fixture.json', import.meta.url), 'utf8')
    );
    const swap = fixture.model.capital_structure.debt_instruments[0].spec.spec;
    swap.side = side;
    swap.fixed_leg.rate = fixedRate;
    const forward = fixture.market.curves.find((curve) => curve.type === 'forward');
    forward.knot_points = [
      [0, 1],
      [1.25, discount],
    ];
    const result = evaluateModelWithMarket(
      JSON.stringify(fixture.model),
      JSON.stringify(fixture.market),
      '2025-01-01'
    );
    const flow = result.cs_cashflows.by_instrument.IRS['2025'];
    const income = Number(flow.interest_income_cash.amount);
    assert.equal(Number(flow.interest_expense_cash.amount), 0);
    for (const key of ['principal_payment', 'debt_balance', 'accrued_interest']) {
      assert.equal(Number(flow[key].amount), 0);
    }
    assert.ok(Math.abs(income - receipt) < 1e-12, name);
    assert.ok(Math.abs(statements.statementResultGet(result, 'income', '2025') - receipt) < 1e-12);
  });
}

test('model validation rejects PIK capitalization of a swap payment', () => {
  const fixture = JSON.parse(
    readFileSync(new URL('./statements_negative_swap.fixture.json', import.meta.url), 'utf8')
  );
  fixture.model.capital_structure.waterfall = {
    priority_of_payments: ['fees', 'interest', 'amortization', 'equity'],
    available_cash_node: 'cash',
    pik_toggle: {
      liquidity_metric: 'cash',
      threshold: 20,
      elections: [{ instrument_id: 'IRS', pik_fraction: '1' }],
    },
  };
  assert.throws(
    () => statements.validateFinancialModelJson(JSON.stringify(fixture.model)),
    /not a term loan/
  );
});

// Twin of `test_check_config_rejects_invalid_thresholds` and
// `test_check_config_json_validates_thresholds` in
// finstack-quant-py/tests/test_statements_senior_review.py: the same Rust
// `CheckConfig::validate` names the offending field in both hosts.
test('checkConfigValidate is the Rust CheckConfig::validate', () => {
  assert.equal(statements.checkConfigValidate({}), undefined);
  assert.equal(statements.checkConfigValidate('{"default_tolerance":0.01}'), undefined);
  for (const field of [
    'default_tolerance',
    'default_relative_tolerance',
    'materiality_threshold',
  ]) {
    for (const value of [-1.0, -0.01]) {
      assert.throws(
        () => statements.checkConfigValidate({ [field]: value }),
        (error) => error.kind === 'validation' && error.message.includes(field)
      );
    }
    // A non-finite number is not JSON: the boundary rejects it before Rust.
    assert.throws(
      () => statements.checkConfigValidate({ [field]: Number.NaN }),
      (error) => error instanceof TypeError
    );
  }
  assert.throws(
    () => statements.checkConfigValidate({ tolerance: 0.01 }),
    (error) => error.kind === 'validation'
  );
  assert.throws(() => statements.checkConfigValidate(1), TypeError);
});

test('empty explicit periods preserve the model builder for retry', () => {
  const builder = new statements.ModelBuilder('recoverable');
  try {
    builder.valueScalar('revenue', { '2025Q1': 100 });
    builder.withMeta('marker', { retained: true });
    builder.currency('EUR');
    assert.throws(
      () => builder.periodsExplicit({ calendar: 'gregorian', periods: [] }),
      /at least one period/
    );
    builder.periods('2025Q1..Q2', '2025Q1');
    builder.forecast('revenue', { method: 'forward_fill', params: {} });
    const model = builder.build();
    assert.equal(model.nodes.revenue.values['2025Q1'], 100);
    assert.deepEqual(model.meta.marker, { retained: true });
    assert.equal(model.meta.currency, 'EUR');
  } finally {
    builder.free();
  }
});

test('failed mixed formula preserves values, forecast, name and parent', () => {
  const parent = new statements.ModelBuilder('mixed-recovery');
  let mixed;
  let ready;
  try {
    parent.periods('2025Q1..Q2', '2025Q1');
    parent.valueScalar('base', { '2025Q1': 100 });
    parent.withMeta('marker', 'retained');
    mixed = parent.mixed('mixed');
    mixed.values({ '2025Q1': 40 });
    mixed.forecast({ method: 'forward_fill', params: {} });
    mixed.name('Retained name');
    assert.throws(() => mixed.formula('('));
    mixed.formula('base * 0.5');
    ready = mixed.build();
    const model = ready.build();
    assert.equal(model.nodes.mixed.values['2025Q1'], 40);
    assert.equal(model.nodes.mixed.name, 'Retained name');
    assert.equal(model.nodes.mixed.formula_text, 'base * 0.5');
    assert.equal(model.meta.marker, 'retained');
    assert.ok(model.nodes.base);
  } finally {
    ready?.free();
    mixed?.free();
    parent.free();
  }
});

test('accounting overflow fails without publishing invalid numbers', () => {
  const input = model({
    a1: values('a1', [1e308, 40, 40]),
    a2: values('a2', [1e308, 60, 60]),
    l: values('l', [1e308, 70, 70]),
    e: values('e', [1e308, 30, 30]),
  });
  const suite = {
    name: 'overflow',
    config: { materiality_threshold: 1e300 },
    builtin_checks: [
      {
        type: 'balance_sheet_articulation',
        assets_nodes: ['a1', 'a2'],
        liabilities_nodes: ['l'],
        equity_nodes: ['e'],
      },
    ],
  };
  // An unrepresentable sum is an execution error: no verdict and no
  // non-finite number is published.
  assert.throws(
    () => statements_analytics.runChecks(input, 'full_snapshot', suite),
    (e) => /cannot be represented/.test(e.message)
  );
});

test('bundled earnings use reported costs and add D&A back once', () => {
  // Hand-worked statement: COGS 400 and OPEX 300 include 80 of D&A between them.
  const registry = statements.Registry.withBuiltins();
  const builder = new statements.ModelBuilder('income');
  try {
    builder.periods('2025Q1..Q1');
    for (const [node, value] of [
      ['revenue', 1000],
      ['cogs', 400],
      ['opex', 300],
      ['depreciation', 50],
      ['amortization', 30],
      ['interest_expense', 40],
      ['tax_expense', 65],
    ]) {
      builder.valueScalar(node, { '2025Q1': value });
    }
    builder.taxonomy(statements.taxonomyLoad('corporate'));
    builder.addMetricFromRegistry('fin.ebitda_margin', registry);
    builder.addMetricFromRegistry('fin.net_margin', registry);
    const result = evaluateModel(builder.build());
    const expected = {
      operating_income: 300,
      ebit: 300,
      ebitda: 380,
      net_income: 195,
      'fin.ebitda_margin': 0.38,
      'fin.net_margin': 0.195,
    };
    for (const [node, value] of Object.entries(expected)) {
      assert.equal(statements.statementResultGet(result, node, '2025Q1'), value, node);
    }
  } finally {
    registry.free();
  }
});

test('a bundled margin is unavailable without positive revenue', () => {
  const registry = statements.Registry.withBuiltins();
  const builder = new statements.ModelBuilder('no-revenue');
  try {
    builder.periods('2025Q1..Q1');
    builder.valueScalar('revenue', { '2025Q1': 0 });
    builder.valueScalar('cogs', { '2025Q1': 40 });
    builder.taxonomy(statements.taxonomyLoad('corporate'));
    builder.addMetricFromRegistry('fin.gross_margin', registry);
    const result = evaluateModel(builder.build());
    assert.deepEqual(result.cells['fin.gross_margin']['2025Q1'], {
      status: 'unavailable',
      reason: 'undefined_base',
      source: 'formula',
    });
  } finally {
    registry.free();
  }
});

test('forecast seeds are exact decimal text and method choices are explicit', () => {
  const model = (forecast) =>
    JSON.stringify({
      id: 'seeded',
      schema_version: 1,
      periods: {
        calendar: 'gregorian',
        periods: [
          { id: '2025Q1', start: '2025-01-01', end: '2025-04-01', is_actual: true },
          { id: '2025Q2', start: '2025-04-01', end: '2025-07-01', is_actual: false },
        ],
      },
      nodes: {
        x: { node_id: 'x', node_type: 'mixed', values: { '2025Q1': 100 }, forecast },
      },
    });
  const normal = (seed) => ({ method: 'normal', params: { mean: 0, std_dev: 1, seed } });
  // 9007199254740993 is not a JavaScript number; as text it is exact.
  const path = (seed) => evaluateModel(model(normal(seed))).cells.x['2025Q2'].value;
  assert.notEqual(path('9007199254740992'), path('9007199254740993'));
  assert.equal(path('9007199254740993'), path('9007199254740993'));

  for (const forecast of [
    normal(42),
    { method: 'fade_to_target', params: { target: 1 } },
    { method: 'fade_to_target', params: { target: 1, shape: 'linear', half_life: 2 } },
    { method: 'growth_pct', params: { rate: 0.1, seed: '1' } },
  ]) {
    assert.throws(
      () => evaluateModel(model(forecast)),
      (e) => e.kind === 'validation'
    );
  }
});
