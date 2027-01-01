/**
 * Facade tests for the free-function twins of the Python calibration classes
 * and the direct Hull-White calibrators (parity slice P3).
 *
 * Wire documents come from
 * `finstack-quant-py/tests/data/calibration_wasm_parity.json`, which holds the
 * Python outputs for the same inputs and is asserted by
 * `finstack-quant-py/tests/test_calibration_wasm_parity.py`, so each case is a
 * cross-host fixture: both hosts call the same Rust entry point.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { calibration, core, models, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const PARITY = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/data/calibration_wasm_parity.json', import.meta.url),
    'utf8'
  )
);
const REPLAY_PIN = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/data/cds_quote_replay_pin.json', import.meta.url),
    'utf8'
  )
);
const HW = PARITY.hull_white;
// Independent flat 3% worksheet. Discount semiannual caplets after the first
// reset, then bisect HW sigma at kappa 0.03 against Bachelier premiums per
// unit of 0.00101401294787925, 0.00434660470992977 and 0.0201685076723774.
// Price each gross forward ratio as a lognormal option under its end measure.
// Relative tolerances cover solver termination and native/WASM precision.
const strip = [0.007000194715323116, 0.008215619739868077, 0.009015288576903608];

function studentTFixture(name) {
  return JSON.parse(
    readFileSync(
      new URL(`../../../finstack-quant/valuations/credit/tests/fixtures/${name}`, import.meta.url)
    )
  );
}

test('Student-t calibration propagates an unresolved tranche marginal', () => {
  const envelope = studentTFixture('student_t_unresolved_calibration.json');
  assert.throws(() => calibration.calibrate(envelope), /marginal quadrature unresolved/);
});

const BASE = '2026-05-08';
const plain = (value) => JSON.parse(JSON.stringify(value));
const close = (actual, expected, rel, label) =>
  assert.ok(
    Math.abs(actual - expected) <= rel * Math.abs(expected),
    `${label}: ${actual} vs ${expected}`
  );
const validation = (error) => error.name === 'FinstackError' && error.kind === 'validation';

const discountCurve = () =>
  new core.DiscountCurve({
    id: HW.curve.id,
    baseDate: HW.curve.base_date,
    knots: HW.curve.knots,
    interp: 'monotone_convex',
    extrapolation: 'extend',
    dayCount: HW.curve.day_count,
  });

test('rateQuoteDeposit builds the Python RateQuote.deposit object', () => {
  assert.deepEqual(
    plain(calibration.rateQuoteDeposit('D3M', 'USD-SOFR-OIS', '3M', 0.052)),
    PARITY.quotes.deposit
  );
  assert.deepEqual(
    plain(
      calibration.rateQuoteDeposit(
        'D3M',
        'USD-SOFR-OIS',
        { tenor: { count: 3, unit: 'months' } },
        0.052
      )
    ),
    PARITY.quotes.deposit
  );
  assert.throws(() => calibration.rateQuoteDeposit('D', 'USD-SOFR-OIS', 'soon', 0.05), validation);
  assert.throws(
    () => calibration.rateQuoteDeposit('D', 'USD-SOFR-OIS', '3M', '0.05'),
    (error) => error.kind === 'invalid_type'
  );
});

test('rateQuoteFra builds the Python RateQuote.fra object', () => {
  assert.deepEqual(
    plain(calibration.rateQuoteFra('F', 'USD-SOFR-OIS', '3M', '6M', 0.05)),
    PARITY.quotes.fra
  );
});

test('rateQuoteFutures defaults the convexity adjustment in Rust', () => {
  assert.deepEqual(
    plain(calibration.rateQuoteFutures('FUT', 'CME:SR3', '2026-09-15', 96.5)),
    PARITY.quotes.futures
  );
  assert.equal(
    calibration.rateQuoteFutures('FUT', 'CME:SR3', '2026-09-15', 96.5, 0.0002).convexity_adjustment,
    0.0002
  );
  assert.throws(
    () => calibration.rateQuoteFutures('FUT', 'CME:SR3', '15/09/2026', 96.5),
    validation
  );
});

test('rateQuoteSwap builds the Python RateQuote.swap object', () => {
  assert.deepEqual(
    plain(calibration.rateQuoteSwap('S5', 'USD-SOFR-OIS', '5Y', 0.045)),
    PARITY.quotes.swap
  );
  assert.deepEqual(
    plain(calibration.rateQuoteSwap('S5d', 'USD-SOFR-OIS', '2031-05-08', 0.045, 0.001)),
    PARITY.quotes.swap_dated
  );
});

test('cdsQuoteParSpread builds the Python CdsQuote.par_spread object', () => {
  assert.deepEqual(
    plain(calibration.cdsQuoteParSpread('ACME-5Y', 'ACME', 'USD', 'isda_na', '5Y', 80.0, 0.4)),
    PARITY.quotes.par_spread
  );
  assert.throws(
    () => calibration.cdsQuoteParSpread('C', 'ACME', 'USD', 'not_a_clause', '5Y', 80.0, 0.4),
    validation
  );
});

test('cdsQuoteUpfront validates typed parameters and preserves the quoted payment basis', () => {
  const params = {
    id: 'ACME-5Y-U',
    entity: 'ACME',
    convention: { currency: 'USD', doc_clause: 'isda_na' },
    pillar: { tenor: { count: 5, unit: 'years' } },
    coupon_bp: 100.0,
    upfront_fraction: 0.01,
    upfront_basis: 'clean',
    recovery_rate: 0.4,
  };
  assert.deepEqual(plain(calibration.cdsQuoteUpfront(params)), PARITY.quotes.upfront);
  assert.throws(() => calibration.cdsQuoteUpfront({ ...params, upfront_pct: 0.01 }), validation);
  assert.throws(
    () => calibration.cdsQuoteUpfront(JSON.stringify(params)),
    (error) => error.name === 'TypeError' && error.kind === 'invalid_type'
  );
  assert.throws(() => calibration.cdsQuoteUpfront({ ...params, type: 'cds_upfront' }), validation);
  assert.throws(() => calibration.cdsQuoteUpfront({ ...params, coupon_bp: 125.0 }), validation);
  const paidAtSettlement = calibration.cdsQuoteUpfront({
    ...params,
    upfront_fraction: -0.01,
    upfront_basis: 'actual_cash',
  });
  assert.equal(paidAtSettlement.upfront_basis, 'actual_cash');
  assert.equal(paidAtSettlement.upfront_fraction, -0.01);
});

test('volQuoteOptionVol matches the shared fixture', () => {
  assert.deepEqual(
    plain(calibration.volQuoteOptionVol('O', 'AAPL', '2027-05-08', 155.0, 0.28)),
    PARITY.quotes.option_vol
  );
});

test('volQuoteSwaptionVol defaults the convention in Rust and requires the quote type', () => {
  assert.deepEqual(
    plain(
      calibration.volQuoteSwaptionVol('SV', '2027-05-08', '2032-05-08', 0.04, 0.0072, 'normal')
    ),
    PARITY.quotes.swaption_vol
  );
  // The quote type decides the unit of `vol`, so omitting it is an error.
  assert.throws(() =>
    calibration.volQuoteSwaptionVol('SV', '2027-05-08', '2032-05-08', 0.04, 0.0072)
  );
});

test('volQuoteCapFloorVol builds the Python VolQuote.cap_floor_vol object', () => {
  assert.deepEqual(
    plain(
      calibration.volQuoteCapFloorVol('CF', '2027-05-08', 0.04, 0.0072, 'normal', false, false)
    ),
    PARITY.quotes.cap_floor_vol
  );
  assert.equal(
    calibration.volQuoteCapFloorVol('CF', '2027-05-08', 0.04, 0.0072, 'normal', false).cap_floor_vol
      .is_cap,
    true
  );
  assert.equal(
    calibration.volQuoteCapFloorVol('CF', '2027-05-08', 0.04, 0.0072, 'normal', true).cap_floor_vol
      .include_first_coupon,
    true
  );
  assert.throws(() => calibration.volQuoteCapFloorVol('CF', '2027-05-08', 0.04, 0.0072, 'normal'));
});

test('rateBoundsForCurrency and rateBoundsEmergingMarkets return the Rust bounds', () => {
  assert.deepEqual(plain(calibration.rateBoundsForCurrency('USD')), PARITY.rate_bounds.USD);
  assert.deepEqual(plain(calibration.rateBoundsForCurrency('JPY')), PARITY.rate_bounds.JPY);
  assert.deepEqual(
    plain(calibration.rateBoundsEmergingMarkets()),
    PARITY.rate_bounds.emerging_markets
  );
  assert.throws(() => calibration.rateBoundsForCurrency('not-a-currency'), validation);
});

const RATES = { currency: 'USD', base_date: BASE };
const STEPS = {
  discount: () => calibration.calibrationStep('USD-OIS', { kind: 'discount', ...RATES }),
  discount_named: () =>
    calibration.calibrationStep(
      'd2',
      { kind: 'discount', ...RATES, curve_id: 'USD-OIS', interpolation: 'linear' },
      'qs'
    ),
  forward: () =>
    calibration.calibrationStep('USD-SOFR-3M', {
      kind: 'forward',
      ...RATES,
      index_tenor: { count: 3, unit: 'months' },
      discount_curve_id: 'USD-OIS',
    }),
  hazard: () =>
    calibration.calibrationStep('ACME', {
      kind: 'hazard',
      ...RATES,
      entity: 'ACME',
      discount_curve_id: 'USD-OIS',
      recovery_rate: 0.4,
    }),
  inflation: () =>
    calibration.calibrationStep('USA-CPI', {
      kind: 'inflation',
      ...RATES,
      discount_curve_id: 'USD-OIS',
      index: 'USA-CPI-U',
      observation_lag: '3M',
      base_cpi: 310.0,
      source_base_date: '2024-10-01',
      source_base_cpi: 310.0,
      day_count: 'act_365f',
      interpolation: 'linear',
      extrapolation: 'extend',
    }),
  vol_surface: () =>
    calibration.calibrationStep('AAPL-VOL', {
      kind: 'vol_surface',
      sabr_controls: {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 2000,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
      },
      sabr_mode: 'free',
      beta: 0.5,
      expiry_extrapolation: 'error',
      base_date: BASE,
      underlying_ticker: 'AAPL',
    }),
  swaption_vol: () =>
    calibration.calibrationStep('USD-SWPT', {
      kind: 'swaption_vol',
      sabr_controls: {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 2000,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
      },
      sabr_mode: 'free',
      sabr_beta: 0.5,
      vol_convention: 'lognormal',
      ...RATES,
      discount_curve_id: 'USD-OIS',
    }),
  base_correlation: () =>
    calibration.calibrationStep('CDX-CORR', {
      kind: 'base_correlation',
      copula: { type: 'gaussian' },
      ...RATES,
      index_id: 'CDX.NA.IG',
      series: 42,
      index_version: 1,
      curve_id: 'CDX-42-V1-2031',
      maturity: '2031-05-08',
      discount_curve_id: 'USD-OIS',
    }),
  student_t: () =>
    calibration.calibrationStep('T', {
      kind: 'student_t',
      base_date: BASE,
      notional: 1,
      fit_id: 'TRANCHE-1-DF',
      tranche_instrument_id: 'TRANCHE-1',
      discount_curve_id: 'USD-OIS',
      correlation: 0.3,
    }),
  hull_white: () =>
    calibration.calibrationStep('HW', {
      kind: 'hull_white',
      ...RATES,
      curve_id: 'USD-OIS',
      fit_tolerance: 1e-4,
    }),
  cap_floor_hull_white: () =>
    calibration.calibrationStep('HWCF', {
      kind: 'cap_floor_hull_white',
      ...RATES,
      discount_curve_id: 'USD-OIS',
      forward_curve_id: 'USD-SOFR-3M',
      index_id: 'USD-SOFR-3M',
      fit_tolerance: 1e-4,
    }),
  svi_surface: () =>
    calibration.calibrationStep('AAPL-SVI', {
      kind: 'svi_surface',
      expiry_extrapolation: 'error',
      fit_controls: {
        seed: { a: 0.04, b: 0.1, rho: 0.0, m: 0.0, sigma: 0.1 },
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 300,
        density_points: [-2.0, -1.0, -0.5, -0.3, -0.1, 0.0, 0.1, 0.3, 0.5, 1.0, 2.0],
        density_tolerance: 1e-10,
      },
      slice_vol_tolerance: 0.001,
      base_date: BASE,
      underlying_ticker: 'AAPL',
    }),
  xccy_basis: () =>
    calibration.calibrationStep('EUR-XCCY', {
      kind: 'xccy_basis',
      currency: 'EUR',
      base_date: BASE,
      fx_spot: 1.1,
      domestic_discount_id: 'USD-OIS',
    }),
  parametric: () =>
    calibration.calibrationStep('USD-NS', {
      kind: 'parametric',
      ...RATES,
      curve_id: 'USD-NS',
      model: 'ns',
      initial_params: {
        variant: 'ns',
        beta0: 0.03,
        beta1: -0.02,
        beta2: 0.01,
        tau: 1.5,
      },
      tau_bounds: {
        variant: 'ns',
        tau: { lower: 0.01, upper: 30.0 },
      },
    }),
};

for (const [name, build] of Object.entries(STEPS)) {
  test(`calibrationStep matches Python (${name})`, () => {
    assert.deepEqual(plain(build()), PARITY.steps[name]);
  });
}

test('calibrationStep rejects unknown fields, missing fields and bad dates', () => {
  assert.throws(
    () => calibration.calibrationStep('USD-OIS', { kind: 'discount', ...RATES, bogus: 1 }),
    (error) => validation(error) && /unknown field/.test(error.message)
  );
  assert.throws(
    () => calibration.calibrationStep('USD-OIS', { kind: 'discount', currency: 'USD' }),
    (error) => validation(error) && /base_date/.test(error.message)
  );
  assert.throws(
    () =>
      calibration.calibrationStep('USD-OIS', {
        kind: 'discount',
        ...RATES,
        base_date: '08/05/2026',
      }),
    validation
  );
  assert.throws(
    () => calibration.calibrationStep('USD-OIS', { kind: 'discount', ...RATES }, ' '),
    (error) => validation(error) && /IDs must be nonempty/.test(error.message)
  );
  assert.throws(
    () => calibration.calibrationStep(' ', { kind: 'discount', ...RATES }),
    (error) => validation(error) && /IDs must be nonempty/.test(error.message)
  );
});

test('a plan built from the step and quote twins calibrates', () => {
  const quotes = [
    calibration.rateQuoteDeposit('USD-DEP-3M', 'USD-SOFR-OIS', '3M', 0.052),
    calibration.rateQuoteSwap('USD-SWAP-2Y', 'USD-SOFR-OIS', '2Y', 0.049),
  ];
  const envelope = {
    schema: 'finstack_quant.calibration/1',
    plan: {
      id: 'parity',
      quote_sets: { 'USD-OIS': quotes.map((quote) => quote.id) },
      steps: [
        calibration.calibrationStep('USD-OIS', {
          kind: 'discount',
          ...RATES,
          overnight_projection: { index_id: 'USD-SOFR-OIS', projection_curve_id: 'USD-OIS' },
        }),
      ],
    },
    market_data: quotes.map((quote) => ({ kind: 'rate_quote', ...quote })),
  };
  assert.deepEqual(plain(envelope.market_data), PARITY.envelope.market_data);
  assert.equal(calibration.calibrate(envelope).result.report.success, true);
});

test('explicit calibration plans share named quote sets and support quote shocks', () => {
  const { plan, market_data: quotes, schema } = PARITY.envelope;
  const discount = (id) => ({
    kind: 'discount',
    ...RATES,
    overnight_projection: { index_id: 'USD-SOFR-OIS', projection_curve_id: id },
  });
  const step = calibration.calibrationStep('USD-OIS', discount('USD-OIS'));
  const next = calibration.calibrationStep('USD-OIS-2', discount('USD-OIS-2'), 'USD-OIS');
  const envelope = { schema, plan: { ...plan, steps: [step, next] }, market_data: quotes };
  assert.equal(calibration.calibrate(envelope).result.report.success, true);
  const shifted = calibration.calibrationEnvelopeBumpQuotesBp(envelope, 'USD-OIS', 2.5);
  assert.ok(Math.abs(shifted.market_data[0].rate - 0.05225) < 1e-12);
  assert.equal(envelope.market_data[0].rate, 0.052);
  const removed = calibration.calibrationEnvelopeWithoutQuote(envelope, quotes[0].id);
  assert.ok(!removed.market_data.some((quote) => quote.id === quotes[0].id));
  assert.ok(!removed.plan.quote_sets['USD-OIS'].includes(quotes[0].id));
  assert.throws(
    () => calibration.validateCalibration({ ...envelope, market_data: [...quotes, quotes[0]] }),
    /duplicate/i
  );

  const { curve_id, ...incomplete } = step;
  assert.equal(curve_id, 'USD-OIS');
  assert.throws(
    () => calibration.validateCalibration({ ...envelope, plan: { ...plan, steps: [incomplete] } }),
    /missing field `curve_id`/
  );
});

test('validateCalibration returns the validated envelope object', () => {
  const validated = calibration.validateCalibration(PARITY.envelope);
  assert.equal(validated.plan.id, 'parity');
  assert.deepEqual(
    validated.plan.steps.map((step) => step.id),
    ['USD-OIS']
  );
  assert.equal(calibration.validateCalibration(JSON.stringify(PARITY.envelope)).plan.id, 'parity');
  assert.deepEqual(calibration.dryRun(PARITY.envelope).errors, []);
  const broken = structuredClone(PARITY.envelope);
  broken.plan.steps[0].quote_set = 'missing';
  assert.throws(
    () => calibration.validateCalibration(broken),
    (error) => error.name === 'CalibrationEnvelopeError' && error.kind === 'undefined_quote_set'
  );
});

test('discount curve restoration preserves executed quote bindings and fit policy', () => {
  const state = calibration.calibrate(PARITY.envelope).result.final_market;
  const recipe = state.curves.find((curve) => curve.id === 'USD-OIS').rate_calibration;
  assert.deepEqual(
    recipe.execution.fit.bindings.map((input) => input.quote_id).sort(),
    [...PARITY.envelope.plan.quote_sets['USD-OIS']].sort()
  );
  assert.ok(recipe.execution.fit.bindings.every((input) => input.pillar_time > 0));
  assert.ok(recipe.execution.fit.calibration_config.solver);
  assert.equal(recipe.execution.fit.outcome.accepted, true);
  assert.equal(recipe.execution.fit.outcome.output.id, 'USD-OIS');
  assert.deepEqual(
    Object.keys(recipe.execution.fit.outcome.residuals_per_unit).sort(),
    recipe.execution.fit.bindings.map((input) => input.quote_id).sort()
  );
  const restored = core.MarketContext.fromJson(JSON.stringify(state));
  try {
    const snapshot = JSON.parse(restored.toJson());
    assert.deepEqual(
      snapshot.curves.find((curve) => curve.id === 'USD-OIS').rate_calibration,
      recipe
    );
  } finally {
    restored.free();
  }
});

test('CDS DV01 rejects a restored discount curve that fails its unshocked replay', () => {
  const fixture = new URL(
    '../../../finstack-quant/valuations/tests/fixtures/cds_inputs.json',
    import.meta.url
  );
  const deal = JSON.parse(readFileSync(fixture, 'utf8'));
  deal.instrument.instrument.spec.premium_leg.business_day_convention = 'following';
  const envelope = structuredClone(PARITY.envelope);
  const asOf = deal.valuation_date;
  Object.assign(envelope.plan.steps[0], {
    base_date: asOf,
    curve_id: 'USD-FLAT-2PCT',
    extrapolation: 'extend',
  });
  envelope.prior_market = [deal.hazard_curve];
  const state = calibration.calibrate(envelope).result.final_market;
  const dv01 = () => {
    const restored = core.MarketContext.fromJson(JSON.stringify(state));
    try {
      return valuations.instruments.priceInstrument(
        JSON.stringify(deal.instrument),
        restored.toJson(),
        asOf,
        deal.model,
        ['dv01']
      ).measures.dv01;
    } finally {
      restored.free();
    }
  };
  assert.ok(Math.abs(dv01() - REPLAY_PIN.dv01) < 1e-6);
  state.curves.find((curve) => curve.id === 'USD-FLAT-2PCT').knot_points.at(-1)[1] = 0.8;
  assert.throws(dv01, /source factor/);
});

test('calibration strict loading rejects invalid FX spot data', () => {
  const plan = {
    ...PARITY.envelope.plan,
    settings: { ...PARITY.envelope.plan.settings, fx: { pivot_currency: null } },
  };
  const spot = { kind: 'fx_spot', id: 'EURUSD', from: 'EUR', to: 'USD', rate: 1.1 };
  const withSpot = (quote) => ({
    ...PARITY.envelope,
    plan,
    market_data: [...PARITY.envelope.market_data, quote],
  });
  assert.equal(calibration.calibrate(withSpot(spot)).result.report.success, true);

  for (const [to, rate] of [
    ['EUR', 1.0],
    ['USD', 0.0],
  ]) {
    const envelope = withSpot({ ...spot, to, rate });
    for (const read of [
      calibration.dryRun,
      calibration.validateCalibration,
      calibration.calibrate,
    ]) {
      assert.throws(
        () => read(envelope),
        (error) =>
          error.name === 'CalibrationEnvelopeError' &&
          /Invalid FX rate|identity/.test(error.message)
      );
    }
  }
});

test('calibrationResultStepReport reads one step and quote rows project that report', () => {
  const result = calibration.calibrate(PARITY.envelope);
  const expected = PARITY.step_report;
  const report = calibration.calibrationResultStepReport(result, 'USD-OIS');
  assert.equal(report.success, expected.success);
  assert.equal(report.residual_units, 'pv_per_unit_notional');
  assert.equal(Object.hasOwn(report.metadata, 'residual_units'), false);
  assert.equal(result.result.report.residual_units, 'absolute_residual_over_step_tolerance');
  assert.equal(Object.hasOwn(result.result.report.metadata, 'residual_units'), false);
  assert.equal(report.iterations, expected.iterations);
  assert.deepEqual(Object.keys(report.residuals).sort(), expected.residual_ids);
  assert.equal(
    calibration.calibrationResultStepReport(JSON.stringify(result), 'USD-OIS').iterations,
    expected.iterations
  );
  const rows = calibration.calibrationReportQuoteRows(report);
  assert.deepEqual(
    rows.map((row) => row.quote_label),
    expected.residual_ids
  );
  for (const row of rows) {
    assert.ok(Math.abs(row.residual) < 1e-8, `${row.quote_label}: ${row.residual}`);
    assert.equal(row.quote_value, undefined);
    assert.equal(row.sensitivity, undefined);
    assert.equal(row.sensitivity_unavailable_reason, 'not_computed');
  }
  assert.deepEqual(calibration.calibrationReportQuoteRows(JSON.stringify(report)), rows);
  assert.throws(
    () => calibration.calibrationResultStepReport(result, 'nope'),
    (error) =>
      error.kind === 'not_found' &&
      error.message.includes(`calibration step 'nope'; available steps: ["USD-OIS"]`)
  );
  assert.throws(
    () => calibration.calibrationResultStepReport('{ not json', 'USD-OIS'),
    (error) => error.name === 'CalibrationEnvelopeError'
  );
});

test('bootstrapHullWhiteSigmaScheduleToCapFloors matches the Python bootstrap', () => {
  const curve = discountCurve();
  const [params, report] = calibration.bootstrapHullWhiteSigmaScheduleToCapFloors(
    curve,
    HW.cap_floor_quotes,
    HW.piecewise_config
  );
  const expected = HW.piecewise;
  assert.equal(report.success, expected.success);
  assert.equal(params.kappa, expected.params.kappa);
  assert.deepEqual(Array.from(params.getTimes()), expected.params.volatility.times);
  assert.deepEqual(Array.from(params.getTimes()), [0, 0.5, 1.5]);
  assert.equal(params.kappa, 0.03);
  const values = params.getValues();
  assert.equal(values.length, strip.length);
  strip.forEach((sigma, index) => {
    close(values[index], sigma, 1e-8, 'caplet strip');
    close(values[index], expected.params.volatility.values[index], 1e-8, 'host parity');
  });
  close(params.getSigma(1.5), strip[2], 1e-8, 'last segment');
  close(params.getSigma(0.5), strip[1], 1e-8, 'middle segment');
  close(params.getSigma(1.5), expected.sigma_at_1_5, 1e-8, 'sigma(1.5)');
  close(params.getSigma(0.5), expected.sigma_at_0_5, 1e-8, 'sigma(0.5)');
  const exact = models.rates.hullWhite.HullWhiteParams.fromJson(expected.params);
  assert.equal(exact.getSigma(1.5), expected.sigma_at_1_5);
  const [explicit] = calibration.bootstrapHullWhiteSigmaScheduleToCapFloors(
    curve,
    JSON.stringify(HW.cap_floor_quotes),
    JSON.stringify(HW.piecewise_config),
    curve
  );
  assert.deepEqual(JSON.parse(explicit.toJson()), JSON.parse(params.toJson()));
  assert.throws(
    () =>
      calibration.bootstrapHullWhiteSigmaScheduleToCapFloors(curve, HW.cap_floor_quotes, {
        ...HW.piecewise_config,
        frequency: 'monthly',
      }),
    validation
  );
});

test('calibrateHullWhiteToCapFloors matches the Python fixed-kappa fit', () => {
  const curve = discountCurve();
  const quotes = HW.cap_floor_quotes.slice(1, 2);
  const [params, report] = calibration.calibrateHullWhiteToCapFloors(
    curve,
    quotes,
    HW.scalar_config
  );
  assert.equal(report.success, HW.scalar.success);
  assert.equal(params.kappa, HW.scalar.params.kappa);
  assert.equal(params.kappa, 0.03);
  close(params.sigma, 0.007565416987476882, 1e-8, 'two-year cap fit');
  close(params.sigma, HW.scalar.params.sigma, 1e-8, 'sigma');
  const [explicit] = calibration.calibrateHullWhiteToCapFloors(
    curve,
    quotes,
    HW.scalar_config,
    curve
  );
  assert.deepEqual(plain(explicit), plain(params));
  const [none] = calibration.calibrateHullWhiteToCapFloors(curve, quotes, HW.scalar_config, null);
  assert.deepEqual(plain(none), plain(params));
  assert.equal(calibration.calibrateHullWhiteToCapFloorsWithForward, undefined);
  assert.equal(calibration.calibrateHullWhiteToCapFloorsWithoutForward, undefined);
  assert.throws(
    () => calibration.calibrateHullWhiteToCapFloors(curve, quotes, { fit_tolerance: 1e-6 }),
    validation
  );
  assert.throws(
    () =>
      calibration.calibrateHullWhiteToCapFloors(curve, quotes, {
        ...HW.scalar_config,
        bogus: 1,
      }),
    validation
  );
});

test('calibrateHullWhiteToSwaptions matches the Python swaption fit', () => {
  const curve = discountCurve();
  const [params, report] = calibration.calibrateHullWhiteToSwaptions(
    curve,
    HW.swaption_quotes,
    HW.swaption_fit_tolerance
  );
  assert.equal(report.success, HW.swaptions.success);
  // Direct Gaussian integration of the semiannual coupon bond beyond
  // the exercise boundary. Gauss-Newton fit to six ATM normal vol errors.
  close(params.kappa, 0.06338794231178829, 1e-6, 'swaption mean reversion');
  close(params.sigma, 0.00846802544993166, 1e-6, 'swaption volatility');
  close(params.kappa, HW.swaptions.params.kappa, 1e-6, 'kappa');
  close(params.sigma, HW.swaptions.params.sigma, 1e-6, 'sigma');
  const [explicit] = calibration.calibrateHullWhiteToSwaptions(
    curve,
    HW.swaption_quotes,
    HW.swaption_fit_tolerance,
    'semi_annual',
    null
  );
  assert.deepEqual(plain(explicit), plain(params));
  assert.throws(
    () =>
      calibration.calibrateHullWhiteToSwaptions(
        curve,
        HW.swaption_quotes,
        HW.swaption_fit_tolerance,
        'monthly'
      ),
    (error) => validation(error) && /invalid swap frequency 'monthly'/.test(error.message)
  );
  assert.throws(
    () =>
      calibration.calibrateHullWhiteToSwaptions(
        curve,
        HW.swaption_quotes.slice(0, 1),
        HW.swaption_fit_tolerance
      ),
    validation
  );
});

test('inflationQuote constructors build the Python InflationQuote objects', () => {
  assert.deepEqual(
    plain(calibration.inflationQuoteInflationSwap('ZC5Y', '2031-05-08', 0.025, 'USA-CPI-U', 'USD')),
    PARITY.quotes.inflation_swap
  );
  assert.deepEqual(
    plain(
      calibration.inflationQuoteYoyInflationSwap(
        'YOY5Y',
        '2031-05-08',
        0.024,
        'USA-CPI-U',
        '1Y',
        'USD'
      )
    ),
    PARITY.quotes.yoy_inflation_swap
  );
  assert.throws(
    () => calibration.inflationQuoteInflationSwap('ZC', '2031-05-08', NaN, 'USA-CPI-U', 'USD'),
    validation
  );
});

const overlapChecks = (forwardPrices) => ({
  forward_prices: forwardPrices,
  total_variance_abs_tol: 1e-8,
});

test('model surface checks expose a verdict, distinct from input errors', () => {
  const surface = (vols) =>
    new core.VolSurface('EQ-VOL', [1.0, 2.0], [90, 100, 110], vols, {
      secondaryAxis: 'strike',
      quoteType: 'black_lognormal',
      interpolationMode: 'vol',
    });
  const clean = surface([0.205, 0.2, 0.205, 0.215, 0.21, 0.215]);
  const config = { ...overlapChecks([100, 100]), price_abs_tol: 1e-8 };
  assert.equal(models.volatility.checkSurface(clean, config).status, 'passed');
  const inverted = surface([0.3, 0.3, 0.3, 0.1, 0.1, 0.1]);
  const report = models.volatility.checkSurface(inverted, config);
  assert.equal(report.status, 'failed');
  assert.ok(report.counts_by_type.calendar_spread > 0);
  assert.deepEqual(
    models.volatility.checkSurface(clean, {
      max_volatility: 0.1,
    }).counts_by_type,
    { volatility_bounds: 6 }
  );
  clean.free();
  inverted.free();
});

test('checked quote constructors match Python and reject invalid fields', () => {
  const xccy = PARITY.quotes.xccy;
  const tranche = PARITY.quotes.cds_tranche;
  assert.deepEqual(plain(calibration.xccyQuote(xccy)), xccy);
  assert.deepEqual(plain(calibration.cdsTrancheQuote(tranche)), tranche);
  const halfPercent = { ...tranche, attachment: 0, detachment: 0.005 };
  assert.deepEqual(plain(calibration.cdsTrancheQuote(halfPercent)), halfPercent);
  for (const coupon_bp of [0, -50]) {
    const signed = { ...tranche, coupon_bp };
    assert.deepEqual(plain(calibration.cdsTrancheQuote(signed)), signed);
  }
  const senior = { ...tranche, attachment: 0.01, detachment: 1 };
  assert.deepEqual(plain(calibration.cdsTrancheQuote(senior)), senior);
  const withoutSpot = { ...xccy };
  delete withoutSpot.spot_fx;
  assert.deepEqual(plain(calibration.xccyQuote(withoutSpot)), withoutSpot);
  for (const spot of [0, -1]) {
    assert.throws(() => calibration.xccyQuote({ ...xccy, spot_fx: spot }), validation);
  }
  for (const patch of [
    { attachment: -0.01 },
    { attachment: 0.03, detachment: 0.030000000000000002 },
    { detachment: 1.01 },
    { attachment: 0.07 },
    { upfront_fraction: 4.25 },
    { schedule: { type: 'bespoke', slices: [] } },
    { convention: { currency: 'USD', doc_clause: 'bad_clause' } },
    { convention: { currency: 'NOT_CURRENCY', doc_clause: 'cr14' } },
    { maturity: 'not-a-date' },
    { bogus: true },
  ]) {
    assert.throws(() => calibration.cdsTrancheQuote({ ...tranche, ...patch }), validation);
  }
  assert.throws(() => calibration.xccyQuote({ ...xccy, bogus: true }), validation);
  assert.throws(() => calibration.xccyQuote({ ...xccy, far_pillar: 'soon' }), validation);
  for (const value of [NaN, Infinity, -Infinity]) {
    for (const field of ['basis_spread_bp', 'spot_fx']) {
      assert.throws(
        () => calibration.xccyQuote({ ...xccy, [field]: value }),
        (error) => error.name === 'TypeError' && error.kind === 'invalid_type'
      );
    }
    for (const field of ['attachment', 'detachment', 'upfront_fraction', 'coupon_bp']) {
      assert.throws(
        () => calibration.cdsTrancheQuote({ ...tranche, [field]: value }),
        (error) => error.name === 'TypeError' && error.kind === 'invalid_type'
      );
    }
  }
});

test('overlap checks use the actual forward at every expiry', () => {
  const expiring = new core.VolSurface('EXPIRING', [1e-6, 1], [90, 100], [0.2, 0.2, 0.2, 0.2], {
    secondaryAxis: 'strike',
    quoteType: 'black_lognormal',
    interpolationMode: 'vol',
  });
  assert.equal(
    models.volatility.checkSurface(expiring, overlapChecks([100, 105])).status,
    'passed'
  );
  for (const forwards of [[], [100], [100, 0], [100, -1], [100, NaN], [100, Infinity]]) {
    assert.throws(() => models.volatility.checkSurface(expiring, overlapChecks(forwards)));
  }
  expiring.free();
});

test('calendar acceptance uses forward moneyness and the configured tolerance', () => {
  const surface = new core.VolSurface('MONEYNESS', [1, 2], [100, 200], [0.4, 0.1, 0.3, 0.2], {
    secondaryAxis: 'strike',
    quoteType: 'black_lognormal',
    interpolationMode: 'vol',
  });
  assert.equal(models.volatility.checkSurface(surface, overlapChecks([100, 100])).status, 'passed');
  const pointOnly = models.volatility.checkSurface(surface, {
    ...overlapChecks([100, 200]),
    total_variance_abs_tol: 0.09,
  });
  assert.equal(pointOnly.status, 'incomplete');
  const calendar = pointOnly.coverage.find((entry) => entry.check === 'calendar_spread');
  assert.equal(calendar.gaps.length, 1);
  assert.match(calendar.gaps[0], /Point-only/);
  const drift = overlapChecks([100, 150]);
  assert.equal(models.volatility.checkSurface(surface, drift).status, 'failed');
  assert.equal(
    models.volatility.checkSurface(surface, { ...drift, total_variance_abs_tol: 0.09 }).status,
    'passed'
  );
  surface.free();
});

for (const [enabled, limit] of [
  [false, 1],
  [true, 0],
  [true, 1],
  [true, 1000],
]) {
  test(`explanation options reach step report: enabled=${enabled}, limit=${limit}`, () => {
    const envelope = structuredClone(PARITY.envelope);
    envelope.plan.settings = { explain: { enabled, max_entries: limit } };
    const report = calibration.calibrationResultStepReport(
      calibration.calibrate(envelope),
      'USD-OIS'
    );
    if (enabled) {
      const count = PARITY.step_report.residual_ids.length;
      assert.equal(report.explanation.entries.length, Math.min(count, limit));
      assert.equal(report.explanation.truncated, count > limit);
    } else {
      assert.equal(report.explanation, undefined);
    }
  });
}

test('native step constructor keeps the output, step and quote-set identities distinct', () => {
  const step = calibration.calibrationStep(
    'discount-front',
    { ...RATES, kind: 'discount', curve_id: 'USD-OIS' },
    'on-the-run'
  );
  assert.equal(step.kind, 'discount');
  assert.equal(step.curve_id, 'USD-OIS');
  assert.equal(step.id, 'discount-front');
  assert.equal(step.quote_set, 'on-the-run');
  const defaulted = calibration.calibrationStep('discount-front', { ...RATES, kind: 'discount' });
  assert.equal(defaulted.curve_id, 'discount-front');
  assert.equal(defaulted.quote_set, 'discount-front');
});

test('a restored parametric market prices the quoted deposit', () => {
  const { envelope, deposit, expected_spot_df, expected_maturity_df } = PARITY.restored_parametric;
  const result = calibration.calibrate(envelope).result;
  assert.equal(result.report.success, true);
  const market = core.MarketContext.fromJson(JSON.stringify(result.final_market));
  const source = market.getDiscounting('USD-NS');
  try {
    assert.equal(source.df(0), 1);
    for (const time of ['1', null]) {
      assert.throws(
        () => source.df(time),
        (error) => error.name === 'TypeError' && error.kind === 'invalid_type'
      );
    }
    const { start_date, maturity } = deposit.instrument.spec;
    assert.ok(Math.abs(source.dfOnDate(start_date) - expected_spot_df) < 1e-10);
    assert.ok(Math.abs(source.dfOnDate(maturity) - expected_maturity_df) < 1e-10);
    const pv = valuations.instruments.priceInstrument(
      JSON.stringify(deposit),
      market.toJson(),
      '2025-01-02'
    );
    assert.ok(Math.abs(Number(pv.value.amount)) < 1e-4);
  } finally {
    source.free();
    market.free();
  }
});

test('scalar cap refit replaces the prior schedule before restored pricing', () => {
  const { cap } = PARITY.restored_cap_fit;
  const price = (warmStart) => {
    const envelope = structuredClone(PARITY.restored_cap_fit.envelope);
    if (warmStart) {
      envelope.plan.steps.unshift({
        ...envelope.plan.steps[0],
        id: 'old-strip',
        quote_set: 'old-caps',
        volatility_mode: 'piecewise',
      });
      envelope.market_data.push({
        kind: 'vol_quote',
        cap_floor_vol: { ...envelope.market_data[0].cap_floor_vol, id: 'old-cap', vol: 0.02 },
      });
      envelope.plan.quote_sets['old-caps'] = ['old-cap'];
    }
    const result = calibration.calibrate(envelope).result;
    assert.equal(result.report.success, true);
    const market = core.MarketContext.fromJson(JSON.stringify(result.final_market));
    try {
      const { cap_floor_hw1f_models } = JSON.parse(market.toJson());
      assert.equal(cap_floor_hw1f_models.length, 1);
      // Spot 6 Jan 2025. The 1% normal USD-SOFR-3M quote has a Bachelier
      // premium of 0.014270845228674446 on the ACT/360 strip excluding spot.
      // Solve the payment-measure gross-rate options including the two-day reset.
      close(cap_floor_hw1f_models[0].volatility.scalar, 0.01061628919006621, 1e-10, 'strip sigma');
      return Number(
        valuations.instruments.priceInstrument(
          JSON.stringify(cap),
          market.toJson(),
          '2025-01-02',
          'hull_white_1f'
        ).value.amount
      );
    } finally {
      market.free();
    }
  };
  const cold = price(false);
  close(cold, PARITY.restored_cap_fit.expected_pv, 1e-10, 'restored cap PV');
  // The 10m trade starts April 2, distinct from the quote's April 6 start.
  // Apply the fitted volatility to those 19 periods. Allow root-solver precision.
  const warm = price(true);
  close(cold, 142795.33678656412, 1e-10, 'cold cap PV');
  close(warm, 142795.33678656412, 1e-10, 'warm cap PV');
  assert.ok(Math.abs(warm - cold) < 1e-7);
});

test('LMM calibration preserves total Black variance across restored surface clocks', () => {
  const asOf = '2025-01-02';
  const trade = valuations.instruments.BermudanSwaption.fromJson(
    JSON.stringify(PARITY.restored_lmm)
  );
  const evaluate = (clockDayCount, annualVol, lastExpiry) => {
    const date = core.createDate(2025, 1, 2);
    const clock = new core.VolatilityClock(date, clockDayCount);
    const surface = new core.VolSurface(
      'USD-SWPNVOL',
      [0.001, lastExpiry],
      [0.001, 0.2],
      Array(4).fill(annualVol),
      {
        secondaryAxis: 'strike',
        quoteType: 'black_lognormal',
        interpolationMode: 'vol',
        expiryClock: clock,
      }
    );
    const curve = core.DiscountCurve.flat('D', asOf, 0.03, 'act_365f');
    const market = new core.MarketContext().insert(curve).insert(surface);
    const restored = core.MarketContext.fromJson(market.toJson());
    try {
      return calibration.calibrateBermudanLmmBaseVol(trade.toJson(), restored, asOf);
    } finally {
      restored.free();
      market.free();
      curve.free();
      surface.free();
      clock.free();
      clockDayCount.free();
    }
  };
  try {
    // Independent 2027–37 variance match. At 20% Black vol the
    // swap exposure beta is 0.21374247724, relative loading 0.81479245129.
    // Both clocks preserve total variance. Allow only solver roundoff.
    const reference = 0.24546128242156118;
    const modelSigma = evaluate(core.DayCount.act365f(), 0.2, 15);
    const alternate = evaluate(core.DayCount.act360(), 0.1986254132645683, 15);
    assert.ok(Math.abs(modelSigma - reference) < 1e-12);
    assert.ok(Math.abs(alternate - reference) < 1e-12);
    assert.ok(Math.abs(alternate - modelSigma) < 1e-12);
    assert.throws(
      () => evaluate(core.DayCount.act365f(), 0.2, 3),
      (error) => error.kind === 'validation'
    );
  } finally {
    trade.free();
  }
});

function cdxCalibrationEnvelope() {
  const fixture = new URL(
    '../../../finstack-quant/calibration/examples/market_bootstrap/05_cdx_base_correlation.json',
    import.meta.url
  );
  const envelope = JSON.parse(readFileSync(fixture, 'utf8'));
  delete envelope.$schema;
  return envelope;
}

test('restored tranche pricing selects the quoted index version and maturity', () => {
  const envelope = cdxCalibrationEnvelope();
  const result = calibration.calibrate(envelope).result;
  assert.equal(result.report.success, true);
  const market = core.MarketContext.fromJson(JSON.stringify(result.final_market));
  const wire = structuredClone(PARITY.restored_tranche);
  const spec = wire.instrument.spec;
  const index = market.getCreditIndex(spec.credit_index_id);
  try {
    assert.equal(index.correlationBindings.length, 1);
    const binding = index.correlationBindings[0];
    assert.deepEqual(
      [binding.series, binding.index_version, binding.maturity],
      [46, 1, '2031-06-20']
    );
    assert.ok(binding.copula_fingerprint);
    const stale = structuredClone(result.final_market);
    const pool = stale.credit_indices.find((row) => row.id === spec.credit_index_id);
    assert.equal(pool.composition.num_constituents, 125);
    pool.composition.num_constituents = 100;
    assert.throws(
      () => core.MarketContext.fromJson(JSON.stringify(stale)),
      /does not match the original tranche fit/
    );
    const price = () =>
      Number(
        valuations.instruments.priceInstrument(JSON.stringify(wire), market.toJson(), '2026-05-08')
          .value.amount
      );
    const quote = envelope.market_data.find((q) => q.kind === 'cds_tranche_quote');
    // USD 10m, maximum PV error 0.1% of notional under the contract.
    assert.equal(spec.notional.amount, '10000000');
    assert.equal(quote.fit_tolerance, 0.001);
    assert.ok(Math.abs(price()) <= 10_000);
    spec.index_version = 2;
    assert.throws(price, /correlation/i);
  } finally {
    index.free();
    market.free();
  }
});

test('restored Student-t fit reprices the actual cash settlement', () => {
  const envelope = studentTFixture('student_t_two_name_calibration.json');
  const [step] = envelope.plan.steps;
  const quote = envelope.market_data.find((row) => row.kind === 'cds_tranche_quote');
  const result = calibration.calibrate(envelope).result;
  assert.equal(result.report.success, true);
  assert.equal(result.final_market.student_t_fits.length, 1);
  const [rawFit] = result.final_market.student_t_fits;
  assert.equal(rawFit.id, 'TR1-DF');
  assert.equal(rawFit.quote_id, 'TR1');
  assert.ok(Math.abs(rawFit.degrees_of_freedom - 32) < 1e-6);
  assert.ok(result.step_reports.T.max_residual < 1e-10);

  const market = core.MarketContext.fromJson(JSON.stringify(result.final_market));
  try {
    const state = JSON.parse(market.toJson());
    assert.equal(state.student_t_fits.length, 1);
    const [fit] = state.student_t_fits;
    const [pool] = state.credit_indices;
    assert.equal(pool.composition.num_constituents, 2);
    pool.composition.num_constituents = 3;
    assert.throws(
      () => core.MarketContext.fromJson(JSON.stringify(state)),
      /Student-t fit .*original credit pool/
    );
    assert.equal(fit.id, step.fit_id);
    assert.equal(fit.quote_id, quote.id);
    assert.ok(Math.abs(fit.degrees_of_freedom - 32) < 1e-6);
    assert.equal(fit.correlation, step.correlation);
    const wire = structuredClone(PARITY.restored_student_t);
    const spec = wire.instrument.spec;
    const [settlement, cash] = spec.upfront;
    assert.equal(settlement, quote.settlement_date);
    assert.equal(Number(cash.amount), quote.upfront_fraction);
    const price = () =>
      Number(
        valuations.instruments.priceInstrument(
          JSON.stringify(wire),
          market.toJson(),
          step.base_date
        ).value.amount
      );
    assert.ok(Math.abs(price()) < 1e-10);
    spec.index_version = 2;
    assert.throws(price, /Student-t fit.*different index/);
  } finally {
    market.free();
  }
});

test('FRA accrual must match the benchmark tenor', () => {
  const fixture = new URL(
    '../../../finstack-quant/calibration/examples/market_bootstrap/02_usd_3m_forward_curve.json',
    import.meta.url
  );
  const envelope = JSON.parse(readFileSync(fixture, 'utf8'));
  delete envelope.$schema;
  const quote = envelope.market_data.find((row) => row.id === 'FRA-SOFR-3M-12X15');
  quote.end = { date: '2027-11-12' };
  assert.throws(() => calibration.calibrate(envelope), /FRA.*tenor of USD-SOFR-3M/);
});
