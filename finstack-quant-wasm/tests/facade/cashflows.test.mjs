/**
 * Cashflows-namespace facade runtime tests.
 *
 * Loads the public facade (`index.js` + `exports/cashflows.js`), initializes
 * the web-target wasm module from bytes, asserts every exported key is a
 * live function (a renamed `js_name` would silently export `undefined`), and
 * exercises an end-to-end build/validate/flows/accrual round trip from a
 * JSON spec fixture.
 *
 * The spec fixture is byte-identical to `_cashflow_spec()` in
 * `finstack-quant-py/tests/test_cashflows.py` so the Python and WASM surfaces stay
 * directly comparable (cross-language determinism).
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
const { cashflows, core, valuations } = facade;

await init({ module_or_path: readFileSync(WASM_BG) });

/** Accrue a schedule JSON payload through the typed accrual engine. */
function accruedInterest(scheduleJson, asOf, firstExDates) {
  const schedule = cashflows.CashFlowSchedule.fromJson(scheduleJson);
  try {
    return Number(cashflows.accruedInterest(schedule, asOf, 'USD', firstExDates).amount);
  } finally {
    schedule.free();
  }
}

function buildScheduleJson(spec, marketJson = null, asOf = undefined) {
  const market = marketJson == null ? null : core.MarketContext.fromJson(marketJson);
  try {
    const schedule = cashflows.buildCashflowSchedule(spec, market, asOf);
    try {
      return schedule.toJson();
    } finally {
      schedule.free();
    }
  } finally {
    market?.free();
  }
}

function validateScheduleJson(scheduleJson) {
  const schedule = cashflows.CashFlowSchedule.fromJson(scheduleJson);
  try {
    schedule.validate();
    return schedule.toJson();
  } finally {
    schedule.free();
  }
}

function settlementsJson(scheduleJson) {
  const schedule = cashflows.CashFlowSchedule.fromJson(scheduleJson);
  try {
    return JSON.stringify(schedule.getSettlements('2024-01-01', true));
  } finally {
    schedule.free();
  }
}

// Same fixture as finstack-quant-py/tests/test_cashflows.py::_cashflow_spec().
const cashflowSpec = JSON.stringify({
  notional: {
    initial: { amount: '1000000', currency: 'USD' },
    amort: 'none',
    opening_date: '2024-08-31',
  },
  principal_exchange: 'initial_and_final',
  issue_date: '2024-08-31',
  maturity: '2025-08-31',
  coupon_program: [
    {
      kind: 'fixed',
      spec: {
        coupon_type: 'cash',
        rate: '0.06',
        schedule: {
          frequency: { count: 12, unit: 'months' },
          day_count: '30_360',
          business_day_convention: 'following',
          calendar_id: 'weekends_only',
          stub: 'none',
          grid: 'natural',
          adjust_accrual_dates: false,
          payment_lag_days: 0,
        },
      },
    },
  ],
});

const EXPORTED_KEYS = [
  'AccrualIndex',
  'CashFlowBuilder',
  'CashFlowSchedule',
  'absToSmm',
  'accruedInterest',
  'aggregateByPeriod',
  'amortizationSpecPercentOfOriginalPerPeriod',
  'amortizationSpecPercentOfRemainingPerPeriod',
  'annualToMonthly',
  'buildCashflowSchedule',
  'calendarYearLadder',
  'cashTotal',
  'couponTypeGetCashFraction',
  'couponTypeGetPikFraction',
  'couponTypeSplit',
  'defaultModelSpecConstantCdr',
  'defaultModelSpecCumulativeLoss',
  'defaultModelSpecGetTarget',
  'defaultModelSpecMdr',
  'defaultModelSpecSdaAge',
  'defaultModelSpecTiming',
  'defaultModelSpecValidate',
  'defaultModelSpecVector',
  'feeBaseUndrawn',
  'feeSpecGetAccrualBasis',
  'feeSpecGetStub',
  'feeSpecPeriodicBp',
  'floatingLegCompoundingIsOvernight',
  'floatingRateSpecOvernightFixings',
  'floatingRateSpecValidate',
  'materializeFixings',
  'mergeCashflowSchedules',
  'monthlyToAnnual',
  'notionalNew',
  'notionalValidate',
  'periodAggregationGetAmount',
  'periodAggregationGetPeriod',
  'prepaymentModelSpecAbs',
  'prepaymentModelSpecConstantCpr',
  'prepaymentModelSpecLockout',
  'prepaymentModelSpecPsa',
  'prepaymentModelSpecSmm',
  'prepaymentModelSpecValidate',
  'prepaymentModelSpecVector',
  'recoveryModelSpecConstant',
  'recoveryModelSpecGetLagMonths',
  'recoveryModelSpecGetRate',
  'recoveryModelSpecGetSeverity',
  'recoveryModelSpecValidate',
  'recoveryModelSpecVector',
  'scheduleParamsValidate',
  'schema',
  'sculptDebt',
];

test('coupon settlement getters expose exact quoted shares', () => {
  assert.equal(cashflows.couponTypeGetCashFraction('cash'), '1');
  assert.equal(cashflows.couponTypeGetPikFraction('cash'), '0');
  assert.equal(cashflows.couponTypeGetCashFraction('"pik"'), '0');
  assert.equal(cashflows.couponTypeGetPikFraction('"pik"'), '1');
  const exact = {
    split: {
      cash_fraction: '0.1234567890123456789012345678',
    },
  };
  assert.equal(cashflows.couponTypeGetCashFraction(exact), exact.split.cash_fraction);
  assert.equal(
    cashflows.couponTypeGetPikFraction(JSON.stringify(exact)),
    '0.8765432109876543210987654322'
  );

  assert.deepEqual(cashflows.couponTypeSplit('0.60'), {
    split: { cash_fraction: '0.6' },
  });
  for (const cash of ['1.25', '-0.5', '1.0000000000000000000000000001']) {
    assert.throws(() => cashflows.couponTypeSplit(cash), { kind: 'validation' });
  }

  for (const split of [
    { cash_fraction: '1.25' },
    { cash_fraction: 0.5 },
    { cash_fraction: '0.5', pik_fraction: '0.5' },
  ]) {
    assert.throws(() => cashflows.couponTypeGetCashFraction({ split }), { kind: 'validation' });
  }
});

test('fee getters require explicit terms and return null for one-time fees', () => {
  const periodic = {
    base: 'drawn',
    stub: 'short_front',
    accrual_basis: 'opening',
    bp: '50',
    frequency: { count: 3, unit: 'months' },
    day_count: 'act_360',
    business_day_convention: 'modified_following',
    calendar_id: 'weekends_only',
  };
  assert.equal(cashflows.feeSpecGetAccrualBasis({ periodic_bp: periodic }), 'opening');
  assert.equal(cashflows.feeSpecGetStub(JSON.stringify({ periodic_bp: periodic })), 'short_front');
  for (const field of ['stub', 'accrual_basis', 'business_day_convention']) {
    const missing = { ...periodic };
    delete missing[field];
    assert.throws(() => cashflows.feeSpecGetStub({ periodic_bp: missing }), { kind: 'validation' });
  }
  const explicit = {
    periodic_bp: { ...periodic, accrual_basis: 'integrated', stub: 'long_back' },
  };
  assert.equal(cashflows.feeSpecGetAccrualBasis(explicit), 'integrated');
  assert.deepEqual(cashflows.feeSpecPeriodicBp(explicit), explicit);
  assert.throws(() => cashflows.feeBaseUndrawn({ amount: '-1', currency: 'USD' }), {
    kind: 'validation',
  });
  assert.equal(cashflows.feeSpecGetStub(explicit), 'long_back');

  const fixed = { fixed: { date: '2026-01-02', amount: { amount: '500', currency: 'USD' } } };
  assert.equal(cashflows.feeSpecGetAccrualBasis(fixed), null);
  assert.equal(cashflows.feeSpecGetStub(fixed), null);
  assert.throws(() => cashflows.feeSpecGetStub({ periodic_bp: { ...periodic, stub: 'invalid' } }), {
    kind: 'validation',
  });
});

test('cashflows schedules have no generic CDS roll grid', () => {
  // Record CALIBRATION-FRAMEWORK-007 (O7): CDS products select their own date regime.
  const spec = JSON.parse(cashflowSpec);
  spec.coupon_program[0].spec.schedule.grid = 'cds_imm';
  assert.throws(() => buildScheduleJson(JSON.stringify(spec), null));
});

test('cashflows IMM coupons cover the contractual off-roll maturity', () => {
  const spec = JSON.parse(cashflowSpec);
  // A back-stub IMM leg starts on the IMM lattice (record CORE-CONVENTIONS-008 #6).
  spec.issue_date = '2025-03-19';
  spec.notional.opening_date = spec.issue_date;
  spec.maturity = '2025-12-31';
  Object.assign(spec.coupon_program[0].spec, {
    rate: '0.05',
    coupon_type: 'cash',
    schedule: {
      frequency: { count: 3, unit: 'months' },
      day_count: 'act_360',
      business_day_convention: 'unadjusted',
      stub: 'short_back',
      grid: 'quarterly_imm',
      adjust_accrual_dates: false,
    },
  });
  const schedule = JSON.parse(buildScheduleJson(JSON.stringify(spec), null));
  const coupons = schedule.flows.filter((flow) => flow.kind === 'fixed' || flow.kind === 'stub');
  assert.equal(coupons.at(-1).accrual.end, spec.maturity);
  // 2025 quarterly IMM Wednesdays span 91 days each with a 14-day stub.
  // Offline Decimal, USD on ACT/360. Allow only binary64 conversion error.
  const expected = [
    ['2025-06-18', 'fixed', 12638.888888888889],
    ['2025-09-17', 'fixed', 12638.888888888889],
    ['2025-12-17', 'fixed', 12638.888888888889],
    ['2025-12-31', 'stub', 1944.4444444444443],
  ];
  assert.equal(coupons.length, expected.length);
  for (const [i, [date, kind, amount]] of expected.entries()) {
    assert.equal(coupons[i].date, date);
    assert.equal(coupons[i].kind, kind);
    assert.ok(Math.abs(Number(coupons[i].amount.amount) - amount) < 1e-9);
  }
});

test('cashflows conserves exact decimal custom repayments through the JSON bridge', () => {
  const spec = JSON.parse(cashflowSpec);
  spec.issue_date = '2025-01-01';
  spec.notional.opening_date = spec.issue_date;
  spec.maturity = '2025-07-01';
  spec.coupon_program = [];
  spec.notional = {
    opening_date: spec.issue_date,
    initial: { amount: '0.30', currency: 'USD' },
    amort: {
      custom_principal: {
        items: [
          ['2025-04-01', { amount: '0.10', currency: 'USD' }],
          ['2025-07-01', { amount: '0.20', currency: 'USD' }],
        ],
      },
    },
  };
  const scheduleJson = buildScheduleJson(JSON.stringify(spec), null);
  validateScheduleJson(scheduleJson);
  const settlements = JSON.parse(settlementsJson(scheduleJson));
  assert.deepEqual(settlements, [
    { date: '2025-01-01', amount: { amount: '-0.3', currency: 'USD' } },
    { date: '2025-04-01', amount: { amount: '0.1', currency: 'USD' } },
    { date: '2025-07-01', amount: { amount: '0.2', currency: 'USD' } },
  ]);
});

test('cashflows namespace exposes exactly the contract surface as functions and classes', () => {
  for (const key of EXPORTED_KEYS) {
    // `schema` is the nested JSON Schema namespace; every other key is callable.
    const expected = key === 'schema' ? 'object' : 'function';
    assert.equal(
      typeof cashflows[key],
      expected,
      `cashflows.${key} must be a ${expected} (got ${typeof cashflows[key]})`
    );
  }
  assert.deepEqual(Object.keys(cashflows).sort(), EXPORTED_KEYS);
});

test('cashflows end-to-end build/validate/flows/accrual from JSON spec', () => {
  const scheduleJson = buildScheduleJson(cashflowSpec, null);
  const schedule = JSON.parse(scheduleJson);
  assert.equal(schedule.meta.issue_date, '2024-08-31');

  // Deterministic: a second build from the same spec is byte-identical.
  assert.equal(buildScheduleJson(cashflowSpec, null), scheduleJson);

  const validated = validateScheduleJson(scheduleJson);
  assert.deepEqual(JSON.parse(validated), schedule);

  const flows = JSON.parse(settlementsJson(scheduleJson));
  assert.equal(flows.length, schedule.flows.length);

  const accrued = accruedInterest(scheduleJson, '2025-02-28', []);
  assert.equal(typeof accrued, 'number');
  assert.ok(Number.isFinite(accrued));
  assert.ok(accrued > 0);

  const typedSchedule = cashflows.CashFlowSchedule.fromJson(scheduleJson);
  const bond = valuations.instruments.Bond.builder()
    .id('CUSTOM-CF')
    .notional(new core.Money(1_000_000, new core.Currency('USD')))
    .issueDate('2024-08-31')
    .maturity('2025-08-31')
    .cashflowSpec({
      custom: {
        schedule: JSON.parse(typedSchedule.toJson()),
        conventions: {
          frequency: { count: 6, unit: 'months' },
          day_count: 'act_365f',
          business_day_convention: 'following',
          calendar_id: 'weekends_only',
          stub: 'none',
          grid: 'natural',
          payment_lag_days: 0,
          adjust_accrual_dates: false,
        },
      },
    })
    .quoteCompounding({ periodic: 2 })
    .discountCurveId('USD-OIS')
    .settlementConvention({
      settlement_days: 0,
      settlement_calendar_id: 'weekends_only',
      ex_coupon_days: 0,
    })
    .instrumentPricingOverrides({ market_quotes: { quoted_clean_price_pct: 99.0 } })
    .build();
  const instrument = JSON.parse(bond.toJson());
  assert.equal(instrument.schema, 'finstack_quant.instrument/1');
  assert.equal(instrument.instrument.type, 'bond');
  assert.equal(instrument.instrument.spec.cashflow_spec.custom.conventions.day_count, 'act_365f');
  assert.deepEqual(instrument.instrument.spec.cashflow_spec.custom.schedule, schedule);
  assert.throws(
    () =>
      valuations.instruments.Bond.builder()
        .id('BAD-QUOTE')
        .notional(new core.Money(1_000_000, new core.Currency('USD')))
        .issueDate('2024-08-31')
        .maturity('2025-08-31')
        .cashflowSpec({
          fixed: {
            coupon_type: 'cash',
            rate: '0',
            schedule: {
              frequency: { count: 6, unit: 'months' },
              day_count: 'unknown_day_count',
              business_day_convention: 'following',
              calendar_id: 'weekends_only',
              stub: 'none',
              grid: 'natural',
              payment_lag_days: 0,
              adjust_accrual_dates: false,
            },
          },
        }),
    (error) => error.kind === 'validation'
  );
});

test('cashflows facade builds fixed-to-float and preserves Rust window errors', () => {
  const schedule = {
    frequency: { count: 3, unit: 'months' },
    day_count: 'act_360',
    business_day_convention: 'following',
    calendar_id: 'weekends_only',
    stub: 'none',
    grid: 'natural',
    adjust_accrual_dates: false,
    payment_lag_days: 0,
  };
  const floating = {
    rate_spec: {
      index_id: 'USD-SOFR-3M',
      forward_curve_id: 'USD-SOFR-3M',
      spread_bp: '150',
      gearing: '1',
      gearing_includes_spread: true,
      compounding: 'simple',
      reset_lag_days: 0,
    },
    coupon_type: 'cash',
    schedule,
  };
  const base = {
    notional: {
      initial: { amount: '1000000', currency: 'USD' },
      amort: 'none',
      opening_date: '2025-01-01',
    },
    principal_exchange: 'initial_and_final',
    issue_date: '2025-01-01',
    maturity: '2027-01-01',
  };
  const fixedToFloat = () =>
    JSON.stringify({
      ...base,
      coupon_program: [
        {
          kind: 'fixed_to_float',
          switch: '2026-01-01',
          fixed: { coupon_type: 'cash', rate: '0.04', schedule },
          floating,
        },
      ],
    });
  const market = readFileSync(join(__dirname, 'parity', 'parity_market.json'), 'utf8');
  assert.throws(
    () => buildScheduleJson(fixedToFloat(), market, '2025-01-01'),
    /no publication on 2026-01-01/
  );
  // A separate T-2 contract observes Term SOFR on the second preceding publication day.
  floating.rate_spec.reset_lag_days = 2;
  const built = JSON.parse(buildScheduleJson(fixedToFloat(), market, '2025-01-01'));
  const kinds = new Set(built.flows.map((flow) => flow.kind));
  assert.ok(kinds.has('fixed'));
  assert.ok(kinds.has('floating'));

  const overlapping = JSON.stringify({
    ...base,
    coupon_program: [{ kind: 'fixed', spec: { coupon_type: 'cash', rate: '0.04', schedule } }],
    payment_program: [
      {
        kind: 'window',
        start: '2025-01-01',
        end: '2026-06-01',
        split: 'pik',
      },
      {
        kind: 'window',
        start: '2026-01-01',
        end: '2027-01-01',
        split: 'cash',
      },
    ],
  });
  assert.throws(() => buildScheduleJson(overlapping, null), /overlapping payment windows/);
});

test('cashflows step-up rates use contractual starts with adjusted accrual dates', () => {
  // Both adjusted final periods span 91 ACT/360 days on USD 1m.
  for (const [issueDate, maturity, convention, expectedRate, amount] of [
    ['2025-01-05', '2025-07-05', 'following', 0.04, 10111.111111111111],
    ['2025-01-06', '2025-07-06', 'preceding', 0.08, 20222.222222222223],
  ]) {
    const spec = JSON.parse(cashflowSpec);
    Object.assign(spec, { issue_date: issueDate, maturity });
    spec.notional.opening_date = spec.issue_date;
    spec.coupon_program[0].kind = 'step_up';
    const coupon = spec.coupon_program[0].spec;
    delete coupon.rate;
    Object.assign(coupon, {
      initial_rate: '0.04',
      step_schedule: [['2025-04-06', '0.08']],
      coupon_type: 'cash',
      schedule: {
        frequency: { count: 3, unit: 'months' },
        day_count: 'act_360',
        business_day_convention: convention,
        calendar_id: 'weekends_only',
        adjust_accrual_dates: true,
        stub: 'short_back',
        grid: 'natural',
      },
    });
    const built = JSON.parse(validateScheduleJson(buildScheduleJson(JSON.stringify(spec), null)));
    const lastCoupon = built.flows
      .filter((flow) => flow.kind === 'fixed' || flow.kind === 'stub')
      .at(-1);
    assert.equal(lastCoupon.rate, expectedRate);
    assert.ok(Math.abs(lastCoupon.accrual_factor - 0.25277777777777777) < 1e-15);
    assert.ok(Math.abs(Number(lastCoupon.amount.amount) - amount) < 1e-8);
  }
});

test('cashflows rejects principal events after the adjusted terminal accrual date', () => {
  for (const [kind, amount] of [
    ['notional', '100000'],
    ['amortization', '-100000'],
  ]) {
    const spec = JSON.parse(cashflowSpec);
    Object.assign(spec, { issue_date: '2024-12-31', maturity: '2025-03-30' });
    spec.notional.opening_date = spec.issue_date;
    Object.assign(spec.coupon_program[0].spec.schedule, {
      frequency: { count: 3, unit: 'months' },
      day_count: 'act_360',
      business_day_convention: 'preceding',
      adjust_accrual_dates: true,
      stub: 'short_back',
    });
    spec.principal_events = [
      {
        date: '2025-03-30',
        payment_date: '2025-03-30',
        kind,
        delta: { amount, currency: 'USD' },
        cash: { amount: '0', currency: 'USD' },
      },
    ];
    assert.throws(
      () => buildScheduleJson(JSON.stringify(spec), null),
      (error) => {
        assert.equal(error.kind, 'validation');
        assert.match(error.message, /effective terminal accrual date 2025-03-28/);
        return true;
      }
    );
    spec.coupon_program[0].spec.schedule.adjust_accrual_dates = false;
    validateScheduleJson(buildScheduleJson(JSON.stringify(spec), null));
  }
});

test('cashflows nonbinding overnight period cap preserves changing-balance interest', () => {
  const spec = JSON.parse(cashflowSpec);
  Object.assign(spec, { issue_date: '2025-01-06', maturity: '2025-01-08' });
  spec.notional.opening_date = spec.issue_date;
  spec.coupon_program[0].kind = 'floating';
  const coupon = spec.coupon_program[0].spec;
  delete coupon.rate;
  Object.assign(coupon, {
    coupon_type: 'cash',
    schedule: {
      frequency: { count: 3, unit: 'months' },
      day_count: 'act_360',
      business_day_convention: 'unadjusted',
      stub: 'short_back',
      grid: 'natural',
      adjust_accrual_dates: false,
    },
    rate_spec: {
      index_id: 'RFR',
      forward_curve_id: 'RFR',
      spread_bp: '0',
      gearing: '1',
      gearing_includes_spread: true,
      reset_lag_days: 0,
      compounding: { compounded_in_arrears: { lookback_days: 0 } },
      overnight_index_constraints: 'period',
      overnight_basis: 'act_360',
    },
  });
  spec.principal_events = [
    {
      date: '2025-01-07',
      payment_date: '2025-01-07',
      kind: 'amortization',
      delta: { amount: '-500000', currency: 'USD' },
      cash: { amount: '500000', currency: 'USD' },
    },
  ];
  const market = JSON.stringify({
    schema_version: 1,
    curves: [
      {
        type: 'forward',
        id: 'RFR',
        base: '2025-01-06',
        day_count: 'act_360',
        // 10% simple overnight rate for the first day, zero afterwards.
        knot_points: [
          [0, 1],
          [0.002777777777777778, 0.9997222993612885],
          [1, 0.9997222993612885],
        ],
        interp_style: 'log_linear',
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
  });
  const unbounded = JSON.parse(buildScheduleJson(JSON.stringify(spec), market, '2025-01-06'));
  coupon.rate_spec.index_cap_bp = '600';
  const capped = JSON.parse(
    validateScheduleJson(buildScheduleJson(JSON.stringify(spec), market, '2025-01-06'))
  );
  // The first day earns 10% on USD 1m ACT/360. The second fixing is zero.
  // The two balance contributions settle once at the original coupon date.
  for (const schedule of [unbounded, capped]) {
    const flows = schedule.flows.filter((flow) => flow.kind === 'floating');
    assert.equal(flows.length, 1);
    assert.equal(flows[0].date, '2025-01-08');
    assert.equal(flows[0].rate, undefined);
    assert.ok(Math.abs(Number(flows[0].amount.amount) - 277.77777777777777) < 1e-8);
    const { contributions, rate } = schedule.meta.coupon_calculations[0];
    assert.ok(Math.abs(Number(rate) - 0.05) < 1e-14);
    assert.deepEqual(
      contributions.map(({ end, balance }) => [end, balance.amount]),
      [
        ['2025-01-07', '1000000'],
        ['2025-01-08', '500000'],
      ]
    );
    const [first, second] = schedule.meta.overnight_coupons[0].observations;
    assert.equal(first.observation_date, '2025-01-06');
    assert.ok(Math.abs(first.rate - 0.1) < 1e-14);
    assert.equal(second.observation_date, '2025-01-07');
    assert.equal(second.rate, 0);
    assert.equal(second.accrued_return, first.accrued_return);
  }
  assert.deepEqual(
    capped.meta.coupon_calculations[0].contributions,
    unbounded.meta.coupon_calculations[0].contributions
  );
});

test('cashflows rejects malformed schedule JSON', () => {
  assert.throws(
    () => validateScheduleJson('{not json'),
    (error) => error.kind === 'validation' && /key must be a string/.test(error.message)
  );
});

test('cash accrued quotation requires explicit coupon accrual dates', () => {
  const raw = JSON.parse(buildScheduleJson(cashflowSpec));
  const coupon = raw.flows.find((flow) => flow.kind === 'fixed');
  delete coupon.accrual;
  raw.flows = [coupon];
  raw.meta = { representation: 'contractual' };
  raw.opening = null;
  assert.throws(() => accruedInterest(JSON.stringify(raw), '2025-02-28', []), /accrual/);
});

test('cashflow accrual slices preserve the original coupon period', () => {
  const parent = {
    start: '2025-01-01',
    end: '2025-07-01',
    day_count: 'act_360',
    context: { calendar_id: 'weekends_only', end_is_termination_date: false },
  };
  const slice = { ...parent, start: '2025-04-01' };
  const withRate = (projected_index_rate) =>
    core.cashFlowAccrualWithCouponPeriod({ ...slice, projected_index_rate }, parent);
  for (const flag of [false, true]) {
    assert.throws(
      () => withRate(flag),
      (error) => error.kind === 'validation'
    );
  }
  for (const rate of [0, 0.035, 1]) assert.equal(withRate(rate).projected_index_rate, rate);
  for (const nominal_dates of [null, [], [parent.start], [parent.start, slice.start, parent.end]]) {
    assert.throws(() => core.cashFlowAccrualWithCouponPeriod({ ...slice, nominal_dates }, parent));
    assert.throws(() => core.cashFlowAccrualWithCouponPeriod(slice, { ...parent, nominal_dates }));
  }
  const quoted = core.cashFlowAccrualWithCouponPeriod(slice, parent);
  assert.equal(quoted.start, '2025-04-01');
  assert.equal(quoted.coupon_period.start, '2025-01-01');
  assert.throws(
    () => core.cashFlowAccrualWithCouponPeriod(parent, slice),
    /coupon quotation period/
  );
});

test('cashflows quotes negative fixed cash interest and checks first-ex dates', () => {
  const spec = JSON.parse(cashflowSpec);
  spec.issue_date = '2025-01-01';
  spec.notional.opening_date = spec.issue_date;
  spec.maturity = '2025-07-01';
  Object.assign(spec.coupon_program[0].spec.schedule, {
    frequency: { count: 6, unit: 'months' },
    business_day_convention: 'unadjusted',
  });
  spec.coupon_program[0].spec.rate = '-0.4';
  const schedule = buildScheduleJson(JSON.stringify(spec), null);
  const accrued = accruedInterest(schedule, '2025-04-01', []);
  assert.ok(Math.abs(accrued + 100000) < 1e-8);
  // Rebate of the entire negative coupon on its inclusive first-ex date.
  assert.equal(accruedInterest(schedule, '2025-04-01', ['2025-04-01']), 100000);
  for (const dates of [[null, null], ['2025-07-02'], ['2025-02-30']]) {
    assert.throws(() => accruedInterest(schedule, '2025-04-01', dates));
  }
});

test('cashflows preserves principal deltas and accrual calendars through JSON', () => {
  const spec = JSON.parse(cashflowSpec);
  spec.issue_date = '2025-01-01';
  spec.notional.opening_date = spec.issue_date;
  spec.maturity = '2025-04-01';
  Object.assign(spec.coupon_program[0].spec, {
    rate: '0.1',
    coupon_type: 'cash',
    schedule: {
      frequency: { count: 3, unit: 'months' },
      day_count: 'bus_252',
      calendar_id: 'weekends_only',
      business_day_convention: 'unadjusted',
      stub: 'short_front',
      grid: 'natural',
      adjust_accrual_dates: false,
    },
  });
  spec.principal_events = [
    {
      date: '2025-02-01',
      payment_date: '2025-02-03',
      kind: 'notional',
      delta: { amount: '100', currency: 'USD' },
      cash: { amount: '-98', currency: 'USD' },
    },
  ];
  const raw = buildScheduleJson(JSON.stringify(spec), null);
  const built = JSON.parse(validateScheduleJson(raw));
  const draw = built.flows.find((flow) => flow.date === '2025-02-03' && flow.kind === 'notional');
  assert.equal(draw.principal_date, '2025-02-01');
  assert.equal(Number(draw.principal_delta.amount), 100);
  assert.equal(Number(draw.amount.amount), -98);
  assert.equal(built.meta.coupon_calculations[0].accrual.context.calendar_id, 'weekends_only');
  // The full coupon covers 23 business days before the draw and 41 days after it.
  // Offline Decimal, 10% BUS/252 on USD 1m then 1,000,100, earned for 23 days.
  assert.ok(Math.abs(accruedInterest(raw, '2025-02-01', []) - 9127.568824404761) < 1e-8);
});

test('cashflows retains earned accrual until the delayed payment', () => {
  const spec = JSON.parse(cashflowSpec);
  spec.issue_date = '2025-01-01';
  spec.notional.opening_date = spec.issue_date;
  spec.maturity = '2025-07-01';
  Object.assign(spec.coupon_program[0].spec, {
    rate: '0.1',
    coupon_type: 'cash',
    schedule: {
      frequency: { count: 6, unit: 'months' },
      day_count: 'act_360',
      business_day_convention: 'unadjusted',
      calendar_id: 'weekends_only',
      payment_lag_days: 2,
      stub: 'short_front',
      grid: 'natural',
      adjust_accrual_dates: false,
    },
  });
  const raw = buildScheduleJson(JSON.stringify(spec), null);
  assert.ok(Math.abs(accruedInterest(raw, '2025-07-02', []) - 50277.77777777778) < 1e-8);
  assert.equal(accruedInterest(raw, '2025-07-03', []), 0);
});

test('cashflows accrual preserves ICMA reference periods and ISDA termination dates', () => {
  for (const [issue, maturity, dayCount, asOf, expected] of [
    ['2025-01-15', '2025-10-15', 'act_act_isma', '2025-07-15', 50000],
    ['2024-08-31', '2025-02-28', '30e_360_isda', '2025-01-31', 41666.666666666664],
  ]) {
    const spec = JSON.parse(cashflowSpec);
    Object.assign(spec, { issue_date: issue, maturity });
    spec.notional.opening_date = spec.issue_date;
    Object.assign(spec.coupon_program[0].spec, {
      rate: '0.1',
      coupon_type: 'cash',
      schedule: {
        frequency: { count: 6, unit: 'months' },
        day_count: dayCount,
        business_day_convention: 'unadjusted',
        stub: 'long_back',
        grid: 'natural',
        adjust_accrual_dates: false,
      },
    });
    const raw = validateScheduleJson(buildScheduleJson(JSON.stringify(spec), null));
    assert.ok(Math.abs(accruedInterest(raw, asOf, []) - expected) < 1e-8);
  }
});

test('canonical credit-rate conversions preserve boundaries and reject invalid rates', () => {
  for (const annual of [5e-11, 1e-15, 1e-20]) {
    const monthly = cashflows.annualToMonthly(annual);
    assert.ok(monthly > 0);
    assert.ok(Math.abs(cashflows.monthlyToAnnual(monthly) / annual - 1) < 1e-15);
  }
  assert.throws(
    () => cashflows.annualToMonthly(Number.MIN_VALUE),
    /positive mortality cannot be resolved/
  );
  for (const rate of [0, 0.02, 0.06, 0.5, 1]) {
    const monthly = cashflows.annualToMonthly(rate);
    assert.ok(Math.abs(cashflows.monthlyToAnnual(monthly) - rate) < 1e-14);
  }
  for (const [convert, name] of [
    [cashflows.annualToMonthly, 'annual'],
    [cashflows.monthlyToAnnual, 'monthly'],
  ]) {
    assert.ok(Object.is(convert(-0), 0));
    for (const invalid of [-0.01, 1.01, NaN, Infinity, -Infinity]) {
      assert.throws(
        () => convert(invalid),
        (error) => {
          assert.equal(error.kind, 'validation');
          assert.match(error.message, new RegExp(`${name} must be a decimal`));
          return true;
        }
      );
    }
    assert.throws(
      () => convert('0.06'),
      (error) => error.kind === 'invalid_type'
    );
  }
});

test('fiscal aggregation retains the plan and exact payment at a quarter boundary', () => {
  const fiscal = new core.FiscalConfig(4, 1);
  try {
    const plan = core.buildFiscalPeriods('FY2025Q1..FY2025Q2', fiscal, 'FY2025Q1');
    const amount = { amount: '9007199254740992.01', currency: 'USD' };
    const report = cashflows.aggregateByPeriod([{ date: '2024-07-01', amount }], plan);
    assert.deepEqual(report.plan, plan);
    assert.equal(cashflows.periodAggregationGetPeriod(report, 'FY2025Q1'), null);
    assert.deepEqual(cashflows.periodAggregationGetAmount(report, 'FY2025Q2', 'USD'), amount);
  } finally {
    fiscal.free();
  }
});

test('period lookups distinguish missing cash from invalid periods', () => {
  const plan = core.buildPeriods('2025Q1..Q3');
  const amount = { amount: '100.25', currency: 'USD' };
  const totals = cashflows.aggregateByPeriod([{ date: '2025-02-01', amount }], plan);
  assert.deepEqual(totals.plan, plan);
  const first = cashflows.periodAggregationGetPeriod(totals, '2025Q1');
  assert.deepEqual(first, { USD: amount });
  first.USD = { amount: '1', currency: 'USD' };
  assert.equal(cashflows.periodAggregationGetAmount(totals, '2025Q1', 'USD').amount, '100.25');
  assert.equal(cashflows.periodAggregationGetPeriod(totals, '2025Q2'), null);
  assert.equal(cashflows.periodAggregationGetAmount(totals, '2025Q2', 'USD'), null);
  assert.equal(cashflows.periodAggregationGetAmount(totals, '2025Q1', 'EUR'), null);
  assert.equal(cashflows.periodAggregationGetPeriod(totals, '2025Q3'), null);
  for (const malformed of ['nope', '', '2025Q4']) {
    assert.throws(() => cashflows.periodAggregationGetPeriod(totals, malformed));
    assert.throws(() => cashflows.periodAggregationGetAmount(totals, malformed, 'USD'));
  }
  const bad = { plan, totals: [{ period: '2025Q1', currency: 'EUR', amount }] };
  assert.throws(() => cashflows.periodAggregationGetPeriod(bad, '2025Q1'));
  assert.throws(() => cashflows.periodAggregationGetAmount(bad, '2025Q1', 'USD'));
});

test('CashFlowBuilder setters update the builder in place and chain', () => {
  const builder = cashflows.CashFlowSchedule.builder();
  const money = { amount: '1000000', currency: 'USD' };
  assert.equal(
    builder
      .principal(money, '2025-01-15', '2025-01-15', '2027-01-15')
      .principalExchange('initial_and_final')
      .amortization('none'),
    builder
  );
  assert.throws(() =>
    builder.principal('bad', '2025-01-15', '2025-01-15', '2027-01-15').amortization('none')
  );
  assert.equal(builder.principalExchange('none'), builder);
});

test('notionals require an opening date and explicit amortization', () => {
  const initial = { amount: '100', currency: 'USD' };
  const openingDate = '2025-01-15';
  assert.equal(cashflows.notionalNew(initial, openingDate, 'none').opening_date, openingDate);
  assert.throws(() => cashflows.notionalNew(initial, openingDate));
  assert.throws(() => cashflows.notionalNew(initial, 'bad', 'none'));
});

test('AccrualIndex excludes PIK and recoveryRate rejects zero seasoning', () => {
  const pikSpec = {
    notional: {
      initial: { amount: '1000000', currency: 'EUR' },
      amort: 'none',
      opening_date: '2025-01-15',
    },
    principal_exchange: 'initial_and_final',
    issue_date: '2025-01-15',
    maturity: '2026-01-15',
    coupon_program: [
      {
        kind: 'fixed',
        spec: {
          coupon_type: 'pik',
          rate: '0.05',
          schedule: {
            frequency: { count: 6, unit: 'months' },
            day_count: '30_360',
            business_day_convention: 'modified_following',
            calendar_id: 'weekends_only',
            stub: 'short_front',
            grid: 'natural',
            adjust_accrual_dates: false,
          },
        },
      },
    ],
  };
  const schedule = cashflows.buildCashflowSchedule(pikSpec);
  const defaultIndex = cashflows.AccrualIndex.build(schedule, 'EUR', []);
  try {
    assert.equal(defaultIndex.getCurrency(), 'EUR');
    assert.deepEqual(defaultIndex.getAccrued('2025-04-15'), { amount: '0', currency: 'EUR' });
    assert.deepEqual(cashflows.accruedInterest(schedule, '2025-04-15', 'USD', []), {
      amount: '0',
      currency: 'USD',
    });
  } finally {
    defaultIndex.free();
    schedule.free();
  }

  assert.throws(
    () => cashflows.recoveryModelSpecGetRate({ curve: 'constant', rate: 0.4, lag_months: 6 }, 0),
    (error) => error.kind === 'validation'
  );
});

test('buildCashflowSchedule and buildCashflowScheduleJson accept asOf cutoff override', () => {
  const marketJson = readFileSync(join(__dirname, 'parity', 'parity_market.json'), 'utf8');
  const floatingSpec = {
    notional: {
      initial: { amount: '1000000', currency: 'USD' },
      amort: 'none',
      opening_date: '2025-01-15',
    },
    principal_exchange: 'initial_and_final',
    issue_date: '2025-01-15',
    maturity: '2026-01-15',
    coupon_program: [
      {
        kind: 'floating',
        spec: {
          rate_spec: {
            index_id: 'USD-SOFR-3M',
            forward_curve_id: 'USD-SOFR-3M',
            spread_bp: '150',
            gearing: '1',
            gearing_includes_spread: true,
            compounding: 'simple',
            reset_lag_days: 0,
          },
          coupon_type: 'cash',
          schedule: {
            frequency: { count: 3, unit: 'months' },
            day_count: 'act_360',
            business_day_convention: 'following',
            calendar_id: 'weekends_only',
            stub: 'none',
            grid: 'natural',
            adjust_accrual_dates: false,
            payment_lag_days: 0,
          },
        },
      },
    ],
  };

  const market = core.MarketContext.fromJson(marketJson);
  try {
    assert.throws(
      () => cashflows.buildCashflowSchedule(floatingSpec, market, '2025-02-01'),
      /fixing|FIXING/
    );
    assert.throws(
      () => buildScheduleJson(JSON.stringify(floatingSpec), market.toJson(), '2025-02-01'),
      /fixing|FIXING/
    );

    market.insertSeries(
      new core.ScalarTimeSeries('FIXING:USD-SOFR-3M', [['2025-01-15', 0.06]], 'step', 'error')
    );
    const schedule = cashflows.buildCashflowSchedule(floatingSpec, market, '2025-02-01');
    try {
      const viaJson = JSON.parse(
        buildScheduleJson(JSON.stringify(floatingSpec), market.toJson(), '2025-02-01')
      );
      assert.deepEqual(JSON.parse(schedule.toJson()), viaJson);
      const firstCoupon = schedule.getFlows().find((flow) => flow.kind === 'floating');
      assert.ok(firstCoupon);
      assert.ok(Math.abs(firstCoupon.rate - 0.075) < 1e-12);
    } finally {
      schedule.free();
    }
  } finally {
    market.free();
  }
});

test('nominal ICMA dates are validated on slices and their parent periods', () => {
  const dates = ['2025-01-15', '2025-07-15', '2026-01-15'];
  const parent = {
    start: dates[0],
    end: '2025-10-15',
    day_count: 'act_act_isma',
    context: { frequency: { count: 6, unit: 'months' }, end_is_termination_date: true },
    nominal_dates: dates,
  };
  const slice = { ...parent, start: '2025-03-15' };
  const quoted = core.cashFlowAccrualWithCouponPeriod(slice, parent);
  assert.deepEqual(quoted.nominal_dates, dates);
  assert.deepEqual(quoted.coupon_period.nominal_dates, dates);
  for (const nominal_dates of [null, [], dates.slice(0, 2), [dates[0], dates[2], dates[1]]]) {
    assert.throws(() => core.cashFlowAccrualWithCouponPeriod({ ...slice, nominal_dates }, parent));
    assert.throws(() => core.cashFlowAccrualWithCouponPeriod(slice, { ...parent, nominal_dates }));
  }
});
