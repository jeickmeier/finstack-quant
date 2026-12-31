/**
 * Typed cashflows surface: every entry point bound for Python parity, with
 * cross-host fixtures.
 *
 * Each case below computes one JSON value from fixed inputs. The values are
 * pinned in `parity/cashflows_parity.json`, and
 * `finstack-quant-py/tests/test_cashflows_wasm_parity.py` asserts the Python
 * twins against the same file, so both hosts are held to one set of numbers.
 * This read-only file checks the wire format. `goldens/wasm/cashflows.test.mjs`
 * checks the contractual amounts against independent references.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { createWireCodec } from '../../codec/codec.mjs';
import init, { cashflows, core } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const SOFR_RATE = {
  index_id: 'USD-SOFR',
  forward_curve_id: 'USD-SOFR',
  spread_bp: '0',
  gearing: '1',
  gearing_includes_spread: true,
  overnight_index_constraints: 'daily',
  reset_lag_days: 0,
  fixing_calendar_id: 'sofr',
  compounding: { compounded_in_arrears: { lookback_days: 0 } },
  overnight_basis: 'act_360',
};
const BOND_SCHEDULE = {
  frequency: { count: 6, unit: 'months' },
  day_count: '30_360',
  business_day_convention: 'following',
  calendar_id: 'usny',
  stub: 'short_front',
  grid: 'natural',
  adjust_accrual_dates: false,
};
const PARITY = new URL('./parity/cashflows_parity.json', import.meta.url);
const MARKET_JSON = readFileSync(new URL('./parity/parity_market.json', import.meta.url), 'utf8');

const usd = (amount) => ({ amount, currency: 'USD' });
const fixedSpec = {
  coupon_type: 'cash',
  rate: '0.06',
  schedule: {
    frequency: { count: 6, unit: 'months' },
    day_count: '30_360',
    business_day_convention: 'following',
    calendar_id: 'weekends_only',
    stub: 'none',
    grid: 'natural',
    payment_lag_days: 0,
    adjust_accrual_dates: false,
  },
};
const floatingSpec = {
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
    payment_lag_days: 0,
    adjust_accrual_dates: false,
  },
};
const ISSUE = '2025-01-15';
const CURVE_DATE = '2025-01-01';
const MATURITY = '2027-01-15';
const periods = core.buildPeriods('2025Q1..2027Q1');

const bond = () =>
  cashflows.CashFlowSchedule.builder()
    .principal(usd('1000000'), ISSUE, ISSUE, MATURITY)
    .principalExchange('initial_and_final')
    .amortization('none')
    .fixedCf(fixedSpec)
    .build();

/** Run `body` with handles that are freed afterwards. */
function withHandles(make, body) {
  const handles = make();
  try {
    return body(...handles);
  } finally {
    for (const handle of handles) handle.free();
  }
}

const withBond = (body) => withHandles(() => [bond()], body);
const withMarket = (body) => withHandles(() => [core.MarketContext.fromJson(MARKET_JSON)], body);
const json = (handle) => {
  try {
    return JSON.parse(handle.toJson());
  } finally {
    handle.free();
  }
};

const cases = {
  // --- CashFlowBuilder / CashFlowSchedule -------------------------------------
  'builder.fixed_bond': () => json(bond()),
  'builder.treasury_first_coupon': () => {
    const schedule = json(
      cashflows.CashFlowSchedule.builder()
        .principal(usd('100000000'), '2025-02-28', '2025-02-28', '2027-02-28')
        .principalExchange('initial_and_final')
        .amortization('none')
        .fixedCf({
          ...fixedSpec,
          rate: '0.04125',
          schedule: {
            ...fixedSpec.schedule,
            day_count: 'act_act_isma',
            calendar_id: 'usny',
            grid: 'end_of_month',
          },
        })
        .build()
    );
    const coupon = schedule.flows.find((flow) => flow.kind === 'fixed');
    return { accrual_end: coupon.accrual.end, payment: coupon.date, amount: coupon.amount };
  },
  'builder.amortizing_with_fee_and_event': () =>
    json(
      cashflows.CashFlowSchedule.builder()
        .principal(usd('1000000'), ISSUE, ISSUE, MATURITY)
        .principalExchange('initial_and_final')
        .amortization({ linear_to: { final_notional: usd('400000') } })
        .fixedCf(fixedSpec)
        .fee({ fixed: { date: '2025-07-15', amount: usd('2500') } })
        .addPrincipalEvent({
          date: '2025-10-15',
          payment_date: '2025-10-17',
          delta: usd('-100000'),
          cash: usd('100000'),
          kind: 'amortization',
        })
        .build()
    ),
  'builder.prepayment_events': () =>
    withHandles(
      () => [cashflows.CashFlowSchedule.builder()],
      (builder) => {
        const schedule = json(
          builder
            .principal(usd('1000000'), ISSUE, ISSUE, MATURITY)
            .principalExchange('initial_and_final')
            .amortization({ custom_principal: { items: [['2025-07-15', usd('250000')]] } })
            .addPrincipalEvent({
              date: '2025-04-15',
              payment_date: '2025-04-17',
              kind: 'pre_payment',
              delta: usd('-100000'),
              cash: usd('100000'),
              application_order: 'forward_order',
            })
            .addPrincipalEvent({
              date: '2025-10-15',
              payment_date: '2025-10-17',
              kind: 'pre_payment',
              delta: usd('-750000'),
              cash: usd('750000'),
            })
            .build()
        );
        return schedule.flows.map((f) => [
          f.kind,
          f.principal_date,
          f.date,
          f.principal_delta.amount,
          f.amount.amount,
        ]);
      }
    ),
  'builder.step_up': () =>
    json(
      cashflows.CashFlowSchedule.builder()
        .principal(usd('1000000'), ISSUE, ISSUE, MATURITY)
        .principalExchange('initial_and_final')
        .amortization('none')
        .stepUpCf({
          coupon_type: fixedSpec.coupon_type,
          schedule: fixedSpec.schedule,
          initial_rate: '0.05',
          step_schedule: [['2026-01-15', '0.07']],
        })
        .build()
    ),
  'builder.windows_and_pik_program': () =>
    json(
      cashflows.CashFlowSchedule.builder()
        .principal(usd('1000000'), ISSUE, ISSUE, MATURITY)
        .principalExchange('initial_and_final')
        .amortization('none')
        .addFixedWindow(ISSUE, '2026-01-15', { ...fixedSpec, rate: '0.04' })
        .addFixedWindow('2026-01-15', MATURITY, { ...fixedSpec, rate: '0.08' })
        .paymentSplitsUntil([
          ['2026-01-15', 'pik'],
          [MATURITY, { split: { cash_fraction: '0.5' } }],
        ])
        .build()
    ),
  'builder.payment_window': () =>
    json(
      cashflows.CashFlowSchedule.builder()
        .principal(usd('1000000'), ISSUE, ISSUE, MATURITY)
        .principalExchange('initial_and_final')
        .amortization('none')
        .fixedCf(fixedSpec)
        .addPaymentWindow(ISSUE, '2026-01-15', 'pik')
        .build()
    ),
  'builder.floating_with_market': () =>
    withMarket((market) =>
      json(
        cashflows.CashFlowSchedule.builder()
          .principal(usd('1000000'), ISSUE, ISSUE, MATURITY)
          .principalExchange('initial_and_final')
          .amortization('none')
          .floatingCf(floatingSpec)
          .build(market, CURVE_DATE)
      )
    ),
  'builder.fixed_to_float': () =>
    withMarket((market) =>
      json(
        cashflows.CashFlowSchedule.builder()
          .principal(usd('1000000'), ISSUE, ISSUE, MATURITY)
          .principalExchange('initial_and_final')
          .amortization('none')
          .fixedToFloat(
            '2026-01-15',
            {
              ...fixedSpec,
              schedule: { ...fixedSpec.schedule, frequency: { count: 3, unit: 'months' } },
            },
            floatingSpec
          )
          .build(market, CURVE_DATE)
      )
    ),
  'builder.float_margin_steps_and_floating_window': () =>
    withMarket((market) => [
      json(
        cashflows.CashFlowSchedule.builder()
          .principal(usd('1000000'), ISSUE, ISSUE, MATURITY)
          .principalExchange('initial_and_final')
          .amortization('none')
          .floatMarginSteps([['2026-01-15', '250']], floatingSpec)
          .build(market, CURVE_DATE)
      ),
      json(
        cashflows.CashFlowSchedule.builder()
          .principal(usd('1000000'), ISSUE, ISSUE, MATURITY)
          .principalExchange('initial_and_final')
          .amortization('none')
          .addFloatingWindow(ISSUE, MATURITY, floatingSpec)
          .build(market, CURVE_DATE)
      ),
    ]),
  'schedule.accessors': () =>
    withBond((schedule) => ({
      flows: schedule.getFlows(),
      coupons: schedule.coupons(),
      dates: schedule.dates(),
      opening: schedule.getOpening(),
      meta: schedule.getMeta(),
    })),
  'schedule.outstanding_by_date': () => withBond((schedule) => schedule.outstandingByDate()),
  'schedule.calendar_year_ladder': () => withBond((schedule) => schedule.calendarYearLadder()),
  'schedule.from_parts_and_from_flows': () =>
    withBond((schedule) => {
      const flows = schedule.getFlows();
      return [
        json(
          cashflows.CashFlowSchedule.fromFlows(flows, schedule.getOpening(), schedule.getMeta())
        ),
        json(
          cashflows.CashFlowSchedule.fromFlows(flows.slice(1, 3), null, {
            representation: 'contractual',
          })
        ),
      ];
    }),
  build_cashflow_schedule: () =>
    withMarket((market) => {
      const spec = {
        notional: { initial: usd('1000000'), amort: 'none', opening_date: ISSUE },
        principal_exchange: 'initial_and_final',
        issue_date: ISSUE,
        maturity: MATURITY,
        coupon_program: [{ kind: 'floating', spec: floatingSpec }],
      };
      return json(cashflows.buildCashflowSchedule(spec, market, CURVE_DATE));
    }),
  get_settlements: () => withBond((schedule) => schedule.getSettlements(ISSUE, true)),
  merge_cashflow_schedules: () =>
    withBond((schedule) =>
      withHandles(
        () => [
          cashflows.CashFlowSchedule.fromFlows(schedule.getFlows(), null, {
            representation: 'contractual',
          }),
          cashflows.CashFlowSchedule.fromFlows(
            [{ date: '2025-06-30', amount: usd('1500'), kind: 'fee', accrual_factor: 0.0 }],
            null,
            { representation: 'contractual' }
          ),
        ],
        (first, second) => json(cashflows.mergeCashflowSchedules([first, second.toJson()]))
      )
    ),
  // --- accrual -----------------------------------------------------------------
  accrual: () =>
    withBond((schedule) =>
      withHandles(
        () => [
          cashflows.AccrualIndex.build(schedule, 'USD', []),
          cashflows.AccrualIndex.build(schedule, 'USD', ['2025-07-08', null, null, null]),
        ],
        (linear, withExCoupon) => ({
          amount: cashflows.accruedInterest(schedule, '2025-04-15', 'USD', []),
          index_currency: linear.getCurrency(),
          index: ['2025-01-15', '2025-04-15', '2025-07-10', '2026-12-31'].map((date) =>
            linear.getAccrued(date)
          ),
          index_ex_coupon: ['2025-04-15', '2025-07-10'].map((date) =>
            withExCoupon.getAccrued(date)
          ),
        })
      )
    ),
  // --- aggregation -------------------------------------------------------------
  aggregation: () => {
    const flows = [
      { date: '2025-03-15', amount: usd('100.25') },
      { date: '2025-09-15', amount: usd('50') },
      { date: '2026-02-01', amount: { amount: '75', currency: 'EUR' } },
      { date: '2026-02-02', amount: usd('0.1') },
    ];
    const aggregation = cashflows.aggregateByPeriod(flows, periods);
    return {
      by_period: aggregation,
      get_amount: [
        cashflows.periodAggregationGetAmount(aggregation, '2026Q1', 'EUR'),
        cashflows.periodAggregationGetAmount(aggregation, '2025Q1', 'EUR'),
      ],
      checked: cashflows.cashTotal(flows.slice(0, 2), 'USD'),
      ladder: cashflows.calendarYearLadder([
        { date: '2025-03-15', amount: usd('100.25'), kind: 'fixed', accrual_factor: 0 },
        {
          date: '2025-09-15',
          amount: usd('50'),
          kind: 'amortization',
          accrual_factor: 0,
          principal_delta: usd('-50'),
          principal_date: '2025-09-15',
        },
        {
          date: '2026-02-01',
          amount: { amount: '75', currency: 'EUR' },
          kind: 'fee',
          accrual_factor: 0,
        },
      ]),
    };
  },
  // --- primitives --------------------------------------------------------------
  primitives: () => {
    const flow = {
      date: '2025-07-15',
      reset_date: null,
      amount: usd('30000'),
      kind: 'fixed',
      accrual_factor: 0.5,
      rate: 0.06,
    };
    const accrual = {
      start: '2025-01-15',
      end: '2025-07-15',
      day_count: '30_360',
      context: {
        calendar_id: null,
        frequency: null,
        bus_basis: null,
        coupon_period: null,
        end_is_termination_date: false,
      },
    };
    return {
      parse: ['fixed', 'pre_payment', 'collateral_substitution_out'].map((name) =>
        core.cfKindFromName(name)
      ),
      interest_like: ['fixed', 'floating', 'fee', 'notional'].map((kind) =>
        core.cfKindIsCoupon(kind)
      ),
      principal_like: ['fixed', 'pik', 'amortization', 'recovery'].map((kind) =>
        core.cfKindIsPrincipalLike(kind)
      ),
      cash_settlement: ['fixed', 'pik', 'defaulted_notional', 'notional'].map((kind) =>
        core.cfKindIsCashSettlement(kind)
      ),
      balance_date: [
        core.cashFlowGetBalanceDate(flow),
        // Only a principal row carries a balance date (record CORE-CONVENTIONS-015 #6).
        core.cashFlowGetBalanceDate({
          ...flow,
          kind: 'amortization',
          principal_delta: usd('-1000'),
          principal_date: '2025-07-11',
        }),
      ],
      with_accrual: core.cashFlowWithAccrual(flow, accrual),
      with_principal: core.cashFlowWithPrincipal(
        {
          ...flow,
          kind: 'amortization',
          principal_delta: usd('-30000'),
          principal_date: '2025-07-15',
        },
        usd('-1000'),
        '2025-07-11'
      ),
    };
  },
  // --- specs ---------------------------------------------------------------------
  // The WASM API accepts plain wire objects for these enum variants.
  // Use the production Notional constructor to read back each amortization.
  'specs.amortization': () =>
    [
      { linear_to: { final_notional: usd('250000') } },
      {
        step_remaining: {
          schedule: [
            ['2026-01-15', usd('750000')],
            ['2027-01-15', usd('0')],
          ],
        },
      },
      cashflows.amortizationSpecPercentOfOriginalPerPeriod('0.05'),
      cashflows.amortizationSpecPercentOfRemainingPerPeriod('0.1'),
      { linear_between: { start: '2025-07-15', end: '2027-01-15' } },
      { custom_principal: { items: [['2026-01-15', usd('250000')]] } },
    ].map((amort) => cashflows.notionalNew(usd('1000000'), ISSUE, amort).amort),
  'specs.coupon_fee_floating': () => {
    // These wire-only coupon and fee variants have no constructor handles.
    // Decode the complete documents against the published bundled schemas.
    const fixed = createWireCodec(cashflows.schema.get('coupon_specs.schema.json', 'bundled'));
    const floating = createWireCodec(
      cashflows.schema.get('floating_coupon_spec.schema.json', 'bundled')
    );
    const fees = createWireCodec(cashflows.schema.get('fee_specs.schema.json', 'bundled'));
    const split = fixed.validator.parse({
      ...fixedSpec,
      coupon_type: { split: { cash_fraction: '0.6' } },
    }).coupon_type;
    const fixedFee = fees.validator.parse({ fixed: { date: '2025-03-01', amount: usd('25000') } });
    const periodicFee = fees.validator.parse({
      periodic_bp: {
        base: { undrawn: { commitment: usd('5000000') } },
        bp: '37.5',
        frequency: { count: 3, unit: 'months' },
        day_count: 'act_360',
        business_day_convention: 'modified_following',
        calendar_id: 'usny',
        stub: 'short_front',
        accrual_basis: 'opening',
      },
    });
    const term = floating.validator.parse({
      ...floatingSpec,
      rate_spec: { ...floatingSpec.rate_spec, index_day_count: 'act_360' },
    }).rate_spec;
    const conventions = [
      { compounded_in_arrears: { lookback_days: 5 } },
      { compounded_with_observation_shift: { shift_days: 2 } },
      { compounded_with_rate_cutoff: { cutoff_days: 3 } },
    ].map(
      (compounding) =>
        floating.validator.parse({
          ...floatingSpec,
          rate_spec: {
            ...SOFR_RATE,
            compounding,
          },
        }).rate_spec
    );
    return [
      split,
      periodicFee.periodic_bp.base,
      fixedFee,
      periodicFee,
      term.index_day_count,
      ...conventions.map((rate) => rate.compounding),
    ];
  },
  'specs.notional': () => [
    cashflows.notionalNew(usd('1000000.005'), ISSUE, 'none'),
    cashflows.notionalNew({ amount: '5', currency: 'JPY' }, ISSUE, 'none').initial.currency,
  ],
  'specs.default_model': () => {
    const models = [
      cashflows.defaultModelSpecConstantCdr(0.03),
      cashflows.defaultModelSpecSdaAge(1.5),
      cashflows.defaultModelSpecConstantCdr(0.02),
      cashflows.defaultModelSpecVector(new Float64Array([0.01, 0.02, 0.04])),
      cashflows.defaultModelSpecCumulativeLoss([0.5, 1.5, 2.0], 0.4),
      cashflows.defaultModelSpecTiming(0.1, [15, 30, 30, 15, 10]),
    ];
    return {
      models,
      mdr: models.map((model, i) =>
        [1, 12, 31, 90].map((month) =>
          cashflows.defaultModelSpecMdr(model, month, [null, null, null, null, 1, 1][i])
        )
      ),
    };
  },
  'specs.prepayment_model': () => {
    const models = [
      cashflows.prepaymentModelSpecConstantCpr(0.06),
      cashflows.prepaymentModelSpecPsa(1.5),
      cashflows.prepaymentModelSpecPsa(1.0),
      cashflows.prepaymentModelSpecLockout(60, 0.1),
      cashflows.prepaymentModelSpecAbs(0.015),
      cashflows.prepaymentModelSpecVector([0.02, 0.05, 0.08]),
    ];
    return {
      models,
      smm: models.map((model) =>
        [1, 12, 31, 90].map((month) => cashflows.prepaymentModelSpecSmm(model, month))
      ),
    };
  },
  'specs.recovery_model': () => {
    const flat = cashflows.recoveryModelSpecConstant(0.4, 6);
    const vector = cashflows.recoveryModelSpecVector([0.7, 0.6, 0.55], 6);
    return {
      vector,
      recovery_rate: [flat, vector].map((model) =>
        [1, 2, 3, 12].map((month) => cashflows.recoveryModelSpecGetRate(model, month))
      ),
    };
  },
  // --- fixings -----------------------------------------------------------------
  materialize_fixings: () =>
    withMarket((market) => {
      market.insertSeries(new core.ScalarTimeSeries('FIXING:USD-SOFR', [], 'step', 'error'));
      const row = {
        index_id: 'USD-SOFR',
        date: '2025-01-03',
        value: 0.03,
        as_of: '2025-01-02',
        source: 'USD-OIS',
      };
      return json(cashflows.materializeFixings(market, [['USD-SOFR', '2025-01-03']], [row])).series;
    }),
};

const parity = JSON.parse(readFileSync(PARITY, 'utf8'));

for (const [name, compute] of Object.entries(cases)) {
  test(`cashflows parity: ${name}`, () => {
    // Round-trip through JSON so `undefined` and key order compare as on the wire.
    const actual = JSON.parse(JSON.stringify(compute()));
    assert.deepEqual(actual, parity[name]);
  });
}

test('prepayment benchmarks retain small positive survival at exact boundaries', () => {
  // CASHFLOWS-010 exact binary64 survival and loan-count references.
  const psa = cashflows.prepaymentModelSpecPsa(45.45454545454545);
  assert.ok(Math.abs(cashflows.prepaymentModelSpecSmm(psa, 11) - 0.9582037309389736) <= 2e-15);
  assert.equal(cashflows.absToSmm(2.3283064370807974e-10, 4294967295), 0.9999999997671694);
  assert.throws(() => cashflows.prepaymentModelSpecSmm(psa, 0), kind('validation', /month/));
  const tiny = cashflows.prepaymentModelSpecConstantCpr(Number.MIN_VALUE);
  assert.throws(() => cashflows.prepaymentModelSpecSmm(tiny, 1), kind('computation', /mortality/));
});

test('balances, fixings and aggregation totals of the fixed bond', () => {
  assert.deepEqual(cases['schedule.outstanding_by_date'](), [
    { date: ISSUE, amount: usd('1000000') },
    { date: MATURITY, amount: usd('0') },
  ]);
  assert.deepEqual(cases['builder.treasury_first_coupon'](), {
    accrual_end: '2025-08-31',
    payment: '2025-09-02',
    amount: usd('2062500'),
  });
  assert.deepEqual(cases.materialize_fixings()[0].observations, []);
  assert.deepEqual(cases.materialize_fixings()[0].model_fixings, [
    {
      index_id: 'USD-SOFR',
      date: '2025-01-03',
      value: 0.03,
      as_of: '2025-01-02',
      source: 'USD-OIS',
    },
  ]);
  const aggregation = cases.aggregation();
  assert.deepEqual(aggregation.checked, usd('150.25'));
  assert.deepEqual(aggregation.get_amount, [{ amount: '75', currency: 'EUR' }, null]);
  assert.deepEqual(aggregation.ladder, [
    { year: 2025, principal_cash: usd('50'), other_cash: usd('100.25') },
    {
      year: 2026,
      principal_cash: { amount: '0', currency: 'EUR' },
      other_cash: { amount: '75', currency: 'EUR' },
    },
  ]);
});

test('accrual index uses contractual 30/360 day counts and seven-day ex-coupon period', () => {
  // The full USD 30,000 coupon spans 180 days. Independent fractions
  // at 0, 90, 175 and 166 days, the latter under the US bond convention.
  const result = cases.accrual();
  assert.deepEqual(result.amount, usd('15000'));
  for (const [rows, amounts] of [
    [result.index, [0, 15000, 29166.666666666668, 27666.666666666668]],
    [result.index_ex_coupon, [15000, -833.3333333333334]],
  ]) {
    assert.equal(rows.length, amounts.length);
    for (const [index, expected] of amounts.entries()) {
      assert.equal(rows[index].currency, 'USD');
      assert.ok(Math.abs(Number(rows[index].amount) - expected) < 1e-8);
    }
  }
});

test('payment steps reject duplicates atomically and retain the base split', () => {
  const program = cashflows.CashFlowSchedule.builder()
    .principal(usd('1000000'), ISSUE, ISSUE, MATURITY)
    .principalExchange('initial_and_final')
    .amortization('none')
    .fixedCf({ ...fixedSpec, coupon_type: 'pik' });
  try {
    const cut = '2026-01-15';
    assert.throws(
      () =>
        program.paymentSplitsUntil([
          [cut, 'cash'],
          [cut, 'pik'],
        ]),
      kind('validation', /dates must be strictly increasing/)
    );
    const rows = json(program.paymentSplitsUntil([[cut, 'cash']]).build()).flows;
    assert.deepEqual(
      rows.map((flow) => flow.kind),
      ['notional', 'fixed', 'fixed', 'pik', 'pik', 'notional']
    );
  } finally {
    program.free();
  }
});

test('projected coupons match independent USD-SOFR-3M amounts through both builders', () => {
  // 60-digit Decimal log-linear projection on the supplied curve. QuantLib
  // US SOFR T+2 Modified Following, 150 bp margin, ACT/360. USD 1e-8 allows
  // for binary64 factor division on a USD 1m balance.
  const amounts = [
    13805.548490204457, 14278.372467708612, 14761.70191361098, 15098.015513947976,
    15041.66430628133, 15363.577897162784, 15700.002234519969, 15862.674976005615,
  ];
  // January 2026 switches either a 6% quarterly 30/360 coupon to SOFR
  // or the floating margin from 150 bp to 250 bp.
  const [stepped, window] = cases['builder.float_margin_steps_and_floating_window']();
  for (const [schedule, expected] of [
    [cases['builder.floating_with_market'](), amounts],
    [cases.build_cashflow_schedule(), amounts],
    [window, amounts],
    [
      stepped,
      [
        13805.548490204457, 14278.372467708612, 14761.70191361098, 15098.015513947976,
        17541.664306281327, 17891.35567494056, 18255.557790075523, 18418.23053156117,
      ],
    ],
    [
      cases['builder.fixed_to_float'](),
      [
        15000, 15000, 15000, 15000, 15041.66430628133, 15363.577897162784, 15700.002234519969,
        15862.674976005615,
      ],
    ],
  ]) {
    const coupons = schedule.flows.filter(
      (flow) => flow.kind === 'floating' || flow.kind === 'fixed'
    );
    assert.equal(coupons.length, expected.length);
    for (const [i, amount] of expected.entries()) {
      assert.ok(Math.abs(Number(coupons[i].amount.amount) - amount) < 1e-8);
    }
  }
});

test('cashflows parity: file is complete', () => {
  assert.deepEqual(Object.keys(parity).sort(), Object.keys(cases).sort());
});

const kind = (expected, pattern) => (error) => {
  assert.ok(error instanceof Error, `expected an Error, got ${typeof error}: ${error}`);
  assert.equal(error.kind, expected, `kind of: ${error.message}`);
  assert.match(error.message, pattern);
  return true;
};

test('split coupons take one exact cash share', () => {
  assert.deepEqual(cashflows.couponTypeSplit('0.6'), {
    split: { cash_fraction: '0.6' },
  });
  for (const cash of ['1.25', '-0.5', '1.0000000000000000000000000001']) {
    assert.throws(() => cashflows.couponTypeSplit(cash), { kind: 'validation' });
  }
  assert.throws(() => cashflows.couponTypeSplit(0.5), kind('invalid_type', /cashFraction/));
});

test('per-period amortization uses exact fractions on both input paths', () => {
  const fraction = '0.1234567890123456789012345678';
  for (const [variant, construct] of [
    ['percent_of_original_per_period', cashflows.amortizationSpecPercentOfOriginalPerPeriod],
    ['percent_of_remaining_per_period', cashflows.amortizationSpecPercentOfRemainingPerPeriod],
  ]) {
    for (const value of ['0', fraction, '1']) {
      assert.deepEqual(construct(value), { [variant]: { fraction: value } });
    }
    for (const invalid of [0.05, '5%', '-1e-28', '1e-29', '1.0000000000000000000000000001']) {
      assert.throws(() => construct(invalid));
      assert.throws(() =>
        cashflows.CashFlowSchedule.builder().amortization({ [variant]: { fraction: invalid } })
      );
    }
    for (const payload of [{ pct: 0.05 }, { fraction, pct: 0.05 }]) {
      assert.throws(() =>
        cashflows.CashFlowSchedule.builder().amortization({ [variant]: payload })
      );
    }
  }
});

test('standalone validation and funded balloons use exact principal', () => {
  assert.throws(
    () => cashflows.notionalNew(usd('-1'), ISSUE, 'none'),
    kind('validation', /non-negative/)
  );
  assert.throws(
    () =>
      cashflows.notionalNew(usd('9007199254740992'), ISSUE, {
        linear_to: { final_notional: usd('9007199254740993') },
      }),
    kind('validation', /cannot exceed/)
  );

  const funded = (target) =>
    withHandles(
      () => [cashflows.CashFlowSchedule.builder()],
      (builder) =>
        json(
          builder
            .principal(usd('100'), ISSUE, ISSUE, '2025-07-15')
            .principalExchange('initial_and_final')
            .addPrincipalEvent({
              date: '2025-03-15',
              payment_date: '2025-03-17',
              delta: usd('1'),
              cash: usd('-1'),
              kind: 'notional',
            })
            .fixedCf(fixedSpec)
            .amortization({ weighted_schedule: { weights: [1], final_notional: usd(target) } })
            .build()
        )
    );
  const schedule = funded('101');
  assert.deepEqual(json(cashflows.CashFlowSchedule.fromJson(JSON.stringify(schedule))), schedule);
  assert.throws(() => funded('200'), kind('validation', /final_notional/));
});

test('revolving settlement is literal and overdrafts fail', () => {
  const event = {
    date: '2025-06-15',
    payment_date: '2025-06-17',
    kind: 'revolving_repayment',
    delta: usd('-100'),
    cash: usd('102'),
  };
  const schedule = (overrides) =>
    withHandles(
      () => [cashflows.CashFlowSchedule.builder()],
      (builder) =>
        json(
          builder
            .principal(usd('100'), ISSUE, ISSUE, MATURITY)
            .principalExchange('initial_and_final')
            .amortization('none')
            .addPrincipalEvent({ ...event, ...overrides })
            .build()
        )
    );
  for (const [override, expected] of [
    [{}, '102'],
    [{ cash: usd('90') }, '90'],
    [{ cash: usd('-150') }, '-150'],
  ]) {
    const row = schedule(override).flows.find((f) => f.kind === event.kind);
    assert.equal(row.principal_date, event.date);
    assert.equal(row.date, event.payment_date);
    assert.deepEqual(row.principal_delta, usd('-100'));
    assert.deepEqual(row.amount, usd(expected));
  }
  assert.throws(
    () => schedule({ settlement_cash: usd('-150') }),
    kind('validation', /unknown field/)
  );
  assert.throws(() => schedule({ delta: usd('-150') }), kind('validation', /negative/));
  assert.deepEqual(
    schedule({ kind: 'pre_payment', delta: usd('50') }).flows.at(-1).amount,
    usd('150')
  );
});

test('same-day movements close together and preserve each settlement', () => {
  const repayment = {
    date: '2025-06-15',
    payment_date: '2025-06-18',
    kind: 'revolving_repayment',
    delta: usd('-75'),
    cash: usd('77'),
  };
  const draw = {
    date: '2025-06-15',
    payment_date: '2025-06-16',
    kind: 'revolving_draw',
    delta: usd('50'),
    cash: usd('-49'),
  };
  for (const [first, second] of [
    [repayment, draw],
    [draw, repayment],
  ]) {
    withHandles(
      () => [cashflows.CashFlowSchedule.builder()],
      (builder) => {
        builder
          .principal(usd('50'), ISSUE, ISSUE, MATURITY)
          .principalExchange('initial_and_final')
          .amortization('none');
        const invalid = { ...first };
        delete invalid.cash;
        assert.throws(
          () => builder.addPrincipalEvent(invalid),
          kind('validation', /missing field .*cash/)
        );
        const rows = json(builder.addPrincipalEvent(first).addPrincipalEvent(second).build()).flows;
        assert.deepEqual(
          rows.map((f) => [f.kind, f.amount.amount, f.principal_delta.amount]),
          [
            ['notional', '-50', '0'],
            ['revolving_draw', '-49', '50'],
            ['revolving_repayment', '77', '-75'],
            ['notional', '25', '-25'],
          ]
        );
      }
    );
  }
});

test('typed and spec schedule builders agree', () => {
  const spec = {
    notional: { initial: usd('1000000'), amort: 'none', opening_date: ISSUE },
    principal_exchange: 'initial_and_final',
    issue_date: ISSUE,
    maturity: MATURITY,
    coupon_program: [{ kind: 'fixed', spec: fixedSpec }],
  };
  const built = json(cashflows.buildCashflowSchedule(spec));
  assert.deepEqual(json(cashflows.buildCashflowSchedule(JSON.stringify(spec), null)), built);
  assert.deepEqual(json(bond()), built);
  withBond((schedule) => {
    assert.deepEqual(json(cashflows.CashFlowSchedule.fromJson(schedule.toJson())), built);
    assert.deepEqual(json(cashflows.CashFlowSchedule.fromJson(built)), built);
    assert.equal(schedule.getSettlements(ISSUE, true).length, built.flows.length);
    assert.equal(schedule.validate(), undefined);
  });
});

test('builder setters update the receiver in place; build does not consume it', () => {
  const builder = cashflows.CashFlowSchedule.builder();
  assert.equal(
    builder
      .principal(usd('1000'), ISSUE, ISSUE, MATURITY)
      .principalExchange('initial_and_final')
      .amortization('none'),
    builder
  );
  // A rejected argument throws and leaves the builder usable.
  assert.throws(
    () =>
      builder.addPrincipalEvent({
        date: '2025-04-15',
        payment_date: '2025-04-17',
        delta: usd('-100'),
        cash: usd('100'),
      }),
    kind('validation', /missing field `kind`/)
  );
  assert.throws(() => builder.fixedCf({ ...fixedSpec, bogus: 1 }));
  assert.equal(builder.fixedCf(fixedSpec), builder);
  const first = builder.build();
  const second = builder.build();
  assert.equal(first.toJson(), second.toJson());
  for (const handle of [first, second, builder]) handle.free();
});

test('builder and schedule errors are structured and Rust-owned', () => {
  const empty = cashflows.CashFlowSchedule.builder();
  assert.throws(() => empty.build(), kind('not_found', /call principal\(\) first/));
  empty.free();
  assert.throws(
    () =>
      cashflows.CashFlowSchedule.builder().principal(
        usd('1'),
        'not-a-date',
        'not-a-date',
        MATURITY
      ),
    kind('validation', /date/i)
  );
  assert.throws(
    () =>
      cashflows.CashFlowSchedule.builder()
        .principal({ amount: 1, currency: 'USD' }, ISSUE, ISSUE, MATURITY)
        .principalExchange('initial_and_final')
        .amortization('none'),
    kind('validation', /initial: invalid type/)
  );
  assert.throws(
    () => cashflows.CashFlowSchedule.builder().fixedCf({ ...fixedSpec, bogus: 1 }),
    kind('validation', /spec: unknown field `bogus`/)
  );
  assert.throws(() => cashflows.CashFlowSchedule.fromJson(7), kind('invalid_type', /^json: /));
  // With no market, Rust cannot resolve the valuation date or this projection curve.
  assert.throws(
    () =>
      cashflows.CashFlowSchedule.builder()
        .principal(usd('1000000'), ISSUE, ISSUE, MATURITY)
        .principalExchange('initial_and_final')
        .amortization('none')
        .floatingCf(floatingSpec)
        .build(),
    kind('validation', /USD-SOFR-3M needs a market and an as_of date/)
  );
});

test('spec functions validate through Rust and reject wrong host types', () => {
  // A wire value is a plain object or bare wire string; the same document as JSON text also works.
  assert.equal(
    cashflows.notionalValidate(JSON.stringify(cashflows.notionalNew(usd('100'), ISSUE, 'none'))),
    undefined
  );
  assert.equal(core.cfKindIsCoupon('"fixed"'), true);
  assert.equal(core.cfKindIsCoupon('fixed'), true);
  assert.equal(cashflows.scheduleParamsValidate(BOND_SCHEDULE), undefined);
  assert.throws(
    () =>
      cashflows.scheduleParamsValidate({
        ...BOND_SCHEDULE,
        calendar_id: 'nowhere',
      }),
    kind('validation', /nowhere/)
  );
  assert.equal(cashflows.floatingRateSpecValidate(SOFR_RATE), undefined);
  assert.throws(
    () =>
      cashflows.floatingRateSpecValidate({
        ...SOFR_RATE,
        reset_lag_days: -1,
      }),
    kind('validation', /reset_lag_days must be non-negative/)
  );
  for (const [fields, message] of [
    [{ index_floor_bp: '100', index_cap_bp: '50' }, /index_floor_bp/],
    [{ all_in_floor_bp: '100', all_in_cap_bp: '50' }, /all_in_floor_bp/],
  ]) {
    assert.throws(
      () => cashflows.floatingRateSpecValidate({ ...SOFR_RATE, ...fields }),
      kind('validation', message)
    );
  }
  assert.equal(
    cashflows.notionalValidate(cashflows.notionalNew(usd('100'), ISSUE, 'none')),
    undefined
  );
  assert.throws(
    () =>
      cashflows.notionalValidate({
        initial: usd('100'),
        opening_date: ISSUE,
        amort: { linear_to: { final_notional: usd('200') } },
      }),
    kind('validation', /cannot exceed initial notional/)
  );
  assert.equal(
    cashflows.defaultModelSpecValidate({ curve: 'sda_age', speed_multiplier: 1 }),
    undefined
  );
  assert.throws(
    () => cashflows.defaultModelSpecValidate({ curve: 'constant', cdr: -0.1 }),
    kind('validation', /must be a decimal in \[0,1\]; got -0\.1/)
  );
  assert.equal(
    cashflows.prepaymentModelSpecValidate({ curve: 'psa', speed_multiplier: 1.0 }),
    undefined
  );
  assert.throws(
    () => cashflows.prepaymentModelSpecValidate({ curve: 'abs', speed: 1.5 }),
    kind('validation', /abs|speed/i)
  );
  assert.equal(
    cashflows.recoveryModelSpecValidate({ curve: 'constant', rate: 0.4, lag_months: 0 }),
    undefined
  );
  assert.throws(
    () => cashflows.recoveryModelSpecValidate({ curve: 'constant', rate: 1.4, lag_months: 0 }),
    kind('validation', /rate/)
  );
  assert.equal(
    core.cashFlowValidate({
      date: '2025-07-15',
      reset_date: null,
      amount: usd('1'),
      kind: 'fixed',
      accrual_factor: 0.5,
      rate: null,
    }),
    undefined
  );
  assert.throws(
    () =>
      core.cashFlowValidate({
        date: '2025-07-15',
        reset_date: '2025-08-01',
        amount: usd('1'),
        kind: 'fixed',
        accrual_factor: 0.5,
        rate: null,
      }),
    kind('validation', /reset_date must not be after payment date/)
  );
  assert.throws(
    () => core.cfKindFromName('coupon-ish'),
    kind('validation', /unknown cashflow kind/)
  );
  assert.throws(() => core.cfKindFromName(3), kind('invalid_type', /^name: /));
  assert.throws(
    () => core.cfKindIsCoupon('coupon-ish'),
    kind('validation', /kind: unknown variant `coupon-ish`/)
  );
  assert.throws(
    () => cashflows.defaultModelSpecMdr({ curve: 'constant', cdr: 0.02 }, 1.5, null),
    kind('invalid_type', /^month: /)
  );
  assert.throws(
    () => cashflows.CashFlowSchedule.builder().fee({ periodic_bp: { bp: '10' } }),
    kind('validation', /missing field `base`/)
  );
  assert.throws(
    () => cashflows.notionalNew({ amount: '100', currency: 'usd!' }, ISSUE, 'none'),
    kind('validation', /currency|usd!/i)
  );
  withBond((schedule) => {
    assert.throws(
      () => cashflows.AccrualIndex.build(schedule, 'USD', ['2025-07-16', null, null, null]),
      kind('validation', /first ex date/)
    );
    assert.throws(
      () => cashflows.accruedInterest(schedule, '2025-04-15', 'EUR', []),
      kind('validation', /currency/i)
    );
  });
  assert.throws(
    () => cashflows.cashTotal([{ date: '2025-01-01', amount: usd('1') }], 'EUR'),
    kind('validation', /currency/i)
  );
  assert.throws(
    () =>
      cashflows.aggregateByPeriod([], {
        ...periods,
        periods: [periods.periods[1], periods.periods[0]],
      }),
    kind('validation', /sorted|order|overlap/i)
  );
  assert.throws(
    () =>
      cashflows.calendarYearLadder([
        {
          date: '2025-01-01',
          amount: usd('0'),
          kind: 'pik',
          accrual_factor: 0,
          principal_delta: usd('50'),
          principal_date: '2025-01-01',
        },
      ]),
    kind('validation', /takes cash rows/)
  );
  assert.throws(
    () => cashflows.mergeCashflowSchedules('nope'),
    kind('invalid_type', /^schedules: /)
  );
  withMarket((market) => {
    assert.throws(
      () => cashflows.materializeFixings(market, [['UNCONFIGURED', '2025-01-03']], []),
      kind('validation', /No fixing series/)
    );
  });
});

test('CFCC-008: fromFlows validates every row in Rust', () => {
  const row = (overrides) => ({
    date: '2025-07-15',
    reset_date: null,
    amount: usd('10'),
    kind: 'fixed',
    accrual_factor: 0.25,
    rate: null,
    ...overrides,
  });
  const opening = { opening_date: ISSUE, balance: usd('1000'), through_date: MATURITY };
  const meta = { representation: 'contractual' };
  for (const [bad, pattern] of [
    [row({ accrual_factor: -1 }), /accrual_factor must be non-negative/],
    [row({ reset_date: '2025-08-01' }), /reset_date must not be after payment date/],
  ]) {
    assert.throws(
      () => cashflows.CashFlowSchedule.fromFlows([bad], opening, meta),
      kind('validation', pattern)
    );
  }
  const repayment = row({
    kind: 'amortization',
    amount: usd('1500'),
    accrual_factor: 0,
    principal_delta: usd('-1500'),
    principal_date: '2025-07-15',
  });
  const tracked = {
    flows: [repayment],
    opening,
    meta,
  };
  assert.throws(
    () => cashflows.CashFlowSchedule.fromFlows([repayment], opening, meta),
    /repayments exceed/
  );
  assert.throws(() => cashflows.CashFlowSchedule.fromJson(tracked), /repayments exceed/);
  const untracked = cashflows.CashFlowSchedule.fromJson({
    ...tracked,
    opening: null,
  });
  assert.equal(untracked.getSettlements('2025-07-15', true).length, 1);
  assert.throws(() => untracked.outstandingByDate(), /no tracked principal/);
  untracked.free();
  assert.equal(cashflows.CashFlowSchedule.fromFlows([row({})], opening, meta).getFlows().length, 1);
});

test('credit factories and raw wire queries reject invalid rates even beyond the query month', () => {
  const lockout = { curve: 'lockout', lockout_months: 60, post_lockout_cpr: 1.2 };
  assert.throws(() => cashflows.prepaymentModelSpecLockout(60, 1.2), kind('validation', /annual/));
  assert.throws(() => cashflows.prepaymentModelSpecSmm(lockout, 1), kind('validation', /annual/));
  for (const rates of [[], [0.1, -0.1]]) {
    const prepay = { curve: 'vector', annual_cpr: rates };
    const defaults = { curve: 'vector', annual_cdr: rates };
    assert.throws(
      () => cashflows.prepaymentModelSpecVector(rates),
      kind('validation', /annual_cpr/)
    );
    assert.throws(
      () => cashflows.prepaymentModelSpecSmm(prepay, 1),
      kind('validation', /annual_cpr/)
    );
    assert.throws(() => cashflows.defaultModelSpecVector(rates), kind('validation', /annual_cdr/));
    assert.throws(
      () => cashflows.defaultModelSpecValidate(defaults),
      kind('validation', /annual_cdr/)
    );
    assert.throws(
      () => cashflows.defaultModelSpecMdr(defaults, 1, null),
      kind('validation', /annual_cdr/)
    );
    assert.throws(
      () => cashflows.defaultModelSpecGetTarget(defaults, 1),
      kind('validation', /annual_cdr/)
    );
    assert.throws(
      () => cashflows.recoveryModelSpecVector(rates, 6),
      kind('validation', /severity_by_month/)
    );
  }
  assert.throws(() => cashflows.defaultModelSpecSdaAge(167), kind('validation', /CDR/));
  assert.throws(() => cashflows.defaultModelSpecConstantCdr(true), kind('invalid_type', /cdr/));
  assert.throws(
    () => cashflows.recoveryModelSpecConstant(0.4, -1),
    kind('invalid_type', /lagMonths/)
  );
  assert.throws(
    () => cashflows.prepaymentModelSpecVector(['0.5']),
    kind('invalid_type', /annualCpr/)
  );
});

test('CFCC-010: overnight classification and default-model survival helpers come from Rust', () => {
  const inArrears = { compounded_in_arrears: { lookback_days: 0 } };
  assert.equal(cashflows.floatingLegCompoundingIsOvernight('simple'), false);
  assert.equal(cashflows.floatingLegCompoundingIsOvernight('simple_average'), true);
  assert.equal(cashflows.floatingLegCompoundingIsOvernight(inArrears), true);

  const timing = cashflows.defaultModelSpecTiming(0.1, [1, 1]);
  assert.throws(() =>
    cashflows.defaultModelSpecMdr(
      { curve: 'timing', cumulative_default_rate: 0.1, annual_pct: [100] },
      1,
      1
    )
  );
  assert.throws(
    () => cashflows.defaultModelSpecMdr({ ...timing, annual_pct: [100] }, 1, 1),
    /annual_pct/
  );
  assert.ok(Math.abs(cashflows.defaultModelSpecGetTarget(timing, 12) - 0.05) < 1e-12);
  assert.equal(
    cashflows.defaultModelSpecGetTarget({ curve: 'constant', cdr: 0.02 }, 12),
    undefined
  );
  assert.ok(
    cashflows.defaultModelSpecMdr(timing, 6, 0.5) > cashflows.defaultModelSpecMdr(timing, 6, 1)
  );
  assert.throws(
    () => cashflows.defaultModelSpecMdr(timing, 6, -1),
    kind('validation', /available_fraction/)
  );
});

test('explicit observation cutoff requires and consumes post-anchor fixings', () => {
  const market = core.MarketContext.fromJson(MARKET_JSON);
  const spec = structuredClone(floatingSpec);
  spec.rate_spec.spread_bp = '0';
  const builder = () =>
    cashflows.CashFlowSchedule.builder()
      .principal(usd('1000000'), ISSUE, ISSUE, '2026-01-15')
      .principalExchange('initial_and_final')
      .amortization('none')
      .floatingCf(spec);
  assert.throws(() => builder().build(market, '2025-02-01'), /fixing|FIXING/);
  market.insertSeries(
    new core.ScalarTimeSeries('FIXING:USD-SOFR-3M', [['2025-01-15', 0.06]], 'step', 'error')
  );
  const before = builder().build(market, ISSUE);
  const released = market.withPublishedFixings(ISSUE, ['USD-SOFR-3M']);
  const after = builder().build(released, ISSUE);
  assert.notEqual(before.getFlows().find((row) => row.kind === 'floating').rate, 0.06);
  assert.equal(after.getFlows().find((row) => row.kind === 'floating').rate, 0.06);
  for (const handle of [before, released, after]) handle.free();
  const result = builder().build(market, '2025-02-01');
  const coupon = result.getFlows().find((flow) => flow.kind === 'floating');
  assert.ok(coupon);
  assert.ok(Math.abs(coupon.rate - 0.06) < 1e-12);
  assert.ok(Math.abs(Number(coupon.amount.amount) - 15000) < 1e-8);
});

test('annual ICMA stub respects the contractual February roll', () => {
  // One year plus 243 days of the 366- or 365-day first ICMA period.
  for (const [endOfMonth, nominalStart, expectedAmount] of [
    [false, '2024-02-28', 8319672.131147541],
    [true, '2024-02-29', 8328767.123287671],
  ]) {
    const schedule = cashflows.CashFlowSchedule.builder()
      .principal(usd('100000000'), '2024-06-30', '2024-06-30', '2027-02-28')
      .principalExchange('initial_and_final')
      .amortization('none')
      .fixedCf({
        ...fixedSpec,
        rate: '0.05',
        coupon_type: 'cash',
        schedule: {
          frequency: { count: 1, unit: 'years' },
          day_count: 'act_act_isma',
          business_day_convention: 'unadjusted',
          stub: 'long_front',
          grid: endOfMonth ? 'end_of_month' : 'natural',
          adjust_accrual_dates: false,
        },
      })
      .build();
    const { flows, meta } = json(schedule);
    const stub = flows.find((flow) => flow.kind === 'stub');
    const parent = meta.coupon_calculations.find((coupon) => coupon.is_stub);
    assert.deepEqual(parent.accrual.nominal_dates, [nominalStart, '2025-02-28', '2026-02-28']);
    assert.equal(parent.accrual.context.coupon_period, null);
    assert.ok(Math.abs(Number(stub.amount.amount) - expectedAmount) < 0.005);
  }
});

test('accrual nets signed components before proration', () => {
  const coupon = withBond((schedule) => schedule.coupons()[0]);
  for (const [amounts, expected] of [
    [['-10000000000000000', '1', '10000000000000000'], 0.5],
    [['-0.30', '0.10', '0.20'], 0],
  ]) {
    const flows = amounts.map((amount) => ({ ...coupon, amount: usd(amount) }));
    const schedule = cashflows.CashFlowSchedule.fromFlows(flows, null, {
      representation: 'contractual',
    });
    withHandles(
      () => [schedule, cashflows.AccrualIndex.build(schedule, 'USD', [])],
      (_, index) => {
        assert.equal(
          Number(cashflows.accruedInterest(schedule, '2025-04-15', 'USD', []).amount),
          expected
        );
        assert.equal(Number(index.getAccrued('2025-04-15').amount), expected);
        assert.deepEqual(index.getAccruedAfterPayments('2025-04-15', '2025-07-15'), usd('0'));
      }
    );
  }
});

test('historical coupons retain the contractual index across projection curves', () => {
  const snapshot = JSON.parse(MARKET_JSON);
  const curve = snapshot.curves.find((item) => item.type === 'forward');
  snapshot.curves.push({ ...curve, id: 'PROXY' });
  const market = core.MarketContext.fromJson(JSON.stringify(snapshot));
  const fixing = (id, rate) =>
    new core.ScalarTimeSeries(`FIXING:${id}`, [[ISSUE, rate]], 'step', 'error');
  market.insertSeries(fixing('PROXY', 0.05));
  const coupon = (projection) => {
    const terms = structuredClone(floatingSpec);
    Object.assign(terms.rate_spec, {
      index_id: 'CONTRACT',
      index_day_count: 'act_360',
      forward_curve_id: projection,
      spread_bp: '0',
    });
    const schedule = cashflows.CashFlowSchedule.builder()
      .principal(usd('100000000'), ISSUE, ISSUE, '2025-04-15')
      .principalExchange('initial_and_final')
      .amortization('none')
      .floatingCf(terms)
      .build(market, '2025-02-01');
    return json(schedule).flows.find((row) => row.kind === 'floating');
  };
  assert.throws(() => coupon('PROXY'), /CONTRACT/);
  market.insertSeries(fixing('CONTRACT', 0.04));
  for (const id of [curve.id, 'PROXY']) assert.equal(Number(coupon(id).amount.amount), 1000000);
});

test('default targets require explicit capacity and primary severity survives rounding', () => {
  const target = cashflows.defaultModelSpecTiming(1, [Number.MIN_VALUE, 1]);
  assert.throws(() => cashflows.defaultModelSpecMdr(target, 1, null));
  assert.throws(() => cashflows.defaultModelSpecMdr(target, 1, 0));
  assert.throws(() => cashflows.defaultModelSpecGetTarget(target, 1));
  assert.equal(cashflows.defaultModelSpecMdr(target, 1, Number.MIN_VALUE), 0.08333333333333333);
  const flat = cashflows.defaultModelSpecConstantCdr(0.04);
  assert.throws(() => cashflows.defaultModelSpecMdr(flat, 1));
  assert.throws(() => cashflows.defaultModelSpecMdr(flat, 1, 1));
  const spec = cashflows.recoveryModelSpecVector([1e-17, 0.75], 4294967295);
  assert.equal(cashflows.recoveryModelSpecGetRate(spec, 1), 1);
  assert.equal(cashflows.recoveryModelSpecGetSeverity(spec, 1), 1e-17);
  assert.equal(cashflows.recoveryModelSpecGetRate(spec, 12), 0.25);
  assert.equal(cashflows.recoveryModelSpecGetLagMonths(spec), 4294967295);
  assert.throws(() => cashflows.recoveryModelSpecGetRate({ ...spec, rate: 0.5 }, 1));
});
