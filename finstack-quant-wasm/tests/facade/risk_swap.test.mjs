/** Independent adjacent-factor and two-sided zero-shock IRS controls. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('adjacent projection factors, both signed coupon shocks and all IRS key rates in USD', () => {
  const controls = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/rates/tests/irs/metrics/adjacent_projection.json',
        import.meta.url
      ),
      'utf8'
    )
  );
  const swap = valuations.instruments.InterestRateSwap.fromJson(controls.swap);
  try {
    assert.equal(Object.keys(controls.markets).length, 13);
    assert.equal(Object.keys(controls.flat_metrics).length, 24);
    const clock = {
      baseDate: controls.as_of,
      dayCount: 'act_360',
      interp: 'log_linear',
      extrapolation: 'extend',
    };
    for (const [label, row] of Object.entries(controls.markets)) {
      const market = new core.MarketContext();
      const discount = new core.DiscountCurve({
        ...clock,
        id: 'USD-DISC',
        knots: [0, 1, 0.5, row.df],
      });
      const forward = new core.ForwardCurve({
        ...clock,
        id: 'USD-TERM',
        knots: [0, 1, 0.25, row.start, 0.5, row.end],
      });
      try {
        market.insert(discount);
        market.insert(forward);
        const snapshot = market.toJson();
        const cashflows = () =>
          valuations.instruments.instrumentCashflows(
            controls.swap,
            snapshot,
            controls.as_of,
            'discounting'
          );
        if ('unadmitted_rate' in row) {
          const rate = forward.rateBetween(0.25, 0.5, 0.25);
          assert.ok(Math.abs(rate - row.unadmitted_rate) < 2e-31, label);
          assert.throws(cashflows, /Decimal conversion overflow/);
          for (const requested of [[], ['pv_float'], ['pv_float', 'dv01', 'bucketed_dv01']]) {
            assert.throws(
              () => swap.price(snapshot, controls.as_of, 'discounting', requested),
              /Decimal conversion overflow/
            );
          }
          continue;
        }
        const schedule = cashflows();
        const floating = schedule.flows.filter((flow) => flow.kind === 'floating');
        assert.equal(floating.length, 1);
        assert.equal(floating[0].date, '2025-04-02');
        assert.ok(Math.abs(floating[0].amount - row.coupon) < row.tolerance, label);
        const plain = swap.price(snapshot, controls.as_of, 'discounting', ['pv_float']);
        assert.ok(Math.abs(plain.measures.pv_float - row.pv_float) < row.tolerance, label);
        assert.ok(Math.abs(Number(plain.value.amount) - row.price) < 2e-10, label);
        const risk = ['pv_float', 'dv01', 'bucketed_dv01'];
        if ('residual_rate' in row) {
          assert.throws(
            () => swap.price(snapshot, controls.as_of, 'discounting', risk),
            /Decimal conversion overflow/
          );
          continue;
        }
        const result = swap.price(snapshot, controls.as_of, 'discounting', risk);
        assert.ok(Math.abs(result.measures.pv_float - row.pv_float) < row.tolerance, label);
        assert.ok(Math.abs(Number(result.value.amount) - row.price) < 2e-10, label);
        if (label === 'flat') {
          for (const [key, target] of Object.entries(controls.flat_metrics)) {
            if (target === 0) {
              assert.equal(result.measures[key], 0, key);
            } else {
              assert.ok(
                Math.abs(result.measures[key] - target) < (key === 'dv01' ? 4e-11 : 2e-12),
                key
              );
            }
          }
        }
      } finally {
        forward.free();
        discount.free();
        market.free();
      }
    }
  } finally {
    swap.free();
  }
});
