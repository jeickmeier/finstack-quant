import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { calibration, core } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const fixtures = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/data/calibration_wasm_parity.json', import.meta.url),
    'utf8'
  )
);

test('calibration result exposes Rust string sort order and a pricing market', () => {
  const envelope = structuredClone(fixtures.envelope);
  const [originalStep] = envelope.plan.steps;
  envelope.plan.steps = [
    { ...originalStep, id: '2' },
    {
      ...originalStep,
      id: '10',
      curve_id: 'USD-OIS-2',
      overnight_projection: {
        ...originalStep.overnight_projection,
        projection_curve_id: 'USD-OIS-2',
      },
    },
  ];
  const result = calibration.calibrate(envelope);
  assert.deepEqual(calibration.calibrationResultStepIds(result), ['10', '2']);
  const market = calibration.calibrationResultMarket(result);
  assert.ok(market instanceof core.MarketContext);
  assert.ok(market.contains('USD-OIS'));
  assert.ok(market.contains('USD-OIS-2'));
  assert.throws(
    () => calibration.calibrationResultMarket({ ...result, schema: 'incorrect' }),
    (error) => error.name === 'CalibrationEnvelopeError'
  );
});

test('calibration report accessors use the effective Rust solver settings', () => {
  const { report } = calibration.calibrate(fixtures.envelope).result;
  const reportWithDefaults = { ...report };
  delete reportWithDefaults.solver_config;
  assert.equal(calibration.calibrationReportSolverMaxIterations(reportWithDefaults), 100);
  assert.equal(calibration.calibrationReportSolverTolerance(reportWithDefaults), 1e-12);

  const reportWithOverrides = {
    ...report,
    solver_config: { max_iterations: 17, tolerance: 0.00001 },
  };
  assert.equal(calibration.calibrationReportSolverMaxIterations(reportWithOverrides), 17);
  assert.equal(calibration.calibrationReportSolverTolerance(reportWithOverrides), 0.00001);
  assert.throws(() =>
    calibration.calibrationReportSolverMaxIterations({
      ...report,
      solver_config: { max_iterations: 0 },
    })
  );
});

test('validation report validity uses the Rust structural-error check', () => {
  const valid = calibration.dryRun(fixtures.envelope);
  assert.equal(calibration.calibrationValidationReportIsValid(valid), true);

  const invalidEnvelope = structuredClone(fixtures.envelope);
  invalidEnvelope.plan.steps[0].quote_set = 'MISSING-QUOTE-SET';
  const invalid = calibration.dryRun(invalidEnvelope);
  assert.ok(invalid.errors.length > 0);
  assert.equal(calibration.calibrationValidationReportIsValid(invalid), false);
  assert.throws(() => calibration.calibrationValidationReportIsValid({ errors: [] }));
});

test('rate quote implied rate includes the futures convexity adjustment', () => {
  assert.equal(
    calibration.rateQuoteImpliedRate(fixtures.quotes.deposit),
    fixtures.quotes.deposit.rate
  );
  const quote = { ...fixtures.quotes.futures, convexity_adjustment: 0.0002 };
  assert.ok(Math.abs(calibration.rateQuoteImpliedRate(quote) - 0.0348) < 1e-12);
  assert.throws(() =>
    calibration.rateQuoteImpliedRate({ ...quote, price: Number.POSITIVE_INFINITY })
  );
});
