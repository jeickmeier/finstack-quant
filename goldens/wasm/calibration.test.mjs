/** Goldens for trades priced on calibrated markets. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { calibration, core, valuations } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const REFERENCE = load('calibration/student_t_upfront.json');

test('a tranche on the Student-t fit is worth its discounted cash upfront', () => {
  const { envelope, instrument } = REFERENCE.inputs;
  instrument.instrument.spec.upfront = null;
  const state = calibration.calibrate(envelope).result.final_market;
  const market = core.MarketContext.fromJson(JSON.stringify(state));
  try {
    const { value } = valuations.instruments.priceInstrument(
      JSON.stringify(instrument),
      market.toJson(),
      envelope.plan.steps[0].base_date
    );
    const { running_pv_usd } = REFERENCE.expected;
    assert.ok(Math.abs(Number(value.amount) - running_pv_usd) < 1e-10, value.amount);
  } finally {
    market.free();
  }
});

test('a FRA strip calibrates to its closed-form projection factors', () => {
  const { inputs, expected } = load('calibration/fra_strip.json');
  const state = calibration.calibrate(inputs.envelope).result.final_market;
  const market = core.MarketContext.fromJson(JSON.stringify(state));
  const curve = market.getForward(inputs.curve_id);
  try {
    assert.equal(expected.factors.length, 3);
    for (const { date, factor } of expected.factors) {
      const actual = curve.df(date);
      assert.ok(Math.abs(actual - factor) <= expected.tolerance, `${date}: ${actual}`);
    }
  } finally {
    curve.free();
    market.free();
  }
});
