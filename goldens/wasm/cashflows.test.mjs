/** Goldens for the `cashflows` namespace. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { cashflows } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const references = load('cashflows/cashflows_independent.json');
const sculpted = load('cashflows/sculpting_references.json');
const sculptingRequests = JSON.parse(
  readFileSync(
    new URL(
      '../../finstack-quant-wasm/tests/facade/parity/sculpting_requests.json',
      import.meta.url
    ),
    'utf8'
  )
);

const ISSUE = '2025-01-15';
const SWITCH = '2026-01-15';
const MATURITY = '2027-01-15';
const usd = (amount) => ({ amount, currency: 'USD' });
const schedule = {
  frequency: { count: 6, unit: 'months' },
  day_count: '30_360',
  business_day_convention: 'following',
  calendar_id: 'weekends_only',
  stub: 'none',
  grid: 'natural',
  adjust_accrual_dates: false,
  payment_lag_days: 0,
};
const fixed = (rate) => ({ schedule, coupon_type: 'cash', rate });

/** Build a USD 1m two-year schedule from `terms`, read it with `read` and free it. */
function withSchedule(terms, read) {
  const builder = cashflows.CashFlowSchedule.builder();
  try {
    const built = terms(
      builder
        .principal(usd('1000000'), ISSUE, ISSUE, MATURITY)
        .principalExchange('initial_and_final')
    ).build();
    try {
      return read(built);
    } finally {
      built.free();
    }
  } finally {
    builder.free();
  }
}

const contracts = {
  'builder.fixed_bond': (b) => b.amortization('none').fixedCf(fixed('0.06')),
  'builder.step_up': (b) =>
    b.amortization('none').stepUpCf({
      schedule,
      coupon_type: 'cash',
      initial_rate: '0.05',
      step_schedule: [[SWITCH, '0.07']],
    }),
  'builder.windows_and_pik_program': (b) =>
    b
      .amortization('none')
      .addFixedWindow(ISSUE, SWITCH, fixed('0.04'))
      .addFixedWindow(SWITCH, MATURITY, fixed('0.08'))
      .paymentSplitsUntil([
        [SWITCH, 'pik'],
        [MATURITY, { split: { cash_fraction: '0.5' } }],
      ]),
  'builder.payment_window': (b) =>
    b.amortization('none').fixedCf(fixed('0.06')).addPaymentWindow(ISSUE, SWITCH, 'pik'),
  'builder.amortizing_with_fee_and_event': (b) =>
    b
      .amortization({ linear_to: { final_notional: usd('400000') } })
      .fixedCf(fixed('0.06'))
      .fee({ fixed: { date: '2025-07-15', amount: usd('2500') } })
      .addPrincipalEvent({
        date: '2025-10-15',
        payment_date: '2025-10-17',
        delta: usd('-100000'),
        cash: usd('100000'),
        kind: 'amortization',
      }),
};

test('every contract with reference amounts is built', () => {
  assert.deepEqual(Object.keys(contracts).sort(), Object.keys(references.amounts).sort());
});

for (const [name, terms] of Object.entries(contracts)) {
  test(`schedule amounts match the cash ledger: ${name}`, () => {
    const flows = withSchedule(terms, (built) => JSON.parse(built.toJson()).flows);
    assert.deepEqual(
      flows.map((flow) => flow.amount.amount),
      references.amounts[name]
    );
  });
}

function addFirstPrepayment(builder) {
  return builder
    .amortization({
      custom_principal: { items: [['2025-07-15', usd('250000')]] },
    })
    .addPrincipalEvent({
      date: '2025-04-15',
      payment_date: '2025-04-17',
      kind: 'pre_payment',
      delta: usd('-100000'),
      cash: usd('100000'),
      application_order: 'forward_order',
    });
}

test('prepayments reduce later principal', () => {
  const flows = withSchedule(
    (b) =>
      addFirstPrepayment(b).addPrincipalEvent({
        date: '2025-10-15',
        payment_date: '2025-10-17',
        kind: 'pre_payment',
        delta: usd('-750000'),
        cash: usd('750000'),
      }),
    (built) => JSON.parse(built.toJson()).flows
  );
  assert.deepEqual(
    flows.map((f) => [f.kind, f.principal_date, f.date, f.principal_delta.amount, f.amount.amount]),
    references.prepayments
  );
});

test('oversized prepayments are rejected', () => {
  assert.throws(
    () =>
      withSchedule(
        (b) =>
          addFirstPrepayment(b).addPrincipalEvent({
            date: '2025-10-15',
            payment_date: '2025-10-17',
            kind: 'pre_payment',
            delta: usd('-900000'),
            cash: usd('900000'),
          }),
        (built) => built.toJson()
      ),
    { kind: 'validation', message: /outstanding balance negative/ }
  );
});

test('calendar-year ladder of the fixed bond', () => {
  const ladder = withSchedule(contracts['builder.fixed_bond'], (built) =>
    built.calendarYearLadder()
  );
  assert.deepEqual(ladder, references.ladder);
});

test('BUS/252 coupons match QuantLib business-day counts', () => {
  const { meta, cases } = load('cashflows/business_252.json');
  const [{ coupons }] = cases;
  const builder = cashflows.CashFlowSchedule.builder();
  const built = builder
    .principal(usd('1000000'), ISSUE, ISSUE, '2055-01-15')
    .principalExchange('initial_and_final')
    .amortization('none')
    .fixedCf({
      ...fixed('0.06'),
      schedule: {
        ...schedule,
        frequency: { count: 1, unit: 'months' },
        day_count: 'bus_252',
        business_day_convention: 'modified_following',
        calendar_id: 'usny',
      },
    })
    .build();
  const actual = JSON.parse(built.toJson()).flows.filter(({ kind }) => kind === 'fixed');
  built.free();
  builder.free();
  assert.deepEqual(
    actual.map(({ date }) => date),
    coupons.map(({ payment_date }) => payment_date)
  );
  const { accrual_factor, amount } = meta.extra.tolerance;
  actual.forEach((flow, i) => {
    const expected = coupons[i];
    assert.ok(Math.abs(flow.accrual_factor - expected.accrual_factor) <= accrual_factor, flow.date);
    assert.ok(Math.abs(flow.amount.amount - expected.amount) <= amount, flow.date);
  });
});

const flatRecovery = cashflows.recoveryModelSpecConstant(0.4, 6);
const rateTables = {
  mdr: {
    months: [1, 12, 31, 90],
    rate: cashflows.defaultModelSpecMdr,
    models: [
      cashflows.defaultModelSpecConstantCdr(0.03),
      cashflows.defaultModelSpecSdaAge(1.5),
      cashflows.defaultModelSpecConstantCdr(0.02),
      cashflows.defaultModelSpecVector(new Float64Array([0.01, 0.02, 0.04])),
      cashflows.defaultModelSpecCumulativeLoss([0.5, 1.5, 2.0], 0.4),
      cashflows.defaultModelSpecTiming(0.1, [15, 30, 30, 15, 10]),
    ],
  },
  smm: {
    months: [1, 12, 31, 90],
    rate: cashflows.prepaymentModelSpecSmm,
    models: [
      cashflows.prepaymentModelSpecConstantCpr(0.06),
      cashflows.prepaymentModelSpecPsa(1.5),
      cashflows.prepaymentModelSpecPsa(1.0),
      cashflows.prepaymentModelSpecLockout(60, 0.1),
      cashflows.prepaymentModelSpecAbs(0.015),
      cashflows.prepaymentModelSpecVector([0.02, 0.05, 0.08]),
    ],
  },
  recovery_rate: {
    months: [1, 2, 3, 12],
    rate: cashflows.recoveryModelSpecGetRate,
    models: [flatRecovery, cashflows.recoveryModelSpecVector([0.7, 0.6, 0.55], 6)],
  },
};

for (const [field, { months, rate, models }] of Object.entries(rateTables)) {
  test(`monthly rates match the published conventions: ${field}`, () => {
    assert.equal(models.length, references[field].length);
    for (const [i, model] of models.entries()) {
      assert.equal(months.length, references[field][i].length);
      for (const [j, month] of months.entries()) {
        const capacities = {
          4: [1, 0.95, 0.95, 0.95],
          5: [1, 0.98625, 0.94, 0.9],
        };
        const actual =
          field === 'mdr' ? rate(model, month, capacities[i]?.[j] ?? null) : rate(model, month);
        const expected = references[field][i][j];
        assert.ok(
          Math.abs(actual - expected) < references.rate_abs_tol,
          `model ${i}, month ${month}: ${actual} vs ${expected}`
        );
      }
    }
  });
}

for (const [name, tolerance] of [
  ['lagged', 1e-9],
  ['tied', 1e-9],
  ['capitalizing', 1e-12],
]) {
  test(`sculptDebt sizes ${name} debt service`, () => {
    const { periods } = cashflows.sculptDebt(sculptingRequests[name]);
    assert.equal(periods.length, sculpted[name].length);
    for (const [index, { end, ...amounts }] of sculpted[name].entries()) {
      assert.equal(periods[index].accrual_end, end);
      for (const [field, expected] of Object.entries(amounts)) {
        const { amount, currency } = periods[index][field];
        assert.equal(currency, 'USD');
        assert.ok(Math.abs(Number(amount) - expected) < tolerance, `${end} ${field}: ${amount}`);
      }
    }
  });
}
