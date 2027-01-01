/**
 * Public-facade tests for structured calibration errors.
 *
 * Requires the wasm-pack web build: npm run build
 */

import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const PKG_DIR = join(__dirname, '..', '..', 'pkg');
const WASM_BG = join(PKG_DIR, 'finstack_quant_wasm_bg.wasm');
const EQUITY_VOL_EXAMPLE = join(
  __dirname,
  '..',
  '..',
  '..',
  'finstack-quant',
  'calibration',
  'examples',
  'market_bootstrap',
  '08_equity_vol_surface.json'
);

if (!existsSync(WASM_BG)) {
  throw new Error(
    `finstack-quant-wasm web build not found at ${WASM_BG}. Generate it with: npm run build`
  );
}

const facade = await import('../../index.js');
const { default: init, calibration, core, valuations } = facade;
await init({ module_or_path: readFileSync(WASM_BG) });

function captureError(operation) {
  try {
    operation();
  } catch (error) {
    return error;
  }
  assert.fail('operation must throw');
}

function assertStructuredError(error) {
  assert.equal(error.name, 'CalibrationEnvelopeError');
  assert.equal(typeof error.kind, 'string');
  assert.equal(typeof error.stage, 'string');
  assert.ok(error.step_id === undefined || typeof error.step_id === 'string');
  assert.ok(error.solver_diagnostics === undefined || typeof error.solver_diagnostics === 'object');
  assert.equal(typeof error.details, 'string');
  assert.deepEqual(error.cause, JSON.parse(error.details));
  assert.ok(Array.isArray(error.diagnostics));
  assert.deepEqual(error.diagnostics, error.cause.diagnostics ?? []);
}

function swapEnvelope(spread) {
  return {
    schema: 'finstack_quant.calibration/1',
    plan: {
      id: 'swap-spread',
      quote_sets: { quotes: ['USD-SWAP-2Y'] },
      settings: {},
      steps: [
        {
          id: 'USD-OIS',
          kind: 'discount',
          curve_id: 'USD-OIS',
          overnight_projection: { index_id: 'USD-SOFR-OIS', projection_curve_id: 'USD-OIS' },
          currency: 'USD',
          base_date: '2026-09-30',
          quote_set: 'quotes',
        },
      ],
    },
    market_data: [
      {
        kind: 'rate_quote',
        type: 'swap',
        id: 'USD-SWAP-2Y',
        index: 'USD-SOFR-OIS',
        pillar: { tenor: { count: 2, unit: 'years' } },
        rate: 0.04,
        spread_decimal: spread,
      },
    ],
  };
}

test('object calibration inputs reject non-finite optional spreads before JSON conversion', () => {
  for (const [spread, text] of [
    [NaN, 'NaN'],
    [Infinity, 'inf'],
    [-Infinity, '-inf'],
  ]) {
    for (const operation of [
      calibration.calibrate,
      calibration.validateCalibration,
      calibration.dryRun,
    ]) {
      // The Rust `json_text` boundary rejects a non-finite number before any JSON is built.
      assert.throws(
        () => operation(swapEnvelope(spread)),
        (error) => {
          assert.ok(error instanceof TypeError);
          assert.equal(error.kind, 'invalid_type');
          assert.match(
            error.message,
            new RegExp(
              `^(\\w+): \\1\\.market_data\\[0\\]\\.spread_decimal is ${text}, ` +
                'which JSON cannot represent$'
            )
          );
          return true;
        }
      );
    }
  }
});

test('object calibration inputs preserve finite and absent optional spreads', () => {
  for (const spread of [null, 0, 0.001, -0.001]) {
    const envelope = swapEnvelope(spread);
    const canonical = calibration.validateCalibration(envelope);
    assert.equal(canonical.market_data[0].spread_decimal, spread);
    assert.equal(calibration.calibrate(envelope).result.report.success, true);
  }
});

test('calibration is owned only by the calibration namespace', () => {
  for (const name of [
    'calibrate',
    'calibrateBermudanLmmBaseVol',
    'calibrateBermudanLmmBaseVolWithConfig',
    'dryRun',
    'validateCalibration',
  ]) {
    assert.equal(typeof calibration[name], 'function');
    assert.equal(valuations[name], undefined);
  }
});

test('calibrated final market restores through the reusable market handle', () => {
  const result = calibration.calibrate({
    schema: 'finstack_quant.calibration/1',
    plan: { id: 'market-round-trip', quote_sets: {}, steps: [], settings: {} },
  });
  const state = result.result.final_market;
  for (const input of [JSON.stringify(state), state]) {
    const market = core.MarketContext.fromJson(input);
    try {
      assert.deepEqual(JSON.parse(market.toJson()), state);
    } finally {
      market.free();
    }
  }
});

test('market re-ingestion rejects hierarchy nesting beyond canonical limits', () => {
  const result = calibration.calibrate({
    schema: 'finstack_quant.calibration/1',
    plan: { id: 'market-depth', quote_sets: {}, steps: [], settings: {} },
  });
  const state = result.result.final_market;
  let node = {};
  for (let level = 0; level < 50; level += 1) {
    node = { children: [{ name: `Level${level}`, node }] };
  }
  state.hierarchy = { roots: [{ name: 'Rates', node }] };
  assert.throws(
    () => core.MarketContext.fromJson(JSON.stringify(state)),
    (error) => {
      assert.equal(error.name, 'ContractValidationError');
      assert.equal(error.kind, 'validation');
      assert.equal(error.code, 'limit_exceeded');
      assert.match(error.message, /JSON depth.*96/);
      return true;
    }
  );
});

test('market re-ingestion requires an explicit supported schema version', () => {
  const result = calibration.calibrate({
    schema: 'finstack_quant.calibration/1',
    plan: { id: 'market-version', quote_sets: {}, steps: [], settings: {} },
  });
  const unversioned = { ...result.result.final_market };
  delete unversioned.schema_version;
  for (const state of [unversioned, { ...unversioned, schema_version: 2 }]) {
    assert.throws(
      () => core.MarketContext.fromJson(state),
      (error) => {
        assert.equal(error.name, 'ContractValidationError');
        assert.equal(error.kind, 'validation');
        assert.match(`${error.message} ${JSON.stringify(error.report ?? null)}`, /version/);
        return true;
      }
    );
  }
});

test('malformed calibration input exposes canonical ingestion details', () => {
  const error = captureError(() => calibration.validateCalibration('{ malformed'));

  assertStructuredError(error);
  assert.equal(error.kind, 'strict_load');
  assert.equal(error.stage, 'ingestion');
  assert.equal(error.step_id, undefined);
  assert.equal(error.solver_diagnostics, undefined);
  assert.equal(error.cause.category, 'strict_load');
});

test('every envelope entry point reports malformed JSON with the same parse diagnostic', () => {
  for (const name of ['calibrate', 'dryRun', 'validateCalibration']) {
    const error = captureError(() => calibration[name]('not json'));
    assertStructuredError(error);
    assert.equal(error.kind, 'strict_load', name);
    assert.equal(error.diagnostics[0].code, 'contract/parse-error', name);
    assert.equal(error.diagnostics[0].pointer, null, name);
  }
});

test('dryRun returns a structured report that can be serialized', () => {
  const envelope = {
    schema: 'finstack_quant.calibration/1',
    plan: {
      id: 'dry',
      quote_sets: {},
      settings: {},
      steps: [
        {
          id: 'discount_step',
          quote_set: 'missing_quotes',
          kind: 'discount',
          curve_id: 'USD-OIS',
          currency: 'USD',
          base_date: '2026-05-08',
        },
      ],
    },
  };
  const report = calibration.dryRun(envelope);
  assert.equal(typeof report, 'object');
  assert.equal(report.errors[0].kind, 'undefined_quote_set');
  assert.equal(report.dependency_graph.nodes[0].step_id, 'discount_step');
  assert.deepEqual(report, JSON.parse(JSON.stringify(report)));
});

test('unusable solver settings are rejected by validation and execution', () => {
  const EMPTY = JSON.parse(readFileSync(EQUITY_VOL_EXAMPLE, 'utf8'));
  for (const solver of [{ tolerance: 0 }, { tolerance: -1 }, { max_iterations: 0 }]) {
    const envelope = structuredClone(EMPTY);
    envelope.plan.settings.solver = solver;
    for (const name of ['calibrate', 'validateCalibration', 'dryRun']) {
      const error = captureError(() => calibration[name](envelope));
      assertStructuredError(error);
      assert.match(
        error.message,
        /solver (tolerance|max_iterations)/,
        `${name} ${JSON.stringify(solver)}`
      );
    }
  }
});

test('Hull-White calibration requires an explicit quoted-volatility fit budget', () => {
  const envelope = {
    schema: 'finstack_quant.calibration/1',
    plan: {
      id: 'hw-budget',
      quote_sets: { quotes: [] },
      settings: {},
      steps: [
        {
          id: 'hw',
          quote_set: 'quotes',
          kind: 'hull_white',
          curve_id: 'USD-OIS',
          currency: 'USD',
          base_date: '2025-01-01',
        },
      ],
    },
  };
  const error = captureError(() => calibration.validateCalibration(JSON.stringify(envelope)));
  assertStructuredError(error);
  assert.equal(error.stage, 'ingestion');
  assert.match(error.message, /fit_tolerance/);
});

test('cap/floor Hull-White inputs require index conventions and reject frequency overrides', () => {
  const envelope = {
    schema: 'finstack_quant.calibration/1',
    plan: {
      id: 'cap-conventions',
      quote_sets: { caps: [] },
      settings: {},
      steps: [
        {
          id: 'HW-CAPS',
          quote_set: 'caps',
          kind: 'cap_floor_hull_white',
          discount_curve_id: 'EUR-OIS',
          forward_curve_id: 'EUR-EURIBOR-3M',
          currency: 'EUR',
          base_date: '2026-09-30',
          fit_tolerance: 1e-4,
        },
      ],
    },
  };
  const missingIndex = captureError(() => calibration.dryRun(envelope));
  assertStructuredError(missingIndex);
  assert.match(missingIndex.message, /index_id/);

  envelope.plan.steps[0].index_id = 'EUR-EURIBOR-3M';
  const report = calibration.dryRun(envelope);
  assert.ok(Array.isArray(report.errors));
  assert.deepEqual(report, JSON.parse(JSON.stringify(report)));

  envelope.plan.steps[0].payment_frequency = 'quarterly';
  const override = captureError(() => calibration.dryRun(envelope));
  assertStructuredError(override);
  assert.match(override.message, /payment_frequency/);
});

test('step-scoped validation error keeps kind distinct from step id', () => {
  const envelope = {
    schema: 'finstack_quant.calibration/1',
    plan: {
      id: 'invalid-step',
      description: null,
      quote_sets: {},
      steps: [
        {
          id: 'discount_step',
          quote_set: 'missing_quotes',
          kind: 'discount',
          curve_id: 'USD-OIS',
          currency: 'USD',
          base_date: '2026-05-08',
        },
      ],
      settings: {},
    },
  };

  const error = captureError(() => calibration.calibrate(envelope));

  assertStructuredError(error);
  assert.equal(error.kind, 'undefined_quote_set');
  assert.equal(error.stage, 'ingestion');
  assert.equal(error.step_id, 'discount_step');
  assert.notEqual(error.kind, error.step_id);
  assert.equal(error.solver_diagnostics, undefined);
  assert.equal(error.cause.category, 'undefined_quote_set');
});

test('unacceptable SABR slices fail before a surface report exists', () => {
  const envelope = JSON.parse(readFileSync(EQUITY_VOL_EXAMPLE, 'utf8'));
  envelope.plan.settings.fail_on_bad_fit = true;
  envelope.plan.settings.vol_surface = { validation_tolerance: 1e-4 };

  const error = captureError(() => calibration.calibrate(envelope));

  assertStructuredError(error);
  assert.equal(error.kind, 'vol_surface');
  assert.equal(error.stage, 'target');
  assert.equal(error.step_id, 'AAPL-EQUITY-VOL-STEP');
  assert.match(
    error.message,
    /no deterministic SABR start fits every quote within native cap 0\.0001:/
  );
  assert.match(error.message, /SABR maximum native error .* cap 0\.0001, weighted norm/);
  assert.equal(error.solver_diagnostics, undefined);
});

test('surface acceptance uses the published grid rather than fitted SABR slices', () => {
  const envelope = JSON.parse(readFileSync(EQUITY_VOL_EXAMPLE, 'utf8'));
  envelope.plan.steps[1].target_strikes = [140, 180, 220];
  envelope.plan.settings.fail_on_bad_fit = true;
  envelope.plan.settings.vol_surface = { validation_tolerance: 0.001 };
  const error = captureError(() => calibration.calibrate(envelope));
  assertStructuredError(error);
  assert.equal(error.stage, 'solver');
  assert.equal(error.kind, 'solver_not_converged');
  assert.ok(error.solver_diagnostics.max_residual > 0.001);
  assert.equal(error.solver_diagnostics.tolerance, 0.001);
  assert.equal(typeof error.solver_diagnostics.iterations, 'number');
  assert.equal(typeof error.solver_diagnostics.worst_quote_id, 'string');
  assert.equal(typeof error.solver_diagnostics.worst_quote_residual, 'number');
  assert.deepEqual(error.solver_diagnostics, error.cause.solver_diagnostics);
});

test('parametric calibration rejects a separate discount curve', () => {
  const envelope = JSON.parse(readFileSync(EQUITY_VOL_EXAMPLE, 'utf8'));
  const discount = envelope.plan.steps[0];
  envelope.plan.steps = [
    discount,
    {
      id: 'NS',
      kind: 'parametric',
      curve_id: 'NS',
      model: 'ns',
      base_date: discount.base_date,
      discount_curve_id: discount.curve_id,
      quote_set: discount.quote_set,
    },
  ];
  const error = captureError(() => calibration.calibrate(envelope));
  assertStructuredError(error);
  assert.equal(error.stage, 'ingestion');
  assert.match(error.message, /discount_curve_id/);
});

test('discount solve settings reject the removed curve-shape keys', () => {
  for (const key of ['interp_style', 'extrapolation_policy']) {
    const error = captureError(() =>
      calibration.validateCalibration({
        schema: 'finstack_quant.calibration/1',
        plan: { id: 'p', steps: [], settings: { discount_curve: { [key]: 'linear' } } },
      })
    );
    assert.equal(error.name, 'CalibrationEnvelopeError');
    assert.equal(error.kind, 'strict_load');
    assert.match(error.message, new RegExp(`unknown field \`${key}\``));
  }
});

test('market freshness age is accepted as a plain number', () => {
  const envelope = {
    schema: 'finstack_quant.calibration/1',
    plan: { id: 'p', steps: [], settings: { market_freshness: { max_age_seconds: 3600 } } },
  };
  assert.deepEqual(calibration.dryRun(envelope).errors, []);
  const canonical = calibration.validateCalibration(envelope);
  assert.equal(canonical.plan.settings.market_freshness.max_age_seconds, 3600);
});

test('calibration configuration accepts nested solver settings and rejects flat shortcuts', () => {
  const envelope = JSON.parse(readFileSync(EQUITY_VOL_EXAMPLE, 'utf8'));
  envelope.plan.settings = { solver: { max_iterations: 64 } };
  assert.doesNotThrow(() => calibration.dryRun(envelope));
  for (const field of ['tolerance', 'max_iterations']) {
    envelope.plan.settings = { [field]: 1 };
    const error = captureError(() => calibration.dryRun(envelope));
    assertStructuredError(error);
    assert.match(error.message, new RegExp(field));
  }
});

test('dividend schedules use direct market-datum fields', () => {
  const datum = {
    kind: 'dividend_schedule',
    id: 'AAPL-DIVS',
    underlying: 'AAPL',
    currency: 'USD',
    share_basis: 'AAPL',
    events: [
      {
        event_id: 'Q1',
        ex_date: '2026-08-15',
        pay_date: '2026-08-15',
        amount: { amount: '0.25', currency: 'USD' },
      },
    ],
  };
  const envelope = {
    schema: 'finstack_quant.calibration/1',
    plan: { id: 'dividends', quote_sets: {}, steps: [] },
    market_data: [datum],
    prior_market: [],
  };
  const validated = calibration.validateCalibration(envelope);
  assert.deepEqual(validated.market_data, [datum]);
  assert.equal(calibration.calibrate(envelope).result.report.success, true);
  const { kind, ...schedule } = datum;
  envelope.market_data = [{ kind, schedule }];
  const error = captureError(() => calibration.validateCalibration(envelope));
  assertStructuredError(error);
  assert.match(error.message, /schedule/);
});

test('validated envelopes reject integers that structured JavaScript results cannot preserve', () => {
  const envelope =
    '{"schema":"finstack_quant.calibration/1","plan":{"id":"wide","steps":[],"settings":{"market_freshness":{"max_age_seconds":9007199254740993}}}}';
  assert.throws(
    () => calibration.validateCalibration(envelope),
    /can't be represented as a JavaScript number/
  );
  // Diagnostics do not echo the settings, so the same exact input remains valid for dry runs.
  assert.deepEqual(calibration.dryRun(envelope).errors, []);
});

test('base correlation requires its credit index', () => {
  const envelope = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/calibration/examples/market_bootstrap/05_cdx_base_correlation.json',
        import.meta.url
      ),
      'utf8'
    )
  );
  envelope.market_data = envelope.market_data.filter((datum) => datum.kind !== 'credit_index');
  const error = captureError(() => calibration.calibrate(envelope));
  assertStructuredError(error);
  assert.equal(error.kind, 'input');
  assert.equal(error.stage, 'preflight');
  assert.equal(error.step_id, 'CDX-NA-IG-46-BASE-CORR-STEP');
  assert.match(error.message, /CDX-NA-IG-46/);
});
