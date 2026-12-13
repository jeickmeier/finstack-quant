import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { cashflows } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const requests = JSON.parse(
  readFileSync(new URL('./golden/sculpting_requests.json', import.meta.url), 'utf8')
);

for (const [name, fees] of [
  ['lagged', '273.96'],
  ['tied', '49.34'],
]) {
  test(`sculptDebt assigns ${name} cashflows to their earning periods`, () => {
    const { periods, schedule } = cashflows.sculptDebt(requests[name]);
    const totalFees = periods.reduce((total, p) => total + Number(p.fees.amount), 0);
    assert.equal(totalFees.toFixed(2), fees);
    if (name === 'lagged') {
      assert.equal(periods[0].payment_date, '2025-04-17');
      assert.equal(schedule.flows.find((row) => row.kind === 'fee').date, '2025-04-15');
    } else {
      assert.deepEqual(
        periods.map((p) => p.payment_date),
        ['2025-04-04', '2025-04-04']
      );
    }
    for (const p of periods) {
      const earned = schedule.flows.filter((row) => row.accrual?.end === p.accrual_end);
      assert.deepEqual(
        p.interest,
        earned.find((row) => ['fixed', 'stub'].includes(row.kind)).amount
      );
      assert.deepEqual(p.fees, earned.find((row) => row.kind === 'fee').amount);
      const principal = schedule.flows.find(
        (row) => row.kind === 'amortization' && row.principal_date === p.accrual_end
      );
      assert.deepEqual(p.scheduled_principal, principal.amount);
      assert.ok(Math.abs(p.actual_dscr - 1.25) < 1e-12);
    }
  });
}

test('sculptDebt preserves opt-in capitalization when replayed from signed terms', () => {
  const request = requests.capitalizing;
  const result = cashflows.sculptDebt(request);
  const first = result.periods[0];
  assert.ok(Math.abs(Number(first.capitalized_interest.amount) - 12.0348128122427) < 1e-12);
  assert.ok(Math.abs(Number(first.interest.amount) - 20 / 1.3) < 1e-12);
  assert.ok(result.periods.every((p) => Math.abs(p.actual_dscr - 1.3) < 1e-12));
  const pik = result.schedule.flows.find((row) => row.kind === 'pik');
  assert.deepEqual(pik.principal_delta, first.capitalized_interest);
  assert.equal(Number(pik.amount.amount), 0);
  assert.deepEqual(result.amortization.sculpted.items[0], [
    first.accrual_end,
    { amount: `-${first.capitalized_interest.amount}`, currency: 'USD' },
  ]);
  const builder = cashflows.CashFlowSchedule.builder();
  const replay = builder
    .principal(result.sized_principal, request.issue_date, request.maturity)
    .amortization(result.amortization)
    .fixedCf({ ...request.schedule, rate: '0.07', coupon_type: 'cash' })
    .build();
  try {
    assert.deepEqual(replay.getFlows(), result.schedule.flows);
  } finally {
    replay.free();
    builder.free();
  }
  const ordinary = cashflows.sculptDebt({ ...request, constraints: {} });
  assert.ok(ordinary.amortization.custom_principal);
  assert.ok(ordinary.periods.every((p) => Number(p.capitalized_interest.amount) === 0));
});

test('sculptDebt defers the entire fractional coupon at balance precision', () => {
  const request = structuredClone(requests.lagged);
  request.periodic_fee_bp = '0';
  request.constraints = { non_negative_principal: false };
  request.cfads[1][1].amount = '0';
  const { periods, schedule } = cashflows.sculptDebt(request);
  assert.equal(Number(periods[1].total_debt_service.amount), 0);
  assert.ok(Number(periods[1].capitalized_interest.amount) > 0);
  assert.deepEqual(periods[1].closing_balance, periods[2].opening_balance);
  const pik = schedule.flows.find((row) => row.kind === 'pik');
  assert.deepEqual(pik.principal_delta, periods[1].capitalized_interest);
});

test('sculptDebt rejects fee shortfalls even when interest capitalization is allowed', () => {
  assert.throws(
    () => cashflows.sculptDebt({ ...requests.capitalizing, periodic_fee_bp: '1000' }),
    (error) => error.kind === 'validation' && /fee|coupon|capitaliz/i.test(error.message)
  );
});
