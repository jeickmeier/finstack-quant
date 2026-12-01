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

function validateEngineJson(engineJson) {
  const engine = covenants.CovenantEngine.fromJson(engineJson);
  try {
    engine.validate();
    return engine.toJson();
  } finally {
    engine.free();
  }
}

function evaluateEngineJson(engineJson, metricsJson, asOf) {
  const engine = covenants.CovenantEngine.fromJson(engineJson);
  try {
    return engine.evaluate(metricsJson, asOf);
  } finally {
    engine.free();
  }
}

test('covenants namespace exposes typed engine and template functions', () => {
  assert.equal(typeof covenants.CovenantEngine, 'function');
  assert.equal(typeof covenants.covenantTemplate, 'function');
});

test('covenant type inspection uses the Rust engine conventions', () => {
  const leverage = { max_debt_to_ebitda: { threshold: 4.25 } };
  const minimum = { custom: { metric: 'liquidity', test: { minimum: 1000 } } };
  const restriction = { negative: { restriction: 'prohibit new guarantees' } };

  assert.equal(covenants.covenantTypeDescriptionText(leverage), 'Debt/EBITDA <= 4.25x');
  assert.equal(covenants.covenantTypeId(leverage), 'max_debt_ebitda');
  assert.equal(covenants.covenantTypeBoundKind(leverage), 'at_most');
  assert.equal(covenants.covenantTypeBoundKind(minimum), 'at_least');
  assert.equal(covenants.covenantTypeBoundKind(restriction), null);
  assert.equal(covenants.covenantTypeGetThreshold(leverage), 4.25);
  assert.equal(covenants.covenantTypeGetThreshold(minimum), 1000);
  assert.equal(covenants.covenantTypeGetThreshold(restriction), null);
  assert.throws(() => covenants.covenantTypeBoundKind({ unknown_covenant: {} }));
});

test('covenants facade generates and evaluates template specs', () => {
  const specs = covenants.covenantTemplate({
    kind: 'lbo_standard',
    initial_leverage: 5.0,
    interest_coverage: 1.5,
    fixed_charge_coverage: 1.2,
    max_capex: 10_000_000.0,
  });
  const engine = JSON.stringify({
    specs: [specs[0]],
    breach_history: [],
    windows: [],
    waivers: [],
  });
  const canonical = validateEngineJson(engine);
  const reports = evaluateEngineJson(
    canonical,
    JSON.stringify({ debt_to_ebitda: 4.0 }),
    '2026-03-31'
  );

  // Structured object, not a JSON string and not an ES2015 Map: property
  // reads must resolve directly.
  assert.ok(!(reports instanceof Map), 'evaluate must not return an ES2015 Map');
  assert.equal(typeof reports, 'object');
  const report = reports.max_debt_ebitda;
  assert.equal(report.passed, true);
  assert.equal(report.headroom_raw, 1);
  assert.equal(report.headroom, 0.2);
  assert.equal(typeof report.covenant_type, 'string');
  assert.equal(typeof report.actual_value, 'number');
  assert.equal(typeof report.threshold, 'number');
  assert.ok(report.meta, 'report carries the results meta stamp');

  // Round-trips through JSON without collapsing to `{}` (the ES-Map regression).
  const roundTripped = JSON.stringify(reports);
  assert.ok(roundTripped.length > 2, `evaluate result must serialize: ${roundTripped}`);
  assert.equal(JSON.parse(roundTripped).max_debt_ebitda.passed, true);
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
  const spec = covenants.covenantTemplate({
    kind: 'lbo_standard',
    initial_leverage: 5,
    interest_coverage: 1.5,
    fixed_charge_coverage: 1.2,
    max_capex: 1000,
  })[0];
  spec.covenant.covenant_type = { max_net_debt_to_ebitda: { threshold: 4.5 } };
  spec.metric_id = 'net_debt_to_ebitda';
  spec.denominator_metric_id = 'ebitda';
  const engine = JSON.stringify({ specs: [spec] });
  for (const ebitda of [50, 0, -50]) {
    const reports = evaluateEngineJson(
      engine,
      JSON.stringify({ net_debt_to_ebitda: -1, ebitda }),
      '2026-03-31'
    );
    const report = reports[spec.covenant.label];
    assert.equal(report.passed, ebitda > 0);
    assert.equal(report.headroom != null, ebitda > 0);
    assert.equal(report.headroom_raw != null, ebitda > 0);
  }
  assert.throws(() =>
    evaluateEngineJson(engine, JSON.stringify({ net_debt_to_ebitda: -1 }), '2026-03-31')
  );
});

test('engine validation rejects overlapping amendments and invalid sweep fractions', () => {
  const spec = covenants.covenantTemplate({
    kind: 'lbo_standard',
    initial_leverage: 5,
    interest_coverage: 1.5,
    fixed_charge_coverage: 1.2,
    max_capex: 1000,
  })[0];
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
  spec.covenant.consequences = [{ cash_sweep: { sweep_percentage: 1.5 } }];
  assert.throws(() => validateEngineJson(JSON.stringify({ specs: [spec] })), /sweep/);
});

test('JSON metric-map errors come from the Rust parser (same text as Python)', () => {
  const spec = covenants.covenantTemplate({
    kind: 'lbo_standard',
    initial_leverage: 5.0,
    interest_coverage: 1.5,
    fixed_charge_coverage: 1.2,
    max_capex: 10_000_000.0,
  })[0];
  const engine = JSON.stringify({ specs: [spec] });
  for (const [metrics, message] of [
    [
      '{"debt_to_ebitda": true}',
      "Validation error: Metric 'debt_to_ebitda' must be a finite JSON number",
    ],
    ['[1,2]', 'Validation error: Invalid metric map JSON: invalid type: sequence'],
  ]) {
    assert.throws(
      () => evaluateEngineJson(engine, metrics, '2026-03-31'),
      (error) => error.kind === 'validation' && error.message.startsWith(message)
    );
  }
});

test('covenant engine accepts a typed standard template', () => {
  const engine = covenants.CovenantEngine.fromTemplate({
    kind: 'cov_lite',
    max_leverage: 7,
    max_senior_leverage: 4.5,
  });
  assert.ok(engine instanceof covenants.CovenantEngine);
});
