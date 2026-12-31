/**
 * Margin-namespace XVA facade runtime tests.
 *
 * Loads the public facade (`index.js` + `exports/margin.js` + `exports/core.js`),
 * initializes the web-target wasm module from bytes, and exercises
 * `margin.computeBilateralXva` end-to-end through the new `core.HazardCurve`.
 *
 * The zero-hazard fixture is byte-equivalent to the Rust integration test
 * `toy_forward_valuer_path_im_flows_into_total_xva` and to
 * `finstack-quant-py/tests/test_margin_mva.py::test_compute_bilateral_xva_aggregates_mva_into_total`,
 * so the Rust, Python and WASM surfaces produce the same MVA figure
 * (cross-language determinism).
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
const { core, margin, models } = facade;

await init({ module_or_path: readFileSync(WASM_BG) });

// Flat DF = 1 out to 4y, so discounting is a no-op and the arithmetic is
// hand-checkable.
const flatDiscount = () =>
  new core.DiscountCurve({
    id: 'USD-OIS',
    baseDate: '2025-01-01',
    knots: [0.0, 1.0, 1.0, 1.0, 2.0, 1.0, 3.0, 1.0, 4.0, 1.0],
    interp: 'log_linear',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });

const hazardOptions = (knots, recoveryRate, id = 'HZ') => ({
  id,
  baseDate: '2025-01-01',
  knots,
  recoveryRate,
  dayCount: 'act_365f',
});

const flatHazard = (lambda) =>
  new core.HazardCurve(hazardOptions([1.0, lambda, 30.0, lambda], 0.4));

const exposure = {
  as_of: '2025-01-01',
  currency: 'USD',
  basis: { kind: 'external', source_id: 'xva-test', policy_id: 'unsecured' },
  dates: ['2025-01-01', '2026-01-01', '2027-01-01'],
  times: [0, 1, 2],
  mtm_values: [1e6, 1e6, 1e6],
  epe: [1e6, 1e6, 1e6],
  ene: [0, 0, 0],
  diagnostics: { market_roll_failures: 0, valuation_failures: 0, total_time_points: 3 },
};
const exposureJson = JSON.stringify(exposure);

function expectedIm(dates, imValues) {
  return {
    as_of: exposure.as_of,
    currency: exposure.currency,
    basis: {
      kind: 'external',
      source_id: 'xva-im-fixture',
      netting_set: { kind: 'bilateral', counterparty_id: 'bank', csa_id: 'agreement' },
    },
    dates,
    im_values: imValues,
  };
}

test('margin namespace exports computeBilateralXva as a live function', () => {
  assert.equal(typeof margin.computeBilateralXva, 'function');
});

test('core namespace exports HazardCurve as a live constructor', () => {
  assert.equal(typeof core.HazardCurve, 'function');
  const hz = flatHazard(0.02);
  assert.equal(hz.id, 'HZ');
  assert.equal(hz.baseDate, '2025-01-01');
  assert.ok(Math.abs(hz.recoveryRate - 0.4) < 1e-12);
  // S(t) = exp(-0.02 t) for a flat 200bp intensity.
  assert.ok(Math.abs(hz.sp(1.0) - 0.9801986733067553) < 1e-9);
  assert.ok(Math.abs(hz.hazardRate(1.0) - 0.02) < 1e-9);
});

test('HazardCurve rejects missing recovery', () => {
  // `recoveryRate` is a required option key: serde rejects its absence.
  assert.throws(
    () =>
      new core.HazardCurve({
        id: 'HZ',
        baseDate: '2025-01-01',
        knots: [1.0, 0.02],
        dayCount: 'act_365f',
      }),
    (error) => error.kind === 'validation' && /missing field `recoveryRate`/.test(error.message)
  );
  // NaN has no JSON form, so the options walker rejects it before Rust runs.
  assert.throws(
    () => new core.HazardCurve(hazardOptions([1.0, 0.02, 30.0, 0.02], Number.NaN)),
    (error) => error instanceof TypeError && error.kind === 'invalid_type'
  );
});

test('HazardCurve recovery boundaries round-trip', () => {
  for (const recovery of [0.0, 1.0]) {
    const hz = new core.HazardCurve(
      hazardOptions([1.0, 0.02, 30.0, 0.02], recovery, `HZ-${recovery}`)
    );
    assert.equal(hz.recoveryRate, recovery);
  }
});

test('computeBilateralXva folds MVA into total_xva', () => {
  const noDefault = flatHazard(0.0);
  const result = margin.computeBilateralXva(
    exposureJson,
    noDefault,
    noDefault,
    flatDiscount(),
    0.4,
    0.4,
    JSON.stringify({
      funding_spread_bp: 50.0,
      funding_benefit_bp: 30.0,
      im_profile: expectedIm(exposure.dates, [1e6, 1e6, 1e6]),
      margin_funding_spread: { kind: 'flat', spread_bp: 50 },
    })
  );

  // Zero hazard ⇒ no credit legs; MVA is exactly the hand-checked 10_000
  // (flat 1e6 IM, 50bp, DF = 1, grid [1, 2]) — same figure as Rust/Python.
  assert.ok(Math.abs(result.cva) < 1e-12);
  assert.ok(Math.abs(result.dva) < 1e-12);
  assert.ok(Math.abs(result.mva - 10_000.0) < 1e-6);
  // Funding the same USD 1m unsecured exposure for two years costs
  // another USD 10k. The 1e-9 USD bound covers floating-point addition.
  assert.ok(Math.abs(result.fva - 10_000) < 1e-9);
  assert.ok(Math.abs(result.total_xva - 20_000) < 1e-9);
});

test('computeBilateralXva accepts plain-object funding and null funding', () => {
  const noDefault = flatHazard(0.0);
  const fvaOnly = margin.computeBilateralXva(
    exposure,
    noDefault,
    noDefault,
    flatDiscount(),
    0.4,
    0.4,
    { funding_spread_bp: 50.0 }
  );
  assert.ok(Math.abs(fvaOnly.fva - 10_000) < 1e-9);
  assert.equal(fvaOnly.mva, undefined);
  assert.ok(Math.abs(fvaOnly.total_xva - 10_000) < 1e-9);

  const withMva = margin.computeBilateralXva(
    exposure,
    noDefault,
    noDefault,
    flatDiscount(),
    0.4,
    0.4,
    {
      funding_spread_bp: 50.0,
      funding_benefit_bp: 30.0,
      im_profile: expectedIm(exposure.dates, [1e6, 1e6, 1e6]),
      margin_funding_spread: { kind: 'flat', spread_bp: 50 },
    }
  );
  assert.ok(Math.abs(withMva.mva - 10_000.0) < 1e-6);
  assert.ok(Math.abs(withMva.total_xva - 20_000) < 1e-9);

  const nullFunding = margin.computeBilateralXva(
    exposure,
    noDefault,
    noDefault,
    flatDiscount(),
    0.4,
    0.4,
    null
  );
  assert.equal(nullFunding.fva, undefined);
  assert.equal(nullFunding.mva, undefined);

  assert.throws(
    () =>
      margin.computeBilateralXva(exposure, noDefault, noDefault, flatDiscount(), 0.4, 0.4, {
        funding_spread_bp: 50.0,
        unknown_key: 1,
      }),
    /unknown field `unknown_key`/
  );
});

test('computeBilateralXva uses the exposed ENE when IM funding is selected', () => {
  const negativeExposureJson = JSON.stringify({
    ...exposure,
    mtm_values: [-1e6, -1e6, -1e6],
    epe: [0, 0, 0],
    ene: [1e6, 1e6, 1e6],
  });
  const args = [negativeExposureJson, flatHazard(0.0), flatHazard(0.03), flatDiscount(), 0.4, 0.4];

  const withoutIm = margin.computeBilateralXva(...args);
  const withIm = margin.computeBilateralXva(
    ...args,
    JSON.stringify({
      funding_spread_bp: 0.0,
      funding_benefit_bp: 0.0,
      im_profile: expectedIm(exposure.dates, [400_000, 400_000, 400_000]),
      margin_funding_spread: { kind: 'flat', spread_bp: 0 },
    })
  );

  // Own default mass over two years at 3% is .05823546641575.
  // The 60% loss on USD 1m is a desk benefit with zero funding cost.
  for (const result of [withoutIm, withIm]) {
    assert.equal(result.cva, 0);
    assert.ok(Math.abs(result.dva - 34_941.279849450766) < 1e-9);
    assert.ok(Math.abs(result.total_xva + 34_941.279849450766) < 1e-9);
  }
  assert.equal(withIm.fva, 0);
  assert.equal(withIm.mva, 0);
  assert.equal(withoutIm.fva, undefined);
  assert.equal(withoutIm.mva, undefined);
});

test('computeBilateralXva rejects an IM/exposure horizon mismatch', () => {
  assert.throws(
    () =>
      margin.computeBilateralXva(
        exposureJson,
        flatHazard(0.02),
        flatHazard(0.03),
        flatDiscount(),
        0.4,
        0.4,
        JSON.stringify({
          funding_spread_bp: 50.0,
          im_profile: expectedIm(['2025-01-01', '2026-01-01', '2028-01-01'], [1e6, 1e6, 1e6]),
          margin_funding_spread: { kind: 'flat', spread_bp: 50 },
        })
      ),
    /horizon/
  );
});

test('computeBilateralXva omits uncomputed legs without funding', () => {
  const result = margin.computeBilateralXva(
    exposureJson,
    flatHazard(0.02),
    flatHazard(0.03),
    flatDiscount(),
    0.4,
    0.4
  );

  // Optional legs are skipped on the wire when not computed.
  assert.equal(result.fva, undefined);
  assert.equal(result.mva, undefined);
  // Annual 2% default increments times midpoint own survival at 3%
  // and USD 600k loss, evaluated offline. Only CVA is nonzero.
  assert.ok(Math.abs(result.cva - 22_839.590605944275) < 1e-9);
  assert.equal(result.dva, 0);
  assert.ok(Math.abs(result.total_xva - 22_839.590605944275) < 1e-9);
});

test('computeBilateralXva throws on an out-of-range recovery rate', () => {
  assert.throws(() =>
    margin.computeBilateralXva(
      exposureJson,
      flatHazard(0.02),
      flatHazard(0.02),
      flatDiscount(),
      1.5,
      0.4
    )
  );
});

test('computeBilateralXva throws on a malformed exposure payload', () => {
  assert.throws(
    () =>
      margin.computeBilateralXva(
        { ...exposure, epe: [1, 2] },
        flatHazard(0.02),
        flatHazard(0.02),
        flatDiscount(),
        0.4,
        0.4
      ),
    /vector lengths must be equal/
  );
});

test('computeBilateralXva rejects unknown funding fields', () => {
  assert.throws(() =>
    margin.computeBilateralXva(
      exposureJson,
      flatHazard(0.02),
      flatHazard(0.02),
      flatDiscount(),
      0.4,
      0.4,
      JSON.stringify({ funding_spread_bp: 50.0, funding_spred_bp: 40.0 })
    )
  );
});

test('computeBilateralXva rejects unknown exposure-profile fields', () => {
  const profile = JSON.parse(exposureJson);
  const diagnostics = { market_roll_failures: 3, valuation_failures: 0, total_time_points: 3 };
  const run = (p) =>
    margin.computeBilateralXva(
      JSON.stringify(p),
      flatHazard(0.02),
      flatHazard(0.02),
      flatDiscount(),
      0.4,
      0.4
    );
  // A correctly spelled `diagnostics` with failures trips the XVA validity gate ...
  assert.throws(() => run({ ...profile, diagnostics }), /diagnostics must reconcile/);
  // ... and a misspelled key can no longer bypass it.
  assert.throws(() => run({ ...profile, diagnostic: diagnostics }), /unknown field `diagnostic`/);
  assert.throws(() => run({ ...profile, bogus: 1 }), /unknown field `bogus`/);
});

test('VM validation and desk direction retain settlement metadata', () => {
  const csa = margin.csaSpecUsdRegulatory('USD-OIS');
  const collect = new margin.VmCalculator(csa).calculate(1e6, 0, 'USD', '2025-01-10');
  // Canonical Rust `VmResult` serde: Money amounts are exact decimal strings.
  assert.deepEqual(Object.keys(collect).sort(), [
    'collateral_balance',
    'collect_amount',
    'date',
    'gross_exposure',
    'independent_amount',
    'mta',
    'net_exposure',
    'post_amount',
    'rounding_increment',
    'settlement_date',
    'threshold',
    'unrounded_call',
  ]);
  assert.deepEqual(collect.collect_amount, { amount: '1000000', currency: 'USD' });
  assert.equal(Number(collect.post_amount.amount), 0);
  assert.equal(collect.gross_exposure.currency, 'USD');
  assert.equal(collect.date, '2025-01-10');
  assert.equal(collect.settlement_date, '2025-01-13');
  const post = new margin.VmCalculator(csa).calculate(-1e6, 0, 'USD', '2025-01-10');
  assert.equal(Number(post.post_amount.amount), 1e6);
  const invalid = structuredClone(csa);
  invalid.calendar_id = 'unknown-calendar';
  assert.throws(() => margin.csaSpecValidate(invalid));
});

test('a Merton-calibrated hazard curve feeds computeBilateralXva through HazardCurve.fromJson', () => {
  const credit = models.credit;
  const merton = new credit.MertonModel(
    100.0,
    0.25,
    80.0,
    0.05,
    0,
    'terminal',
    'geometric_brownian'
  );
  const [direct] = merton.toHazardCurve(
    'CPTY-MERTON',
    '2025-01-01',
    [1.0, 3.0, 5.0],
    0.4,
    'act_365f',
    { survival_basis: 'terminal_proxy' }
  );
  const hz = core.HazardCurve.fromJson(direct.toJson());
  assert.equal(hz.id, 'CPTY-MERTON');
  assert.equal(hz.toJson(), core.HazardCurve.fromJson(hz.toJson()).toJson());
  const result = margin.computeBilateralXva(exposureJson, hz, hz, flatDiscount(), 0.4, 0.4);
  // Independent normal CDF of Merton d2 at years 1 and 3 and
  // log-linear survival at year 2. Equal intensities split the two-year
  // joint default mass equally. Allow 1e-6 USD for CDF roundoff.
  assert.ok(Math.abs(hz.sp(1) - 0.8333714675540299) < 1e-12);
  assert.ok(Math.abs(hz.sp(2) - 0.7856236324168384) < 1e-12);
  assert.ok(Math.abs(hz.sp(3) - 0.7406114990033691) < 1e-12);
  assert.ok(Math.abs(result.cva - 114_838.6524564517) < 1e-6);
  assert.equal(result.dva, 0);
  assert.ok(Math.abs(result.total_xva - 114_838.6524564517) < 1e-6);
});

test('HazardCurve JSON round trip and members pass through Rust', () => {
  const hz = new core.HazardCurve({
    ...hazardOptions([1.0, 0.02, 5.0, 0.03], 0.4),
    issuer: 'ACME',
    seniority: 'senior',
    currency: 'USD',
  });
  const back = core.HazardCurve.fromJson(hz.toJson());
  assert.equal(back.toJson(), hz.toJson());
  assert.deepEqual([...hz.knots], [1.0, 5.0]);
  assert.deepEqual([...hz.hazardRates], [0.02, 0.03]);
  assert.equal(hz.dayCount, 'act_365f');
  assert.equal(hz.calendarId, undefined);
  assert.equal(hz.issuer, 'ACME');
  assert.equal(hz.seniority, 'senior');
  assert.equal(hz.currency.toString(), 'USD');
  // One year at 2%, then four at 3%. Integrated hazards .02 and .14.
  assert.ok(Math.abs(hz.sp(1) - 0.9801986733067553) < 1e-15);
  assert.ok(Math.abs(hz.sp(5) - 0.8693582353988059) < 1e-15);
  assert.ok(Math.abs(hz.defaultProb(1.0, 5.0) - 0.1108404379079494) < 1e-15);
  assert.throws(
    () => hz.defaultProb(5.0, 1.0),
    (error) => error.kind === 'validation'
  );
  assert.equal(hz.sp('2025-01-01'), 1.0);
  assert.deepEqual([...hz.survivalAtDates(['2025-01-01'])], [1.0]);
  assert.equal(hz.withRecoveryRate(0.25).recoveryRate, 0.25);
  assert.equal(new core.HazardCurve(hazardOptions([1.0, 0.02], 0.4)).currency, undefined);

  const flat = core.HazardCurve.flat('F', '2025-01-01', 0.02, 0.4, 'act_365f');
  assert.ok(Math.abs(flat.sp(5.0) - 0.9048374180359595) < 1e-12);
  const pillars = core.HazardCurve.fromSurvivalProbs(
    'S',
    '2025-01-01',
    [1.0, 0.98, 5.0, 0.9],
    0.4,
    'act_365f'
  );
  assert.ok(Math.abs(pillars.sp(5.0) - 0.9) < 1e-12);
  assert.throws(
    () => new core.HazardCurve({ ...hazardOptions([1.0, 0.02], 0.4), extra: 1 }),
    (error) => error.kind === 'validation' && /unknown field `extra`/.test(error.message)
  );
});

// Host fixture shared with the Rust test
// `xva::cva::tests::unilateral_legs_match_closed_forms_on_the_host_fixture` and
// finstack-quant-py/tests/test_margin_unilateral_xva.py.
test('unilateral computeCva / computeDva / computeFva match the Rust closed forms', () => {
  const profile = { ...exposure, ene: [5e5, 5e5, 5e5] };
  const hazard = new core.HazardCurve(hazardOptions([30.0, 0.02], 0.4, 'CPTY'));
  const discount = flatDiscount();
  // Flat 200bp intensity for two years, LGD 60%, EPE USD 1m and
  // ENE USD 500k. The FVA legs use 50bp and 25bp respectively.
  assert.ok(Math.abs(hazard.defaultProb(0, 2) - 0.0392105608476768) < 1e-15);
  try {
    const cva = margin.computeCva(profile, hazard, discount, 0.4);
    assert.ok(Math.abs(cva.cva - 23_526.336_508_606) < 1e-6);
    assert.ok(Math.abs(cva.total_xva - 23_526.336_508_606) < 1e-6);
    assert.equal(cva.dva, undefined);
    assert.ok(
      Math.abs(
        margin.computeCva(JSON.stringify(profile), hazard, discount, 0.4).cva - 23_526.336_508_606
      ) < 1e-6
    );

    const dva = margin.computeDva(profile, hazard, discount, 0.4);
    assert.ok(Math.abs(dva - 11_763.168254303047) < 1e-6, String(dva));
    const fva = margin.computeFva(profile, discount, 50, 25);
    assert.ok(Math.abs(fva - 7_500) < 1e-6, String(fva));

    assert.throws(() => margin.computeCva(profile, hazard, discount, 1.5), /recovery_rate/);
    assert.throws(() => margin.computeDva(profile, hazard, discount, -0.1), /own_recovery_rate/);
    assert.throws(() => margin.computeFva(profile, discount, 25, 50), /funding_benefit_bp/);
    assert.throws(() => margin.computeFva(profile, discount, '50', 25), /fundingSpreadBp/);
  } finally {
    hazard.free();
    discount.free();
  }
});
