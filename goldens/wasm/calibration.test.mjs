/** Goldens for trades priced on calibrated markets. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { calibration, core, valuations } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const REFERENCE = load('calibration/quote_replay.json');

/** Price `instrument` on the calibrated market after a JSON round trip. */
function priceRestored(envelope, instrument, asOf, model, metrics) {
  const state = calibration.calibrate(envelope).result.final_market;
  const market = core.MarketContext.fromJson(JSON.stringify(state));
  try {
    return valuations.instruments.priceInstrument(
      JSON.stringify(instrument),
      market.toJson(),
      asOf,
      model,
      metrics
    );
  } finally {
    market.free();
  }
}

test('CDS DV01 replays the discount quotes', () => {
  const { as_of, envelope, instrument, model } = REFERENCE.inputs.discount_quote_replay;
  const { measures } = priceRestored(envelope, instrument, as_of, model, ['dv01']);
  const { dv01 } = REFERENCE.expected.discount_quote_replay;
  assert.ok(Math.abs(measures.dv01 - dv01) < 1e-6, `${measures.dv01} vs ${dv01}`);
});

test('a tranche on the Student-t fit is worth its discounted cash upfront', () => {
  const { envelope, instrument } = structuredClone(REFERENCE.inputs.student_t);
  instrument.instrument.spec.upfront = null;
  const { value } = priceRestored(envelope, instrument, envelope.plan.steps[0].base_date);
  const { running_pv_usd } = REFERENCE.expected.student_t;
  assert.ok(Math.abs(Number(value.amount) - running_pv_usd) < 1e-10, value.amount);
});
