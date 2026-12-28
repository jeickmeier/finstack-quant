/**
 * Typed covenants surface: every entry point bound for Python parity, with
 * cross-host goldens.
 *
 * Each case computes one JSON value from fixed inputs. The values are pinned
 * in `golden/covenants_parity.json`, and
 * `finstack-quant-py/tests/test_covenants_wasm_parity.py` asserts the Python
 * twins against the same read-only contract. Independent threshold cases
 * below distinguish numerical decisions from host document agreement.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { covenants } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const GOLDEN = new URL('./golden/covenants_parity.json', import.meta.url);
const QUARTERLY = { count: 3, unit: 'months' };
const CONFLICT_POLICY = {
  rate_increase: 'cumulative',
  cash_sweep: 'max_fraction',
  cash_trap: 'max_fraction',
  accelerate_maturity: 'earliest_date',
};
const templateTerms = (label, scope = 'maintenance', curePeriodDays = null) => ({
  label,
  scope,
  test_frequency: QUARTERLY,
  is_active: true,
  cure_period_days: curePeriodDays,
  consequences: [],
});
const lboTemplate = () => ({
  kind: 'lbo_standard',
  debt_to_ebitda: {
    terms: templateTerms('max_debt_ebitda'),
    metric_id: 'debt_to_ebitda',
    denominator_metric_id: 'ebitda',
    threshold: 5.0,
  },
  interest_coverage: {
    terms: templateTerms('min_interest_coverage'),
    metric_id: 'interest_coverage',
    denominator_metric_id: 'interest_expense',
    threshold: 1.5,
  },
  fixed_charge_coverage: {
    terms: templateTerms('min_fcc'),
    metric_id: 'fixed_charge_coverage',
    denominator_metric_id: 'fixed_charges',
    threshold: 1.2,
  },
  max_capex: {
    terms: templateTerms('max_capex'),
    metric_id: 'capex',
    threshold: '10000000',
  },
  conflict_policy: CONFLICT_POLICY,
});
const covLiteTemplate = () => ({
  kind: 'cov_lite',
  total_leverage: {
    terms: templateTerms('max_total_leverage', 'incurrence'),
    metric_id: 'total_leverage',
    denominator_metric_id: 'ebitda',
    threshold: 7.0,
  },
  senior_leverage: {
    terms: templateTerms('max_senior_leverage', 'incurrence'),
    metric_id: 'senior_leverage',
    denominator_metric_id: 'ebitda',
    threshold: 4.5,
  },
  negative_restriction: {
    terms: templateTerms('negative', 'incurrence'),
    description: 'No additional senior debt',
  },
  conflict_policy: CONFLICT_POLICY,
});
const realEstateTemplate = () => ({
  kind: 'real_estate',
  min_dscr: {
    terms: templateTerms('min_dscr'),
    metric_id: 'dscr',
    denominator_metric_id: 'debt_service',
    threshold: 1.25,
  },
  min_debt_yield: {
    terms: templateTerms('min_debt_yield'),
    metric_id: 'debt_yield',
    denominator_metric_id: 'debt',
    threshold: 0.08,
  },
  max_ltv: {
    terms: templateTerms('max_ltv'),
    metric_id: 'ltv',
    denominator_metric_id: 'property_value',
    threshold: 0.65,
  },
  conflict_policy: CONFLICT_POLICY,
});
const projectFinanceTemplate = () => ({
  kind: 'project_finance',
  dscr_tiers: {
    metric_id: 'dscr',
    denominator_metric_id: 'debt_service',
    default_dscr: 1.15,
    default_terms: templateTerms('min_dscr_default'),
    lockup_dscr: 1.3,
    lockup_terms: templateTerms('min_dscr_lockup'),
  },
  min_liquidity: {
    terms: templateTerms('min_liquidity'),
    metric_id: 'liquidity',
    threshold: '5000000',
  },
  max_net_leverage: {
    terms: templateTerms('max_net_debt_ebitda'),
    metric_id: 'net_debt_to_ebitda',
    denominator_metric_id: 'ebitda',
    threshold: 4.0,
  },
  conflict_policy: CONFLICT_POLICY,
});

const leverage = (curePeriodDays = null) =>
  covenants.covenantNew(
    { kind: 'max_debt_to_ebitda', threshold: 4.5 },
    'max_leverage',
    'maintenance',
    QUARTERLY,
    true,
    curePeriodDays
  );
const leverageSpec = (curePeriodDays = null) => ({
  ...covenants.covenantSpecWithMetric(leverage(curePeriodDays), 'debt_to_ebitda'),
  denominator_metric_id: 'ebitda',
});
const series = [
  { date: '2026-06-30', metrics: { debt_to_ebitda: 4.8, ebitda: 100 } },
  { date: '2026-03-31', metrics: { debt_to_ebitda: 4.0, ebitda: 110 } },
  { date: '2026-09-30', metrics: { debt_to_ebitda: 4.4, ebitda: 105 } },
];
const detConfig = {
  scope: 'maintenance',
  mode: { kind: 'deterministic' },
  breach_probability_cutoff: null,
};
const analyticConfig = {
  scope: 'maintenance',
  mode: { kind: 'analytic', volatility: 0.2, reference_date: '2025-12-31' },
  breach_probability_cutoff: 0.2,
};
const mcConfig = {
  scope: 'maintenance',
  mode: {
    kind: 'monte_carlo',
    volatility: 0.2,
    reference_date: '2025-12-31',
    num_paths: 2000,
    seed: '7',
    antithetic: true,
  },
  breach_probability_cutoff: 0.2,
};

function withEngine(specs, body) {
  const engine = new covenants.CovenantEngine(specs);
  try {
    return body(engine);
  } finally {
    engine.free();
  }
}

const cases = {
  covenant_types: () => [
    { kind: 'max_debt_to_ebitda', threshold: 4.5 },
    { kind: 'min_interest_coverage', threshold: 2.0 },
    { kind: 'min_fixed_charge_coverage', threshold: 1.2 },
    { kind: 'max_total_leverage', threshold: 6.0 },
    { kind: 'max_senior_leverage', threshold: 4.0 },
    { kind: 'min_asset_coverage', threshold: 1.5 },
    { kind: 'negative', restriction: 'no additional senior debt' },
    { kind: 'affirmative', requirement: 'deliver audited financials within 90 days' },
    { kind: 'custom', metric: 'net_working_capital', test: { kind: 'minimum', value: '25' } },
    { kind: 'custom', metric: 'capex_to_sales', test: { kind: 'maximum', value: 0.08 } },
    { kind: 'basket', name: 'restricted_payments', limit: '5000000' },
    { kind: 'min_dscr', threshold: 1.25 },
    { kind: 'max_net_debt_to_ebitda', threshold: 3.5 },
    { kind: 'max_capex', threshold: '10000000' },
    { kind: 'min_liquidity', threshold: '2500000' },
    { kind: 'max_ltv', threshold: 0.65 },
    { kind: 'min_debt_yield', threshold: 0.08 },
  ],
  consequences: () => [
    { kind: 'default' },
    { kind: 'rate_increase', bp_increase: '200' },
    { kind: 'cash_sweep', sweep_fraction: '0.5' },
    { kind: 'block_distributions' },
    { kind: 'require_collateral', description: 'first lien on receivables' },
    { kind: 'accelerate_maturity', new_maturity: '2027-12-31' },
    { kind: 'draw_stop' },
    { kind: 'cash_trap', trap_fraction: '0.5', reserve_id: 'dsra' },
  ],
  covenant_modifiers: () => {
    const base = leverage();
    return [
      base,
      { ...base, cure_period_days: 30 },
      { ...base, cure_period_days: null },
      { ...base, consequences: [{ kind: 'rate_increase', bp_increase: '200' }] },
      { ...base, scope: 'incurrence' },
      {
        ...base,
        springing_condition: {
          metric_id: 'revolver_utilization',
          test: { kind: 'minimum', value: 0.35 },
        },
      },
    ];
  },
  spec_modifiers: () => {
    const netLeverage = {
      ...covenants.covenantSpecWithMetric(
        covenants.covenantNew(
          { kind: 'max_net_debt_to_ebitda', threshold: 3.5 },
          'max_net_leverage',
          'maintenance',
          QUARTERLY,
          true,
          null
        ),
        'net_debt'
      ),
      denominator_metric_id: 'ebitda',
    };
    const qualitative = covenants.covenantSpecQualitative(
      covenants.covenantNew(
        { kind: 'negative', restriction: 'no new liens' },
        'neg_liens',
        'maintenance',
        QUARTERLY,
        true,
        null
      )
    );
    const schedule = [
      ['2026-01-01', 4.5],
      ['2026-07-01', 4.0],
    ];
    return {
      qualitative,
      with_metric: [leverageSpec(), netLeverage],
      with_denominator_metric: { ...netLeverage, denominator_metric_id: 'adjusted_ebitda' },
      with_threshold_schedule: { ...leverageSpec(), threshold_schedule: schedule },
      threshold_for: ['2025-12-31', '2026-01-01', '2026-06-30', '2026-07-01'].map(
        (date) => covenants.thresholdScheduleThresholdFor(schedule, date) ?? null
      ),
    };
  },
  templates: () => [
    covenants.covenantTemplate(lboTemplate()),
    covenants.covenantTemplate(covLiteTemplate()),
    covenants.covenantTemplate(realEstateTemplate()),
    covenants.covenantTemplate(projectFinanceTemplate()),
  ],
  engine_evaluate: () =>
    withEngine(covenants.covenantTemplate(covLiteTemplate()), (engine) => ({
      pass: engine.evaluate(
        { total_leverage: 5.0, senior_leverage: 3.0, ebitda: 100.0 },
        '2026-03-31',
        'incurrence'
      ),
      breach: engine.evaluate(
        JSON.stringify({ total_leverage: 7.5, senior_leverage: 3.0, ebitda: 100.0 }),
        '2026-03-31',
        'incurrence'
      ),
      specs: engine.specs,
      waivers: engine.waivers,
      breach_history: engine.breachHistory,
    })),
  engine_track_waive_and_round_trip: () => {
    const engine = new covenants.CovenantEngine();
    try {
      engine.addSpec(leverageSpec(30));
      engine.validate();
      const breached = engine.evaluateAndTrack(
        { debt_to_ebitda: 5.0, ebitda: 100.0 },
        '2026-03-31',
        { kind: 'maintenance' }
      );
      const history = engine.breachHistory;
      const trackingLog = engine.trackingLog;
      engine.addWaiver({
        covenant_id: 'max_leverage',
        effective_date: '2026-06-01',
        expiry_date: null,
        amended_threshold: 5.5,
        description: 'amendment no. 1',
      });
      const amended = engine.evaluate(
        { debt_to_ebitda: 5.0, ebitda: 100.0 },
        '2026-06-30',
        'maintenance'
      );
      const restored = covenants.CovenantEngine.fromJson(engine.toJson());
      try {
        return {
          breached,
          history,
          tracking_log: trackingLog,
          amended,
          waivers: restored.waivers,
          engine: JSON.parse(restored.toJson()),
        };
      } finally {
        restored.free();
      }
    } finally {
      engine.free();
    }
  },
  engine_evaluate_series: () =>
    withEngine([leverageSpec()], (engine) => engine.evaluateSeries(series, 'maintenance')),
  forecast: () => ({
    deterministic: covenants.forecastCovenant(leverageSpec(), series, detConfig),
    stochastic: covenants.forecastCovenant(leverageSpec(), series, analyticConfig),
    monte_carlo: covenants.forecastCovenant(leverageSpec(), series, mcConfig),
    breaches: withEngine([leverageSpec()], (engine) =>
      covenants.forecastBreaches(engine, series, detConfig)
    ),
    breaches_stochastic: withEngine([leverageSpec()], (engine) =>
      covenants.forecastBreaches(engine, series, analyticConfig)
    ),
    with_scope: {
      scope: 'incurrence',
      mode: { kind: 'analytic', volatility: 0.2, reference_date: '2025-12-31' },
      breach_probability_cutoff: 0.05,
    },
  }),
};

test('leverage thresholds and an effective waiver determine the covenant decisions', () => {
  const { pass, breach } = cases.engine_evaluate();
  assert.equal(pass.max_total_leverage.outcome, 'passed');
  assert.equal(pass.max_total_leverage.headroom_raw, 2);
  assert.equal(breach.max_total_leverage.outcome, 'breached');
  assert.equal(breach.max_total_leverage.headroom_raw, -0.5);
  for (const reports of [pass, breach]) {
    assert.equal(reports.max_senior_leverage.outcome, 'passed');
    assert.equal(reports.max_senior_leverage.headroom_raw, 1.5);
    assert.equal(reports.negative.outcome, 'requires_external_assessment');
  }
  const { breached, amended } = cases.engine_track_waive_and_round_trip();
  assert.equal(breached.max_leverage.outcome, 'breached');
  assert.equal(breached.max_leverage.threshold, 4.5);
  assert.equal(amended.max_leverage.outcome, 'passed');
  assert.equal(amended.max_leverage.threshold, 5.5);
});

test('forecast probabilities match independent closed-form lognormal reference values', () => {
  // Closed-form lognormal upper-tail values for h=4.5, sigma=0.2, ref=2025-12-31,
  // ACT/365.25 (90, 181, 273 days) with b=(4.0, 4.8, 4.4), computed externally via erfc.
  const expected = [0.108224268666277, 0.650993781376768, 0.414328666868808];
  const { stochastic, monte_carlo: mc } = cases.forecast();
  expected.forEach((pRef, idx) => {
    assert.ok(Math.abs(stochastic.breach_probability[idx] - pRef) < 1e-12);
    assert.ok(mc.breach_probability_stderr[idx] > 0);
    assert.ok(Math.abs(mc.breach_probability[idx] - pRef) <= 4 * mc.breach_probability_stderr[idx]);
  });
});

const golden = JSON.parse(readFileSync(GOLDEN, 'utf8'));

for (const [name, compute] of Object.entries(cases)) {
  test(`covenants parity golden: ${name}`, () => {
    const actual = JSON.parse(JSON.stringify(compute()));
    assert.deepEqual(actual, golden[name]);
  });
}

test('covenants parity golden: file is complete', () => {
  assert.deepEqual(Object.keys(golden).sort(), Object.keys(cases).sort());
});

const kind = (expected, pattern) => (error) => {
  assert.ok(error instanceof Error, `expected an Error, got ${typeof error}: ${error}`);
  assert.equal(error.kind, expected, `kind of: ${error.message}`);
  assert.match(error.message, pattern);
  return true;
};

test('covenantTemplate expands each package and the engine agrees with the JSON bridge', () => {
  assert.equal(covenants.covenantTemplate(covLiteTemplate()).length, 3);
  const reTemplate = realEstateTemplate();
  const realEstate = covenants.covenantTemplate(reTemplate);
  assert.deepEqual(covenants.covenantTemplate(JSON.stringify(reTemplate)), realEstate);
  assert.deepEqual(
    realEstate.map((spec) => spec.covenant.covenant_type),
    [
      { kind: 'min_dscr', threshold: 1.25 },
      { kind: 'min_debt_yield', threshold: 0.08 },
      { kind: 'max_ltv', threshold: 0.65 },
    ]
  );
  withEngine(covenants.covenantTemplate(covLiteTemplate()), (engine) => {
    const metrics = { total_leverage: 5.0, senior_leverage: 3.0, ebitda: 100.0 };
    const reloaded = covenants.CovenantEngine.fromJson(engine.toJson());
    try {
      assert.deepEqual(
        engine.evaluate(metrics, '2026-03-31', 'incurrence'),
        reloaded.evaluate(metrics, '2026-03-31', 'incurrence')
      );
    } finally {
      reloaded.free();
    }
    assert.equal(engine.addSpec(leverageSpec()), undefined);
    assert.equal(engine.specs.length, 4);
  });
});

test('covenant errors are structured and Rust-owned', () => {
  const badCovLite = covLiteTemplate();
  badCovLite.total_leverage.threshold = -1;
  assert.throws(
    () => covenants.covenantTemplate(badCovLite),
    kind('validation', /finite|negative/i)
  );
  const badTypeCovLite = covLiteTemplate();
  badTypeCovLite.total_leverage.threshold = '7';
  assert.throws(
    () => covenants.covenantTemplate(badTypeCovLite),
    kind('validation', /Invalid CovenantTemplate JSON:.*invalid type/)
  );
  assert.throws(
    () => covenants.covenantTemplate({ kind: 'unitranche', max_leverage: 7 }),
    kind('validation', /unknown variant/)
  );
  assert.throws(
    () => covenants.covenantSpecQualitative({ ...leverage(), scope: 'sometimes' }),
    kind('validation', /Invalid Covenant JSON:.*unknown variant/)
  );
  assert.throws(
    () =>
      covenants.thresholdScheduleThresholdFor(
        [
          ['2026-01-01', 4.5],
          ['2026-01-01', 4.0],
        ],
        '2026-01-01'
      ),
    kind('validation', /Invalid ThresholdSchedule JSON:.*duplicate date 2026-01-01/)
  );
  assert.throws(
    () => new covenants.CovenantEngine('[]'),
    kind('invalid_type', /specs: expected an array/)
  );
  assert.throws(
    () => new covenants.CovenantEngine([{ covenant: 1 }]),
    kind('validation', /specs: invalid type/)
  );
  assert.throws(
    () => covenants.forecastCovenant(leverageSpec(), [], detConfig),
    kind('validation', /at least one dated row/)
  );
  assert.throws(
    () => covenants.forecastCovenant(leverageSpec(), [series[0], series[0]], detConfig),
    kind('validation', /duplicate date 2026-06-30/)
  );
  const missingFc = covenants.forecastCovenant(
    leverageSpec(),
    [{ date: '2026-03-31', metrics: {} }],
    detConfig
  );
  assert.deepEqual(missingFc.outcomes, ['incomplete']);
  assert.match(missingFc.missing_metrics[0], /debt_to_ebitda/);
  assert.throws(
    () =>
      covenants.forecastCovenant(leverageSpec(), series, {
        scope: 'maintenance',
        mode: { kind: 'analytic', reference_date: '2025-12-31' },
        breach_probability_cutoff: 0.2,
      }),
    kind('validation', /volatility/)
  );
  assert.throws(
    () =>
      covenants.forecastCovenant(leverageSpec(), series, {
        scope: 'maintenance',
        mode: { kind: 'analytic', volatility: 0.2 },
        breach_probability_cutoff: 0.2,
      }),
    kind('validation', /reference_date/)
  );
  withEngine([leverageSpec()], (engine) => {
    const missing = engine.evaluate({}, '2026-03-31', 'maintenance');
    assert.equal(missing.max_leverage.outcome, 'incomplete');
    assert.equal(missing.max_leverage.missing_metric, 'metric:debt_to_ebitda');
    assert.throws(
      () => engine.evaluate({ debt_to_ebitda: 'high', ebitda: 100 }, '2026-03-31', 'maintenance'),
      kind('validation', /is not a valid decimal/)
    );
    assert.throws(
      () =>
        engine.evaluateAndTrack({ debt_to_ebitda: 5, ebitda: 100 }, '2026-03-31', {
          kind: 'both',
        }),
      kind('validation', /unknown variant/)
    );
    assert.throws(
      () =>
        engine.evaluateAndTrack({ debt_to_ebitda: 5, ebitda: 100 }, '2026-03-31', {
          kind: 'incurrence',
        }),
      kind('validation', /action_id/)
    );
    assert.equal(engine.breachHistory.length, 0);
    const missingSeries = engine.evaluateSeries(
      [{ date: '2026-03-31', metrics: {} }],
      'maintenance'
    );
    assert.equal(missingSeries[0].reports.max_leverage.outcome, 'incomplete');
    assert.equal(missingSeries[0].reports.max_leverage.missing_metric, 'metric:debt_to_ebitda');
    assert.throws(
      () => engine.addWaiver({ covenant_id: 'x' }),
      kind('validation', /missing field `effective_date`/)
    );
  });
  assert.throws(
    () =>
      withEngine([leverageSpec(), leverageSpec()], (engine) =>
        engine.evaluate({ debt_to_ebitda: 4, ebitda: 100 }, '2026-03-31', 'maintenance')
      ),
    kind('validation', /max_leverage/)
  );
});
