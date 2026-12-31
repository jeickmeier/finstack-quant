/**
 * Cross-host fixtures and entry-point tests for the `statements_analytics`
 * parity surface.
 *
 * The Python twin is `finstack-quant-py/tests/test_statements_wasm_parity.py`:
 * both hosts read the same inputs and assert the same pinned outputs.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  EXPECTED,
  INPUTS,
  Q1,
  Q2,
  assertMatches,
  facade,
  orNull,
  plain,
} from './statements_parity_support.mjs';

const { core, statements, statements_analytics: sa } = facade;
const MODEL = INPUTS.model;

function evaluate(model) {
  const evaluator = new statements.Evaluator();
  try {
    return evaluator.evaluate(model);
  } finally {
    evaluator.free();
  }
}

/** The shared capital-structure model and its evaluation on the shared market. */
function evaluatedCapitalStructure() {
  const evaluator = new statements.Evaluator();
  try {
    const model = INPUTS.capital_structure_model;
    return {
      model,
      results: evaluator.evaluateWithMarket(
        model,
        INPUTS.capital_structure_market,
        INPUTS.capital_structure_as_of,
        'full_snapshot'
      ),
    };
  } finally {
    evaluator.free();
  }
}

/** The shared dated buyout, with an optional sponsor commitment (USD) and exit multiple. */
function lbo(commitment, exitMultiple) {
  const request = structuredClone(INPUTS.lbo_request);
  if (commitment !== undefined) {
    request.funding.sponsor_commitment = {
      amount: commitment,
      currency: 'USD',
    };
  }
  if (exitMultiple !== undefined) {
    request.exit.multiple = exitMultiple;
  }
  return sa.evaluateLbo(INPUTS.lbo_model, request);
}

const valueOf = (model, node, period) =>
  orNull(statements.statementResultGet(evaluate(model), node, period));

test('statements_analytics matches the cross-host fixture', () => {
  const result = evaluate(MODEL);
  const capitalStructure = evaluatedCapitalStructure();
  const tracer = new sa.DependencyTracer(MODEL);

  const corkBuilder = new statements.ModelBuilder('cork');
  corkBuilder.periods('2025Q1..Q2');
  corkBuilder.valueScalar('cash', { [Q1]: 100.0, [Q2]: 120.0 });
  corkBuilder.valueScalar('inflow', { [Q1]: 0.0, [Q2]: 20.0 });
  const corkModel = corkBuilder.build();
  const corkResult = evaluate(corkModel);
  const corkscrew = new sa.CorkscrewExtension(INPUTS.corkscrew_config);
  const scorecard = new sa.CreditScorecardExtension(INPUTS.scorecard_config);
  const sourcedBuilder = statements.ModelBuilder.fromSpec(MODEL);
  sourcedBuilder.sourceSnapshot('accounts-2025');
  const sourced = sourcedBuilder.build();

  const rollBuilder = statements.ModelBuilder.fromSpec(MODEL);
  sa.addRollForward(rollBuilder, 'debt', ['revenue'], ['cogs'], 10.0);
  const rolled = rollBuilder.build();
  const vintageBuilder = statements.ModelBuilder.fromSpec(MODEL);
  sa.addVintageBuildup(vintageBuilder, 'book', 'revenue', [1.0, 0.5]);
  const vintage = vintageBuilder.build();
  const cashBuilder = statements.ModelBuilder.fromSpec(MODEL);
  sa.addNoiBuildup(cashBuilder, 'total_rev', ['revenue'], 'total_exp', ['cogs'], 'noi');
  sa.addNcfBuildup(cashBuilder, 'noi', ['cogs'], 'ncf');
  const ncf = cashBuilder.build();
  const rentBuilder = statements.ModelBuilder.fromSpec(MODEL);
  sa.addRentRoll(rentBuilder, [INPUTS.lease]);
  const rentRoll = rentBuilder.build();
  const propertyBuilder = statements.ModelBuilder.fromSpec(MODEL);
  sa.addPropertyOperatingStatement(propertyBuilder, [INPUTS.lease], [], ['cogs'], []);
  const property = propertyBuilder.build();

  const exposure = INPUTS.exposure;
  const schedule = INPUTS.pd_schedule;
  const stressed = [
    [0, 0],
    [1, 0.03],
    [2, 0.075],
    [3, 0.135],
  ];

  const dcfBuilder = new statements.ModelBuilder('dcf');
  dcfBuilder.periods('2025..2026');
  dcfBuilder.valueMoney('ufcf', {
    2025: { amount: '100', currency: 'USD' },
    2026: { amount: '110', currency: 'USD' },
  });
  dcfBuilder.withMeta('currency', 'USD');
  dcfBuilder.sourceSnapshot('qualified-dcf-forecast');
  const dcf = sa.evaluateDcf(dcfBuilder.build(), {
    cut: {
      as_of: '2025-01-01',
      observed_through: '2025-01-01',
      currency: 'USD',
    },
    inputs: {
      wacc: 0.1,
      terminal_value: { type: 'gordon_growth', stable_growth_rate: 0.02 },
      net_debt_override: 0.0,
    },
    projection: {
      terminal_date: '2026-12-31',
      normalized_annual_fcff: { kind: 'trailing_additive' },
    },
    options: {},
  });

  assert.throws(
    () => sa.runCorporateAnalysis(MODEL, { wacc: 0.1 }),
    (e) => e.kind === 'validation' && /unknown field.*wacc/.test(e.message)
  );
  const corporate = sa.runCorporateAnalysis(MODEL);

  const scenarioSet = INPUTS.scenario_set;
  const scenarioResults = sa.evaluateScenarioSet(MODEL, scenarioSet);
  const down = sa.scenarioResultsGet(scenarioResults, 'down');

  const sensitivity = sa.runSensitivity(MODEL, INPUTS.sensitivity_config);
  assert.throws(
    () => sa.sensitivityResultGetValue(sensitivity, 9, 'profit', Q2),
    (e) => e.kind === 'validation' && /scenario index 9 out of range/.test(e.message)
  );

  const actual = {
    tracer: {
      direct: tracer.directDependencies('margin'),
      all: tracer.allDependencies('margin'),
      dependents: tracer.dependents('revenue'),
      tree: tracer.dependencyTree('margin'),
      text: tracer.dependencyTreeText('margin'),
      detailed: tracer.dependencyTreeDetailedText(result, 'margin', Q1),
    },
    corkscrew: {
      config: corkscrew.config(),
      report: corkscrew.execute(corkModel, corkResult),
    },
    scorecard: {
      config: scorecard.config(),
      report: scorecard.execute(sourced, evaluate(sourced)),
    },
    templates: {
      'roll_forward.node_ids': statements.modelNodeIds(rolled),
      'roll_forward.end': [valueOf(rolled, 'debt_end', Q1), valueOf(rolled, 'debt_end', Q2)],
      'vintage.book': [valueOf(vintage, 'book', Q1), valueOf(vintage, 'book', Q2)],
      noi: [valueOf(ncf, 'noi', Q1), valueOf(ncf, 'noi', Q2)],
      ncf: [valueOf(ncf, 'ncf', Q1), valueOf(ncf, 'ncf', Q2)],
      'rent_roll.node_ids': statements.modelNodeIds(rentRoll),
      'property.node_ids': statements.modelNodeIds(property),
      'property.noi': [valueOf(property, 'noi', Q1), valueOf(property, 'noi', Q2)],
    },
    ecl: {
      stage: sa.classifyStage(exposure, 0.03, 0.02).stage,
      single: sa.computeEcl(exposure, schedule, 'stage1').ecl,
      lifetime: sa.computeEcl(exposure, schedule, 'stage2').ecl,
      weighted: sa.computeEclWeighted(
        exposure,
        [
          { id: 'base', weight: '0.6', pd_schedule: schedule },
          { id: 'stress', weight: '0.4', pd_schedule: stressed },
        ],
        'stage2'
      ).ecl,
    },
    dcf: {
      enterprise_value: Number(dcf.enterprise_value.amount),
      equity_value: Number(dcf.equity_value.amount),
      currency: dcf.enterprise_value.currency,
    },
    corporate: {
      node_count: Object.keys(corporate.statement.cells).length,
      equity: corporate.equity,
    },
    terminal_specs: [
      { type: 'gordon_growth', stable_growth_rate: 0.02 },
      { type: 'exit_multiple', multiple: 8.5 },
      {
        type: 'h_model',
        high_growth_rate: 0.08,
        stable_growth_rate: 0.02,
        half_life_years: 5.0,
      },
    ],
    scenario_diff: sa.scenarioDiff(scenarioResults, 'base', 'down', ['profit'], [Q2]),
    variance_bridge: sa.varianceBridge(result, down, 'profit', Q2, ['revenue'], 'base', 'down'),
    scenario_get: [
      statements.statementResultGet(down, 'profit', Q2),
      sa.scenarioResultsGet(scenarioResults, 'nope') === undefined,
    ],
    scenario_trace: sa.scenarioSetTrace(scenarioSet, 'down'),
    pl_summary_text: sa.plSummaryReportText(result, ['revenue', 'profit'], [Q1, Q2]),
    company_get: [
      orNull(sa.companyMetricsGet(INPUTS.subject, 'ebitda')),
      orNull(sa.companyMetricsGet(INPUTS.subject, 'rule_of_40')),
      orNull(sa.companyMetricsGet(INPUTS.subject, 'nope')),
    ],
    peer_accepts: INPUTS.universe.map((row) => sa.peerFilterAccepts(INPUTS.peer_filter, row)),
    peer_set: sa
      .peerSetFromUniverse(INPUTS.subject, INPUTS.universe, INPUTS.peer_filter, 'ltm')[0]
      .peers.map((row) => row.id),
    sensitivity: {
      config: {
        ...INPUTS.sensitivity_config,
        parameters: [
          ...INPUTS.sensitivity_config.parameters,
          {
            target: { kind: 'cell', node_id: 'cogs', period_id: Q2 },
            base_value: 50.0,
            perturbations: [45.0, 55.0],
          },
        ],
      },
      parameter_value: orNull(
        sa.sensitivityResultGetParameterValue(sensitivity, 0, `revenue@${Q2}`)
      ),
      parameter_missing: orNull(
        sa.sensitivityResultGetParameterValue(sensitivity, 0, `cogs@${Q2}`)
      ),
      value: orNull(sa.sensitivityResultGetValue(sensitivity, 0, 'profit', Q2)),
    },
    explanation_text: sa.explanationToText(sa.explainFormula(MODEL, result, 'profit', Q1)),
    forecast_summary: sa.forecastMetricsSummaryText(
      sa.backtestForecast([100.0, 110.0], [98.0, 112.0])
    ),
    // Execution cases for the comps statistics, the LBO and the DCF tornado
    // (audit finding F240). The empty and one-element samples pin the Rust
    // "no statistic" answers on both hosts.
    comps_stats: {
      peer_stats: INPUTS.comps_samples.map((sample) => orNull(sa.peerStats(sample))),
      percentile_rank: INPUTS.comps_samples.map((sample) => orNull(sa.percentileRank(sample, 2.5))),
      z_score: INPUTS.comps_samples.map((sample) => orNull(sa.zScore(sample, 2.5))),
    },
    // The record's worked example (STATEMENTS-ANALYTICS-VALUATION-03): uses 820, debt
    // proceeds 500, required sponsor cash 320. Sizing only, a 300 commitment (a 20 gap), a
    // 320 commitment (funded, 2.125x), and a 3x exit whose negative residual is floored.
    lbo: {
      sized: lbo(),
      short: lbo('300'),
      funded: lbo('320'),
      insolvent: lbo('320', '3'),
      // The LBO model check suite run by the dated request, on a dated variant of the
      // model the retired evaluator's check fixture used.
      checked: sa.evaluateLbo(INPUTS.lbo_checked_model, INPUTS.lbo_checked_request),
    },
    capital_structure_summary: {
      full_year: sa.capitalStructureSummary(capitalStructure.results, capitalStructure.model, {
        period: '2025Q4',
        ebitda_node: 'ebitda',
        cash_node: 'cash',
      }),
      short_window: sa.capitalStructureSummary(capitalStructure.results, capitalStructure.model, {
        period: '2025Q3',
        ebitda_node: 'ebitda',
      }),
    },
    relative_value_report: {
      full: sa.relativeValueReport(
        INPUTS.relative_value_subject,
        INPUTS.relative_value_universe,
        INPUTS.relative_value_config
      ),
      table_only: sa.relativeValueReport(
        INPUTS.relative_value_subject,
        INPUTS.relative_value_universe,
        INPUTS.relative_value_table_only_config
      ),
      partial_filter: sa.relativeValueReport(
        INPUTS.relative_value_subject,
        INPUTS.relative_value_universe,
        INPUTS.relative_value_partial_filter_config
      ),
    },
  };
  tracer.free();
  corkscrew.free();
  scorecard.free();
  // Q1 margin 60% falls inside the fixture's AAA band, 100 points, and management
  // scores AA, 90 points: 95 is an AA+, and one notch down makes it AA. Debt opens
  // at 10 and receives net inflows of 60 in Q1 and 70 in Q2.
  const score = actual.scorecard.report;
  assert.equal(score.total_score, 95);
  assert.equal(score.anchor_rating, 'AA+');
  assert.equal(score.rating, 'AA');
  assert.equal(score.minimum_check, 'passed');
  assert.equal(score.factors[0].value, 0.6);
  assert.deepEqual(actual.templates['roll_forward.end'], [70, 140]);
  // Quarterly midpoint worksheet. USD 400 loss severity, 5% annual EIR,
  // 2%, 3%, 4% annual default increments and a 60/40 baseline/stress mix.
  assertMatches(
    actual.ecl,
    {
      stage: 'stage1',
      single: 7.807926574140965,
      lifetime: 33.126146531106,
      weighted: 39.7513758373272,
    },
    'ECL'
  );
  assertMatches(plain(actual), EXPECTED.statements_analytics, 'statements_analytics');
});

test('capitalStructureSummary reads the LTM window and rejects a bad request', () => {
  const { model, results } = evaluatedCapitalStructure();
  const summary = sa.capitalStructureSummary(results, model, {
    period: '2025Q4',
    ebitda_node: 'ebitda',
    cash_node: 'cash',
  });
  assert.deepEqual(
    summary.tranches.map((tranche) => [tranche.id, tranche.rank, tranche.payment_class]),
    [
      ['SR-A', 0, '1L'],
      ['SR-B', 0, '1L'],
      ['SUB', 1, '2L'],
    ]
  );
  // 920,000 of debt over 100,000 + 110,000 + 120,000 + 130,000 of EBITDA.
  assert.equal(summary.total_leverage, 2);
  const table = sa.capitalStructureSummaryTable(summary);
  assert.deepEqual(
    table.columns.map((column) => column.name),
    [
      'id',
      'kind',
      'rank',
      'payment_class',
      'native_currency',
      'native_balance',
      'balance',
      'share_of_debt',
      'maturity',
      'rate_kind',
      'effective_rate',
      'cumulative_debt',
      'leverage',
      'net_leverage',
      'interest_coverage',
      'cash_interest_coverage',
      'ltm_interest',
      'ltm_cash_interest',
      'ltm_pik_interest',
      'commitment',
      'lc_outstanding',
      'undrawn_capacity',
      'utilization',
    ]
  );
  const tableCells = Object.fromEntries(
    table.columns.map((column) => [column.name, column.data.values])
  );
  assert.deepEqual(tableCells.id, ['SR-A', 'SR-B', 'SUB']);
  assert.deepEqual(tableCells.payment_class, ['1L', '1L', '2L']);
  assert.deepEqual(
    tableCells.leverage,
    summary.tranches.map((tranche) => tranche.leverage)
  );
  assert.deepEqual(
    summary.maturity_wall.map((bucket) => [bucket.year, bucket.amount.amount]),
    [
      [2029, '500000'],
      [2031, '420000'],
    ]
  );
  const short = sa.capitalStructureSummary(results, model, {
    period: '2025Q3',
    ebitda_node: 'ebitda',
  });
  assert.deepEqual(
    [short.ltm_periods_required, short.ltm_periods_found, short.total_leverage],
    [4, 3, null]
  );
  for (const request of [
    { period: '2025Q4', ebitda_node: 'nope' },
    { period: '2030Q1', ebitda_node: 'ebitda' },
    { period: '2025Q4', ebitda_node: 'ebitda', guess: true },
  ]) {
    assert.throws(
      () => sa.capitalStructureSummary(results, model, request),
      (error) => error.kind === 'validation'
    );
  }
});

test('relativeValueReport hands over the table, the scatter and the score', () => {
  const subject = INPUTS.relative_value_subject;
  const universe = INPUTS.relative_value_universe;
  const report = sa.relativeValueReport(subject, universe, INPUTS.relative_value_config);
  assert.deepEqual(
    report.companies.map((row) => [row.id, row.is_subject]),
    [
      ['SUBJ', true],
      ['P1', false],
      ['P2', false],
      ['P3', false],
      ['P4', false],
      ['P5', false],
    ]
  );
  assert.deepEqual([report.peer_count, report.excluded_count], [5, 1]);
  // 300 / 2.5; 1000 / 100; no P/E inputs.
  assert.deepEqual(report.companies[0].values, [120, 10, null]);
  const table = sa.relativeValueReportTable(report);
  const multiples = report.multiples.map((column) => column.multiple);
  assert.deepEqual(
    table.columns.map((column) => column.name),
    ['id', 'is_subject', ...multiples]
  );
  assert.deepEqual(table.columns[1].data.values, [true, false, false, false, false, false]);
  assert.deepEqual(
    table.columns[2].data.values,
    report.companies.map((row) => row.values[0])
  );
  assert.throws(
    () =>
      sa.relativeValueReportTable({
        ...report,
        multiples: [...report.multiples, report.multiples[0]],
      }),
    (error) => error.kind === 'validation'
  );
  const [regression, , disabled, unavailable] = report.dimensions;
  // y = 10 + 95x over the four pairs, so 105 at x = 1; P5 has no leverage and no point.
  assert.deepEqual(
    regression.points.map((point) => [point.company_id, point.is_subject]),
    [
      ['SUBJ', true],
      ['P1', false],
      ['P2', false],
      ['P3', false],
      ['P4', false],
    ]
  );
  assert.ok(Math.abs(regression.points[1].fitted_y - 105) < 1e-9);
  assert.equal(disabled.excluded_reason, 'zero_weight');
  assert.equal(unavailable.excluded_reason, 'no_subject_value');

  const tableOnly = sa.relativeValueReport(
    subject,
    universe,
    INPUTS.relative_value_table_only_config
  );
  assert.equal(tableOnly.composite, null);
  assert.equal(tableOnly.composite_excluded_reason, 'no_usable_dimension');
  assert.deepEqual(tableOnly.period_basis, { custom: 'FY2025E' });

  for (const config of [
    { period_basis: 'ltm', dimensions: [], multiples: [] },
    {
      period_basis: 'ltm',
      dimensions: [],
      multiples: ['ev_ebitda'],
      guess: true,
    },
    {
      filter: { gics_sector: ['energy'] },
      period_basis: 'ltm',
      dimensions: [],
      multiples: ['pe'],
    },
    {
      period_basis: 'ltm',
      dimensions: [{ label: 'bad', y_extractor: { named: 'oas_bp' }, weight: -1 }],
      multiples: [],
    },
  ]) {
    assert.throws(
      () => sa.relativeValueReport(subject, universe, config),
      (error) => error.kind === 'validation'
    );
  }
  assert.throws(
    () =>
      sa.relativeValueReport(subject, [{ id: 'TYPO', ebidta: 100 }], INPUTS.relative_value_config),
    (error) => error.kind === 'validation' && /ebidta/.test(error.message)
  );
});

test('plSummaryReport returns the Rust table of the text report', () => {
  const result = evaluate(MODEL);
  const table = sa.plSummaryReport(result, ['revenue', 'profit'], [Q1, Q2]);
  assert.ok(Array.isArray(table.columns) && table.columns.length > 0);
  assert.ok(JSON.stringify(table).includes('profit'));
  assert.throws(
    () => sa.plSummaryReport(result, ['revenue'], ['not-a-period']),
    (e) => e.kind === 'validation'
  );
});

test('validateScorecardConfig and the spec validators run the Rust checks', () => {
  assert.equal(sa.validateScorecardConfig(INPUTS.scorecard_config), undefined);
  const template = { ...INPUTS.scorecard_config.template, rating_scale: 'Martian' };
  assert.throws(
    () => sa.validateScorecardConfig({ ...INPUTS.scorecard_config, template }),
    (e) => e.kind === 'validation'
  );
  assert.equal(sa.internalScorecardTemplate().aggregation.kind, 'matrix');
  assert.equal(JSON.parse(sa.validateLeaseSpecJson(INPUTS.lease)).node_id, 'lease_a');
  assert.throws(
    () => sa.validateLeaseSpecJson({ ...INPUTS.lease, occupancy: 1.5 }),
    (e) => e.kind === 'validation'
  );
  const renewal = { term_periods: 4, probability: 0.5, rent_factor: 1.1 };
  assert.equal(JSON.parse(sa.validateRenewalSpecJson(renewal)).term_periods, 4);
  assert.throws(
    () => sa.validateRenewalSpecJson({ ...renewal, probability: 2 }),
    (e) => e.kind === 'validation'
  );
});

test('addRollForward opens at zero and the templates reject bad inputs', () => {
  const rollBuilder = statements.ModelBuilder.fromSpec(MODEL);
  sa.addRollForward(rollBuilder, 'debt', ['revenue'], ['cogs']);
  const rolled = rollBuilder.build();
  assert.equal(valueOf(rolled, 'debt_end', Q1), 60);
  const openingBuilder = statements.ModelBuilder.fromSpec(MODEL);
  sa.addRollForward(openingBuilder, 'debt', ['revenue'], ['cogs'], 10);
  assert.equal(valueOf(openingBuilder.build(), 'debt_end', Q1), 70);
  const invalidBuilder = statements.ModelBuilder.fromSpec(MODEL);
  assert.throws(
    () => sa.addRollForward(invalidBuilder, 'debt', ['revenue'], ['cogs'], '10'),
    (e) => e instanceof TypeError && e.kind === 'invalid_type'
  );
  assert.throws(
    () => sa.addRentRoll(statements.ModelBuilder.fromSpec(MODEL), []),
    (e) => e.kind === 'validation'
  );
  assert.throws(
    () => sa.addVintageBuildup(statements.ModelBuilder.fromSpec(MODEL), 'book', 'revenue', ['x']),
    (e) => e instanceof TypeError && e.kind === 'invalid_type'
  );
  const namedBuilder = statements.ModelBuilder.fromSpec(MODEL);
  sa.addRentRoll(namedBuilder, [INPUTS.lease], {
    rent_pgi_node: 'pgi',
    free_rent_node: 'free',
    vacancy_loss_node: 'vacancy',
    rent_effective_node: 'effective',
  });
  assert.ok(statements.modelNodeIds(namedBuilder.build()).includes('effective'));
});

test('classifyStage honours a StagingConfig and rejects bad PDs', () => {
  const strict = sa.classifyStage(INPUTS.exposure, 0.03, 0.02, INPUTS.staging_config);
  assert.equal(strict.stage, 'stage2');
  assert.throws(
    () => sa.classifyStage(INPUTS.exposure, 1.5, 0.02),
    (e) => e.kind === 'validation'
  );
  assert.throws(
    () => sa.classifyStage(INPUTS.exposure, 0.03, 0.02, { pd_delta_absolute: 0.005 }),
    (e) => e.kind === 'validation' && /missing field/.test(e.message)
  );
  const unrated = { ...INPUTS.exposure, current_rating: 'BB+', origination_rating: 'BBB' };
  assert.throws(
    () => sa.classifyStage(unrated, 0.02, 0.015),
    (e) => e.kind === 'validation' && /not on the staging rating scale/.test(e.message)
  );
  assert.throws(
    () => sa.computeEcl(INPUTS.exposure, INPUTS.pd_schedule, 'stage9'),
    (e) => e.kind === 'validation'
  );
  assert.throws(
    () => sa.computeEclWeighted(INPUTS.exposure, [], 'stage1'),
    (e) => e.kind === 'validation'
  );
});

test('peerSetFromUniverse takes the serde period basis', () => {
  const [custom, excluded] = sa.peerSetFromUniverse(
    INPUTS.subject,
    INPUTS.universe,
    INPUTS.peer_filter,
    { custom: 'FY2025E' }
  );
  assert.deepEqual(custom.period_basis, { custom: 'FY2025E' });
  assert.equal(custom.peers.length + excluded, INPUTS.universe.length);
  assert.throws(
    () => sa.peerSetFromUniverse(INPUTS.subject, INPUTS.universe, INPUTS.peer_filter, 'yearly'),
    (e) => e.kind === 'validation'
  );
});

test('DependencyTracer and the extensions reject malformed inputs', () => {
  assert.throws(
    () => new sa.DependencyTracer('{'),
    (e) => e.kind === 'validation'
  );
  const tracer = new sa.DependencyTracer(MODEL);
  assert.throws(
    () => tracer.dependencyTree('nope'),
    (e) => e.kind === 'not_found'
  );
  tracer.free();
  assert.throws(
    () => new sa.CorkscrewExtension({ accounts: [], surprise: true }),
    (e) => e.kind === 'validation'
  );
  assert.throws(
    () => new sa.CreditScorecardExtension({ period: '2025Q1' }),
    (e) => e.kind === 'validation'
  );
});

test('dated DCF reuses matching statements for its grid and coherent sample paths', () => {
  const day = '2024-12-31';
  const builder = new statements.ModelBuilder('qualified-dcf');
  builder.periods('2025..2025');
  builder.currency('USD');
  builder.sourceSnapshot('forecast-at-2024-close');
  const annual = { amount: '100', currency: 'USD' };
  builder.valueMoney('ufcf', { 2025: annual });
  const model = builder.build();
  const evaluator = new statements.Evaluator();
  const context = new core.MarketContext();
  try {
    const market = context.toJson();
    const results = evaluator.evaluateWithMarket(model, market, day, day);
    const request = {
      cut: { as_of: day, observed_through: day, currency: 'USD' },
      inputs: sa.dcfInputs({
        wacc: 0.1,
        terminal_value: { type: 'gordon_growth', stable_growth_rate: 0.02 },
        net_debt_override: 50,
      }),
      options: sa.dcfOptions({}),
      projection: {
        terminal_date: '2026-01-01',
        normalized_annual_fcff: { kind: 'authored', amount: annual },
        stable_growth_ceiling: 0.08,
      },
    };
    const value = sa.evaluateDcfFromResults(model, results, request);
    assert.deepEqual(sa.evaluateDcf(model, request, market), value);
    const shocked = sa.evaluateDcfWithSensitivity(
      model,
      request,
      {
        wacc: { low: '0.01', high: '0.01' },
        terminal: { parameter: 'stable_growth', shocks: { low: '0.005', high: '0.005' } },
      },
      market
    );
    assert.deepEqual(shocked.valuation, value);
    assert.equal(shocked.sensitivity.ok, true);
    assert.deepEqual(shocked.sensitivity.value.baseline_enterprise_value, value.enterprise_value);
    const [waccPair, growthPair] = shocked.sensitivity.value.pairs;
    assert.deepEqual([waccPair.parameter_id, growthPair.parameter_id], ['wacc', 'terminal_growth']);
    // ACT/365.25 Gordon worksheet: 100 due after 365 days, terminal
    // capitalized at day 366. Changes are USD vs the 10%/2% base.
    for (const [shock, change] of [
      [waccPair.low, 178.5611923531901],
      [waccPair.high, -138.88033495706213],
      [growthPair.low, -73.51502282070737],
      [growthPair.high, 83.31702586346773],
    ]) {
      assert.ok(Math.abs(Number(shock.change.amount) - change) < 1e-7);
    }
    const baseline = value.enterprise_value;
    assert.ok(Math.abs(Number(baseline.amount) - 1249.77910868) < 1e-7);
    const grid = sa.dcfSensitivityGrid(
      model,
      results,
      request,
      sa.dcfSensitivityGridSpec({
        wacc_values: [0.09, 0.1],
        terminal_values: [0.015, 0.02, 0.095],
      })
    );
    assert.deepEqual(
      grid.cells.map((row) => row.length),
      [3, 3]
    );
    assert.deepEqual(grid.cells[1][1].enterprise_value, baseline);
    for (const [i, j, pv] of [
      [0, 0, 1333.119057282671],
      [0, 1, 1428.340301035121],
      [1, 0, 1176.2640858612235],
      [1, 1, 1249.779108681931],
    ]) {
      assert.ok(Math.abs(Number(grid.cells[i][j].enterprise_value.amount) - pv) < 1e-7);
    }
    assert.ok(grid.cells.every((row) => row[2].status === 'unavailable'));
    // Gordon inversion of the same worksheet: equity 1,450 plus debt 50 is EV
    // 1,500, so TV = (EV - PV of the flow) grown to day 366 and
    // g = (0.1 TV - 100) / (TV + 100) = 3.33453252442%.
    const spec = sa.dcfGoalSeekSpec({
      driver: 'terminal_growth',
      target: 'equity_value',
      target_value: { amount: '1450', currency: 'USD' },
      target_tolerance: { amount: '0.0001', currency: 'USD' },
      driver_tolerance: 1e-12,
      max_iterations: 100,
    });
    assert.equal(spec.search, null);
    const implied = sa.dcfGoalSeek(model, request, spec, market);
    assert.ok(Math.abs(implied.solved_value - 0.0333453252442008) < 1e-10);
    assert.deepEqual(implied.achieved_value, implied.valuation.equity_value);
    // The request's 8% growth ceiling is below WACC less 10 bp.
    assert.deepEqual(implied.search, { kind: 'bracket', lower: -0.1, upper: 0.08 });
    assert.throws(
      () => sa.dcfGoalSeek(model, request, { ...spec, driver: 'exit_multiple' }),
      /uses a growth terminal value/
    );
    const shocks = sa.dcfSensitivityOnResults(model, results, request, {
      wacc: { low: '0.01', high: '0.02' },
      terminal: {
        parameter: 'stable_growth',
        shocks: { low: '0.005', high: '0.07' },
      },
    });
    const growth = shocks.pairs.find((pair) => pair.parameter_id === 'terminal_growth');
    assert.equal(growth.low.status, 'priced');
    assert.equal(growth.high.status, 'unavailable');
    assert.ok(Math.abs(growth.high.level - 0.09) < 1e-12);
    const paths = evaluator.evaluateMonteCarlo(
      model,
      {
        n_paths: 3,
        seed: '7',
        metrics: ['ufcf'],
        percentiles: [0.5],
        include_path_data: true,
      },
      market,
      day,
      day
    );
    const distribution = sa.evaluateDcfMonteCarlo(model, results, paths, request);
    assert.deepEqual(
      distribution.paths.map((row) => row.path_id),
      [0, 1, 2]
    );
    assert.ok(distribution.paths.every((row) => row.enterprise_value.amount === baseline.amount));
    context.insertPrice('NEW-QUOTE', 0.03);
    const otherPaths = evaluator.evaluateMonteCarlo(
      model,
      {
        n_paths: 3,
        seed: '7',
        metrics: ['ufcf'],
        percentiles: [0.5],
        include_path_data: true,
      },
      context.toJson(),
      day,
      day
    );
    assert.throws(
      () => sa.evaluateDcfMonteCarlo(model, results, otherPaths, request),
      /market snapshot/
    );
  } finally {
    context.free();
    evaluator.free();
    builder.free();
  }
});

test('statement credit scores use annual monetary sources and a string period', () => {
  const builder = new statements.ModelBuilder('score-annual');
  const evaluator = new statements.Evaluator();
  try {
    builder.periods('2025..2025');
    builder.currency('USD');
    for (const [node, amount] of Object.entries({
      total_assets: '1000',
      total_debt: '500',
      net_income: '75',
      current_assets: '200',
      current_liabilities: '125',
    })) {
      builder.valueMoney(node, { 2025: { amount, currency: 'USD' } });
    }
    const results = evaluator.evaluate(builder.build());
    const model = { model: 'zmijewski' };
    const score = sa.scoreStatement(results, '2025', model);
    // Zmijewski worksheet with ROA 7.5%, leverage 50%, current ratio 1.6.
    assert.ok(Math.abs(score.score - -1.828575) < 1e-12);
    const series = sa.scoreStatementSeries(results, [['2025', model]]);
    assert.deepEqual(series.periods, ['2025']);
    assert.deepEqual(series.scores, [score]);
    assert.deepEqual(sa.scoreSeries(['2025'], [score]), series);
    const table = sa.scoreSeriesTable(series);
    const columns = Object.fromEntries(table.columns.map(({ name, data }) => [name, data.values]));
    assert.deepEqual(columns.period, ['2025']);
    assert.deepEqual(columns.score, [score.score]);
    assert.deepEqual(columns.model_probability, [score.model_probability]);
    assert.throws(() => sa.scoreSeries(['2025', '2025'], [score, score]), /twice/);
    assert.throws(() => sa.scoreSeriesTable({ ...series, periods: [] }), /distinct fiscal period/);
    assert.throws(() => sa.scoreStatement(results, 2025, model), /period/);
    assert.throws(
      () => sa.scoreStatement(results, '2025Q4', model),
      /not present in the statement period plan/
    );
  } finally {
    evaluator.free();
    builder.free();
  }
});

test('computeImpairedEcl discounts dated recovery without a default curve', () => {
  const result = sa.computeImpairedEcl(
    {
      exposure_id: 'loan',
      carrying_amount_source: 'ledger',
      carrying_amount: { amount: '100', currency: 'USD' },
      reporting_date: '2025-01-01',
      effective_interest_rate: '0.10',
      recovery_day_count: 'act_365f',
    },
    {
      source_id: 'approved workout',
      amount: { amount: '88', currency: 'USD' },
      date: '2026-01-01',
    }
  );
  assert.equal(result.allowance.currency, 'USD');
  assert.ok(Math.abs(Number(result.allowance.amount) - 20) < 1e-10);
  assert.equal(result.recovery.source_id, 'approved workout');
  const table = sa.impairedEclResultTable(result);
  assert.equal(table.row_count, 1);
  const columns = Object.fromEntries(table.columns.map(({ name, data }) => [name, data.values]));
  assert.deepEqual(columns.currency, ['USD']);
  assert.deepEqual(columns.recovery_source, ['approved workout']);
  assert.deepEqual(columns.carrying_amount, [result.exposure.carrying_amount.amount]);
  assert.deepEqual(columns.allowance, [result.allowance.amount]);
  assert.deepEqual(columns.recovery_date, ['2026-01-01']);
});

test('weighted Stage 3 keeps measured recovery when another scenario is unavailable', () => {
  const money = (amount) => ({ amount, currency: 'USD' });
  const exposure = {
    exposure_id: 'weighted-loan',
    carrying_amount_source: 'ledger',
    carrying_amount: money('100'),
    reporting_date: '2025-01-01',
    effective_interest_rate: '0',
    recovery_day_count: 'act_365f',
  };
  const recovery = (amount) => ({
    source_id: 'approved-workout',
    amount: money(amount),
    date: '2026-01-01',
  });
  const base = { id: 'base', weight: '0.70', recovery: recovery('80') };
  const measured = sa.computeImpairedEclWeighted(exposure, [
    base,
    { id: 'stress', weight: '0.30', recovery: recovery('20') },
  ]);
  assert.equal(Number(measured.allowance.amount), 38);
  const partial = sa.computeImpairedEclWeighted(exposure, [
    base,
    { id: 'stress', weight: '0.30' },
    { id: 'ignored', weight: '0', recovery: recovery('-12') },
  ]);
  assert.equal(partial.allowance, null);
  assert.deepEqual(
    partial.outcomes.map((row) => row.status),
    ['measured', 'unavailable', 'zero_weight']
  );
  assert.equal(Number(partial.outcomes[0].weighted_allowance.amount), 14);
});

test('computed statement analytics properties use the canonical Rust operations', () => {
  assert.equal(
    sa.equityBridgeNetAdjustment({
      total_debt: 100,
      cash: 20,
      preferred_equity: 5,
      minority_interest: 7,
      non_operating_assets: 6,
      other_adjustments: [['asset', 3]],
    }),
    83
  );
  assert.equal(
    sa.eclScenarioOutcomeWeightedAllowance({
      id: 'zero',
      weight: '0',
      lgd_override: null,
      measurement: { status: 'zero_weight' },
    }),
    0
  );
  assert.equal(
    sa.eclScenarioOutcomeWeightedAllowance({
      id: 'missing',
      weight: '0.5',
      lgd_override: null,
      measurement: { status: 'unavailable', reason: 'missing PD' },
    }),
    undefined
  );
  assert.equal(
    sa.peerSetPeerCount({
      subject: { id: 'subject' },
      peers: [{ id: 'first' }, { id: 'second' }],
      period_basis: 'ltm',
    }),
    2
  );
  const flags = {
    watchlist: true,
    adverse_conditions: true,
    custom: ['internal'],
    bankruptcy: true,
    cross_default: true,
    other_default_evidence: ['workout'],
  };
  assert.deepEqual(sa.qualitativeFlagsActiveFlags(flags), [
    'watchlist',
    'adverse_conditions',
    'internal',
  ]);
  assert.deepEqual(sa.qualitativeFlagsActiveDefaultEvidence(flags), [
    'bankruptcy',
    'cross_default',
    'workout',
  ]);
  const dimension = {
    label: 'Valuation',
    weight: 1,
    y_extractor: { multiple: 'p_fcf' },
  };
  assert.equal(sa.scoringDimensionY(dimension), 'multiple:p_fcf');
  assert.equal(sa.scoringDimensionX(dimension), undefined);
  assert.equal(
    sa.scoringDimensionX({ ...dimension, x_extractor: { custom: 'portfolio_metric' } }),
    'custom:portfolio_metric'
  );
  const config = INPUTS.sensitivity_config;
  assert.equal(sa.sensitivityConfigParameterCount(config), config.parameters.length);
  const pctSpec = sa.parameterSpecWithPercentages('revenue', '2025Q2', 110, [-10, 10]);
  assert.equal(pctSpec.target.kind, 'cell');
  assert.equal(pctSpec.target.node_id, 'revenue');
  assert.equal(pctSpec.target.period_id, '2025Q2');
  assert.equal(pctSpec.base_value, 110);
  assert.deepEqual(pctSpec.pct_range, [-10, 10]);
  assert.equal(pctSpec.perturbations, undefined);
  assert.throws(() => sa.parameterSpecWithPercentages('revenue', '2025Q2', 0, [10]));
  assert.throws(() => sa.parameterSpecWithPercentages('revenue', '2025Q2', Number.NaN, [-10]));
  const path = sa.parameterSpecForecastPath('revenue', 'multiplicative_pct', [10]);
  const curve = sa.parameterSpecCurveParallelBp('USD-OIS', 'discount', [100]);
  assert.deepEqual(path.perturbations, [10]);
  assert.deepEqual(curve.perturbations, [100]);
  for (const { target } of [path, curve]) {
    assert.throws(() => sa.parameterSpecParameterKey({ target, base_value: 100, pct_range: [10] }));
  }
  assert.equal(sa.tornadoEntrySwing({ parameter_id: 'wacc', downside: 8, upside: -5 }), -13);
});

test('scenario names preserve the original JSON order for numeric names', () => {
  const scenarioSetJson = '{"scenarios":{"10":{},"2":{},"base":{}}}';
  assert.deepEqual(sa.scenarioSetNames(scenarioSetJson), ['10', '2', 'base']);
  assert.throws(() => sa.scenarioSetNames(JSON.parse(scenarioSetJson)), /string/i);

  const statement = JSON.stringify(evaluate(MODEL));
  const scenarioResultsJson = `{"10":${statement},"2":${statement},"base":${statement}}`;
  assert.deepEqual(sa.scenarioResultsNames(scenarioResultsJson), ['10', '2', 'base']);
  assert.throws(() => sa.scenarioResultsNames(JSON.parse(scenarioResultsJson)), /string/i);
});

// Host fixture pinned identically by the Rust request tests
// (`compute_ecl_applies_the_configured_lgd_methodology`,
// `compute_cecl_matches_the_engine_and_rejects_missing_evidence`) and
// finstack-quant-py/tests/test_statements_analytics_ecl.py.
const HOST_EXPOSURE = {
  id: 'host',
  currency: 'USD',
  ead: 100.0,
  lgd: 0.4,
  eir: 0.0,
  remaining_maturity_years: 2.0,
  ccf: 0.0,
};
const HOST_SCHEDULE = [
  [0.0, 0.0],
  [2.0, 0.2],
];

test('computeEcl applies the EclConfig LGD methodology', () => {
  const near = (actual, wanted) => assert.ok(Math.abs(actual - wanted) < 1e-12, `${actual}`);
  near(sa.computeEcl(HOST_EXPOSURE, HOST_SCHEDULE, 'stage2').ecl, 8.0);
  const pit = { bucket_width_years: 0.25, lgd_type: 'point_in_time' };
  near(sa.computeEcl(HOST_EXPOSURE, HOST_SCHEDULE, 'stage2', pit).ecl, 8.0);
  assert.throws(
    () => sa.computeEcl(HOST_EXPOSURE, HOST_SCHEDULE, 'stage2', {}),
    (e) => e.kind === 'validation' && /missing field/.test(e.message)
  );
  const ttc = { bucket_width_years: 0.25, lgd_type: 'through_the_cycle', ttc_lgd: 0.5 };
  near(sa.computeEcl(HOST_EXPOSURE, HOST_SCHEDULE, 'stage2', ttc).ecl, 10.0);
  near(sa.computeEcl(HOST_EXPOSURE, HOST_SCHEDULE, 'stage2', JSON.stringify(ttc)).ecl, 10.0);
  assert.throws(
    () =>
      sa.computeEclWeighted(
        HOST_EXPOSURE,
        [{ id: 'base', weight: '1', pd_schedule: HOST_SCHEDULE, lgd_override: 0.3 }],
        'stage2',
        ttc
      ),
    (e) => e.kind === 'validation' && /ThroughTheCycle|through/i.test(e.message)
  );
  const downturn = {
    bucket_width_years: 0.25,
    lgd_type: 'downturn',
    downturn_lgd: { method: { add_on_and_floor: { add_on: 0.1, floor: 0.0 } } },
  };
  near(sa.computeEcl(HOST_EXPOSURE, HOST_SCHEDULE, 'stage2', downturn).ecl, 10.0);
  assert.throws(
    () =>
      sa.computeEcl(HOST_EXPOSURE, HOST_SCHEDULE, 'stage2', {
        bucket_width_years: 0.25,
        lgd_type: 'downturn',
      }),
    (e) => e.kind === 'validation' && /downturn_lgd/.test(e.message)
  );
  assert.throws(
    () =>
      sa.computeEcl(HOST_EXPOSURE, HOST_SCHEDULE, 'stage2', {
        bucket_width_years: 0,
        lgd_type: 'point_in_time',
      }),
    (e) => e.kind === 'validation' && /bucket_width_years/.test(e.message)
  );
});

test('computeCecl matches the Rust values and rejects missing evidence', () => {
  const scenarios = [
    { id: 'base', weight: '0.75', pd_schedule: HOST_SCHEDULE },
    {
      id: 'down',
      weight: '0.25',
      pd_schedule: [
        [0.0, 0.0],
        [2.0, 0.4],
      ],
      lgd_override: 0.5,
    },
  ];
  const result = sa.computeCecl(HOST_EXPOSURE, scenarios);
  assert.ok(Math.abs(result.ecl - 11.0) < 1e-12, `${result.ecl}`);
  assert.equal(result.exposure_id, 'host');
  assert.equal(result.horizon, 2.0);
  assert.equal(result.methodology, 'pd_lgd_ead');

  const warmPolicy = {
    bucket_width_years: 0.25,
    forecast_horizon_years: 0,
    reversion_method: 'immediate',
    historical_annual_pd: 0,
    impaired_dpd_threshold: 90,
    impaired_qualitative_triggers_enabled: true,
    impaired_time_to_recovery_years: 0,
    discount_expected_losses: false,
    methodology: 'warm',
  };
  const warm = sa.computeCecl(HOST_EXPOSURE, [], {
    ...warmPolicy,
    warm_annual_loss_rate: 0.01,
  });

  assert.ok(Math.abs(warm.ecl - 2.0) < 1e-12, `${warm.ecl}`);
  assert.equal(warm.methodology, 'warm');

  assert.throws(
    () => sa.computeCecl(HOST_EXPOSURE, [{ id: 'base', weight: '1' }]),
    (e) => e.kind === 'validation' && /no PD schedule/.test(e.message)
  );
  assert.throws(
    () => sa.computeCecl(HOST_EXPOSURE, [], warmPolicy),
    (e) => e.kind === 'validation' && /warm_annual_loss_rate/.test(e.message)
  );
  const incomplete = { ...warmPolicy, warm_annual_loss_rate: 0.01 };
  delete incomplete.discount_expected_losses;
  assert.throws(
    () => sa.computeCecl(HOST_EXPOSURE, [], incomplete),
    (e) => e.kind === 'validation' && /missing field `discount_expected_losses`/.test(e.message)
  );
});

test('zero origination PD keeps the absolute staging test', () => {
  assert.equal(sa.classifyStage(HOST_EXPOSURE, 0.001, 0).stage, 'stage1');
  assert.equal(sa.classifyStage(HOST_EXPOSURE, 0.02, 0).stage, 'stage2');
});
