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
    assert.equal(Object.keys(controls.markets).length, 10);
    assert.equal(Object.keys(controls.base_metrics).length, 24);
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
        const schedule = valuations.instruments.instrumentCashflows(
          controls.swap,
          snapshot,
          controls.as_of,
          'discounting'
        );
        const floating = schedule.flows.filter((flow) => flow.kind === 'floating');
        assert.equal(floating.length, 1);
        assert.equal(floating[0].date, '2025-04-02');
        assert.ok(Math.abs(floating[0].amount - row.coupon) < row.tolerance, label);
        const result = swap.price(snapshot, controls.as_of, 'discounting', [
          'pv_float',
          'dv01',
          'bucketed_dv01',
        ]);
        assert.ok(Math.abs(result.measures.pv_float - row.pv_float) < row.tolerance, label);
        assert.ok(Math.abs(Number(result.value.amount) - row.price) < 2e-10, label);
        if (label === 'base') {
          for (const [key, target] of Object.entries(controls.base_metrics)) {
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
