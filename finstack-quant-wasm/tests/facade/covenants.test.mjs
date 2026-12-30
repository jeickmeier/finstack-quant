/**
 * Covenants-namespace facade smoke tests.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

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
const init = facade.default;
const { covenants } = facade;

await init({ module_or_path: readFileSync(WASM_BG) });

const QUARTERLY = { count: 3, unit: 'months' };
const CONFLICT_POLICY = {
  rate_increase: 'cumulative',
  cash_sweep: 'max_fraction',
  cash_trap: 'max_fraction',
  accelerate_maturity: 'earliest_date',
};

function terms(label, scope = 'maintenance', curePeriodDays = null, consequences = []) {
  return {
    label,
    scope,
    test_frequency: QUARTERLY,
    is_active: true,
    cure_period_days: curePeriodDays,
    consequences,
  };
}

function lboTemplate() {
  return {
    kind: 'lbo_standard',
    debt_to_ebitda: {
      terms: terms('max_debt_ebitda'),
      metric_id: 'debt_to_ebitda',
      denominator_metric_id: 'ebitda',
      threshold: 5.0,
    },
    interest_coverage: {
      terms: terms('min_interest_coverage'),
      metric_id: 'interest_coverage',
      denominator_metric_id: 'interest_expense',
      threshold: 1.5,
    },
    fixed_charge_coverage: {
      terms: terms('min_fcc'),
      metric_id: 'fixed_charge_coverage',
      denominator_metric_id: 'fixed_charges',
      threshold: 1.2,
    },
    max_capex: {
      terms: terms('max_capex'),
      metric_id: 'capex',
      threshold: '10000000',
    },
    conflict_policy: CONFLICT_POLICY,
  };
}

function covLiteTemplate() {
  return {
    kind: 'cov_lite',
    total_leverage: {
      terms: terms('max_total_leverage', 'incurrence'),
      metric_id: 'total_leverage',
      denominator_metric_id: 'ebitda',
      threshold: 7.0,
    },
    senior_leverage: {
      terms: terms('max_senior_leverage', 'incurrence'),
      metric_id: 'senior_leverage',
      denominator_metric_id: 'ebitda',
      threshold: 4.5,
    },
    negative_restriction: {
      terms: terms('negative_debt', 'incurrence'),
      description: 'No additional senior debt',
    },
    conflict_policy: CONFLICT_POLICY,
  };
}

function validateEngineJson(engineJson) {
  const engine = covenants.CovenantEngine.fromJson(engineJson);
  try {
    engine.validate();
    return engine.toJson();
  } finally {
    engine.free();
  }
}

function evaluateEngineJson(engineJson, metricsJson, asOf, scope = 'maintenance') {
  const engine = covenants.CovenantEngine.fromJson(engineJson);
  try {
    return engine.evaluate(metricsJson, asOf, scope);
  } finally {
    engine.free();
  }
}

test('covenants namespace exposes typed engine and template functions', () => {
  assert.equal(typeof covenants.CovenantEngine, 'function');
  assert.equal(typeof covenants.covenantTemplate, 'function');
});

test('covenant type inspection uses the Rust engine conventions', () => {
  const leverage = { kind: 'max_debt_to_ebitda', threshold: 4.25 };
  const minimum = { kind: 'custom', metric: 'liquidity', test: { kind: 'minimum', value: '1000' } };
  const restriction = { kind: 'negative', restriction: 'prohibit new guarantees' };

  assert.equal(covenants.covenantTypeDescriptionText(leverage), 'Debt/EBITDA <= 4.25x');
  assert.equal(covenants.covenantTypeId(leverage), 'max_debt_ebitda');
  assert.equal(covenants.covenantTypeBoundKind(leverage), 'at_most');
  assert.equal(covenants.covenantTypeBoundKind(minimum), 'at_least');
  assert.equal(covenants.covenantTypeBoundKind(restriction), null);
  assert.equal(covenants.covenantTypeGetThreshold(leverage), 4.25);
  assert.equal(covenants.covenantTypeGetThreshold(minimum), '1000');
  assert.equal(covenants.covenantTypeGetThreshold(restriction), null);
  assert.throws(() => covenants.covenantTypeBoundKind({ kind: 'unknown_covenant' }));
});

test('covenants facade generates and evaluates template specs', () => {
  const specs = covenants.covenantTemplate(lboTemplate());
  const engine = JSON.stringify({
    specs: [specs[0]],
    breach_history: [],
    windows: [],
    waivers: [],
  });
  const canonical = validateEngineJson(engine);
  const reports = evaluateEngineJson(
    canonical,
    JSON.stringify({ debt_to_ebitda: 4.0, ebitda: 100.0 }),
    '2026-03-31',
    'maintenance'
  );

  // Structured object, not a JSON string and not an ES2015 Map: property
  // reads must resolve directly.
  assert.ok(!(reports instanceof Map), 'evaluate must not return an ES2015 Map');
  assert.equal(typeof reports, 'object');
  const report = reports.max_debt_ebitda;
  assert.equal(report.outcome, 'passed');
  assert.equal(report.headroom_raw, 1);
  assert.equal(report.headroom, 0.2);
  assert.equal(typeof report.covenant_type, 'string');
  assert.equal(typeof report.actual_value, 'number');
  assert.equal(typeof report.threshold, 'number');
  assert.equal(report.threshold_source, 'static');
  assert.equal(report.meta ?? null, null);

  // Round-trips through JSON without collapsing to `{}` (the ES-Map regression).
  const roundTripped = JSON.stringify(reports);
  assert.ok(roundTripped.length > 2, `evaluate result must serialize: ${roundTripped}`);
  assert.equal(JSON.parse(roundTripped).max_debt_ebitda.outcome, 'passed');
});

test('covenants facade rejects unknown validation fields', () => {
  const engine = JSON.stringify({
    specs: [],
    breach_history: [],
    windows: [],
    waviers: [],
  });

  assert.throws(() => validateEngineJson(engine), /unknown field/);
});

test('net cash requires a positive earnings denominator across the JSON bridge', () => {
  const spec = covenants.covenantTemplate(lboTemplate())[0];
  spec.covenant.covenant_type = { kind: 'max_net_debt_to_ebitda', threshold: 4.5 };
  spec.metric_id = 'net_debt_to_ebitda';
  spec.denominator_metric_id = 'ebitda';
  const engine = JSON.stringify({ specs: [spec] });
  for (const ebitda of [50, 0, -50]) {
    const reports = evaluateEngineJson(
      engine,
      JSON.stringify({ net_debt_to_ebitda: -1, ebitda }),
      '2026-03-31',
      'maintenance'
    );
    const report = reports[spec.covenant.label];
    if (ebitda > 0) {
      assert.equal(report.outcome, 'passed');
      assert.ok(report.headroom != null);
      assert.ok(report.headroom_raw != null);
    } else {
      assert.equal(report.outcome, 'indeterminate');
      assert.equal(report.indeterminate_reason, 'non_positive_denominator');
      assert.equal(report.headroom ?? null, null);
      assert.equal(report.headroom_raw ?? null, null);
    }
  }
  const missing = evaluateEngineJson(
    engine,
    JSON.stringify({ net_debt_to_ebitda: -1 }),
    '2026-03-31',
    'maintenance'
  );
  assert.equal(missing[spec.covenant.label].outcome, 'incomplete');
  assert.equal(missing[spec.covenant.label].missing_metric, 'metric:ebitda');
});

test('engine validation rejects overlapping amendments and invalid sweep fractions', () => {
  const spec = covenants.covenantTemplate(lboTemplate())[0];
  const waiver = {
    covenant_id: spec.covenant.label,
    effective_date: '2026-01-01',
    expiry_date: null,
    amended_threshold: 6,
    description: 'amendment',
  };
  assert.throws(
    () =>
      validateEngineJson(
        JSON.stringify({
          specs: [spec],
          waivers: [waiver, { ...waiver, effective_date: '2026-02-01' }],
        })
      ),
    /overlapping waivers/
  );
  spec.covenant.consequences = [{ kind: 'cash_sweep', sweep_fraction: '1.5' }];
  assert.throws(() => validateEngineJson(JSON.stringify({ specs: [spec] })), /sweep/);
});

test('JSON metric-map errors come from the Rust parser (same text as Python)', () => {
  const spec = covenants.covenantTemplate(lboTemplate())[0];
  const engine = JSON.stringify({ specs: [spec] });
  for (const [metrics, pattern] of [
    [
      '{"debt_to_ebitda": true}',
      /^Validation error: Metric 'debt_to_ebitda' must be a JSON number, exact decimal string, or Money object$/,
    ],
    ['{"debt_to_ebitda": "high"}', /is not a valid decimal/],
    ['[1,2]', /^Validation error: Invalid metric map JSON: expected a JSON object$/],
    [
      '{"debt_to_ebitda": 3.0, "debt_to_ebitda": 4.0}',
      /^Validation error: Invalid metric map JSON: .*duplicate/i,
    ],
    ['{"   ": 1.0}', /^Validation error: Metric key must not be empty$/],
  ]) {
    assert.throws(
      () => evaluateEngineJson(engine, metrics, '2026-03-31', 'maintenance'),
      (error) => error.kind === 'validation' && pattern.test(error.message)
    );
  }
});

test('covenants.schema exposes the compiled-in schema registry', () => {
  const index = covenants.schema.index();
  assert.equal(index.artifacts.length, 10);
  assert.ok(index.artifacts.some((row) => row.path.endsWith('covenant_engine.schema.json')));
  assert.equal(covenants.schema.get('covenant_engine.schema.json').title, 'CovenantEngine');
  assert.ok(covenants.schema.validate('covenant_engine.schema.json', {}).has_errors);
});

test('covenant engine accepts a typed standard template', () => {
  const engine = covenants.CovenantEngine.fromTemplate(covLiteTemplate());
  assert.ok(engine instanceof covenants.CovenantEngine);
});

test('CovenantEngine.fromJson validates directly without calling validate()', () => {
  const spec = covenants.covenantTemplate(lboTemplate())[0];
  const waiver = {
    covenant_id: spec.covenant.label,
    effective_date: '2026-01-01',
    expiry_date: null,
    amended_threshold: 6,
    description: 'amendment',
  };
  const isValidation = (pattern) => (error) =>
    error.kind === 'validation' && pattern.test(error.message);

  assert.throws(
    () =>
      covenants.CovenantEngine.fromJson(
        JSON.stringify({
          specs: [spec],
          waivers: [waiver, { ...waiver, effective_date: '2026-02-01' }],
        })
      ),
    isValidation(/overlapping waivers/)
  );

  const invalidSweepSpec = structuredClone(spec);
  invalidSweepSpec.covenant.consequences = [{ kind: 'cash_sweep', sweep_fraction: '1.5' }];
  assert.throws(
    () => covenants.CovenantEngine.fromJson(JSON.stringify({ specs: [invalidSweepSpec] })),
    isValidation(/sweep/)
  );

  assert.throws(
    () => covenants.CovenantEngine.fromJson(JSON.stringify({ specs: [spec, spec] })),
    isValidation(/duplicate|unique|max_debt_ebitda/i)
  );
});
