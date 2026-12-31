/** Bonds, swaps, swaptions and American futures options against QuantLib. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { valuations } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const { priceInstrument, Swaption } = valuations.instruments;

const close = (actual, expected, tolerance, label) =>
  assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: ${actual} vs ${expected}`);

const rates = load('valuations/rate_risk.json');
for (const c of rates.cases) {
  test(`rate risk matches QuantLib: ${c.instrument.instrument.spec.id}`, () => {
    const { market, as_of, tolerance } = rates.meta.extra;
    const metrics = ['dv01', 'bucketed_dv01'];
    const result = priceInstrument(
      JSON.stringify(c.instrument),
      JSON.stringify(market),
      as_of,
      'discounting',
      metrics
    );
    close(Number(result.value.amount), c.pv, tolerance, 'value');
    for (const metric of metrics) close(result.measures[metric], c[metric], tolerance, metric);
  });
}

for (const c of rates.meta.extra.swaptions) {
  test(`swaption matches QuantLib: ${c.instrument.instrument.spec.id}`, () => {
    const { market, as_of, tolerance, swaption_rate_tolerance } = rates.meta.extra;
    const forward = Swaption.fromJson(c.instrument).forwardSwapRate(market, as_of);
    close(forward, c.forward, swaption_rate_tolerance, 'forward swap rate');
    const result = priceInstrument(
      JSON.stringify(c.instrument),
      JSON.stringify(market),
      as_of,
      'black76',
      []
    );
    close(Number(result.value.amount), c.pv, tolerance, 'value');
  });
}

const options = load('valuations/future_option_american.json');
for (const c of options.cases) {
  test(`American future option matches QuantLib: ${c.steps} steps`, () => {
    const { market, as_of, tolerance, instrument } = options.meta.extra;
    const result = priceInstrument(
      JSON.stringify(instrument),
      JSON.stringify(market),
      as_of,
      'discounting',
      'delta' in c ? ['delta'] : [],
      { instrument_pricing_overrides: { model_config: { tree_steps: c.steps } } }
    );
    close(Number(result.value.amount), c.pv, tolerance.pv, 'value');
    if ('delta' in c) close(result.measures.delta, c.delta, tolerance.delta, 'delta');
  });
}
