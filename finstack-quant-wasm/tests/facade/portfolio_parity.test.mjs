/**
 * Facade tests for the portfolio entry points bound for Python parity (P8).
 *
 * `finstack-quant/portfolio/tests/fixtures/host_parity.json` holds one set of
 * inputs and the expected outputs; `finstack-quant-py/tests/test_portfolio_host_parity.py`
 * asserts the same file, so both hosts are pinned to the same numbers.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, models, portfolio, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const { inputs, expected } = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant/portfolio/tests/fixtures/host_parity.json', import.meta.url),
    'utf8'
  )
);

/** Structural equality with a tolerance for native-vs-wasm32 float drift. */
function assertClose(actual, wanted, path = '$') {
  if (Number.isInteger(wanted)) {
    // Numeric equality keeps integer and zero checks exact across JSON,
    // whose stringify operation encodes both signed zeros as 0.
    assert.ok(actual === wanted, `${path}: ${actual} vs ${wanted}`);
  } else if (typeof wanted === 'number') {
    assert.equal(typeof actual, 'number', path);
    const tolerance = 1e-9 * Math.max(1, Math.abs(wanted));
    assert.ok(Math.abs(actual - wanted) <= tolerance, `${path}: ${actual} vs ${wanted}`);
  } else if (Array.isArray(wanted)) {
    assert.ok(Array.isArray(actual), path);
    assert.equal(actual.length, wanted.length, path);
    wanted.forEach((item, index) => assertClose(actual[index], item, `${path}[${index}]`));
  } else if (wanted && typeof wanted === 'object') {
    assert.ok(actual && typeof actual === 'object' && !(actual instanceof Map), path);
    assert.deepEqual(Object.keys(actual).sort(), Object.keys(wanted).sort(), path);
    for (const key of Object.keys(wanted)) assertClose(actual[key], wanted[key], `${path}.${key}`);
  } else {
    assert.equal(actual ?? null, wanted, path);
  }
}

/** A plain object survives `JSON.stringify`; an ES `Map` would not. */
const wire = (value) => JSON.parse(JSON.stringify(value));

const book = portfolio.Portfolio.fromSpec(inputs.portfolio_spec);
const marketT0 = core.MarketContext.fromJson(inputs.market_t0);
const marketT1 = core.MarketContext.fromJson(inputs.market_t1);

test('allocateWeights matches Python', () => {
  assertClose(wire(portfolio.allocateWeights(inputs.allocation_spec)), expected.allocate_weights);
  assertClose(
    wire(portfolio.allocateWeights(JSON.stringify(inputs.allocation_spec))),
    expected.allocate_weights
  );
  assert.throws(
    () => portfolio.allocateWeights({ ...inputs.allocation_spec, scheme: 'nope' }),
    (error) => error.kind === 'validation'
  );
  assert.throws(() => portfolio.allocateWeights(7), TypeError);
});

test('scenarioPnl matches Python and keeps input order', () => {
  const batch = portfolio.scenarioPnl(book, inputs.scenarios, marketT0);
  assertClose(wire(batch), expected.scenario_pnl);
  assert.deepEqual(
    batch.map((item) => item.scenario_id),
    ['up_10bp', 'down_15bp']
  );
  assert.deepEqual(portfolio.scenarioPnl(book, [], marketT0), []);
  // A single scenario goes in an array of one; a bare scenario object is refused.
  assert.throws(
    () => portfolio.scenarioPnl(book, inputs.scenarios[0], marketT0),
    (error) => ['validation', 'invalid_type'].includes(error.kind)
  );
  assertClose(wire(portfolio.scenarioPnl(book, [inputs.scenarios[0]], marketT0)), [
    expected.scenario_pnl[0],
  ]);
  assert.throws(
    () => portfolio.scenarioPnl(book, [{ id: '', operations: [] }], marketT0),
    (error) => error.kind === 'validation'
  );
});

test('historicalRiskSource arranges a scenario batch position-major', () => {
  const batch = portfolio.scenarioPnl(book, inputs.scenarios, marketT0);
  const ids = Object.keys(batch[0].pnl.by_position);
  assert.deepEqual(ids, ['POS-0', 'POS-1']);
  const source = portfolio.historicalRiskSource(batch, ids);
  // SCENARIOS-014 records the offline 181-day deposit values. Rows are
  // positions and columns are the +10 bp and −15 bp scenarios.
  assertClose(source.pnls, [
    [-495.80512634664626, Number('744.1688388477864')],
    [-991.6102526932925, 1488.337677695573],
  ]);
  assert.throws(
    () => portfolio.historicalRiskSource(batch, ['NOT-HELD']),
    (error) => error.kind === 'validation' && /NOT-HELD/.test(error.message)
  );
  const pnl = batch[0].pnl;
  const expectedReturn = -0.0004957674776303872;
  assert.ok(Math.abs(portfolio.scenarioPnlTotalReturn(pnl) - expectedReturn) < 1e-12);
});

test('scenarioPnl preserves Rust base-valuation error precedence', () => {
  const emptyMarket = new core.MarketContext();
  try {
    assert.throws(
      () => portfolio.scenarioPnl(book, [{ id: '', operations: [] }], emptyMarket),
      (error) => {
        assert.doesNotMatch(error.message, /Scenario ID cannot be empty/);
        assert.match(error.message, /curve|market|missing|not found/i);
        return true;
      }
    );
  } finally {
    emptyMarket.free();
  }
});

test('attributePortfolioPnl and its result methods match Python', () => {
  const attribution = portfolio.attributePortfolioPnl(
    book,
    marketT0,
    marketT1,
    inputs.as_of_t0,
    inputs.as_of_t1,
    JSON.stringify(inputs.attribution_method)
  );
  assertClose(wire(attribution), expected.attribute_portfolio_pnl);
  // The method is a wire value: a unit variant is its bare label, an object
  // variant is a plain object, and JSON text of either is equivalent.
  assert.deepEqual(
    wire(
      portfolio.attributePortfolioPnl(
        book,
        marketT0,
        marketT1,
        inputs.as_of_t0,
        inputs.as_of_t1,
        inputs.attribution_method
      )
    ),
    wire(attribution)
  );
  assert.equal(
    portfolio.portfolioAttributionExplainText(attribution),
    expected.attribution_explain
  );
  assertClose(
    wire(portfolio.portfolioAttributionPctOfTotalByBucket(attribution)),
    expected.attribution_pct_of_total_by_bucket
  );
  assertClose(
    wire(
      portfolio.portfolioAttributionReconciliationCheck(
        attribution,
        inputs.reconciliation_tolerance
      )
    ),
    expected.attribution_reconciliation_check
  );
  assert.throws(
    () =>
      portfolio.attributePortfolioPnl(
        book,
        marketT0,
        marketT1,
        inputs.as_of_t0,
        inputs.as_of_t1,
        '"nope"'
      ),
    (error) => error.kind === 'validation'
  );
});

test('attributePortfolioPnlWithReport forwards config and names its tolerance', () => {
  const args = [
    book,
    marketT0,
    marketT1,
    inputs.as_of_t0,
    inputs.as_of_t1,
    inputs.attribution_method,
  ];
  const report = portfolio.attributePortfolioPnlWithReport(...args, {
    reconciliationTolerance: inputs.reconciliation_tolerance,
  });
  assert.deepEqual(wire(report.attribution), wire(portfolio.attributePortfolioPnl(...args)));
  assertClose(wire(report.reconciliation), expected.attribution_reconciliation_check);
  // The config reaches the attribution: a malformed one is rejected.
  assert.throws(
    () =>
      portfolio.attributePortfolioPnlWithReport(...args, {
        reconciliationTolerance: inputs.reconciliation_tolerance,
        config: { rounding: 'nope' },
      }),
    (error) => error.kind === 'validation'
  );
  assert.throws(
    () => portfolio.attributePortfolioPnlWithReport(...args, {}),
    (error) => error instanceof TypeError && /reconciliationTolerance/.test(error.message)
  );
});

test('FactorModel handle reuses one model and matches Python', () => {
  const model = portfolio.FactorModel.fromConfig(inputs.factor_model_config);
  try {
    const asOf = inputs.as_of_t0;
    const whatIf = model.positionWhatIf(book, marketT0, asOf, inputs.changes);
    assertClose(wire(whatIf), expected.position_what_if);
    assert.ok(whatIf.before.total_risk > whatIf.after.total_risk);
    assert.throws(
      () => model.positionWhatIf(book, marketT0, asOf, [{ kind: 'add', position: {} }]),
      (error) => error.kind === 'validation' && /unknown variant/.test(error.message)
    );
    assert.throws(
      () => model.positionWhatIf(book, marketT0, asOf, [{ kind: 'remove', position_id: 'NOPE' }]),
      (error) => error.kind === 'validation'
    );
    const stress = model.factorStress(book, marketT0, asOf, inputs.stresses);
    assertClose(wire(stress), expected.factor_stress);

    const systematic = model.analyzeSystematic(book, marketT0, asOf);
    assertClose(wire(systematic), expected.position_what_if.before);
    const decomposition = model.analyze(book, marketT0, asOf);
    assertClose(wire(decomposition), expected.position_what_if.before);

    const pnl = model.factorStressPnl(book, marketT0, asOf, inputs.stresses);
    assertClose(wire(pnl), {
      total_pnl: expected.factor_stress.total_pnl,
      position_pnl: expected.factor_stress.position_pnl,
    });

    const report = model.assignFactors(book, marketT0);
    assert.deepEqual(
      report.assignments.map((row) => row.position_id),
      ['POS-0', 'POS-1']
    );
    assert.deepEqual(report.unmatched, []);
    for (const assignment of report.assignments) {
      assert.deepEqual(assignment.evidence, [
        [
          { curve: { id: 'USD-OIS', curve_type: 'discount' } },
          { cascade: [], selection: { mapping_table: { rule: 0, overlaps: [] } } },
        ],
      ]);
    }

    const matrix = model.computeSensitivities(book, marketT0, asOf);
    assert.equal(matrix.base_currency, 'USD');
    assert.deepEqual(matrix.position_ids, ['POS-0', 'POS-1']);
    assert.deepEqual(matrix.sensitivity_units, ['rates_bp']);
    assert.equal(matrix.data.length, 2);

    assert.throws(
      () => model.factorStressPnl(book, marketT0, asOf, [['nope', 1]]),
      (error) => error.kind === 'validation' && /Unknown factor/.test(error.message)
    );
  } finally {
    model.free();
  }
  assert.throws(
    () =>
      portfolio.FactorModel.fromConfig({
        ...inputs.factor_model_config,
        matching: {
          mapping_table: [{ dependency_filter: {}, attribute_filter: {}, factor_id: 'missing' }],
        },
      }),
    (error) => error.kind === 'validation'
  );
});

test('factor models reject missing measure, horizon and finite-difference steps', () => {
  for (const required of ['risk_measure', 'horizon_years', 'bump_config']) {
    const config = { ...inputs.factor_model_config };
    delete config[required];
    assert.throws(
      () => portfolio.FactorModel.fromConfig(config),
      (error) =>
        error.kind === 'validation' &&
        error.message.includes(required === 'bump_config' ? 'missing explicit bump' : required)
    );
  }
  assert.throws(
    () =>
      portfolio.FactorModel.fromConfig({
        ...inputs.factor_model_config,
        bump_config: { rates_bp: 1, overrides: { missing: 1 } },
      }),
    /unknown bump factor ID/
  );
});

test('buildCreditVolReport and checked restoration preserve every bucket key', () => {
  const model = models.factor.credit.CreditFactorModel.fromJson(inputs.credit_model);
  const id = 'credit::level0::Rating::__proto__';
  // A single unit sensitivity to a 1 bp² variance factor assigns the entire
  // USD² of variance to its one rating bucket.
  const decomposition = models.factor.risk.decomposeFactors(
    { base_currency: 'USD', position_ids: ['P'], factor_ids: [id], data: [[1]] },
    { factor_ids: [id], n: 1, data: [1] },
    'variance',
    {
      reporting_currency: 'USD',
      horizon_years: 1,
      sensitivity_units: ['credit_bp'],
      covariance_units: ['credit_bp'],
    }
  );
  try {
    const report = portfolio.buildCreditVolReport(decomposition, model, false);
    assert.deepEqual(report.by_level[0].by_bucket, { ['__proto__']: 1 });
    for (const input of [report, JSON.stringify(report)]) {
      const restored = portfolio.validateCreditVolReport(input);
      assert.deepEqual(restored.by_level[0].by_bucket, { ['__proto__']: 1 });
      assert.equal(restored.total, 1);
    }
  } finally {
    model.free();
  }
});

test('buildCreditVolReport matches Python', () => {
  const model = models.factor.credit.CreditFactorModel.fromJson(
    JSON.stringify(inputs.credit_model)
  );
  const report = portfolio.buildCreditVolReport(inputs.credit_decomposition, model, true);
  assertClose(wire(report), expected.build_credit_vol_report);
  const summary = portfolio.buildCreditVolReport(inputs.credit_decomposition, model, false);
  assert.equal(summary.by_position, null);
  assertClose(wire(summary), { ...expected.build_credit_vol_report, by_position: null });
  const restored = portfolio.validateCreditVolReport(JSON.stringify(summary));
  assert.equal(restored.by_position, null);
  assert.equal(restored.total, 1);
  assert.equal(restored.by_level[1].by_bucket['IG.EU'], 0.3);
  // Omitting the region leaves only 0.70 USD² of the 1.00 USD² total.
  const incomplete = wire(summary);
  incomplete.by_level.pop();
  for (const input of [incomplete, JSON.stringify(incomplete)]) {
    assert.throws(
      () => portfolio.validateCreditVolReport(input),
      (error) => error.kind === 'validation' && /credit portfolio risk/.test(error.message)
    );
  }
  assert.throws(
    () => portfolio.buildCreditVolReport(inputs.credit_decomposition, model, 1),
    TypeError
  );
  const unattributable = models.factor.risk.decomposeFactors(
    { base_currency: 'USD', position_ids: ['POS1'], factor_ids: ['usd_rates'], data: [[1]] },
    { factor_ids: ['usd_rates'], n: 1, data: [1] },
    'variance',
    {
      reporting_currency: 'USD',
      horizon_years: 1,
      sensitivity_units: ['credit_bp'],
      covariance_units: ['credit_bp'],
    }
  );
  assert.throws(
    () => portfolio.buildCreditVolReport(unattributable, model, false),
    (error) => error.kind === 'validation' && /usd_rates/.test(error.message)
  );
  model.free();
});

test('valuation and metrics lookups match Python', () => {
  const valuation = portfolio.valuePortfolio(
    book,
    core.MarketContext.fromJson(inputs.market_t0),
    undefined,
    ['dv01']
  );
  const position = portfolio.portfolioValuationGetPositionValue(valuation, 'POS-1');
  assertClose(Number(position.value_base.amount), expected.valuation_position_value_base);
  assert.equal(portfolio.portfolioValuationGetPositionValue(valuation, 'NOPE'), undefined);
  assertClose(
    Number(portfolio.portfolioValuationGetEntityValue(valuation, 'FUND').amount),
    expected.valuation_entity_value
  );
  assert.equal(portfolio.portfolioValuationGetEntityValue(valuation, 'NOPE'), undefined);

  const metrics = portfolio.aggregateMetrics(valuation);
  const report = portfolio.portfolioResultNew(valuation);
  assert.deepEqual(report.valuation, valuation);
  assert.deepEqual(report.metrics, metrics);
  assert.equal(report.meta.fx_policy_applied, valuation.fx_collapse_policy);
  assert.equal(report.meta.timestamp, undefined);
  const stamped = portfolio.portfolioResultNew(valuation, '2025-01-15T17:30:00Z');
  assert.equal(stamped.meta.rounding_applied, undefined);
  assert.equal(stamped.meta.timestamp, '+002025-01-15T17:30:00.000000000Z');
  assert.throws(() => portfolio.portfolioResultNew(valuation, '2025-01-15T17:30:00'), {
    kind: 'validation',
    message: /timestamp/,
  });
  assertClose(portfolio.portfolioMetricsGetTotal(metrics, 'dv01'), expected.metrics_total_dv01);
  assert.equal(portfolio.portfolioMetricsGetTotal(metrics, 'nope'), undefined);
  assertClose(
    portfolio.portfolioMetricsGetMetric(metrics, 'dv01').total,
    expected.metrics_total_dv01
  );
  assert.equal(portfolio.portfolioMetricsGetMetric(metrics, 'nope'), undefined);
  assertClose(
    portfolio.portfolioMetricsGetPositionMetrics(metrics, 'POS-1').metrics.dv01,
    expected.metrics_position_dv01
  );
  assert.equal(portfolio.portfolioMetricsGetPositionMetrics(metrics, 'NOPE'), undefined);
});

test('scenario preserves direct risk and fixed coupon eligibility', () => {
  const market = core.MarketContext.fromJson(inputs.market_t0);
  const usd = new core.Currency('USD');
  const amount = new core.Money(1_000_000, usd);
  const bond = valuations.instruments.Bond.builder()
    .id('BOND-1')
    .notional(amount)
    .issueDate('2024-01-15')
    .maturity('2034-01-15')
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
  const position = new portfolio.Position('holding', bond.toJson(), 1);
  const fixed = portfolio.Portfolio.builder('book', 'USD', inputs.as_of_t0)
    .position(position)
    .build();
  try {
    const menu = ['dv01', 'discount_margin'];
    const base = portfolio.valuePortfolio(fixed, market, true, menu);
    const stressed = portfolio.applyScenarioAndRevalue(fixed, inputs.scenarios[0], market, {
      strict_risk: true,
      metrics: { mode: 'only', metrics: menu },
    }).valuation;
    assertClose(Number(base.total_base_currency.amount), 1_071_479.7583255707);
    assertClose(Number(stressed.total_base_currency.amount), 1_063_551.8488836857);
    // US settlement dates from QuantLib and independent continuous discounting at ±1 bp.
    for (const [valuation, dv01] of [
      [base, -796.1139061841716],
      [stressed, -789.4777729699996],
    ]) {
      const metrics = portfolio.aggregateMetrics(valuation);
      assert.equal(metrics.degraded_positions, undefined);
      assert.deepEqual(metrics.inapplicable_positions, { discount_margin: ['holding'] });
      assert.equal(metrics.aggregated.dv01.basis.shock, 'direct_rate');
      assertClose(portfolio.portfolioMetricsRequireTotal(metrics, 'dv01'), dv01);
      assert.throws(() => portfolio.portfolioMetricsRequireTotal(metrics, 'discount_margin'), {
        kind: 'validation',
        message: /unavailable/,
      });
    }
  } finally {
    for (const handle of [fixed, position, bond, amount, usd, market]) handle.free();
  }
});

test('monetary risk uses the frozen conversion even at zero PV', () => {
  const spec = structuredClone(inputs.portfolio_spec);
  spec.positions = spec.positions.slice(0, 1);
  // A forward-starting, interest-free EUR deposit is at par on the zero curve.
  const terms = spec.positions[0].instrument_spec.spec;
  terms.notional.currency = 'EUR';
  terms.start_date = '2025-01-16';
  terms.maturity = '2026-01-16';
  terms.fixed_rate = '0';
  terms.discount_curve_id = 'EUR-OIS';
  const curve = core.DiscountCurve.flat('EUR-OIS', inputs.as_of_t0, 0, 'act_365f');
  const market = new core.MarketContext();
  market.insert(curve);
  const fx = new core.FxMatrix(null);
  const deposit = portfolio.Portfolio.fromSpec(spec);
  try {
    fx.setQuotes([['EUR', 'USD', 1.25]]);
    market.insertFx(fx);
    const wire = portfolio.valuePortfolio(deposit, market, true, ['dv01']);
    fx.setQuotes([['EUR', 'USD', 1.1]]);
    assertClose(portfolio.valuePortfolio(deposit, market).position_values['POS-0'].fx_rate, 1.1);
    const row = wire.position_values['POS-0'];
    assert.equal(row.fx_rate, 1.25);
    assert.equal(Number(row.value_native.amount), 0);
    assert.equal(Number(wire.total_base_currency.amount), 0);
    const metrics = portfolio.aggregateMetrics(wire);
    // Direct ±1 bp discounting of EUR 1m on days 1 and 366 at the locked 1.25.
    assertClose(portfolio.portfolioMetricsRequireTotal(metrics, 'dv01'), -125.00000021005036);
    assert.equal(metrics.aggregated.dv01.currency, 'USD');
    delete row.fx_rate;
    assert.throws(() => portfolio.aggregateMetrics(wire), {
      kind: 'not_found',
      message: /FX conversion/,
    });
  } finally {
    fx.free();
    deposit.free();
    market.free();
    curve.free();
  }
});

test('valuePortfolioWithMetrics aggregates the same in any position order', () => {
  const spec = structuredClone(inputs.portfolio_spec);
  const position = spec.positions[0];
  spec.entities = {
    LATER: { ...spec.entities.FUND, id: 'LATER' },
    EARLIER: { ...spec.entities.FUND, id: 'EARLIER' },
  };
  spec.positions = [
    { ...position, position_id: '10', entity_id: 'LATER' },
    { ...position, position_id: '2', entity_id: 'EARLIER' },
  ];
  const numericBook = portfolio.Portfolio.fromSpec(spec);
  try {
    const { valuation, metrics } = portfolio.valuePortfolioWithMetrics(numericBook, marketT0);
    assert.deepEqual(valuation, portfolio.valuePortfolio(numericBook, marketT0));
    assert.deepEqual(metrics, portfolio.aggregateMetrics(valuation));
    // Rust folds by position id ("10" < "2"), whatever order the host lists
    // positions in, so the entity met first is LATER on every host.
    assert.deepEqual(Object.keys(metrics.aggregated.dv01.by_entity), ['LATER', 'EARLIER']);
    assert.equal(
      metrics.aggregated.dv01.total,
      portfolio.aggregateMetrics(JSON.stringify(valuation)).aggregated.dv01.total
    );
  } finally {
    numericBook.free();
  }
});

test('Portfolio.builder builds the same portfolio as Python', () => {
  const spec = inputs.portfolio_spec;
  let builder = portfolio.Portfolio.builder(spec.id, spec.base_currency, spec.as_of)
    .name('Desk book')
    .entity({ id: 'FUND', name: null });
  for (const position of spec.positions) {
    const holding = portfolio.Position.fromJson(JSON.stringify(position));
    builder = builder.position(holding);
    holding.free();
  }
  const built = builder.tag('desk', 'rates').meta('owner', { team: 'rates' }).build();
  assertClose(JSON.parse(built.toJson()), expected.builder_spec);
  // `toSpec` is the plain-object form of the same Rust `Portfolio::to_spec`.
  assert.deepEqual(built.toSpec(), JSON.parse(built.toJson()));
  const rebuilt = portfolio.Portfolio.fromSpec(built.toSpec());
  assert.equal(rebuilt.toJson(), built.toJson());
  rebuilt.free();
  assert.equal(built.name, 'Desk book');
  assert.deepEqual(built.positionIds, ['POS-0', 'POS-1']);
  built.free();

  assert.throws(
    () => portfolio.Portfolio.builder('book', 'USD', 'not-a-date'),
    (error) => error.kind === 'validation'
  );
  assert.throws(() => portfolio.Portfolio.builder('book', 'USD', 20250101), TypeError);
  assert.throws(
    () =>
      portfolio.Portfolio.builder('book', 'USD', '2025-01-01')
        .position(
          portfolio.Position.fromJson(
            JSON.stringify({ ...spec.positions[0], entity_id: 'MISSING' })
          )
        )
        .build(),
    (error) => error.kind === 'not_found' && /unknown entity 'MISSING'/.test(error.message)
  );
  assert.throws(
    () => portfolio.Position.fromJson('{"nope":1}'),
    (error) => error.kind === 'validation'
  );
});

test('optimization result methods read the wire result', () => {
  const optimized = portfolio.optimizePortfolio(
    {
      portfolio: inputs.portfolio_spec,
      objective: { maximize: { weighted_sum: { metric: { constant: 1.0 } } } },
      constraints: [{ budget: { rhs: 1.0 } }],
      weighting: 'notional_weight',
      missing_metric_policy: 'zero',
      label: null,
    },
    inputs.market_t0
  );
  assert.deepEqual(portfolio.portfolioOptimizationResultNewPositionTrades(optimized), []);
  // The trade list is the wire `trades` field, computed once by Rust.
  assert.deepEqual(portfolio.portfolioOptimizationResultToTradeList(optimized), optimized.trades);
  assert.deepEqual(
    portfolio.portfolioOptimizationResultToTradeList(JSON.stringify(optimized)),
    optimized.trades
  );
  assert.throws(
    () => portfolio.portfolioOptimizationResultToTradeList({ nope: 1 }),
    (error) => error.kind === 'validation'
  );
  const binding = portfolio.portfolioOptimizationResultBindingConstraints(optimized);
  assert.ok(binding.length >= 1, 'the budget constraint binds');
  for (const [label, slack] of binding) {
    assert.equal(typeof label, 'string');
    assert.ok(Math.abs(slack) < 1e-6);
  }
  assert.throws(
    () => portfolio.portfolioOptimizationResultBindingConstraints({ nope: 1 }),
    (error) => error.kind === 'validation'
  );
  assert.throws(() => portfolio.portfolioOptimizationResultNewPositionTrades(3), TypeError);
  // Feasibility is derived from `status`; the wire carries no stored flag.
  assert.equal(optimized.status, 'optimal');
  assert.equal('is_feasible' in optimized, false);
  assert.equal(portfolio.portfolioOptimizationResultIsFeasible(optimized), true);
  assert.equal(
    portfolio.portfolioOptimizationResultIsFeasible({ ...optimized, status: 'infeasible' }),
    false
  );
});

test('optimizePortfolio validates constraint objects and requires a UnitScaling budget', () => {
  const spec = (constraints, weighting = 'notional_weight') => ({
    portfolio: inputs.portfolio_spec,
    objective: { maximize: { weighted_sum: { metric: { constant: 1.0 } } } },
    constraints,
    weighting,
    missing_metric_policy: 'zero',
    label: null,
  });
  for (const [constraint, pattern] of [
    [{ budget: { rhs: -1.0 } }, /budget rhs/],
    [{ max_turnover: { label: null, max_turnover: -0.1 } }, /max_turnover/],
    [{ weight_bounds: { label: null, filter: 'all', min: 0.2, max: 0.1 } }, /weight bounds/],
  ]) {
    assert.throws(
      () => portfolio.optimizePortfolio(spec([constraint]), inputs.market_t0),
      (error) => error.kind === 'validation' && pattern.test(error.message)
    );
  }
  assert.throws(
    () => portfolio.optimizePortfolio(spec([], 'unit_scaling'), inputs.market_t0),
    (error) =>
      error.kind === 'validation' &&
      /UnitScaling requires an explicit budget/.test(error.message) &&
      !/MO-9/.test(error.message)
  );
});

test('brinsonLinked matches Python', () => {
  assertClose(wire(portfolio.brinsonLinked(inputs.brinson_periods)), expected.brinson_linked);
});

test('twrrLinked matches Python, annualised flag included', () => {
  assertClose(
    inputs.twrr_date_grids.map((grid) =>
      wire(portfolio.twrrLinked(JSON.stringify(inputs.twrr_returns), grid))
    ),
    expected.twrr_linked
  );
});

test('historicalRiskSource checks exact holding marks and common opening', () => {
  const batch = portfolio.scenarioPnl(book, inputs.scenarios, marketT0);
  const ids = ['POS-0', 'POS-1'];
  const evidence = batch[0].reconciliation;
  assert.equal(evidence.opening_date, '2025-01-15');
  assert.equal(evidence.stressed_date, '2025-01-15');
  assert.deepEqual(
    evidence.holdings.map((row) => row.position_id),
    ids
  );
  assert.deepEqual(
    evidence.holdings.map((row) => row.instrument_id),
    ['DEP-0', 'DEP-1']
  );

  const missing = structuredClone(batch);
  delete missing[0].reconciliation;
  assert.throws(() => portfolio.historicalRiskSource(missing, ids), /reconciliation/);
  for (const [path, replacement, reason] of [
    [['pnl', 'base_value', 'amount'], '0', /NAV/],
    [['pnl', 'total', 'currency'], 'EUR', /currency disagrees/],
    [['pnl', 'by_position', 'POS-0', 'amount'], '0', /endpoint marks/],
    [
      ['reconciliation', 'holdings', 0, 'opening', 'value_native', 'amount'],
      '0',
      /signed native mark/,
    ],
    [['reconciliation', 'holdings', 1, 'stressed', 'value_base', 'amount'], '0', /translated mark/],
    [['reconciliation', 'holdings', 0, 'scale'], '3', /signed native mark/],
    [['reconciliation', 'holdings', 0, 'position_id'], 'POS-1', /position identity/],
    [['reconciliation', 'difference', 'amount'], '1', /difference/],
    [['reconciliation', 'stressed_date'], '2025-01-16', /dates disagree/],
  ]) {
    const doc = structuredClone(batch);
    let parent = doc[0];
    for (const key of path.slice(0, -1)) parent = parent[key];
    parent[path.at(-1)] = replacement;
    assert.throws(
      () => portfolio.historicalRiskSource(doc, ids),
      (error) => error.kind === 'validation' && reason.test(error.message)
    );
  }

  const standalone = structuredClone(batch[0].pnl);
  standalone.base_value.currency = 'EUR';
  assert.throws(() => portfolio.scenarioPnlTotalReturn(standalone), /currency/i);
  assert.throws(
    () => portfolio.historicalRiskSource(batch, ['POS-0', 'POS-0']),
    /position identifiers must be unique/
  );
  const resizedSpec = structuredClone(inputs.portfolio_spec);
  resizedSpec.positions[0].quantity = 3;
  const resized = portfolio.Portfolio.fromSpec(resizedSpec);
  try {
    const [other] = portfolio.scenarioPnl(resized, [inputs.scenarios[1]], marketT0);
    assert.throws(() => portfolio.historicalRiskSource([batch[0], other], ids), /opening/i);
  } finally {
    resized.free();
  }
});

test('historicalRiskSource keeps original holding order across integer-like position IDs', () => {
  const numberedSpec = structuredClone(inputs.portfolio_spec);
  numberedSpec.positions[0].position_id = '10';
  numberedSpec.positions[1].position_id = '2';
  const numbered = portfolio.Portfolio.fromSpec(numberedSpec);
  try {
    const batch = portfolio.scenarioPnl(numbered, inputs.scenarios, marketT0);
    // JS enumerates integer keys numerically, independently of authored order.
    assert.deepEqual(Object.keys(batch[0].pnl.by_position), ['2', '10']);
    assert.deepEqual(
      batch[0].reconciliation.holdings.map((row) => row.position_id),
      ['10', '2']
    );
    const source = portfolio.historicalRiskSource(batch, ['10', '2']);
    // Independent 181-day deposit references in SCENARIOS-014.
    assertClose(source.pnls, [
      [-495.80512634664626, Number('744.1688388477864')],
      [-991.6102526932925, 1488.337677695573],
    ]);
  } finally {
    numbered.free();
  }
});

test('native hazard profiles distinguish CDS quote replay', () => {
  const day = inputs.as_of_t0;
  const market = core.MarketContext.fromJson(JSON.stringify(inputs.market_t0));
  const hazard = core.HazardCurve.flat('ACME-CDS', day, 0.02, 0.4, 'act_365f');
  try {
    market.insert(hazard);
    const native = models.factor.factorDefinition('hazard', 'credit', {
      curve_parallel: { curve_ids: ['ACME-CDS'], units: 'rate_bp' },
    });
    const profile = portfolio.computePnlProfiles(
      book,
      [native],
      market,
      day,
      { credit_bp: 1 },
      3
    )[0];
    assert.equal(profile.coordinate, 'hazard_bp');
    // The USD deposits depend only on their discount curve.
    assert.deepEqual(profile.position_pnls, [
      [0, 0],
      [0, 0],
      [0, 0],
    ]);
    const spread = models.factor.factorDefinition('spread', 'credit', {
      credit_spread: { curve_ids: ['ACME-CDS'] },
    });
    assert.throws(
      () => portfolio.computePnlProfiles(book, [spread], market, day, { credit_bp: 1 }, 3),
      /calibration recipe/
    );
  } finally {
    hazard.free();
    market.free();
  }
});
