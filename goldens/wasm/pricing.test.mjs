/** Goldens for priced instruments. The other pricing fixtures run in Rust and Python. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { core, valuations } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const { priceInstrument } = valuations.instruments;

test('explain reports the QuantLib cashflow PVs and price', () => {
  for (const [name, model] of [
    ['usd_fixed_10y_risk_free_quantlib', 'discounting'],
    ['usd_fixed_5y_hazard_quantlib', 'hazard_rate'],
  ]) {
    const g = load(`pricing/quantlib/bond/${name}.json`);
    const asOf = g.metadata.valuation_date;
    const result = priceInstrument(g.instrument, g.market.data, asOf, model, null, {
      explain: true,
    });
    const { type, entries } = result.explanation;

    assert.equal(type, 'pricing');
    assert.ok(entries.length > 0);
    assert.ok(entries.every((entry) => entry.kind === 'cashflow_pv'));
    const [funding, ...holderPayments] = entries;
    assert.equal(funding.date, asOf);
    assert.ok(funding.cashflow_amount < 0);
    assert.equal(funding.pv_amount, 0);
    assert.equal(funding.survival_probability, undefined);
    assert.ok(holderPayments.length > 0);
    for (const entry of holderPayments) {
      assert.ok(entry.cashflow_amount > 0);
      if (model === 'hazard_rate') {
        assert.ok(entry.survival_probability > 0 && entry.survival_probability < 1);
      } else {
        assert.equal(entry.survival_probability, undefined);
      }
    }
    // Offline QuantLib 1.43 weekends-only Following dates and US 30/360
    // coupons, 4% continuous discounting, and 2% ACT/365F default intensity
    // on the five-year bond. Redemption is a separate final payment.
    const expected =
      model === 'hazard_rate'
        ? [
            2.4260473659096338, 2.3544113339606216, 2.2969515134381138, 2.2168117871012423,
            2.139639795579826, 2.0880611110860277, 2.02629406336344, 1.9664618983773408,
            1.9082918834880023, 1.8519440725365328, 74.07776290146131,
          ]
        : [
            2.450496683266888, 2.401973597880808, 2.367228356941014, 2.307534459004355,
            2.2495263587282883, 2.2173010917928937, 2.173395588497015, 2.1303594724155284,
            2.08817552852818, 2.0468268826949547, 2.0062969949061964, 1.9665696526663836,
            1.9381226553858701, 1.8995341844352156, 1.841756409750382, 1.8252551785785396,
            1.7695401079792656, 1.7441908151775776, 1.7096535230308896, 1.6758001150890984,
            67.03200460356393,
          ];
    assert.equal(holderPayments.length, expected.length);
    for (const [i, entry] of holderPayments.entries()) {
      assert.ok(Math.abs(entry.pv_amount - expected[i]) < 1e-10, `${name} payment ${i}`);
    }
    assert.ok(Math.abs(Number(result.value.amount) - g.expected.npv) < 1e-10, name);

    // The trace is part of the wire format.
    assert.doesNotThrow(() => valuations.valuationResultToJson(result));
  }
});

test('FX barrier price matches QuantLib from JSON text and from plain objects', () => {
  const golden = load('pricing/quantlib/fx_barrier_option/eurusd_up_out_call_3m_quantlib.json');
  const asOf = golden.metadata.valuation_date;
  for (const { value } of [
    priceInstrument(golden.instrument, golden.market.data, asOf, golden.model),
    priceInstrument(
      JSON.stringify(golden.instrument),
      JSON.stringify(golden.market.data),
      asOf,
      golden.model
    ),
  ]) {
    assert.ok(Math.abs(value.amount - golden.expected.npv) < 1e-6);
  }
});

test('dated SABR cube reproduces QuantLib swaption PV and risk through a market round trip', () => {
  const golden = load('pricing/quantlib/swaption/usd_black_1y1y_payer_swaption_quantlib.json');
  const asOf = golden.metadata.valuation_date;
  const swaption = new valuations.instruments.ParsedInstrument(JSON.stringify(golden.instrument));
  const metrics = ['delta', 'gamma', 'vega', 'dv01'];
  const price = (market) => swaption.price(market, asOf, golden.model, metrics);
  const referenceMarket = core.MarketContext.fromJson(JSON.stringify(golden.market.data));
  const reference = price(referenceMarket);

  // At beta=1 and nu=0, SABR gives the fixture's flat 20% Black volatility.
  const { id } = golden.market.data.surfaces.pop();
  const node = core.sabrParameterDataNew(0.2, 1, 0, 0);
  const cube = new core.VolCube(id, [0.5, 2], [0.5, 2], Array(4).fill(node), Array(4).fill(0.04));
  const clock = new core.VolatilityClock(core.createDate(2026, 4, 30), 'act_365f');
  const dated = cube.withExpiryClock(clock);
  const market = core.MarketContext.fromJson(JSON.stringify(golden.market.data));
  market.insert(cube);
  assert.throws(() => price(market), /expiry_clock/);
  market.insert(dated);
  const restored = core.MarketContext.fromJson(market.toJson());
  try {
    assert.equal(cube.expiryClock, undefined);
    for (const context of [market, restored]) {
      const storedCube = context.getVolCube(id);
      const storedClock = storedCube.expiryClock;
      assert.equal(storedClock.toJson(), clock.toJson());
      storedClock.free();
      storedCube.free();
      const { value, measures } = price(context);
      for (const [name, actual] of Object.entries({
        npv: Number(value.amount),
        vega: measures.vega,
        dv01: measures.dv01,
      })) {
        assert.ok(Math.abs(actual - golden.expected[name]) <= golden.tolerances[name].abs, name);
      }
      for (const name of ['delta', 'gamma']) {
        assert.ok(Math.abs(measures[name] / reference.measures[name] - 1) < 1e-12, name);
      }
    }
  } finally {
    restored.free();
    market.free();
    dated.free();
    clock.free();
    cube.free();
    referenceMarket.free();
    swaption.free();
  }
});
