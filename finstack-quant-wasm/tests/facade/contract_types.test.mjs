/**
 * Runtime outputs satisfy the published, schema-generated TypeScript types.
 *
 * Runs the shipped calibration examples, a dry run, a canonicalized envelope,
 * two portfolio materializations (including a notional-unit position) and a
 * Monte Carlo valuation, writes each value as a typed literal
 * (`const x: CalibrationResultEnvelope = {...}`) and compiles the file with
 * `tsc --strict` under NodeNext with `skipLibCheck: false`. A generated type
 * that disagrees with the serde wire fails here.
 */
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { z } from 'zod';
import { createWireCodec } from '../../codec/codec.mjs';
import init, {
  analytics,
  attribution,
  calibration,
  core,
  covenants,
  curve_fit,
  features,
  margin,
  models,
  portfolio,
  scenarios,
  schema,
  statements,
  statements_analytics,
  valuations,
} from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const PACKAGE = fileURLToPath(new URL('../../', import.meta.url));
const EXAMPLES = new URL(
  '../../../finstack-quant/calibration/examples/market_bootstrap/',
  import.meta.url
);
const MATERIALIZATION = new URL(
  '../../../finstack-quant/portfolio/tests/data/canonical/portfolio_materialization.json',
  import.meta.url
);
const PARITY_INPUTS = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant-py/tests/fixtures/statements_parity_inputs.json',
      import.meta.url
    ),
    'utf8'
  )
);
const BARRIER = new URL(
  '../../../finstack-quant/valuations/tests/fixtures/fx_barrier_inputs.json',
  import.meta.url
);

/**
 * TypeScript source for a runtime value, keeping its JavaScript form:
 * non-finite numbers stay `NaN` / `Infinity`, and typed arrays stay typed
 * arrays. A `bigint` is written as a bigint literal so that it fails the
 * type check: no published type admits one.
 */
function literal(value) {
  if (typeof value === 'bigint') return `${value}n`;
  if (typeof value === 'number') {
    if (Number.isNaN(value)) return 'NaN';
    if (!Number.isFinite(value)) return value > 0 ? 'Infinity' : '-Infinity';
    return JSON.stringify(value);
  }
  if (value === null || typeof value !== 'object') return JSON.stringify(value);
  if (ArrayBuffer.isView(value)) {
    return `new ${value.constructor.name}([${Array.from(value, literal).join(', ')}])`;
  }
  if (Array.isArray(value)) return `[${value.map(literal).join(', ')}]`;
  const fields = Object.entries(value)
    .filter(([, item]) => item !== undefined)
    .map(([key, item]) => `${JSON.stringify(key)}: ${literal(item)}`);
  return `{${fields.join(', ')}}`;
}

function typecheck(declarations) {
  const dir = mkdtempSync(join(tmpdir(), 'fq-contract-types-'));
  try {
    const source = [
      `import type * as fq from ${JSON.stringify(join(PACKAGE, 'index.js'))};`,
      `import type * as types from ${JSON.stringify(join(PACKAGE, 'types/generated/index.js'))};`,
      ...declarations.map(
        ([name, type, value], i) => `export const v${i}_${name}: ${type} = ${literal(value)};`
      ),
    ].join('\n');
    writeFileSync(join(dir, 'probe.mts'), source);
    writeFileSync(
      join(dir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'NodeNext',
          moduleResolution: 'NodeNext',
          lib: ['ES2022', 'DOM'],
          strict: true,
          noEmit: true,
          skipLibCheck: false,
          types: [],
        },
        files: ['probe.mts'],
      })
    );
    const tsc = join(PACKAGE, 'node_modules/typescript/bin/tsc');
    const run = spawnSync(process.execPath, [tsc, '-p', dir], { encoding: 'utf8' });
    assert.equal(run.status, 0, `tsc rejected runtime outputs:\n${run.stdout}${run.stderr}`);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

test('calibration envelopes, results, dry runs and canonical JSON match the generated types', () => {
  const declarations = [];
  const codec = createWireCodec(calibration.schema.get('calibration.schema.json', 'bundled'));
  let checkedSteps = 0;
  for (const file of readdirSync(EXAMPLES)
    .filter((name) => name.endsWith('.json'))
    .sort()) {
    const name = file.replace(/\W/g, '_');
    const text = readFileSync(new URL(file, EXAMPLES), 'utf8');
    const envelope = JSON.parse(text);
    assert.deepEqual(codec.parse(text), envelope, file);
    assert.deepEqual(JSON.parse(codec.stringify(envelope)), envelope, file);
    for (const i of envelope.plan.steps.keys()) {
      const invalid = structuredClone(envelope);
      invalid.plan.steps[i].unknown_extra_field = true;
      const atStep = (error) => {
        assert.ok(error instanceof z.ZodError, file);
        const [issue] = error.issues;
        assert.equal(issue.code, 'unrecognized_keys', file);
        assert.deepEqual(issue.keys, ['unknown_extra_field'], file);
        assert.deepEqual(issue.path, ['plan', 'steps', i], file);
        return true;
      };
      assert.throws(() => codec.parse(JSON.stringify(invalid)), atStep, file);
      assert.throws(() => codec.stringify(invalid), atStep, file);
      checkedSteps++;
    }
    declarations.push([`${name}_input`, 'fq.CalibrationEnvelope', envelope]);
    const canonical = calibration.validateCalibration(envelope);
    declarations.push([`${name}_canonical`, 'fq.CalibrationEnvelope', canonical]);
    declarations.push([
      `${name}_dry_run`,
      'fq.CalibrationValidationReport',
      calibration.dryRun(envelope),
    ]);
    declarations.push([
      `${name}_result`,
      'fq.CalibrationResultEnvelope',
      calibration.calibrate(envelope),
    ]);
  }
  assert.equal(declarations.length, 48, 'all twelve shipped examples are exercised');
  assert.equal(checkedSteps, 21, 'all shipped calibration steps reject unknown fields');
  const broken = {
    schema: 'finstack_quant.calibration/1',
    plan: {
      id: 'p',
      steps: [
        {
          id: 's',
          quote_set: 'missing',
          kind: 'discount',
          curve_id: 'USD-OIS',
          currency: 'USD',
          base_date: '2026-01-02',
        },
      ],
    },
  };
  const findings = calibration.dryRun(broken);
  assert.ok(findings.errors.length > 0, 'the dry run reports the undefined quote set');
  declarations.push(['dry_run_errors', 'fq.CalibrationValidationReport', findings]);
  typecheck(declarations);
});

test('materialization bundles and reports match the generated types', () => {
  const bundle = JSON.parse(readFileSync(MATERIALIZATION, 'utf8'));
  const notional = structuredClone(bundle);
  notional.positions[0].unit = { notional: 'USD' };
  notional.instruments[0].dependencies = null;
  const declarations = [];
  for (const [name, input] of [
    ['canonical', bundle],
    ['notional', notional],
  ]) {
    const text = JSON.stringify(input);
    const loaded = portfolio.Portfolio.fromMaterialization(text);
    try {
      declarations.push([
        `${name}_bundle`,
        'types.portfolio.PortfolioMaterializationEnvelope',
        input,
      ]);
      declarations.push([`${name}_report`, 'fq.MaterializationReport', loaded.report]);
      declarations.push([
        `${name}_validation`,
        'fq.MaterializationReport | fq.ValidationReport',
        portfolio.Portfolio.validateMaterialization(text),
      ]);
    } finally {
      loaded.portfolio.free();
    }
  }
  typecheck(declarations);
});

test('server JSON parsed by the codec matches the generated result type', () => {
  // The path of an application that prices in Python and renders in the
  // browser: canonical JSON text (what Python `ValuationResult.to_json()`
  // writes), parsed against the bundled schema with no engine in the page.
  const inputs = JSON.parse(readFileSync(BARRIER, 'utf8'));
  // Extend flat 10% vol grid to cover 91/365 = 0.2493y under strict no-extrapolation.
  inputs.market.surfaces[0].expiries[0] = 0.2;
  const envelope = structuredClone(inputs.instrument);
  Object.assign(envelope.instrument.spec, {
    monitoring: { type: 'discrete', observation_dates: ['2026-05-29', '2026-06-30', '2026-07-30'] },
    monitoring_start_date: '2026-05-29',
    instrument_pricing_overrides: { model_config: { mc_paths: 256 } },
  });
  const result = valuations.instruments.priceInstrument(
    JSON.stringify(envelope),
    JSON.stringify(inputs.market),
    '2026-04-30',
    'monte_carlo_gbm',
    []
  );
  assert.equal(typeof result.details.data.seed, 'string');
  const text = valuations.valuationResultToJson(result);
  const codec = createWireCodec(schema.get('valuation_result.schema.json', 'bundled'));
  const parsed = codec.parse(text);
  assert.deepEqual(parsed, JSON.parse(text));
  assert.equal(parsed.details.data.seed, result.details.data.seed);
  assert.ok(text.includes(`"seed":"${parsed.details.data.seed}"`), 'the seed text is exact');
  assert.equal(valuations.valuationResultToJson(codec.stringify(parsed)), text);
  typecheck([
    ['valuation', 'fq.ValuationResult', result],
    ['parsed', 'fq.ValuationResult', parsed],
  ]);
});

const AS_OF = '2025-01-15';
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

/** Two-quarter model whose `lag` node is unavailable in the first quarter. */
const LAG_MODEL = {
  id: 'lag',
  schema_version: 1,
  periods: {
    calendar: 'gregorian',
    periods: [
      { id: '2025Q1', start: '2025-01-01', end: '2025-04-01', is_actual: false },
      { id: '2025Q2', start: '2025-04-01', end: '2025-07-01', is_actual: false },
    ],
  },
  nodes: {
    revenue: { node_id: 'revenue', node_type: 'value', values: { '2025Q1': 100, '2025Q2': 110 } },
    lagged: { node_id: 'lagged', node_type: 'calculated', formula_text: 'lag(revenue, 1)' },
  },
};

test('namespace results match their published result types', () => {
  const declarations = [];

  // analytics: typed-array survivors and numeric non-finite results.
  const dates = [
    '2023-12-31',
    '2024-01-01',
    '2024-01-02',
    '2024-01-03',
    '2024-01-04',
    '2024-01-05',
    '2024-01-08',
  ];
  const perf = new analytics.Performance({
    dates,
    series: [
      [0.01, -0.02, 0.015, 0.003, -0.004, 0.02],
      [0.005, -0.01, 0.01, 0.001, -0.002, 0.01],
    ],
    kind: 'returns',
    ticker_names: ['A', 'B'],
    benchmark_ticker: 'B',
    frequency: 'daily',
  });
  try {
    declarations.push(['beta', 'fq.BetaResult[]', perf.beta()]);
    declarations.push(['greeks', 'fq.GreeksResult[]', perf.greeks(0)]);
    declarations.push(['rolling_greeks', 'fq.RollingGreeks', perf.rollingGreeks(0, 3, 0)]);
    declarations.push(['rolling_returns', 'fq.DatedSeries', perf.rollingReturns(0, 3)]);
    declarations.push(['drawdowns', 'fq.DrawdownEpisode[]', perf.drawdownDetails(0, 5)]);
    declarations.push(['period_stats', 'fq.PeriodStats', perf.periodStats(0, 'daily')]);
    declarations.push(['lookback', 'fq.LookbackReturns', perf.lookbackReturns('2024-01-08')]);
  } finally {
    perf.free();
  }

  // attribution
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/attribution/tests/fixtures/production_convertible_credit.json',
        import.meta.url
      ),
      'utf8'
    )
  );
  const params = {
    market_t0: fixture.market_t0,
    market_t1: fixture.market_t1,
    as_of_t0: fixture.as_of_t0,
    as_of_t1: fixture.as_of_t1,
    method: 'metrics_based',
  };
  declarations.push([
    'pnl_attribution',
    'fq.PnlAttribution',
    attribution.attributePnl(fixture.instrument, params),
  ]);

  // covenants
  const covenantTerms = (label) => ({
    label,
    scope: 'maintenance',
    test_frequency: { count: 3, unit: 'months' },
    is_active: true,
    cure_period_days: null,
    consequences: [],
  });
  const specs = covenants.covenantTemplate({
    kind: 'lbo_standard',
    debt_to_ebitda: {
      terms: covenantTerms('max_debt_ebitda'),
      metric_id: 'debt_to_ebitda',
      denominator_metric_id: 'ebitda',
      threshold: 5.0,
    },
    interest_coverage: {
      terms: covenantTerms('min_interest_coverage'),
      metric_id: 'interest_coverage',
      denominator_metric_id: 'interest_expense',
      threshold: 1.5,
    },
    fixed_charge_coverage: {
      terms: covenantTerms('min_fcc'),
      metric_id: 'fixed_charge_coverage',
      denominator_metric_id: 'fixed_charges',
      threshold: 1.2,
    },
    max_capex: {
      terms: covenantTerms('max_capex'),
      metric_id: 'capex',
      threshold: '10000000',
    },
    conflict_policy: {
      rate_increase: 'cumulative',
      cash_sweep: 'max_fraction',
      cash_trap: 'max_fraction',
      accelerate_maturity: 'earliest_date',
    },
  });
  const engine = covenants.CovenantEngine.fromJson(
    JSON.stringify({ specs: [specs[0]], breach_history: [], windows: [], waivers: [] })
  );
  try {
    engine.validate();
    declarations.push([
      'covenant_reports',
      'Record<string, fq.CovenantReport>',
      engine.evaluate({ debt_to_ebitda: 4.0, ebitda: 100.0 }, '2026-03-31', 'maintenance'),
    ]);
  } finally {
    engine.free();
  }

  // curve_fit: the diagnostics and the published curve of a two-cohort fit,
  // of which one cohort has no rows, plus the query and the table views.
  const duration = [1, 2, 3, 5, 8, 10];
  const currency = ['USD', 'EUR', 'USD', 'EUR', 'USD', 'EUR'];
  const curveSpec = curve_fit.modelSpecNew({
    schema: 'finstack_quant.curve_fit_spec/1',
    cohort: { mode: 'independent', column: 'rating', levels: ['A', 'BBB'] },
    response: { column: 'spread', transform: 'identity', unit: 'bp' },
    weights: { kind: 'raw', column: 'weight' },
    terms: [
      {
        kind: 'spline',
        name: 'base',
        x: 'duration',
        basis: 'natural_cubic',
        knots: { kind: 'fixed', values: [1, 5, 10] },
        scope: 'per_cohort',
        penalties: [{ kind: 'curvature', weight: 'lambda' }],
      },
      {
        kind: 'categorical',
        name: 'currency',
        column: 'currency',
        unseen: 'zero',
        scope: 'per_cohort',
        penalties: [{ kind: 'ridge', weight: 'ridge' }],
      },
    ],
    loss: { kind: 'huber', multiple: 1.345, floor: 0.5, burn_in: 3 },
    search: { kind: 'fixed', values: { lambda: { scalar: 1 }, ridge: { scalar: 0.5 } } },
    control: {
      tolerance: 1e-8,
      max_iterations: 200,
      min_pivot: 1e-10,
      feasibility_tolerance: 1e-9,
    },
    constraints: [],
  });
  const fittedCurve = curve_fit.fit(curveSpec, {
    row_count: 6,
    columns: [
      { name: 'rating', data: { type: 'string', values: duration.map(() => 'A') } },
      { name: 'duration', data: { type: 'float64', values: duration } },
      { name: 'currency', data: { type: 'string', values: currency } },
      {
        name: 'spread',
        data: {
          type: 'float64',
          values: duration.map((x, i) => 50 + 2 * x + (currency[i] === 'EUR' ? 4 : -4)),
        },
      },
      { name: 'weight', data: { type: 'float64', values: duration.map(() => 1) } },
    ],
  });
  const publishedCurve = fittedCurve.publish('2026-06-30');
  try {
    const diagnostics = fittedCurve.getDiagnostics();
    assert.deepEqual(
      diagnostics.cohorts.map((cohort) => cohort.outcome.status),
      ['converged', 'no_data']
    );
    declarations.push(['curve_spec', 'types.curve_fit.ModelSpec', curveSpec]);
    declarations.push(['curve_diagnostics', 'types.curve_fit.Diagnostics', diagnostics]);
    declarations.push([
      'published_curve',
      'types.curve_fit.PublishedCurve',
      JSON.parse(publishedCurve.toJson()),
    ]);
    declarations.push([
      'published_cohorts',
      'types.curve_fit.PublishedCohort[]',
      publishedCurve.cohorts,
    ]);
    declarations.push(['published_spec', 'types.curve_fit.ModelSpec', publishedCurve.spec]);
    declarations.push([
      'curve_query',
      'types.curve_fit.CurveQuery',
      { cohort: 'A', x: 4, levels: { currency: 'EUR' } },
    ]);
    declarations.push(['curve_rows', 'fq.TableEnvelope', publishedCurve.getCurveRows()]);
    declarations.push(['effect_rows', 'fq.TableEnvelope', publishedCurve.getEffectRows()]);
    const cohortRows = curve_fit.diagnosticsCohortRows(diagnostics);
    assert.deepEqual(cohortRows.columns.find((column) => column.name === 'status').data.values, [
      'converged',
      'no_data',
    ]);
    declarations.push(['cohort_rows', 'fq.TableEnvelope', cohortRows]);
    declarations.push([
      'constraint_rows',
      'fq.TableEnvelope',
      curve_fit.diagnosticsConstraintRows(JSON.stringify(diagnostics)),
    ]);
    declarations.push([
      'constraint_grid_rows',
      'fq.TableEnvelope',
      curve_fit.diagnosticsConstraintGridRows(diagnostics),
    ]);
  } finally {
    publishedCurve.free();
    fittedCurve.free();
  }

  // features
  declarations.push([
    'feature_values',
    'fq.FeatureValue[]',
    features.transformTimeseries(
      [1, 3, 6],
      ['ACME', 'ACME', 'ACME'],
      ['2026-01-01', '2026-01-02', '2026-01-03'],
      'diff'
    ),
  ]);

  // margin
  const discount = new core.DiscountCurve({
    id: 'USD-OIS',
    baseDate: '2025-01-01',
    knots: [0.0, 1.0, 4.0, 1.0],
    interp: 'log_linear',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });
  const hazard = core.HazardCurve.flat('HZ', '2025-01-01', 0.02, 0.4, 'act_365f');
  try {
    const xva = margin.computeBilateralXva(
      {
        as_of: '2025-01-01',
        currency: 'USD',
        basis: { kind: 'external', source_id: 'type-test', policy_id: 'unsecured' },
        dates: ['2025-01-01', '2026-01-01'],
        times: [0, 1],
        mtm_values: [1e6, 1e6],
        epe: [1e6, 1e6],
        ene: [0, 0],
        diagnostics: { market_roll_failures: 0, valuation_failures: 0, total_time_points: 2 },
      },
      hazard,
      hazard,
      discount,
      0.4,
      0.4,
      JSON.stringify({ funding_spread_bp: 50.0 })
    );
    assert.equal(typeof xva.meta.numeric_mode, 'string', 'XVA results carry their policy stamp');
    declarations.push(['xva', 'fq.XvaResult', xva]);
  } finally {
    discount.free();
    hazard.free();
  }

  // models
  declarations.push([
    'lvar_bangia',
    'fq.LvarBangiaScalar',
    models.liquidity.lvarBangia(-100_000, 1_000_000, 0.002),
  ]);
  assert.throws(
    () => models.factor.risk.evaluateRiskBudget(['A', 'B'], [60, 40], [1, 0], 100, 1.2),
    /portfolio_var must be nonpositive/
  );
  // Signed losses of 60 and 40 consume a budget of 100 assigned entirely to A.
  const budget = models.factor.risk.evaluateRiskBudget(['A', 'B'], [-60, -40], [1, 0], -100, 1.2);
  assert.deepEqual(budget, {
    portfolio_var: -100,
    utilization_threshold: 1.2,
    has_breach: true,
    total_overbudget: 40,
    positions: [
      {
        position_id: 'A',
        actual_component_var: -60,
        target_var_share: 1,
        target_component_var: 100,
        utilization: 0.6,
        excess: -40,
        breach: false,
      },
      {
        position_id: 'B',
        actual_component_var: -40,
        target_var_share: 0,
        target_component_var: 0,
        utilization: Infinity,
        excess: 40,
        breach: true,
      },
    ],
  });
  declarations.push(['risk_budget', 'fq.RiskBudgetResult', budget]);

  // portfolio: attribution results and a Monte Carlo valuation.
  const brinsonCfg = (start, end) => ({
    start,
    end,
    currency: 'USD',
    basis: {
      portfolio_series_id: 'PORT',
      benchmark_series_id: 'BENCH',
      return_policy: 'total_return',
      valuation: 'dirty settlement',
      fx: 'native USD',
      fees: 'net of fees',
    },
  });
  const sectors = JSON.stringify([
    {
      sector: 'A',
      portfolio_weight: '0.6',
      benchmark_weight: '0.4',
      portfolio_return: 0.05,
      benchmark_return: 0.06,
    },
    {
      sector: 'B',
      portfolio_weight: '0.4',
      benchmark_weight: '0.6',
      portfolio_return: 0.01,
      benchmark_return: 0.03,
    },
  ]);
  const brinsonCfg1 = brinsonCfg('2025-01-01', '2025-04-01');
  const brinsonCfg2 = brinsonCfg('2025-04-01', '2025-07-01');
  declarations.push([
    'brinson',
    'fq.BrinsonPeriodResult',
    portfolio.brinsonFachler(sectors, brinsonCfg1),
  ]);
  declarations.push([
    'brinsonLinked',
    'fq.CarinoLinkedAttribution',
    portfolio.brinsonLinked([
      { config: brinsonCfg1, sectors: JSON.parse(sectors) },
      { config: brinsonCfg2, sectors: JSON.parse(sectors) },
    ]),
  ]);
  declarations.push([
    'twrr',
    'fq.LinkedReturn',
    portfolio.twrrLinked(JSON.stringify([0.05, 0.03]), ['2024-01-01', '2024-07-01', '2025-01-01']),
  ]);
  const inputs = JSON.parse(readFileSync(BARRIER, 'utf8'));
  inputs.market.surfaces[0].expiries[0] = 0.2;
  const barrier = structuredClone(inputs.instrument);
  Object.assign(barrier.instrument.spec, {
    monitoring: { type: 'discrete', observation_dates: ['2026-05-29', '2026-06-30', '2026-07-30'] },
    monitoring_start_date: '2026-05-29',
    instrument_pricing_overrides: { model_config: { mc_paths: 256 } },
  });
  const book = JSON.stringify({
    id: 'mc_book',
    name: 'MC book',
    base_currency: 'USD',
    as_of: '2026-04-30',
    entities: { E: { id: 'E', name: null, meta: {} } },
    positions: [
      {
        position_id: 'BARRIER',
        entity_id: 'E',
        instrument_id: barrier.instrument.spec.id,
        instrument_spec: barrier.instrument,
        quantity: 1,
        unit: 'units',
      },
    ],
  });
  const barrierMarket = JSON.stringify(inputs.market);
  const valuation = portfolio.valuePortfolio(
    portfolio.Portfolio.fromSpec(book),
    core.MarketContext.fromJson(barrierMarket),
    false,
    []
  );
  assert.equal(
    typeof valuation.position_values.BARRIER.valuation_result.details.data.seed,
    'string'
  );
  declarations.push(['portfolio_valuation', 'fq.PortfolioValuation', valuation]);
  declarations.push([
    'scenario_revalue',
    'fq.ScenarioRevalueView',
    portfolio.applyScenarioAndRevalue(
      portfolio.Portfolio.fromSpec(book),
      JSON.stringify({ id: 's', operations: [] }),
      core.MarketContext.fromJson(barrierMarket)
    ),
  ]);

  // scenarios
  const up25 = { kind: 'curve_parallel_bp', curve_kind: 'discount', curve_id: 'USD-OIS', bp: 25 };
  const spec = scenarios.parseScenarioSpec(JSON.stringify({ id: 'up25', operations: [up25] }));
  assert.equal(spec.name, null, 'an absent name serializes as null');
  declarations.push(['scenario_spec', 'fq.ScenarioSpec', spec]);
  declarations.push([
    'application',
    'fq.ApplicationEnvelope',
    scenarios.applyScenario(spec, OIS_MARKET, AS_OF, undefined, [DEPOSIT]),
  ]);
  const hold = scenarios.parseScenarioSpec({
    id: 'hold_1m_up25',
    operations: [
      {
        kind: 'time_roll_forward',
        period: '1M',
        apply_shocks: true,
        roll_mode: 'calendar_days',
        policy: { fixings: 'project', volatility: 'preserve', carry: false, hazard_rolls: [] },
      },
      up25,
    ],
  });
  declarations.push([
    'horizon',
    'ReturnType<typeof fq.scenarios.computeHorizonReturn>',
    scenarios.computeHorizonReturn(DEPOSIT, OIS_MARKET, AS_OF, hold, {
      method: 'parallel',
      execution_policy: 'parallel',
      full_cross_attribution: false,
      residual_abs: 1,
      residual_fraction: 0.001,
    }),
  ]);

  // statements: a cell without a value states its status and reason.
  const results = new statements.Evaluator().evaluate(LAG_MODEL);
  assert.deepEqual(results.cells.lagged['2025Q1'], {
    status: 'unavailable',
    reason: 'missing_input',
    source: 'formula',
  });
  declarations.push(['statement_result', 'fq.StatementResult', results]);

  // statements_analytics: flat results restore non-finite values as numbers.
  const metrics = statements_analytics.backtestForecast([0.0, 0.0], [1.0, 2.0]);
  assert.equal(metrics.mape, null);
  assert.equal(metrics.smape, 200);
  assert.equal(metrics.mape_effective_n, 0);
  declarations.push(['forecast_metrics', 'fq.ForecastMetrics', metrics]);
  const explanation = statements_analytics.explainFormula(
    LAG_MODEL,
    JSON.stringify(results),
    'lagged',
    '2025Q2'
  );
  // The second quarter's lag reads the first quarter's revenue of 100.
  assert.equal(explanation.final_value, 100);
  declarations.push(['explanation', 'fq.Explanation', explanation]);
  declarations.push([
    'peer_stats',
    'fq.PeerStats',
    statements_analytics.peerStats([1.0, 2.0, 3.0, 4.0]),
  ]);

  // LboResult with its nullable members null (sizing only) and populated (a
  // funded deal that runs a check suite).
  const datedRequest = (commitment, checks) => ({
    ...PARITY_INPUTS.lbo_request,
    funding: { ...PARITY_INPUTS.lbo_request.funding, sponsor_commitment: commitment },
    checks,
  });
  const sizedLbo = statements_analytics.evaluateLbo(
    PARITY_INPUTS.lbo_model,
    datedRequest(null, null)
  );
  const fundedLbo = statements_analytics.evaluateLbo(
    PARITY_INPUTS.lbo_model,
    datedRequest(
      { amount: '320', currency: 'USD' },
      { suite: { kind: 'spec', spec: PARITY_INPUTS.lbo_check_suite }, required: true }
    )
  );
  assert.equal(sizedLbo.exit.funded_moic, null);
  assert.equal(sizedLbo.checks, null);
  assert.equal(fundedLbo.exit.funded_moic, 2.125);
  assert.equal(fundedLbo.checks.outcome, 'pass');
  declarations.push(['lbo_sized', 'types.statements_analytics.LboResult', sizedLbo]);
  declarations.push(['lbo_funded', 'types.statements_analytics.LboResult', fundedLbo]);
  // The request with each arm of its check-suite choice.
  declarations.push([
    'lbo_request_spec',
    'types.statements_analytics.LboRequest',
    datedRequest(null, {
      suite: { kind: 'spec', spec: PARITY_INPUTS.lbo_check_suite },
      required: true,
    }),
  ]);
  declarations.push([
    'lbo_request_lbo',
    'types.statements_analytics.LboRequest',
    PARITY_INPUTS.lbo_checked_request,
  ]);
  // The generated tagged endpoint union covers both valued and unavailable shocks.
  const dcfModel = {
    ...PARITY_INPUTS.dcf_model,
    source_snapshot: 'qualified-dcf-contract-forecast',
  };
  const evaluator = new statements.Evaluator();
  const market = new core.MarketContext();
  try {
    const day = dcfModel.periods.periods[0].start;
    const dcfResults = evaluator.evaluateWithMarket(dcfModel, market.toJson(), day, day);
    const lastPeriod = dcfModel.periods.periods.at(-1);
    const terminalDate = new Date(new Date(lastPeriod.end).valueOf() - 86400000)
      .toISOString()
      .slice(0, 10);
    const dcf = {
      cut: { as_of: day, observed_through: day, currency: 'USD' },
      inputs: {
        wacc: 0.1,
        terminal_value: { type: 'gordon_growth', stable_growth_rate: 0.02 },
        net_debt_override: 0.0,
      },
      projection: {
        terminal_date: terminalDate,
        normalized_annual_fcff: { kind: 'trailing_additive' },
        stable_growth_ceiling: 0.06,
      },
      options: {},
    };
    const report = statements_analytics.dcfSensitivityOnResults(dcfModel, dcfResults, dcf, {
      wacc: { low: '0.01', high: '0.01' },
      terminal: { parameter: 'stable_growth', shocks: { low: '0.01', high: '0.05' } },
    });
    assert.ok(report.pairs.some((pair) => pair.high.status === 'unavailable'));
    declarations.push(['dcf_shocks', 'types.statements_analytics.DcfShockReport', report]);
  } finally {
    evaluator.free();
    market.free();
  }

  typecheck(declarations);
});

test('portfolio materialization preserves the derived FX pair and currency references', () => {
  const { $defs } = schema.get('portfolio_materialization.schema.json', 'bundled');
  assert.equal($defs.CompositeSpec.properties.fx01_pair.anyOf[0].$ref, '#/$defs/FxPair');
  assert.equal($defs.FxPair.properties.base.$ref, '#/$defs/Currency');
});
