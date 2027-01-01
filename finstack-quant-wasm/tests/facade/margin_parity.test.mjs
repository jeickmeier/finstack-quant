/**
 * Facade tests for the margin surface bound for Python parity (slice P3).
 *
 * Wire parity values come from `finstack-quant-py/tests/data/margin_wasm_parity.json`,
 * the Python outputs for the same inputs
 * (`finstack-quant-py/tests/test_margin_wasm_parity.py` pins Python to the
 * same file), so every case is a cross-host fixture: both hosts call the same
 * Rust entry point. Separate numerical checks below use independent
 * schedules, SIMM worksheets and dated funding integrals.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, margin, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const parity = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/data/margin_wasm_parity.json', import.meta.url),
    'utf8'
  )
);

/** Canonical JSON of a result, without the run-specific `meta` stamp. */
const wire = (value) => {
  const plain = typeof value === 'string' ? JSON.parse(value) : structuredClone(value);
  if (plain && typeof plain === 'object' && !Array.isArray(plain)) delete plain.meta;
  return plain;
};

const numeric = (value) =>
  typeof value === 'string' && value.trim() !== '' && Number.isFinite(Number(value));

/**
 * Deep equality with a relative tolerance on numbers (native and wasm32
 * floating point may differ in the last bits) and on decimal-string Money
 * amounts; `undefined` equals the Python `None` (`null`).
 */
function close(actual, expected, path) {
  if (expected === null) {
    assert.ok(actual === null || actual === undefined, `${path}: expected null, got ${actual}`);
  } else if (Array.isArray(expected)) {
    assert.ok(Array.isArray(actual), `${path}: expected an array`);
    assert.equal(actual.length, expected.length, `${path}: length`);
    expected.forEach((item, index) => close(actual[index], item, `${path}[${index}]`));
  } else if (typeof expected === 'object') {
    assert.equal(typeof actual, 'object', `${path}: expected an object`);
    assert.deepEqual(Object.keys(actual).sort(), Object.keys(expected).sort(), `${path}: keys`);
    for (const key of Object.keys(expected)) close(actual[key], expected[key], `${path}.${key}`);
  } else if (typeof expected === 'number' || (numeric(expected) && numeric(actual))) {
    const [a, e] = [Number(actual), Number(expected)];
    assert.ok(
      Math.abs(a - e) <= 1e-9 * Math.max(1, Math.abs(e)),
      `${path}: ${actual} vs ${expected}`
    );
    if (typeof expected === 'number') assert.equal(typeof actual, 'number', `${path}: type`);
  } else {
    assert.equal(actual, expected, path);
  }
}

const amount = (money) => Number(money.amount);

const throwsKind = (fn, kind, pattern) =>
  assert.throws(fn, (error) => {
    assert.ok(error instanceof Error, 'throws an Error');
    assert.equal(error.kind, kind);
    if (pattern) assert.match(error.message, pattern);
    return true;
  });

function simmSensitivities() {
  const sens = new margin.SimmSensitivities('USD');
  sens.addIrDelta('USD', '5Y', 50_000);
  sens.addIrDelta('USD', '10Y', -20_000);
  sens.addIrVega('USD', '5Y', 4_000);
  sens.addCreditQualifyingDelta('financial', 'ACME', '5Y', 3_000);
  sens.addCreditQualifyingVega('financial', 'ACME', '5Y', 500);
  sens.addCreditNonQualifyingDelta('RMBS_A', '5Y', 1_500);
  sens.addCreditNonQualifyingVega('RMBS_A', '5Y', 200);
  sens.addEquityDelta('AAPL', 10_000);
  sens.addEquityVega('AAPL', 800);
  sens.addFxDelta('EUR', 5_000);
  sens.addFxVega('EUR', 'USD', 300);
  sens.addCommodityDelta('Crude', 2_000);
  sens.addCommodityVega('Crude', 150);
  sens.addCurvature({
    risk_class: 'equity',
    bucket: 'residual',
    factor: 'AAPL',
    expiry_tenor: '1Y',
    volatility_weighted_vega: 1_000,
  });
  return sens;
}

function frtbSensitivities() {
  const sens = new margin.FrtbSensitivities('USD');
  sens.addGirrDelta('USD', 'USD-OIS', '5Y', 100_000);
  sens.addGirrDelta('EUR', 'EUR-ESTR', '10Y', -40_000);
  sens.addGirrInflationDelta('USD', 5_000);
  sens.addGirrXccyBasisDelta('EUR', 2_000);
  sens.addGirrVega('USD', '1Y', '5Y', 3_000);
  sens.addGirrCurvature('USD', -1_500, -2_500);
  sens.addCsrNonsecDelta('ACME', 3, '5Y', 'bond', 5_000);
  sens.addCsrNonsecVega('ACME', 3, '1Y', 700);
  sens.addCsrNonsecCurvature('ACME', 3, -300, -500);
  sens.addCsrSecCtpDelta('TRANCHE_A', 2, '5Y', 'cds', 1_200);
  sens.addCsrSecCtpVega('TRANCHE_A', 2, '1Y', 150);
  sens.addCsrSecCtpCurvature('TRANCHE_A', 2, -80, -120);
  sens.addCsrSecNonctpDelta('RMBS_A', 1, '5Y', 'bond', 900);
  sens.addCsrSecNonctpVega('RMBS_A', 1, '1Y', 110);
  sens.addCsrSecNonctpCurvature('RMBS_A', 1, -60, -90);
  sens.addEquityDelta('AAPL', 1, 25_000);
  sens.addEquityRepoDelta('AAPL', 1, 1_000);
  sens.addEquityVega('AAPL', 1, '1Y', 2_000);
  sens.addEquityCurvature('AAPL', 1, -1_000, -2_000);
  sens.addFxDelta('EUR', 'USD', 10_000);
  sens.addFxVega('EUR', 'USD', '1Y', 400);
  sens.addFxCurvature('EUR', 'USD', -200, -350);
  sens.addCommodityDelta('WTI', 2, '1Y', 'cushing', 2_000);
  sens.addCommodityVega('WTI', 2, '1Y', 250);
  sens.addCommodityCurvature('WTI', 2, -100, -180);
  sens.addDrcPosition({
    issuer: 'ACME',
    jtd_amount: 1_000_000,
    rating_bucket: 4,
    sector: 'corporate',
    seniority: 'senior_unsecured',
    maturity_years: 2.0,
    pnl_adjustment: 0.0,
  });
  sens.addDrcPosition({
    issuer: 'ACME',
    jtd_amount: -250_000,
    rating_bucket: 4,
    sector: 'corporate',
    seniority: 'subordinated',
    maturity_years: 0.5,
    pnl_adjustment: -1_000,
  });
  sens.addRraoPosition('EXOTIC_1', 1_000_000, true);
  sens.addRraoPosition('GAP_1', 2_000_000, false);
  return sens;
}

/** Config carrying the margin-registry overlay shared with the Python fixture generator. */
function marginOverlayConfig() {
  const config = new core.FinstackConfig();
  config.setExtension('margin.registry.v1', { defaults: { defaults: { vm: { mta: 250_000 } } } });
  return config;
}

test('calculators build from a FinstackConfig registry overlay', () => {
  const empty = new core.FinstackConfig();
  assert.equal(
    margin.SimmCalculator.fromFinstackConfig('v2_6', empty).mporDays,
    new margin.SimmCalculator('v2_6').mporDays
  );
  assert.equal(
    margin.ScheduleImCalculator.fromFinstackConfig(empty).mporDays,
    margin.ScheduleImCalculator.fromRegistryId('bcbs_iosco').mporDays
  );
  const broken = new core.FinstackConfig();
  broken.setExtension('margin.registry.v1', { simm: { not_a_section: 1 } });
  throwsKind(() => margin.SimmCalculator.fromFinstackConfig('v2_6', broken), 'validation');
});

test('constants() is the Rust MarginConstants value Python publishes as CONSTANTS', () => {
  close(margin.constants(), parity.constants, 'constants');
});

test('collateral asset class haircuts match Python', () => {
  for (const [label, haircut] of Object.entries(parity.collateral_asset_class.standard_haircut)) {
    close(margin.collateralAssetClassStandardHaircut(label), haircut, `standard_haircut.${label}`);
  }
  for (const [label, addon] of Object.entries(parity.collateral_asset_class.fx_addon)) {
    close(margin.collateralAssetClassFxAddon(label), addon, `fx_addon.${label}`);
  }
  throwsKind(() => margin.collateralAssetClassStandardHaircut('bitcoin'), 'validation');
});

test('CsaSpec twins build, amend, apply and validate plain specifications', () => {
  const csa = parity.csa;
  const usd = margin.csaSpecUsdRegulatory('USD-OIS');
  close(usd, csa.usd, 'usd');
  close(margin.csaSpecEurRegulatory('EUR-ESTR'), csa.eur, 'eur');
  close(margin.csaSpecRegulatory('GBP', 'GBP-CSA', 'GBP-SONIA'), csa.regulatory_gbp, 'gbp');
  const usdMoney = (amount) => ({ amount: String(amount), currency: 'USD' });
  close(
    margin
      .csaSpecToBuilder(usd)
      .vmParams({
        ...usd.vm_params,
        threshold: usdMoney(1_000_000),
        mta: usdMoney(250_000),
        rounding: usdMoney(10_000),
        independent_amount: usdMoney(500_000),
      })
      .build(),
    csa.builder_vm_params,
    'VM terms'
  );
  const currency = new core.Currency('USD');
  const threshold = new core.Money(1_000_000, currency);
  const mta = new core.Money(250_000, currency);
  close(
    margin.csaSpecToBuilder(JSON.stringify(usd)).vmThreshold(threshold, mta).build(),
    csa.builder_vm_threshold,
    'VM threshold and MTA'
  );
  const zeroRounding = new core.Money(0, currency);
  close(
    margin.csaSpecToBuilder(usd).vmRounding(zeroRounding).build(),
    csa.builder_vm_rounding,
    'VM rounding'
  );
  const negRounding = new core.Money(-1, currency);
  throwsKind(
    () => margin.csaSpecToBuilder(usd).vmRounding(negRounding).build(),
    'validation',
    /rounding/
  );
  close(
    margin
      .csaSpecBuilder('CSA-SIMM', 'USD', 'USD-OIS')
      .calendarId('usny')
      .vmParams({
        threshold: usdMoney(0),
        mta: usdMoney(500_000),
        rounding: usdMoney(10_000),
        independent_amount: usdMoney(0),
        frequency: 'daily',
        settlement_lag: 1,
      })
      .eligibleCollateral(margin.eligibleCollateralScheduleCashOnly())
      .imSimm()
      .build(),
    csa.builder_im_simm,
    'builder imSimm'
  );
  threshold.free();
  mta.free();
  zeroRounding.free();
  negRounding.free();
  currency.free();

  const imParams = (methodology, mporDays, threshold, mta, segregated) => ({
    methodology,
    mpor_days: mporDays,
    threshold: usdMoney(threshold),
    mta: usdMoney(mta),
    segregated,
  });
  close(
    margin
      .csaSpecToBuilder(usd)
      .imParams(imParams('schedule', 10, 50_000_000, 500_000, false))
      .build(),
    csa.builder_schedule_im_params,
    'schedule IM'
  );
  close(
    margin
      .csaSpecToBuilder(usd)
      .imParams(imParams('simm', 10, 0, 0, true))
      .build(),
    csa.builder_simm_im_params,
    'SIMM IM'
  );
  const cleared = margin
    .csaSpecToBuilder(usd)
    .imParams(imParams('clearing_house', 5, 0, 0, false))
    .build();
  close(cleared, csa.builder_cleared_im_params, 'cleared IM');
  assert.equal(cleared.im_params.segregated, false);
  close(
    margin.csaSpecRegulatory('USD', 'CSA-CFG', 'USD-OIS', marginOverlayConfig()),
    csa.regulatory_from_config,
    'regulatory_from_config'
  );

  const applied = margin.csaSpecApplyImTerms(usd, 60_000_000, 5_000_000);
  close(
    {
      gross_initial_margin: amount(applied.gross_initial_margin),
      required_collateral: amount(applied.required_collateral),
      current_collateral: amount(applied.current_collateral),
      transfer: amount(applied.transfer),
      currency: applied.transfer.currency,
      segregated: applied.segregated,
    },
    csa.apply_im_terms,
    'apply_im_terms'
  );

  assert.equal(margin.csaSpecValidate(usd), undefined);
  throwsKind(() => margin.csaSpecValidate({ ...usd, calendar_id: 'nowhere' }), 'validation');
  throwsKind(() => margin.csaSpecValidate({ ...usd, surprise: 1 }), 'validation');
  throwsKind(() => margin.csaSpecRegulatory('XXX', 'id', 'curve'), 'validation');
  throwsKind(
    () => margin.csaSpecToBuilder(usd).imParams(imParams('simm', 10.5, 0, 0, true)),
    'validation'
  );
});

test('OtcMarginSpec twins match Python fixture', () => {
  const expected = parity.otc_margin_spec;
  const usd = margin.csaSpecUsdRegulatory('USD-OIS');
  const bilateralSimm = margin.otcMarginSpecBilateralSimm(usd);
  const bilateralSchedule = margin.otcMarginSpecBilateralSchedule(usd);
  const cleared = margin.otcMarginSpecCleared('LCH', 'EUR', 'EUR-ESTR');
  const usdBilateral = margin.otcMarginSpecUsdBilateral('USD-OIS');
  const noImSpec = margin.otcMarginSpecBilateralSimm(
    margin.csaSpecToBuilder(usd).imParams(null).build()
  );

  close(bilateralSimm, expected.bilateral_simm, 'bilateral_simm');
  close(bilateralSchedule, expected.bilateral_schedule, 'bilateral_schedule');
  close(cleared, expected.cleared, 'cleared');
  close(usdBilateral, expected.usd_bilateral, 'usd_bilateral');
  close(
    {
      bilateral_simm: margin.otcMarginSpecGetImMethodology(bilateralSimm),
      bilateral_schedule: margin.otcMarginSpecGetImMethodology(bilateralSchedule),
      cleared: margin.otcMarginSpecGetImMethodology(cleared),
      no_im: margin.otcMarginSpecGetImMethodology(noImSpec),
    },
    expected.get_im_methodology,
    'get_im_methodology'
  );
  close(
    {
      bilateral: margin.otcMarginSpecCcp(usdBilateral),
      cleared: margin.otcMarginSpecCcp(cleared),
    },
    expected.ccp,
    'ccp'
  );
  close(
    {
      bilateral: margin.otcMarginSpecBaseCurrency(usdBilateral),
      cleared: margin.otcMarginSpecBaseCurrency(cleared),
    },
    expected.base_currency,
    'base_currency'
  );
});

test('EligibleCollateralSchedule twins match Python', () => {
  const schedule = parity.schedule;
  const bcbs = margin.eligibleCollateralScheduleBcbsStandard();
  const cashOnly = margin.eligibleCollateralScheduleCashOnly();
  close(bcbs, schedule.bcbs, 'bcbs');
  close(cashOnly, schedule.cash_only, 'cash_only');
  close(margin.eligibleCollateralScheduleUsTreasuries(), schedule.us_treasuries, 'us_treasuries');
  close(
    margin.eligibleCollateralScheduleFromFinstackConfig(marginOverlayConfig(), 'bcbs_standard'),
    schedule.from_finstack_config,
    'from_finstack_config'
  );
  throwsKind(
    () => margin.eligibleCollateralScheduleFromFinstackConfig(new core.FinstackConfig(), 'nowhere'),
    'validation'
  );
  assert.deepEqual(
    [
      margin.eligibleCollateralScheduleIsEligible(bcbs, 'equity'),
      margin.eligibleCollateralScheduleIsEligible(cashOnly, 'equity'),
    ],
    schedule.is_eligible
  );
  close(
    [
      margin.eligibleCollateralScheduleHaircutFor(bcbs, 'government_bonds'),
      margin.eligibleCollateralScheduleHaircutFor(cashOnly, 'equity'),
    ],
    schedule.haircut_for,
    'haircut_for'
  );
  close(
    [
      margin.eligibleCollateralScheduleHaircutForMaturity(bcbs, 'government_bonds', 0.5),
      margin.eligibleCollateralScheduleHaircutForMaturity(bcbs, 'government_bonds', 7.0),
    ],
    schedule.haircut_for_maturity,
    'haircut_for_maturity'
  );
  close(
    margin.eligibleCollateralScheduleCheckConcentrationLimits(schedule.limited, [
      ['equity', 80],
      ['cash', 20],
    ]),
    schedule.breaches,
    'breaches'
  );
  close(
    margin.eligibleCollateralScheduleCheckConcentrationLimits(bcbs, [
      ['government_bonds', 80],
      ['cash', 20],
    ]),
    schedule.no_breaches,
    'no_breaches'
  );
  throwsKind(
    () => margin.eligibleCollateralScheduleCheckConcentrationLimits(bcbs, [['equity', '80']]),
    'validation'
  );
});

test('margin metric constructors and methods match Python', () => {
  const metrics = parity.metrics;
  const utilization = margin.marginUtilization(8_000_000, 10_000_000, 'USD');
  close(utilization, metrics.utilization.wire, 'utilization');
  close(margin.marginUtilizationRatio(utilization), metrics.utilization.ratio, 'ratio');
  assert.equal(margin.marginUtilizationIsAdequate(utilization), metrics.utilization.is_adequate);
  close(margin.marginUtilizationShortfall(utilization), metrics.utilization.shortfall, 'shortfall');
  assert.equal(margin.marginUtilizationRatio(margin.marginUtilization(1, 0, 'USD')), Infinity);
  throwsKind(() => margin.marginUtilization(-1, 10, 'USD'), 'validation');

  const excess = margin.excessCollateral(12_000_000, 10_000_000, 'USD');
  close(excess, metrics.excess.wire, 'excess');
  assert.equal(margin.excessCollateralHasExcess(excess), metrics.excess.has_excess);
  assert.equal(margin.excessCollateralHasShortfall(excess), metrics.excess.has_shortfall);
  close(
    margin.excessCollateralExcessFraction(excess),
    metrics.excess.excess_fraction,
    'excess_fraction'
  );

  const fundingCost = margin.marginFundingCost(10_000_000, 0.05, 0.03, 'USD');
  close(fundingCost, metrics.funding_cost.wire, 'funding_cost');
  close(
    margin.marginFundingCostSpreadRate(fundingCost),
    metrics.funding_cost.spread,
    'spread rate'
  );
  close(margin.marginFundingCostSpreadBp(fundingCost), 200, 'spread basis points');
  close(
    margin.marginFundingCostCostForPeriod(fundingCost, 0.25),
    metrics.funding_cost.cost_for_period,
    'cost_for_period'
  );

  const haircut01 = margin.haircut01(10_000_000, 0.02, 'USD');
  close(haircut01, metrics.haircut01.wire, 'haircut01');
  close(margin.haircut01HaircutBp(haircut01), metrics.haircut01.haircut_bp, 'haircut_bp');
});

test('FundingConfig, profile and decay twins match Python', () => {
  const xva = parity.xva;
  close(
    margin.fundingConfigEffectiveBenefitBp(xva.funding.wire),
    xva.funding.effective_benefit_bp,
    'benefit'
  );
  close(
    margin.fundingConfigEffectiveBenefitBp(xva.funding.symmetric_wire),
    xva.funding.symmetric_benefit_bp,
    'symmetric benefit'
  );
  throwsKind(() => margin.fundingConfigEffectiveBenefitBp({ funding_spread_bp: -1 }), 'validation');

  const constant = 'constant';
  const linear = margin.imDecayProfileLinearToMaturity(5.0);
  const sqrtTime = margin.imDecayProfileSqrtTime(4.0);
  close(constant, xva.decay.constant, 'constant');
  close(linear, xva.decay.linear, 'linear');
  close(sqrtTime, xva.decay.sqrt_time, 'sqrt_time');
  close(
    [
      margin.imDecayProfileFactor(constant, 3.0),
      margin.imDecayProfileFactor(linear, 3.0),
      margin.imDecayProfileFactor(sqrtTime, 3.0),
    ],
    xva.decay.factors,
    'factors'
  );
  close(
    margin.imDecayProfileFactor('{"linear_to_maturity":{"maturity_years":5.0}}', 3.0),
    xva.decay.factors[1],
    'factor from JSON text'
  );
  throwsKind(() => margin.imDecayProfileLinearToMaturity(0), 'validation', /maturity_years/);
  throwsKind(() => margin.imDecayProfileFactor('exponential', 1.0), 'validation');

  const im = {
    as_of: '2025-01-01',
    currency: 'USD',
    basis: {
      kind: 'external',
      source_id: 'supplied-im',
      netting_set: {
        kind: 'bilateral',
        counterparty_id: 'bank',
        csa_id: 'agreement',
      },
    },
    dates: ['2025-01-01', '2026-01-01'],
    im_values: [10, 5],
  };
  assert.equal(margin.imProfileValidate(im), undefined);
  const imTimes = margin.imProfileTimes({
    ...im,
    dates: ['2025-01-01', '2025-02-01', '2026-01-01'],
    im_values: [10, 8, 5],
  });
  assert.ok(imTimes instanceof Float64Array);
  assert.deepEqual(
    Array.from(imTimes),
    // ACT/365F ledger at 0, 31 and 365 elapsed days.
    [0, 0.08493150684931507, 1]
  );
  throwsKind(() => margin.imProfileTimes({ ...im, im_values: [10] }), 'validation');
  throwsKind(
    () => margin.imProfileValidate({ ...im, dates: ['2025-01-01', '2025-01-01'] }),
    'validation',
    /strictly increase/
  );
  const exposure = {
    as_of: '2025-01-01',
    currency: 'USD',
    basis: { kind: 'external', source_id: 'parity-test', policy_id: 'unsecured' },
    dates: ['2025-01-01', '2026-01-01'],
    times: [0, 1],
    mtm_values: [0, 0],
    epe: [0, 0],
    ene: [0, 0],
    diagnostics: { market_roll_failures: 0, valuation_failures: 0, total_time_points: 2 },
  };
  assert.equal(margin.exposureProfileValidate(exposure), undefined);
  throwsKind(
    () => margin.exposureProfileValidate({ ...exposure, mtm_values: [0] }),
    'validation',
    /vector lengths must be equal/
  );
  throwsKind(
    () => margin.exposureProfileValidate({ ...exposure, times: [0.5, 1] }),
    'validation',
    /explicit time-zero/
  );
});

test('CSA and netting identifiers resolve contractual requirements in Rust', () => {
  const usd = margin.csaSpecUsdRegulatory('USD-OIS');
  assert.equal(margin.csaSpecRequiresIm(usd), true);
  assert.equal(margin.csaSpecRequiresIm({ ...usd, im_params: null }), false);

  const bilateral = { kind: 'bilateral', counterparty_id: 'bank', csa_id: 'agreement' };
  assert.equal(margin.nettingSetIdCounterpartyId(bilateral), 'bank');
  const cleared = { kind: 'cleared', ccp_id: 'ccp' };
  assert.equal(margin.nettingSetIdCounterpartyId(cleared), 'ccp');
  throwsKind(() => margin.nettingSetIdCounterpartyId({ kind: 'cleared' }), 'validation');
});

test('SimmSensitivities and SimmCalculator match Python', () => {
  const simm = parity.simm;
  const sens = simmSensitivities();
  close(wire(sens.toJson()), simm.wire, 'wire');
  assert.equal(sens.baseCurrency, simm.base_currency);
  assert.deepEqual([new margin.SimmSensitivities('USD').isEmpty(), sens.isEmpty()], simm.is_empty);
  close(sens.totalIrDelta(), simm.total_ir_delta, 'total_ir_delta');
  close(sens.totalEquityDelta(), simm.total_equity_delta, 'total_equity_delta');
  close(sens.scaled(2).totalIrDelta(), simm.scaled_total_ir_delta, 'scaled');
  throwsKind(() => sens.scaledToCurrency('EUR', 0.9), 'validation', /fx_delta/);
  const nonFxSens = new margin.SimmSensitivities('USD');
  nonFxSens.addIrDelta('USD', '5Y', 50_000);
  nonFxSens.addIrDelta('USD', '10Y', -20_000);
  const inEur = nonFxSens.scaledToCurrency('EUR', 0.9);
  close(
    { base_currency: inEur.baseCurrency, total_ir_delta: inEur.totalIrDelta() },
    simm.eur,
    'eur'
  );
  const merged = simmSensitivities();
  merged.merge(sens);
  close(merged.totalIrDelta(), simm.merged_total_ir_delta, 'merged');
  assert.equal(sens.validate(), undefined);

  const roundTrip = margin.SimmSensitivities.fromJson(sens.toJson());
  close(wire(roundTrip.toJson()), simm.wire, 'round trip');
  close(wire(margin.SimmSensitivities.fromJson(simm.wire).toJson()), simm.wire, 'from object');

  const calculator = new margin.SimmCalculator();
  close(
    { version: calculator.version, mpor_days: calculator.mporDays },
    simm.calculator,
    'calculator'
  );
  assert.equal(new margin.SimmCalculator('v2_6', 5).mporDays, simm.calculator_mpor_override);
  const im = calculator.calculateFromSensitivities(sens, 'USD', '2025-01-15');
  close(wire(im), simm.im, 'im');

  // Independent SIMM 2.6 ten-day worksheet. USD 5Y/10Y weights 60,
  // correlation .95. No concentration. Credit weights 90 and 1300,
  // equity 50, crude 29 and EUR 7.4. Equity curvature uses 365 days
  // and the squared .995 normal quantile. Apply the six-class correlation
  // matrix to delta + vega + curvature before taking the portfolio norm.
  close(im.amount.amount, '3176639.57864463', 'SIMM USD');
  assert.equal(im.amount.currency, 'USD');
  for (const [component, expected] of Object.entries({
    IR_Delta: 1897366.5961010277,
    IR_Vega: 920,
    Credit_Qualifying_Delta: 270000,
    Credit_Qualifying_Vega: 380,
    Credit_NonQualifying_Delta: 1950000,
    Credit_NonQualifying_Vega: 152,
    Equity_Delta: 500000,
    Equity_Vega: 216,
    Equity_Curvature: 127.24459234835199,
    Commodity_Delta: 58000,
    Commodity_Vega: 61.05,
    FX_Delta: 37000,
    FX_Vega: 82.08,
  })) {
    const got = margin.imResultBreakdownAmount(im, component);
    assert.equal(got.currency, 'USD');
    close(Number(got.amount), expected, component);
  }
  assert.equal(sens.totalIrDelta(), 30000);
  assert.equal(sens.totalEquityDelta(), 10000);
  assert.equal(sens.scaled(2).totalIrDelta(), 60000);
  assert.equal(inEur.totalIrDelta(), 27000);
  assert.equal(merged.totalIrDelta(), 60000);
  assert.deepEqual(margin.imResultBreakdownKeys(im), simm.breakdown_keys);
  close(margin.imResultBreakdownAmount(im, 'IR_Delta'), simm.breakdown_ir_delta, 'IR_Delta');
  assert.equal(margin.imResultBreakdownAmount(im, 'nope'), undefined);

  throwsKind(
    () => new margin.SimmSensitivities('USD').merge(new margin.SimmSensitivities('EUR')),
    'validation',
    /cannot merge SIMM sensitivities in EUR into a USD container/
  );
  throwsKind(() => new margin.SimmSensitivities('ZZZ'), 'validation');
  throwsKind(() => new margin.SimmCalculator('v9'), 'validation');
  const typo = new margin.SimmSensitivities('USD');
  typo.addIrDelta('USD', '7Y', 1);
  throwsKind(() => typo.validate(), 'validation');
  throwsKind(() => sens.addCurvature({ risk_class: 'equity' }), 'validation');

  const allCurv = new margin.SimmSensitivities('USD');
  for (const entry of [
    {
      risk_class: 'interest_rate',
      bucket: 'USD',
      factor: 'OIS',
      risk_tenor: '5Y',
      expiry_tenor: '1Y',
      volatility_weighted_vega: 1_000,
    },
    {
      risk_class: 'credit_qualifying',
      bucket: 'sovereign',
      factor: 'ACME',
      risk_tenor: '5Y',
      expiry_tenor: '1Y',
      volatility_weighted_vega: 1_000,
    },
    {
      risk_class: 'credit_non_qualifying',
      bucket: 'residual',
      factor: 'RMBS',
      risk_tenor: '5Y',
      expiry_tenor: '1Y',
      volatility_weighted_vega: 1_000,
    },
    {
      risk_class: 'equity',
      bucket: 'residual',
      factor: 'AAPL',
      expiry_tenor: '1Y',
      volatility_weighted_vega: 1_000,
    },
    {
      risk_class: 'fx',
      bucket: 'fx',
      factor: 'EUR/USD',
      expiry_tenor: '1Y',
      volatility_weighted_vega: 1_000,
    },
    {
      risk_class: 'commodity',
      bucket: '1',
      factor: 'CL',
      expiry_tenor: '1Y',
      volatility_weighted_vega: 1_000,
    },
  ]) {
    allCurv.addCurvature(entry);
  }
  const allCurvIm = calculator.calculateFromSensitivities(allCurv, 'USD', '2025-01-15');
  const expectedCurvKeys = [
    'Commodity_Curvature',
    'Credit_NonQualifying_Curvature',
    'Credit_Qualifying_Curvature',
    'Equity_Curvature',
    'FX_Curvature',
    'IR_Curvature',
  ];
  assert.deepEqual(margin.imResultBreakdownKeys(allCurvIm), expectedCurvKeys);
  assert.deepEqual(
    allCurvIm.simm_detail.components.map((component) => component.component).sort(),
    expectedCurvKeys
  );
  for (const key of expectedCurvKeys) {
    const componentIm = margin.imResultBreakdownAmount(allCurvIm, key);
    assert.ok(componentIm !== undefined, `missing breakdown amount for ${key}`);
    assert.equal(componentIm.currency, 'USD');
    assert.ok(Number(componentIm.amount) > 0, `expected positive curvature IM for ${key}`);
  }
});

test('imProfileFromSimm and computeMva match Python', () => {
  const sens = simmSensitivities();
  const calculator = new margin.SimmCalculator();
  const projection = {
    as_of: '2025-01-01',
    currency: 'USD',
    scope_source: 'shared-parity-risk',
    netting_set: { kind: 'bilateral', counterparty_id: 'bank', csa_id: 'agreement' },
    dates: ['2025-01-01', '2026-01-01', '2027-01-01', '2028-12-31'],
    decay: margin.imDecayProfileLinearToMaturity(5.0),
  };
  const profile = margin.imProfileFromSimm(calculator, sens, projection);
  close(profile, parity.mva.profile, 'profile');
  // ACT/365F elapsed years 0, 1, 2 and 4. Five-year linear runoff of
  // the independent SIMM worksheet leaves 100%, 80%, 60% and 20%.
  assert.deepEqual(profile.dates, projection.dates);
  assert.deepEqual([...margin.imProfileTimes(profile)], [0, 1, 2, 4]);
  close(
    profile.im_values,
    [3176639.57864463, 2541311.6629157043, 1905983.7471867779, 635327.9157289258],
    'projected USD IM'
  );

  const discount = core.DiscountCurve.flat('USD-OIS', '2025-01-01', 0.03, 'act_365f');
  const hazard = core.HazardCurve.flat('BANK', '2025-01-01', 0.02, 0.4, 'act_365f');
  const spreads = {
    kind: 'dated',
    knots: [
      ['2025-01-01', 50],
      ['2030-01-01', 80],
    ],
  };
  assert.throws(
    () => margin.computeMva(profile, spreads, discount),
    /Choose a hazard curve or null/
  );
  const base = margin.computeMva(profile, spreads, discount, null);
  const risky = margin.computeMva(JSON.stringify(profile), spreads, discount, hazard);
  close(base, parity.mva.without_survival, 'null survival');
  close(risky, parity.mva.with_survival, 'with_survival');

  // Four-point Gauss-Legendre integration of linearly interpolated IM,
  // dated spread (50 to 80 bp over 1826 days), 3% discount and, for
  // the second row, 2% survival. Quadrature is exact for these products.
  for (const [result, total, costs] of [
    [base, 43050.18474253569, [14900.985469111089, 12518.00849081836, 15631.190782606242]],
    [risky, 41677.46211859361, [14756.878799227623, 12152.99287439145, 14767.590444974536]],
  ]) {
    close(result.average_im, 1905983.7471867779, 'time-weighted IM');
    close(result.mva, total, 'USD funding cost');
    close(
      result.intervals.map((interval) => interval.contribution),
      costs,
      'interval costs'
    );
  }
  throwsKind(
    () =>
      margin.imProfileFromSimm(calculator, sens, {
        ...projection,
        dates: [...projection.dates].reverse(),
      }),
    'validation'
  );
});

test('ScheduleImCalculator matches Python', () => {
  const expected = parity.schedule_im;
  const schedule = margin.ScheduleImCalculator.fromRegistryId('bcbs_iosco');
  close(schedule.rate('interest_rate', 5.0), expected.rate, 'rate');
  assert.equal(schedule.rate('interest_rate', 5), 0.04);
  assert.equal(schedule.rate('credit', 3), 0.05);
  close(
    {
      mpor_days: schedule.mporDays,
    },
    expected.defaults,
    'defaults'
  );
  close(
    margin.ScheduleImCalculator.fromRegistryId(parity.constants.BCBS_IOSCO_SCHEDULE_ID).rate(
      'credit',
      3.0
    ),
    expected.from_registry_rate,
    'from_registry_rate'
  );
  const single = schedule.calculateForNotional(
    1_000_000,
    'USD',
    'interest_rate',
    5.0,
    '2025-01-15'
  );
  close(wire(single), expected.for_notional, 'for_notional');
  assert.equal(single.amount.amount, '40000');
  const netted = schedule.calculateNettingSetWithNgr(
    [
      [2e6, 1e8, 'interest_rate', 5.0],
      [-1.5e6, 8e7, 'credit', 3.0],
    ],
    'USD',
    '2025-01-15'
  );
  close(wire(netted), expected.ngr, 'ngr');
  // BCBS-IOSCO gross IM USD 8m, net-to-gross replacement cost .25.
  // The resulting 55% charge is USD 4.4m.
  assert.equal(netted.amount.amount, '4400000');
  assert.equal(schedule.calculateNettingSetWithNgr([], 'USD', '2025-01-15'), undefined);
  throwsKind(() => margin.ScheduleImCalculator.fromRegistryId('nope'), 'not_found');
});

test('HaircutImCalculator matches Python', () => {
  const expected = parity.haircut_im;
  const haircut = margin.HaircutImCalculator.fromSchedule(
    margin.eligibleCollateralScheduleBcbsStandard()
  );
  close(haircut.haircutFor('cash'), expected.haircut_for_cash, 'haircut_for_cash');
  assert.equal(haircut.mporDays, expected.mpor_days);
  close(
    margin.HaircutImCalculator.fromSchedule(margin.eligibleCollateralScheduleUsTreasuries())
      .withCollateralTerms(7.0, 'AAA')
      .haircutFor('government_bonds'),
    expected.treasuries_terms_haircut,
    'treasuries_terms_haircut'
  );
  close(
    margin.HaircutImCalculator.fromSchedule(parity.schedule.cash_only).haircutFor('cash'),
    expected.from_schedule_haircut,
    'from_schedule_haircut'
  );
  close(haircut.eligibleCollateral, expected.eligible_collateral, 'eligible_collateral');
  const cash = haircut.calculateForCollateral(10_000_000, 'USD', 'cash', true, '2025-01-15');
  close(wire(cash), expected.for_collateral, 'for_collateral');
  assert.equal(haircut.haircutFor('cash'), 0);
  assert.equal(cash.amount.amount, '800000'); // BCBS 8% currency mismatch
  throwsKind(
    () => haircut.calculateForCollateral(10_000_000, 'USD', 'cash', 'yes', '2025-01-15'),
    'invalid_type'
  );
  throwsKind(() => haircut.withCollateralTerms(-1), 'validation');
});

test('VmCalculator and the VmResult twins match Python', () => {
  const expected = parity.vm;
  const calc = new margin.VmCalculator(margin.csaSpecUsdRegulatory('USD-OIS'));
  assert.equal(calc.csa.id, expected.csa_id);
  const result = calc.calculate(1_000_000, 0, 'USD', '2024-06-17');
  close(result, expected.result, 'result');
  // USD regulatory CSA, zero threshold, no opening collateral and
  // USD 500k minimum transfer. Amounts are from the desk's perspective.
  assert.deepEqual(result.collect_amount, { amount: '1000000', currency: 'USD' });
  assert.deepEqual(result.post_amount, { amount: '0', currency: 'USD' });
  assert.equal(result.settlement_date, '2024-06-18');
  assert.equal(margin.vmResultRequiresCall(result), true);
  close(margin.vmResultNetMargin(result), expected.net_margin, 'net_margin');
  assert.equal(margin.vmResultRequiresCall(result), expected.requires_call);

  const calls = calc.generateMarginCalls(
    [
      ['2024-06-17', 1_000_000],
      ['2024-06-18', 2_500_000],
      ['2024-06-19', 500_000],
    ],
    0
  );
  close(
    calls.map((call) => ({
      call_date: call.call_date,
      settlement_date: call.settlement_date,
      call_type: call.call_type,
      amount: amount(call.amount),
      mtm_trigger: amount(call.mtm_trigger),
      threshold: amount(call.threshold),
      mta_applied: amount(call.mta_applied),
      currency: call.amount.currency,
    })),
    expected.calls,
    'calls'
  );
  // Cumulative held balances are USD 1m, USD 2.5m and USD .5m.
  // Juneteenth rolls the third call to June 20, plus one settlement day.
  assert.deepEqual(
    calls.map((call) => [call.call_date, call.settlement_date, call.call_type, call.amount.amount]),
    [
      ['2024-06-17', '2024-06-18', 'variation_margin_collect', '1000000'],
      ['2024-06-18', '2024-06-20', 'variation_margin_collect', '1500000'],
      ['2024-06-20', '2024-06-21', 'variation_margin_post', '2000000'],
    ]
  );
  const dates = calc.marginCallDates('2024-06-17', '2024-06-21');
  assert.deepEqual(dates, expected.call_dates);
  assert.deepEqual(dates, ['2024-06-17', '2024-06-18', '2024-06-20', '2024-06-21']);
  throwsKind(() => calc.calculate(1_000_000, 0, 'EUR', '2024-06-17'), 'validation');
  throwsKind(() => new margin.VmCalculator({ id: 'x' }), 'validation');

  // H14 VM parity: strictly increasing dates, reversed schedule window, and OnDemand weekend-only window.
  throwsKind(
    () =>
      calc.generateMarginCalls(
        [
          ['2025-01-16', 1_000_000],
          ['2025-01-15', 2_000_000],
        ],
        0
      ),
    'validation'
  );
  throwsKind(() => calc.marginCallDates('2025-01-16', '2025-01-15'), 'validation');
  const onDemandCsa = {
    ...calc.csa,
    vm_params: { ...calc.csa.vm_params, frequency: 'on_demand' },
  };
  assert.deepEqual(
    new margin.VmCalculator(onDemandCsa).marginCallDates('2025-01-11', '2025-01-12'),
    []
  );
});

test('FrtbSensitivities and FrtbSbaEngine match Python', () => {
  const expected = parity.frtb;
  const sens = frtbSensitivities();
  close(wire(sens.toJson()), expected.wire, 'wire');
  assert.equal(sens.baseCurrency, expected.base_currency);
  assert.equal(sens.validate(), undefined);
  close(wire(margin.FrtbSensitivities.fromJson(sens.toJson()).toJson()), expected.wire, 'trip');

  close(wire(new margin.FrtbSbaEngine().calculate(sens)), expected.charge, 'charge');
  close(
    wire(new margin.FrtbSbaEngine(['high']).calculate(sens)),
    expected.charge_high,
    'charge_high'
  );

  const engine = new margin.FrtbSbaEngine(['low', 'high'], ['girr', 'fx']);
  close(
    { scenarios: engine.scenarios, risk_classes: engine.riskClasses },
    expected.engine,
    'engine'
  );
  const all = new margin.FrtbSbaEngine();
  close(
    { scenarios: all.scenarios, risk_classes: all.riskClasses },
    expected.engine_default,
    'engine_default'
  );
  close(wire(engine.calculate(sens)), expected.engine_charge, 'engine_charge');

  throwsKind(
    () => new margin.FrtbSbaEngine(['extreme']),
    'validation',
    /unknown variant `extreme`/
  );
  throwsKind(() => new margin.FrtbSbaEngine([]), 'validation', /at least one correlation scenario/);
  throwsKind(() => sens.addEquityDelta('AAPL', 1.5, 1), 'invalid_type');
  throwsKind(
    () =>
      sens.addDrcPosition({
        issuer: 'X',
        jtd_amount: 1,
        rating_bucket: 4,
        sector: 'nope',
        seniority: 'senior_unsecured',
        maturity_years: 1,
        pnl_adjustment: 0.0,
      }),
    'validation'
  );
});

test('SA-CCR configuration twins and SaCcrEngine match Python', () => {
  const expected = parity.saccr;
  const nettingSet = { kind: 'bilateral', counterparty_id: 'CPTY', csa_id: 'CSA' };
  const unmargined = margin.saCcrNettingSetConfigUnmargined(nettingSet, 0, '2025-01-15');
  const margined = margin.saCcrNettingSetConfigMargined(
    nettingSet,
    10_000,
    50_000,
    5_000,
    0,
    10,
    '2025-01-15'
  );
  close(unmargined, expected.unmargined, 'unmargined');
  close(margined, expected.margined, 'margined');
  assert.equal(margin.saCcrNettingSetConfigValidate(margined), undefined);
  throwsKind(
    () => margin.saCcrNettingSetConfigMargined(nettingSet, 0, -1, 0, 0, 10, '2025-01-15'),
    'validation'
  );

  const trades = expected.trades;
  const saCcr = new margin.SaCcrEngine();
  close(wire(saCcr.calculateEad(trades, unmargined)), expected.ead_unmargined, 'ead_unmargined');
  close(wire(saCcr.calculateEad(trades, margined)), expected.ead_margined, 'ead_margined');
  close(
    wire(new margin.SaCcrEngine(1.5).calculateEad(trades, unmargined)),
    expected.ead_alpha,
    'ead_alpha'
  );
  assert.deepEqual(
    [new margin.SaCcrEngine().alpha, new margin.SaCcrEngine(1.5).alpha],
    expected.engine_alpha
  );
  close(
    wire(new margin.SaCcrEngine(1.5).calculateEad(JSON.stringify(trades), unmargined)),
    expected.engine_ead,
    'engine_ead'
  );
  throwsKind(() => new margin.SaCcrEngine(0.5), 'validation', /alpha/);
});

test('addRraoPosition requires the exotic flag', () => {
  const sens = new margin.FrtbSensitivities('USD');
  throwsKind(() => sens.addRraoPosition('X', 1_000_000), 'invalid_type');
  sens.addRraoPosition('X', 1_000_000, false);
});

test('GIRR requires explicit risk currency and DRC delegates complete Rust validation', () => {
  const sens = new margin.FrtbSensitivities('USD');
  assert.throws(() => sens.addGirrDelta('5Y', 100));
  sens.addGirrDelta('EUR', 'EUR-ESTR', '5Y', 100);
  assert.deepEqual(JSON.parse(sens.toJson()).girr_delta, [['EUR', 'EUR-ESTR', '5Y', 100]]);
  const position = {
    issuer: 'ACME',
    jtd_amount: 1_000_000,
    rating_bucket: 4,
    sector: 'corporate',
    seniority: 'senior_unsecured',
    maturity_years: 2,
  };
  for (const change of [
    { maturity_years: -1 },
    { rating_bucket: 0 },
    { seniority: 'equity', sector: 'sovereign' },
    { asset_type: 'corporate' },
  ]) {
    assert.throws(() => sens.addDrcPosition({ ...position, ...change }));
  }
  assert.deepEqual(JSON.parse(sens.toJson()).drc_positions, []);
  sens.addDrcPosition(position);
  assert.equal(new margin.FrtbSbaEngine().calculate(sens).drc, 45_000);
});

test('instrument roundtrip preserves the CSA-owned no-IM election', () => {
  const csa = margin.csaSpecUsdRegulatory('USD-OIS');
  csa.im_params = null;
  csa.vm_params.frequency = 'weekly';
  csa.vm_params.settlement_lag = 3;
  const spec = { csa, clearing_status: 'bilateral' };
  const payload = JSON.parse(valuations.instruments.InterestRateSwap.example().toJson());
  payload.instrument.spec.margin_spec = spec;
  const swap = valuations.instruments.InterestRateSwap.fromJson(JSON.stringify(payload));
  const canonical = { csa: { ...csa }, clearing_status: 'bilateral' };
  delete canonical.csa.im_params;
  assert.deepEqual(swap.marginSpec, canonical);
  assert.deepEqual(JSON.parse(swap.toJson()).instrument.spec.margin_spec, canonical);
  for (const retired of ['im_methodology', 'vm_frequency', 'settlement_lag']) {
    payload.instrument.spec.margin_spec = { ...spec, [retired]: 'simm' };
    assert.throws(
      () => valuations.instruments.InterestRateSwap.fromJson(JSON.stringify(payload)),
      /unknown field/
    );
  }
});

test('standalone SIMM nets opposing contractual sensitivities before calculating IM', () => {
  const asOf = '2023-12-20';
  const snapshot = new core.MarketContext();
  snapshot.insert(core.DiscountCurve.flat('USD-OIS', asOf, 0.04, 'act_365f'));
  snapshot.insert(core.ForwardCurve.flat('USD-SOFR-3M', asOf, 0.045, 'act_360'));
  const payer = JSON.parse(valuations.instruments.InterestRateSwap.example().toJson());
  const receiver = structuredClone(payer);
  receiver.instrument.spec.id = 'RECEIVER';
  receiver.instrument.spec.side = 'receive';
  const single = valuations.calculateSimm([payer], snapshot, asOf);
  const net = valuations.calculateSimm([payer, receiver], snapshot, asOf);
  // Independent QuantLib 1.43 Fed/SOFR schedule, upward +1 bp exact-vertex
  // zero-rate shocks and SIMM 2.6 D.2 aggregation with subcurve correlation phi = 0.993.
  // Half-cent finite-difference allowance.
  assert.ok(Math.abs(Number(single.amount.amount) - 275068.36607229937) <= 0.005);
  assert.ok(Math.abs(Number(net.amount.amount)) < 1e-5);
  assert.throws(() => valuations.calculateSimm([], snapshot, asOf), /empty/);
  assert.throws(() => valuations.calculateSimm([payer], snapshot, asOf, null, 0), /MPOR/);
  // USD 10m swaps 5.04 years out: 4% BCBS-IOSCO rate, USD 400,000 gross each;
  // opposite marks give NGR 0, so 0.4 x 800,000.
  const schedule = valuations.calculateScheduleIm([payer, receiver], snapshot, asOf);
  assert.ok(Math.abs(Number(schedule.amount.amount) - 320_000) < 1e-6);
  assert.throws(
    () => valuations.calculateScheduleIm([], snapshot, asOf),
    /at least one instrument/
  );
});

test('typed margin authoring validates agreement terms and the default-risk position', () => {
  const usd = new core.Currency('USD');
  const base = margin.csaSpecUsdRegulatory('USD-OIS');
  const withThreshold = margin
    .csaSpecToBuilder(base)
    .vmThreshold(new core.Money(250_000, usd), new core.Money(50_000, usd))
    .imParams(null)
    .build();
  assert.equal(Number(base.vm_params.threshold.amount), 0);
  assert.equal(Number(withThreshold.vm_params.threshold.amount), 250_000);
  assert.equal(Number(withThreshold.vm_params.mta.amount), 50_000);
  assert.equal(withThreshold.im_params, undefined);
  assert.throws(() => margin.csaSpecBuilder('EXPLICIT', 'USD', 'USD-OIS').build(), /calendar_id/);

  const position = margin.drcPosition({
    issuer: 'ACME',
    jtd_amount: 1_000_000,
    rating_bucket: 3,
    sector: 'corporate',
    seniority: 'senior_unsecured',
    maturity_years: 2,
  });
  const sens = new margin.FrtbSensitivities('USD');
  sens.addDrcPosition(position);
  // MAR22, unhedged A-rated senior unsecured, 75% LGD and 3% weight.
  assert.equal(new margin.FrtbSbaEngine().calculate(sens).drc, 22500);
  assert.throws(() => margin.drcPosition({ ...position, maturity_years: -1 }), /maturity/);
});

test('Slice 3 validation, concentration, cleared CSA, runoff and SIMM boundaries', () => {
  // B6: split-lot aggregation and negative/NaN rejection
  const corpSchedule = {
    eligible: [
      { asset_class: 'cash', haircut: 0.0, fx_haircut_addon: 0.08 },
      {
        asset_class: 'corporate_bonds',
        min_rating: 'BBB',
        haircut: 0.04,
        fx_haircut_addon: 0.08,
        concentration_limit: 0.3,
      },
    ],
    default_haircut: null,
  };
  const breaches = margin.eligibleCollateralScheduleCheckConcentrationLimits(corpSchedule, [
    ['corporate_bonds', 25],
    ['cash', 50],
    ['corporate_bonds', 25],
  ]);
  assert.equal(breaches.length, 1);
  assert.ok(Math.abs(breaches[0].fraction - 0.5) < 1e-12);
  throwsKind(
    () =>
      margin.eligibleCollateralScheduleCheckConcentrationLimits(corpSchedule, [
        ['cash', 100],
        ['corporate_bonds', -1],
      ]),
    'validation'
  );
  throwsKind(
    () =>
      margin.eligibleCollateralScheduleCheckConcentrationLimits(corpSchedule, [
        ['cash', 1e308],
        ['corporate_bonds', 1e308],
      ]),
    'validation',
    /overflow/
  );
  throwsKind(
    () =>
      margin.eligibleCollateralScheduleCheckConcentrationLimits(corpSchedule, [
        ['corporate_bonds', 1e308],
        ['corporate_bonds', 1e308],
      ]),
    'validation',
    /overflow/
  );

  // H15: haircutForMaturity rejects NaN/negative remainingYears
  assert.equal(
    margin.eligibleCollateralScheduleHaircutForMaturity(corpSchedule, 'cash', NaN),
    undefined
  );
  assert.equal(
    margin.eligibleCollateralScheduleHaircutForMaturity(corpSchedule, 'cash', -0.01),
    undefined
  );

  // H6: cleared spec zero VM MTA & blank ccp/curve rejection; JPY regulatory CSA scale
  const cleared = margin.otcMarginSpecCleared('LCH', 'USD', 'USD-OIS');
  assert.equal(cleared.csa.vm_params.mta.amount, '0');
  throwsKind(() => margin.otcMarginSpecCleared('', 'USD', 'USD-OIS'), 'validation');
  throwsKind(() => margin.otcMarginSpecCleared('LCH', 'USD', ''), 'validation');

  const jpy = margin.csaSpecRegulatory('JPY', 'JPY-CSA', 'JPY-TONA');
  assert.equal(jpy.vm_params.mta.amount, '70000000');
  assert.equal(jpy.vm_params.rounding.amount, '1000000');
  assert.equal(jpy.im_params.threshold.amount, '7000000000');

  // H9: credit tenors restricted to 5 points and same-currency FX vega rejected
  const badCredit = new margin.SimmSensitivities('USD');
  badCredit.addCreditQualifyingDelta('financial', 'BANK_A', '6M', 100);
  throwsKind(() => badCredit.validate(), 'validation');

  const badFxVega = new margin.SimmSensitivities('USD');
  badFxVega.addFxVega('USD', 'USD', 100);
  throwsKind(() => badFxVega.validate(), 'validation');

  // B7: fractional & leap-year maturities succeed via automatic runoff-node insertion
  const calc = new margin.SimmCalculator('v2_6');
  const sens = new margin.SimmSensitivities('USD');
  sens.addIrDelta('USD', '5Y', 50_000);
  const halfYear = margin.imProfileFromSimm(calc, sens, {
    as_of: '2025-01-01',
    currency: 'USD',
    netting_set: { kind: 'bilateral', counterparty_id: 'dealer', csa_id: 'csa-1' },
    scope_source: 'simm-b7-wasm',
    dates: ['2025-01-01', '2028-01-01'],
    decay: { linear_to_maturity: { maturity_years: 0.5 } },
  });
  assert.deepEqual(halfYear.dates, ['2025-01-01', '2025-07-03', '2028-01-01']);
  assert.deepEqual(halfYear.im_values, [3_000_000, 0, 0]);

  const leap4y = margin.imProfileFromSimm(calc, sens, {
    as_of: '2025-01-01',
    currency: 'USD',
    netting_set: { kind: 'bilateral', counterparty_id: 'dealer', csa_id: 'csa-1' },
    scope_source: 'simm-b7-leap-wasm',
    dates: ['2025-01-01', '2029-01-01'],
    decay: { linear_to_maturity: { maturity_years: 4.0 } },
  });
  assert.deepEqual(leap4y.dates, ['2025-01-01', '2028-12-31', '2029-01-01']);
  assert.deepEqual(leap4y.im_values, [3_000_000, 0, 0]);

  // H13a: ExposureProfile dates/times reconciliation
  throwsKind(
    () =>
      margin.exposureProfileValidate({
        as_of: '2025-01-01',
        currency: 'USD',
        basis: { kind: 'external', source_id: 'mismatch', policy_id: 'unsecured' },
        dates: ['2025-01-01', '2025-07-01', '2026-01-01'],
        times: [0.0, 0.5, 1.0],
        mtm_values: [0, 0, 0],
        epe: [10, 10, 10],
        ene: [0, 0, 0],
        diagnostics: { market_roll_failures: 0, valuation_failures: 0, total_time_points: 3 },
      }),
    'validation'
  );

  // H13b: Cleared NettingSetId accepted on ImProfile
  assert.equal(
    margin.imProfileValidate({
      as_of: '2025-01-01',
      currency: 'USD',
      basis: {
        kind: 'external',
        source_id: 'ccp',
        netting_set: { kind: 'cleared', ccp_id: 'LCH' },
      },
      dates: ['2025-01-01', '2026-01-01'],
      im_values: [1_000_000, 1_000_000],
    }),
    undefined
  );

  // H13d: ImDecayProfile factor rejects negative / non-finite t
  throwsKind(() => margin.imDecayProfileFactor('constant', -1), 'validation');
  throwsKind(
    () => margin.imDecayProfileFactor({ linear_to_maturity: { maturity_years: 2 } }, NaN),
    'validation'
  );
});

test('Slice 4 FRTB tenor grids, FX pairs, atomic adders, duplicate JSON keys, and overflow validation', () => {
  // Commodity 0Y spot accepted (bucket 2 RW = 35%), invalid tenor rejected.
  const spot = new margin.FrtbSensitivities('USD');
  spot.addCommodityDelta('WTI', 2, '0Y', 'cushing', 10_000);
  const spotCharge = new margin.FrtbSbaEngine(['medium'], ['commodity']).calculate(spot);
  assert.ok(Math.abs(spotCharge.total - 350_000) < 1e-8);
  throwsKind(() => spot.addCommodityDelta('WTI', 2, '6M', 'cushing', 10_000), 'validation');

  // CSR 5-pt delta grid, 5-pt vega grid, buckets, and RRAO identifiers validated eagerly and atomically.
  const sens = new margin.FrtbSensitivities('USD');
  throwsKind(() => sens.addCsrNonsecDelta('ACME', 3, '2Y', 'bond', 100), 'validation');
  throwsKind(() => sens.addEquityVega('AAPL', 1, '0.25Y', 100), 'validation');
  throwsKind(() => sens.addEquityDelta('AAPL', 99, 100), 'validation');
  throwsKind(() => sens.addRraoPosition('   ', 100, true), 'validation');
  assert.deepEqual(JSON.parse(sens.toJson()).equity_delta, []);

  // FX self-pairs and reciprocal pairs rejected across delta, vega, and curvature.
  throwsKind(() => sens.addFxDelta('USD', 'USD', 100), 'validation');
  throwsKind(() => sens.addFxVega('USD', 'USD', '1Y', 100), 'validation');
  throwsKind(() => sens.addFxCurvature('USD', 'USD', 10, -5), 'validation');
  sens.addFxDelta('EUR', 'USD', 100);
  throwsKind(() => sens.addFxDelta('USD', 'EUR', 50), 'validation');
  sens.addFxVega('EUR', 'USD', '1Y', 100);
  throwsKind(() => sens.addFxVega('USD', 'EUR', '5Y', 50), 'validation');
  sens.addFxCurvature('EUR', 'USD', 10, -5);
  throwsKind(() => sens.addFxCurvature('USD', 'EUR', 5, -2), 'validation');

  // Duplicate JSON wire keys rejected across all keyed maps.
  const base = JSON.parse(new margin.FrtbSensitivities('USD').toJson());
  throwsKind(
    () =>
      margin.FrtbSensitivities.fromJson(
        JSON.stringify({
          ...base,
          equity_delta: [
            ['AAPL', 1, 100],
            ['AAPL', 1, 200],
          ],
        })
      ),
    'validation',
    /duplicate FRTB equity_delta/
  );
  throwsKind(
    () =>
      margin.FrtbSensitivities.fromJson(
        JSON.stringify({
          ...base,
          fx_delta: [
            ['EUR', 'USD', 100],
            ['EUR', 'USD', 50],
          ],
        })
      ),
    'validation',
    /duplicate FRTB fx_delta/
  );

  // H1: Scaled FX 1e200 succeeds; 1e308 overflows to validation error.
  const hugeFx = new margin.FrtbSensitivities('USD');
  hugeFx.addFxDelta('EUR', 'USD', 1e200);
  hugeFx.addFxDelta('GBP', 'USD', -1e200);
  const resHuge = new margin.FrtbSbaEngine(['medium'], ['fx']).calculate(hugeFx);
  const expectedHuge = 1.341640786499874e201;
  assert.ok(
    Number.isFinite(resHuge.total) && Math.abs(resHuge.total - expectedHuge) / expectedHuge < 1e-13
  );

  const ovfFx = new margin.FrtbSensitivities('USD');
  ovfFx.addFxDelta('EUR', 'USD', 1e308);
  throwsKind(() => new margin.FrtbSbaEngine().calculate(ovfFx), 'validation');
});

test('Slice 4 half-ULP slice-backed reductions are bit-identical across permutations', () => {
  const f64View = new Float64Array(1);
  const u64View = new BigUint64Array(f64View.buffer);
  const f64Bits = (x) => {
    f64View[0] = x;
    return u64View[0];
  };

  const halfUlp = 2 ** -53;
  const tail = 2 ** -106;
  const terms = [1.0, halfUlp, tail, tail, tail];
  const revTerms = [...terms].reverse();
  const frtbEngine = new margin.FrtbSbaEngine();

  // FRTB DRC same-obligor half-ULP.
  const makeDrc = (values) => {
    const sens = new margin.FrtbSensitivities('USD');
    for (const jtd of values) {
      sens.addDrcPosition({
        issuer: 'CO',
        jtd_amount: jtd,
        rating_bucket: 9,
        sector: 'corporate',
        seniority: 'subordinated',
        maturity_years: 1.0,
        pnl_adjustment: 0.0,
      });
    }
    return sens;
  };
  const drcFwd = frtbEngine.calculate(makeDrc(terms));
  const drcRev = frtbEngine.calculate(makeDrc(revTerms));
  assert.equal(f64Bits(drcFwd.drc), 0x3ff0000000000001n);
  assert.equal(f64Bits(drcFwd.drc), f64Bits(drcRev.drc));

  // FRTB RRAO exotic half-ULP.
  const makeRrao = (values) => {
    const sens = new margin.FrtbSensitivities('USD');
    values.forEach((v, idx) => sens.addRraoPosition(`EXOTIC_${idx}`, v * 100.0, true));
    return sens;
  };
  const rraoFwd = frtbEngine.calculate(makeRrao(terms));
  const rraoRev = frtbEngine.calculate(makeRrao(revTerms));
  assert.equal(f64Bits(rraoFwd.rrao), 0x3ff0000000000001n);
  assert.equal(f64Bits(rraoFwd.rrao), f64Bits(rraoRev.rrao));

  // SA-CCR FX same-underlier add-on & RC V - C half-ULP.
  const nettingSet = { kind: 'bilateral', counterparty_id: 'CPTY', csa_id: 'CSA' };
  const cfg = margin.saCcrNettingSetConfigUnmargined(nettingSet, 0, '2025-01-15');
  const saccr = new margin.SaCcrEngine();

  const fxTrades = terms.map((v, i) => ({
    trade_id: `FX_${i}`,
    asset_class: 'fx',
    notional: v * 25.0,
    start_date: '2025-01-15',
    end_date: '2026-01-15',
    underlier: 'EURUSD',
    hedging_set: 'EURUSD',
    direction: 1.0,
    supervisory_delta: 1.0,
    mtm: 0.0,
    is_option: false,
  }));
  const fxFwd = saccr.calculateEad(fxTrades, cfg);
  const fxRev = saccr.calculateEad([...fxTrades].reverse(), cfg);
  assert.equal(f64Bits(fxFwd.add_on_aggregate), 0x3ff0000000000001n);
  assert.equal(f64Bits(fxFwd.add_on_aggregate), f64Bits(fxRev.add_on_aggregate));

  const rcTrades = terms.map((v, i) => ({
    trade_id: `RC_${i}`,
    asset_class: 'fx',
    notional: 1.0,
    start_date: '2025-01-15',
    end_date: '2026-01-15',
    underlier: `PAIR${i}`,
    hedging_set: `PAIR${i}`,
    direction: 1.0,
    supervisory_delta: 1.0,
    mtm: v,
    is_option: false,
  }));
  const rcFwd = saccr.calculateEad(rcTrades, cfg);
  const rcRev = saccr.calculateEad([...rcTrades].reverse(), cfg);
  assert.equal(f64Bits(rcFwd.rc), 0x3ff0000000000001n);
  assert.equal(f64Bits(rcFwd.rc), f64Bits(rcRev.rc));

  // Schedule IM gross_by_class and NGR exact Decimal (no f64 $1 rounding drift).
  const schedule = margin.ScheduleImCalculator.fromRegistryId('bcbs_iosco');
  const grossNotionals = [
    225_179_981_368_524_800.0, 25.0, 2.5e-15, 2.5e-15, 2.5e-15, 2.5e-15, 2.5e-15, 2.5e-15,
  ];
  const grossPositions = grossNotionals.map((notional) => [100.0, notional, 'interest_rate', 10.0]);
  const grossFwd = schedule.calculateNettingSetWithNgr(grossPositions, 'USD', '2025-01-15');
  const grossRev = schedule.calculateNettingSetWithNgr(
    [...grossPositions].reverse(),
    'USD',
    '2025-01-15'
  );
  assert.equal(grossFwd.amount.amount, '9007199254740993');
  assert.deepEqual(grossFwd, grossRev);

  const ngrPositiveMtms = [9_007_199_254_740_992.0, 2.0, 1e-16, 1e-16, 1e-16, 1e-16, 1e-16, 1e-16];
  const ngrPositions = [
    ...ngrPositiveMtms.map((v) => [v, 100_000.0, 'equity', 1.0]),
    [-4_503_599_627_370_497.0, 100_000.0, 'equity', 1.0],
  ];
  const ngrFwd = schedule.calculateNettingSetWithNgr(ngrPositions, 'USD', '2025-01-15');
  const ngrRev = schedule.calculateNettingSetWithNgr(
    [...ngrPositions].reverse(),
    'USD',
    '2025-01-15'
  );
  assert.equal(ngrFwd.amount.amount, '94500');
  assert.deepEqual(ngrFwd, ngrRev);
});

test('Slice 4 collateral concentration half-ULP split-lot permutation and overflow validation', () => {
  const f64View = new Float64Array(1);
  const u64View = new BigUint64Array(f64View.buffer);
  const f64Bits = (x) => {
    f64View[0] = x;
    return u64View[0];
  };

  const terms = [1.0, 2 ** -53, 2 ** -106, 2 ** -106, 2 ** -106];
  const fwd = [...terms.map((v) => ['corporate_bonds', v]), ['cash', 1.0]];
  const rev = [...fwd].reverse();
  const makeSchedule = (limit) => ({
    eligible: [
      { asset_class: 'cash', haircut: 0.0, fx_haircut_addon: 0.08 },
      {
        asset_class: 'corporate_bonds',
        min_rating: 'BBB',
        haircut: 0.04,
        fx_haircut_addon: 0.08,
        concentration_limit: limit,
      },
    ],
    default_haircut: null,
  });

  for (const limit of [0.5, 0.3]) {
    const schedule = makeSchedule(limit);
    const fwdBreaches = margin.eligibleCollateralScheduleCheckConcentrationLimits(schedule, fwd);
    const revBreaches = margin.eligibleCollateralScheduleCheckConcentrationLimits(schedule, rev);
    assert.equal(fwdBreaches.length, 1);
    assert.equal(revBreaches.length, 1);
    assert.equal(fwdBreaches[0].asset_class, 'corporate_bonds');
    assert.equal(f64Bits(fwdBreaches[0].fraction), 0x3fe0000000000001n);
    assert.equal(f64Bits(revBreaches[0].fraction), 0x3fe0000000000001n);
    assert.deepEqual(fwdBreaches, revBreaches);
  }

  const overflowSchedule = makeSchedule(0.5);
  for (const overflowAllocations of [
    [
      ['corporate_bonds', Number.MAX_VALUE],
      ['corporate_bonds', 1e292],
    ],
    [
      ['corporate_bonds', Number.MAX_VALUE],
      ['corporate_bonds', 5e291],
      ['corporate_bonds', 5e291],
    ],
    [
      ['cash', Number.MAX_VALUE],
      ['corporate_bonds', 1e292],
    ],
    [
      ['cash', Number.MAX_VALUE],
      ['corporate_bonds', 5e291],
      ['corporate_bonds', 5e291],
    ],
  ]) {
    throwsKind(
      () =>
        margin.eligibleCollateralScheduleCheckConcentrationLimits(
          overflowSchedule,
          overflowAllocations
        ),
      'validation',
      /overflow/
    );
  }
});

test('Slice 5 strict wire validation (H10), metric precision/bounds (H4), combined haircuts (H5), and partial FRTB JSON (F15)', () => {
  // H4: metric input bounds & exact Decimal at $1e16 + $0.01.
  const util1e16 = {
    posted: { amount: '10000000000000000.00', currency: 'USD' },
    required: { amount: '10000000000000000.01', currency: 'USD' },
  };
  assert.equal(margin.marginUtilizationIsAdequate(util1e16), false);
  assert.deepEqual(margin.marginUtilizationShortfall(util1e16), {
    amount: '0.01',
    currency: 'USD',
  });
  // Exact Decimal retention above 2^53 (cannot be represented as a bare f64).
  const utilAbove2p53 = {
    posted: { amount: '0', currency: 'USD' },
    required: { amount: '10000000000000000.01', currency: 'USD' },
  };
  assert.deepEqual(margin.marginUtilizationShortfall(utilAbove2p53), {
    amount: '10000000000000000.01',
    currency: 'USD',
  });

  throwsKind(() => margin.excessCollateral(-1, 10, 'USD'), 'validation');
  throwsKind(() => margin.excessCollateral(10, -1, 'USD'), 'validation');
  throwsKind(() => margin.marginFundingCost(-1, 0.05, 0.03, 'USD'), 'validation');
  throwsKind(() => margin.marginFundingCost(100, Number.NaN, 0.03, 'USD'), 'validation');
  const fc = margin.marginFundingCost(10_000_000, 0.05, 0.03, 'USD');
  throwsKind(() => margin.marginFundingCostCostForPeriod(fc, -0.25), 'validation');
  throwsKind(() => margin.haircut01(-1, 0.02, 'USD'), 'validation');
  throwsKind(() => margin.haircut01(100, 1.05, 'USD'), 'validation');
  throwsKind(() => margin.haircut01(100, -0.01, 'USD'), 'validation');
  throwsKind(() => margin.haircut01(100, Number.NaN, 'USD'), 'validation');

  // H10: unknown fields and tampered derived fields on metrics + RraoPosition.
  const ex = margin.excessCollateral(120, 100, 'USD');
  throwsKind(() => margin.excessCollateralHasExcess({ ...ex, extra: 1 }), 'validation');
  throwsKind(
    () => margin.excessCollateralHasExcess({ ...ex, excess: { amount: '21', currency: 'USD' } }),
    'validation'
  );
  throwsKind(() => margin.marginFundingCostSpreadRate({ ...fc, extra: 1 }), 'validation');
  throwsKind(
    () =>
      margin.marginFundingCostSpreadRate({
        ...fc,
        annual_cost: { amount: '199999', currency: 'USD' },
      }),
    'validation'
  );
  const h01 = margin.haircut01(5_000_000, 0.02, 'USD');
  throwsKind(() => margin.haircut01HaircutBp({ ...h01, extra: 1 }), 'validation');
  throwsKind(
    () => margin.haircut01HaircutBp({ ...h01, pv_change: { amount: '501', currency: 'USD' } }),
    'validation'
  );

  // H5: combined haircut 0.92 + 0.08 accepted, 0.95 + 0.08 rejected across schedule, calculator, and CSA.
  const boundarySchedule = {
    eligible: [{ asset_class: 'government_bonds', haircut: 0.92, fx_haircut_addon: 0.08 }],
    default_haircut: null,
  };
  assert.equal(
    margin.eligibleCollateralScheduleIsEligible(boundarySchedule, 'government_bonds'),
    true
  );
  const badSchedule = {
    eligible: [{ asset_class: 'government_bonds', haircut: 0.95, fx_haircut_addon: 0.08 }],
    default_haircut: null,
  };
  throwsKind(
    () => margin.eligibleCollateralScheduleIsEligible(badSchedule, 'government_bonds'),
    'validation'
  );
  throwsKind(() => margin.HaircutImCalculator.fromSchedule(badSchedule), 'validation');
  const baseCsa = margin.csaSpecUsdRegulatory('USD-OIS');
  const badCsa = {
    ...baseCsa,
    eligible_collateral: badSchedule,
  };
  throwsKind(() => margin.csaSpecValidate(badCsa), 'validation');

  // H5 (CH2-1): monotonic combined-haircut validation for scale > 28 f64 operands.
  for (const [haircut, fxAddon] of [
    [0.9999999999999999, Number.EPSILON],
    [Number.EPSILON, 0.9999999999999999],
    [0.9999999999999999, 1.5000000000000002e-16],
    [1 - 2 ** -52, 3 * 2 ** -53],
    [1 - 2 ** -44, 2 ** -44 + 2 ** -53],
    [0.9999999999999999, 1.1102230246251568e-16],
  ]) {
    const schedule = {
      eligible: [{ asset_class: 'government_bonds', haircut, fx_haircut_addon: fxAddon }],
      default_haircut: null,
    };
    throwsKind(
      () => margin.eligibleCollateralScheduleIsEligible(schedule, 'government_bonds'),
      'validation'
    );
    throwsKind(
      () => margin.csaSpecValidate({ ...baseCsa, eligible_collateral: schedule }),
      'validation'
    );
  }

  for (const [haircut, fxAddon] of [
    [0.9999999999999999, 1e-16],
    [0.9999999999999999, 9.999999999999999e-17],
    [0.5, 1e-30],
  ]) {
    const schedule = {
      eligible: [{ asset_class: 'government_bonds', haircut, fx_haircut_addon: fxAddon }],
      default_haircut: null,
    };
    assert.equal(margin.eligibleCollateralScheduleIsEligible(schedule, 'government_bonds'), true);
    assert.equal(margin.csaSpecValidate({ ...baseCsa, eligible_collateral: schedule }), undefined);
  }

  // F15 & H10: partial FrtbSensitivities JSON accepted while unknown fields, bad RraoPosition, and duplicate keys fail.
  const emptyFrtb = margin.FrtbSensitivities.fromJson('{"base_currency":"USD"}');
  const engine = new margin.FrtbSbaEngine();
  assert.equal(engine.calculate(emptyFrtb).total, 0);

  const partialFrtb = margin.FrtbSensitivities.fromJson(
    JSON.stringify({
      base_currency: 'USD',
      equity_delta: [['AAPL', 1, 1000.0]],
    })
  );
  close(
    new margin.FrtbSbaEngine(['medium'], ['equity']).calculate(partialFrtb).total,
    55_000.0,
    'partial FRTB equity charge'
  );

  throwsKind(() => margin.FrtbSensitivities.fromJson('{}'), 'validation');
  throwsKind(
    () => margin.FrtbSensitivities.fromJson('{"base_currency":"USD","extra":[]}'),
    'validation'
  );
  throwsKind(
    () =>
      margin.FrtbSensitivities.fromJson(
        JSON.stringify({
          base_currency: 'USD',
          equity_delta: [
            ['AAPL', 1, 100.0],
            ['AAPL', 1, 200.0],
          ],
        })
      ),
    'validation'
  );
  throwsKind(
    () =>
      margin.FrtbSensitivities.fromJson(
        JSON.stringify({
          base_currency: 'USD',
          rrao_exotic_notionals: [
            { instrument_id: 'EXOTIC-1', notional: 1000.0, is_exotic: true, extra: 1 },
          ],
        })
      ),
    'validation'
  );
});

test('Slice 6 factories (H11), MVA validation (H12), F16 shapes, and F17 SIMM/OTC helpers', () => {
  // F16: drcPosition accepts JSON string as well as plain object.
  const drcPayload = {
    issuer: 'ACME',
    maturity_years: 2.0,
    jtd_amount: 100_000.0,
    rating_bucket: 3,
    sector: 'corporate',
    seniority: 'senior_unsecured',
  };
  assert.deepEqual(margin.drcPosition(JSON.stringify(drcPayload)), margin.drcPosition(drcPayload));

  // H11: bilateral OTC spec constructors validate CSA terms via parse_csa.
  const invalidCsa = structuredClone(margin.csaSpecUsdRegulatory('USD-OIS'));
  invalidCsa.calendar_id = 'unknown-calendar';
  throwsKind(() => margin.otcMarginSpecBilateralSimm(invalidCsa), 'validation');
  throwsKind(() => margin.otcMarginSpecBilateralSchedule(invalidCsa), 'validation');

  // F17: all 8 OtcMarginSpec helper functions.
  const bilateral = margin.otcMarginSpecUsdBilateral('USD-OIS');
  assert.equal(margin.otcMarginSpecValidate(bilateral), undefined);
  assert.equal(margin.otcMarginSpecIsBilateral(bilateral), true);
  assert.equal(margin.otcMarginSpecIsCleared(bilateral), false);
  assert.equal(margin.otcMarginSpecCcp(bilateral), undefined);
  assert.equal(margin.otcMarginSpecBaseCurrency(bilateral), 'USD');
  assert.equal(margin.otcMarginSpecGetImMethodology(bilateral), 'simm');
  throwsKind(() => margin.otcMarginSpecValidateForCredit(bilateral), 'validation');
  assert.equal(
    margin.otcMarginSpecValidateForCredit({
      ...bilateral,
      simm_credit_classification: { risk_class: 'qualifying', sector: 'financial' },
    }),
    undefined
  );
  throwsKind(() => margin.otcMarginSpecUsdBilateral('   '), 'validation');

  const cleared = margin.otcMarginSpecCleared('LCH', 'EUR', 'EUR-ESTR');
  assert.equal(margin.otcMarginSpecIsCleared(cleared), true);
  assert.equal(margin.otcMarginSpecIsBilateral(cleared), false);
  assert.equal(margin.otcMarginSpecCcp(cleared), 'LCH');
  assert.equal(margin.otcMarginSpecBaseCurrency(cleared), 'EUR');
  assert.equal(margin.otcMarginSpecGetImMethodology(cleared), 'clearing_house');
  assert.equal(margin.otcMarginSpecValidateForCredit(cleared), undefined);

  const noImCsa = margin
    .csaSpecToBuilder(margin.csaSpecUsdRegulatory('USD-OIS'))
    .imParams(null)
    .build();
  const noImSpec = margin.otcMarginSpecBilateralSimm(noImCsa);
  assert.equal(margin.otcMarginSpecGetImMethodology(noImSpec), undefined);

  // F17: SimmCalculator.withMpor copy-on-write, scaling, overlay preservation, and 0-day rejection.
  const sens = new margin.SimmSensitivities('USD');
  sens.addIrDelta('USD', '5Y', 50_000.0);
  const baseCalc = new margin.SimmCalculator('v2_6');
  const calc20 = baseCalc.withMpor(20);
  assert.equal(baseCalc.mporDays, 10);
  assert.equal(calc20.mporDays, 20);
  close(
    baseCalc.calculateFromSensitivities(sens, 'USD', '2025-01-15').amount.amount,
    '3000000',
    '10d'
  );
  close(
    calc20.calculateFromSensitivities(sens, 'USD', '2025-01-15').amount.amount,
    '4242640.687119285',
    '20d'
  );
  const calc5 = margin.SimmCalculator.fromFinstackConfig(
    'v2_6',
    new core.FinstackConfig()
  ).withMpor(5);
  assert.equal(calc5.mporDays, 5);
  close(
    calc5.calculateFromSensitivities(sens, 'USD', '2025-01-15').amount.amount,
    '2121320.3435596424',
    '5d'
  );
  throwsKind(() => baseCalc.withMpor(0), 'validation');
  throwsKind(() => new margin.SimmCalculator('v2_6', 0), 'validation');
  throwsKind(() => baseCalc.withMpor(-1), 'invalid_type');

  // H11 & H12: all 7 new validated/defaulted margin data-class factories + MVA spread/projection validators.
  const curv = margin.simmCurvatureSensitivity({
    risk_class: 'equity',
    bucket: 'residual',
    factor: 'AAPL',
    expiry_tenor: '1Y',
    volatility_weighted_vega: 1000.0,
  });
  assert.equal(curv.risk_class, 'equity');
  throwsKind(() => margin.simmCurvatureSensitivity({ risk_class: 'equity' }), 'validation');

  const saTrade = margin.saCcrTrade({
    trade_id: 't1',
    asset_class: 'interest_rate',
    notional: 1_000_000,
    start_date: '2025-01-15',
    end_date: '2030-01-15',
    underlier: 'USD',
    hedging_set: 'USD',
    direction: 1,
    supervisory_delta: 1,
    mtm: 0,
    is_option: false,
  });
  assert.equal(saTrade.trade_id, 't1');
  throwsKind(() => margin.saCcrTrade({ ...saTrade, direction: 0 }), 'validation');

  const cfg = margin.fundingConfig({ funding_spread_bp: 50.0, funding_benefit_bp: 25.0 });
  assert.equal(cfg.funding_spread_bp, 50.0);
  throwsKind(() => margin.fundingConfig({ funding_spread_bp: -5.0 }), 'validation');

  assert.deepEqual(margin.exposureDiagnostics(), {
    market_roll_failures: 0,
    valuation_failures: 0,
    total_time_points: 0,
  });
  assert.deepEqual(margin.exposureDiagnostics(1, null, 12), {
    market_roll_failures: 1,
    valuation_failures: 0,
    total_time_points: 12,
  });
  throwsKind(() => margin.exposureDiagnostics(-1), 'invalid_type');

  const exp = margin.exposureProfile({
    as_of: '2025-01-01',
    currency: 'USD',
    basis: { kind: 'external', source_id: 'slice6', policy_id: 'unsecured' },
    dates: ['2025-01-01', '2026-01-01'],
    times: [0, 1],
    mtm_values: [100, 50],
    epe: [100, 50],
    ene: [0, 0],
    diagnostics: margin.exposureDiagnostics(0, 0, 2),
  });
  assert.equal(exp.currency, 'USD');
  throwsKind(() => margin.exposureProfile({ ...exp, epe: [100] }), 'validation');

  const imProf = margin.imProfile({
    as_of: '2025-01-01',
    currency: 'USD',
    basis: {
      kind: 'external',
      source_id: 'slice6-im',
      netting_set: { kind: 'bilateral', counterparty_id: 'bank', csa_id: 'csa' },
    },
    dates: ['2025-01-01', '2026-01-01'],
    im_values: [10, 5],
  });
  assert.equal(imProf.currency, 'USD');
  throwsKind(() => margin.imProfile({ ...imProf, im_values: [-1, 5] }), 'validation');

  const projSpec = margin.imProjectionSpec({
    as_of: '2025-01-01',
    currency: 'USD',
    netting_set: { kind: 'bilateral', counterparty_id: 'bank', csa_id: 'csa' },
    scope_source: 'slice6-risk',
    dates: ['2025-01-01', '2026-01-01'],
    decay: 'constant',
  });
  assert.equal(projSpec.scope_source, 'slice6-risk');
  assert.equal(margin.imProjectionSpecValidate(projSpec), undefined);
  throwsKind(() => margin.imProjectionSpec({ ...projSpec, scope_source: '   ' }), 'validation');
  throwsKind(
    () =>
      margin.imProjectionSpecValidate({
        ...projSpec,
        netting_set: { kind: 'cleared', ccp_id: '' },
      }),
    'validation'
  );

  const flatSpread = margin.marginFundingSpreadFlat(50.0);
  assert.deepEqual(flatSpread, { kind: 'flat', spread_bp: 50.0 });
  assert.equal(margin.marginFundingSpreadValidate(flatSpread), undefined);
  throwsKind(() => margin.marginFundingSpreadFlat(-1.0), 'validation');
  throwsKind(
    () => margin.marginFundingSpreadValidate({ kind: 'flat', spread_bp: -1.0 }),
    'validation'
  );

  const datedSpread = margin.marginFundingSpreadDated([
    ['2025-01-01', 35.0],
    ['2026-01-01', 50.0],
  ]);
  assert.equal(datedSpread.kind, 'dated');
  assert.equal(margin.marginFundingSpreadValidate(datedSpread), undefined);
  throwsKind(() => margin.marginFundingSpreadDated([]), 'validation');
  throwsKind(() => margin.marginFundingSpreadDated([['2025-01-01', 35.0]]), 'validation');
  throwsKind(
    () =>
      margin.marginFundingSpreadDated([
        ['2026-01-01', 50.0],
        ['2025-01-01', 35.0],
      ]),
    'validation'
  );
  throwsKind(
    () =>
      margin.marginFundingSpreadDated([
        ['2025-01-01', -1.0],
        ['2026-01-01', 50.0],
      ]),
    'validation'
  );
});

test('Slice 7 regulatory engine ADR reconciliations (B1, B2, B3, B4/F12, B5, H7, M1)', () => {
  // B1: FRTB FX curvature per-pair bucketing across Low / Medium / High scenarios.
  const fxCurv = new margin.FrtbSensitivities('USD');
  fxCurv.addFxCurvature('EUR', 'USD', 100.0, 0.0);
  fxCurv.addFxCurvature('USD', 'JPY', 0.0, 100.0);
  for (const [scenario, expected] of [
    ['low', 159.37377450509229],
    ['medium', 164.92422502470643],
    ['high', 170.29386365926402],
  ]) {
    const res = new margin.FrtbSbaEngine([scenario], ['fx']).calculate(fxCurv);
    close(res.total, expected, `B1 FX curvature ${scenario}`);
  }

  // B2: FRTB FX vega 2-level per-pair aggregation + MAR21.6 retry.
  const fxVega = new margin.FrtbSensitivities('USD');
  fxVega.addFxVega('EUR', 'USD', '1Y', 100.0);
  fxVega.addFxVega('USD', 'JPY', '5Y', -100.0);
  for (const [scenario, expected] of [
    ['low', 104.88088481701516],
    ['medium', 89.44271909999159],
    ['high', 70.71067811865476],
  ]) {
    const res = new margin.FrtbSbaEngine([scenario], ['fx']).calculate(fxVega);
    close(res.total, expected, `B2 FX vega ${scenario}`);
  }

  const fxVegaRetry = new margin.FrtbSensitivities('USD');
  for (const [tenor, w] of [
    ['0.5Y', 50.0],
    ['1Y', -30.0],
    ['3Y', -50.0],
    ['5Y', -25.0],
    ['10Y', 75.0],
  ]) {
    fxVegaRetry.addFxVega('EUR', 'USD', tenor, w);
    fxVegaRetry.addFxVega('USD', 'JPY', tenor, -w);
  }
  close(
    new margin.FrtbSbaEngine(['medium'], ['fx']).calculate(fxVegaRetry).total,
    6.56260755583601,
    'B2 FX vega MAR21.6 retry'
  );

  // B3: SA-CCR rejects start_date > end_date and applies 10-bd SD floor (0.04).
  const baseIr = {
    trade_id: 'IR-1D',
    asset_class: 'interest_rate',
    notional: 10_000_000,
    start_date: '2025-01-15',
    end_date: '2025-01-16',
    underlier: 'USD-SOFR',
    hedging_set: 'USD',
    direction: 1,
    supervisory_delta: 1,
    mtm: 0,
    is_option: false,
  };
  throwsKind(
    () => margin.saCcrTrade({ ...baseIr, start_date: '2025-01-17', end_date: '2025-01-16' }),
    'validation',
    /start_date/
  );
  const ns = { kind: 'bilateral', counterparty_id: 'BANK_A', csa_id: 'CSA-S7' };
  const unmCfg = margin.saCcrNettingSetConfigUnmargined(ns, 0, '2025-01-15');
  const saccr = new margin.SaCcrEngine();
  const ir1d = saccr.calculateEad([baseIr], unmCfg);
  close(ir1d.add_on_aggregate, 400.0, 'B3 1-day IR add-on');
  close(ir1d.ead, 560.0, 'B3 1-day IR EAD');
  assert.equal(ir1d.is_capped, false);
  assert.equal(ir1d.unmargined_cap, undefined);

  // B4 / F12: Unmargined cap excludes collected VM, retains NICA & posted VM, exposes diagnostics.
  const fxTrade = (mtm) => ({
    trade_id: 'FX1',
    asset_class: 'fx',
    notional: 25_000_000,
    start_date: '2025-01-15',
    end_date: '2026-01-15',
    underlier: 'EURUSD',
    hedging_set: 'EURUSD',
    direction: 1,
    supervisory_delta: 1,
    mtm,
    is_option: false,
  });

  // Case A (REVIEW_REPORT §2 B4): collected VM excluded -> cap = 15.4M, not capped, ead = 8.82M.
  const cfgA = margin.saCcrNettingSetConfigMargined(
    ns,
    10_000_000,
    5_000_000,
    1_000_000,
    0,
    10,
    '2025-01-15'
  );
  const resA = saccr.calculateEad([fxTrade(10_000_000)], cfgA);
  close(resA.pre_cap_ead, 8_820_000.0, 'B4 case A pre_cap_ead');
  close(resA.unmargined_cap, 15_400_000.0, 'B4 case A unmargined_cap');
  close(resA.ead, 8_820_000.0, 'B4 case A ead');
  assert.equal(resA.is_capped, false);

  // Case B (binding cap) & Case D (posted VM < 0 retained).
  const cfgB = margin.saCcrNettingSetConfigMargined(
    ns,
    10_000_000,
    15_000_000,
    1_000_000,
    0,
    10,
    '2025-01-15'
  );
  const resB = saccr.calculateEad([fxTrade(10_000_000)], cfgB);
  close(resB.pre_cap_ead, 22_820_000.0, 'B4 case B pre_cap_ead');
  close(resB.unmargined_cap, 15_400_000.0, 'B4 case B unmargined_cap');
  close(resB.ead, 15_400_000.0, 'B4 case B ead');
  assert.equal(resB.is_capped, true);

  const cfgD = margin.saCcrNettingSetConfigMargined(
    ns,
    -4_000_000,
    15_000_000,
    0,
    0,
    10,
    '2025-01-15'
  );
  const resD = saccr.calculateEad([fxTrade(-2_000_000)], cfgD);
  close(resD.unmargined_cap, 4_200_000.0, 'B4 case D posted VM retained');
  close(resD.ead, 4_200_000.0, 'B4 case D ead');
  assert.equal(resD.is_capped, true);

  // B5: Schedule IM retains 100% gross IM when positive_mtm == 0; 40% when net <= 0 with a positive mark.
  const sched = margin.ScheduleImCalculator.fromRegistryId('bcbs_iosco');
  for (const [m1, m2, expected] of [
    [-100, -60, '160000'],
    [0, 0, '160000'],
    [100, -200, '64000'],
  ]) {
    const res = sched.calculateNettingSetWithNgr(
      [
        [m1, 1_000_000, 'interest_rate', 1.0],
        [m2, 1_000_000, 'equity', 1.0],
      ],
      'USD',
      '2025-01-15'
    );
    close(res.amount.amount, expected, `B5 schedule (${m1}, ${m2})`);
  }

  // H7: SimmSensitivities.scaledToCurrency validation cases.
  const sH7 = new margin.SimmSensitivities('USD');
  sH7.addIrDelta('USD', '5Y', 1_000);
  sH7.addFxDelta('EUR', 500);
  assert.equal(sH7.scaledToCurrency('USD', 1.0).totalIrDelta(), 1_000);
  throwsKind(() => sH7.scaledToCurrency('EUR', 0.9), 'validation', /fx_delta/);
  throwsKind(() => sH7.scaledToCurrency('USD', 999.0), 'validation', /fx_rate == 1\.0/);
  throwsKind(() => sH7.scaledToCurrency('EUR', 0.0), 'validation');
  throwsKind(() => sH7.scaledToCurrency('EUR', -1.0), 'validation');
  throwsKind(() => sH7.scaledToCurrency('EUR', Number.NaN), 'validation');
  const sOvf = new margin.SimmSensitivities('USD');
  sOvf.addIrDelta('USD', '5Y', 1e308);
  throwsKind(() => sOvf.scaledToCurrency('EUR', 2.0), 'validation', /overflow/);
  const sUdf = new margin.SimmSensitivities('USD');
  sUdf.addIrDelta('USD', '5Y', 1e-300);
  throwsKind(() => sUdf.scaledToCurrency('EUR', 1e-30), 'validation', /underflow/);

  // M1: Overlay-parameterizable fx_vega_correlation controls FX vega & curvature independently of FX delta.
  const simmPath = new URL(
    '../../../finstack-quant/margin/data/margin/simm.v1.json',
    import.meta.url
  );
  const baseSimm = JSON.parse(readFileSync(simmPath, 'utf8'));
  const makeOverlayCalc = (fxVegaRho, fxDeltaRho = 0.5) => {
    const sec = structuredClone(baseSimm);
    sec.entries[0].record.fx_vega_correlation = fxVegaRho;
    sec.entries[0].record.fx_intra_bucket_correlation = fxDeltaRho;
    const cfgJson = JSON.parse(new core.FinstackConfig().toJson());
    cfgJson.extensions = { 'margin.registry.v1': { simm: sec } };
    return margin.SimmCalculator.fromFinstackConfig(
      'v2_6',
      core.FinstackConfig.fromJson(JSON.stringify(cfgJson))
    );
  };

  const m1Vega = new margin.SimmSensitivities('USD');
  m1Vega.addFxVega('EUR', 'USD', 100_000);
  m1Vega.addFxVega('USD', 'JPY', 100_000);
  close(
    makeOverlayCalc(0.8).calculateFromSensitivities(m1Vega, 'USD', '2025-01-15').amount.amount,
    '51911.950069324106',
    'M1 FX vega overlay 0.80'
  );
  const m1Three = new margin.SimmSensitivities('USD');
  m1Three.addFxVega('EUR', 'USD', 100_000);
  m1Three.addFxVega('USD', 'JPY', 100_000);
  m1Three.addFxVega('GBP', 'USD', 100_000);
  throwsKind(
    () => makeOverlayCalc(-0.75).calculateFromSensitivities(m1Three, 'USD', '2025-01-15'),
    'validation',
    /positive semi-definite/
  );
  const m1Curv = new margin.SimmSensitivities('USD');
  m1Curv.addCurvature({
    risk_class: 'fx',
    bucket: 'fx',
    factor: 'EUR/USD',
    expiry_tenor: '2W',
    volatility_weighted_vega: 1_000,
  });
  m1Curv.addCurvature({
    risk_class: 'fx',
    bucket: 'fx',
    factor: 'USD/JPY',
    expiry_tenor: '2W',
    volatility_weighted_vega: 1_000,
  });
  close(
    makeOverlayCalc(0.8).calculateFromSensitivities(m1Curv, 'USD', '2025-01-15').amount.amount,
    '6102.615893582854',
    'M1 FX curvature overlay 0.80'
  );
  const m1Delta = new margin.SimmSensitivities('USD');
  m1Delta.addFxDelta('EUR', 100);
  m1Delta.addFxDelta('JPY', -100);
  close(
    makeOverlayCalc(0.8, 0.5).calculateFromSensitivities(m1Delta, 'USD', '2025-01-15').amount
      .amount,
    '740',
    'M1 FX delta decoupled from fx_vega_correlation'
  );
  throwsKind(() => makeOverlayCalc(1.5), 'validation', /fx_vega_correlation/);
});
