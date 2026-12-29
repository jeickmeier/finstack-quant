/**
 * `priceInstrument` stamps `provenance` on every result and, with `explain`,
 * attaches a per-cashflow trace.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

function golden(name) {
  return JSON.parse(
    readFileSync(
      new URL(
        `../../../finstack-quant/valuations/tests/golden/data/pricing/quantlib/bond/${name}.json`,
        import.meta.url
      )
    )
  );
}

const { ParsedInstrument, priceInstrument } = valuations.instruments;

test('every priced result records how it was produced', () => {
  const g = golden('usd_fixed_10y_risk_free_quantlib');
  const asOf = g.metadata.valuation_date;
  const result = priceInstrument(g.instrument, g.market.data, asOf, 'discounting');

  assert.equal(result.explanation, undefined);
  assert.equal(result.provenance.model, 'discounting');
  assert.equal(result.provenance.requested_as_of, asOf);
  assert.ok(result.provenance.market_dependencies.curves.discount_curves.length > 0);
  assert.equal(result.provenance.sensitivity_bumps, undefined);

  const withRisk = priceInstrument(g.instrument, g.market.data, asOf, 'discounting', ['dv01'], {
    metric_pricing_overrides: { bump_config: { rate_bump_bp: 5 } },
  });
  assert.equal(withRisk.provenance.sensitivity_bumps.rate_bump_bp, 5);
  assert.equal(withRisk.provenance.sensitivity_bumps.vol_bump_decimal, 0.01);
});

test('explain reports the QuantLib cashflow PVs and price', () => {
  for (const [name, model] of [
    ['usd_fixed_10y_risk_free_quantlib', 'discounting'],
    ['usd_fixed_5y_hazard_quantlib', 'hazard_rate'],
  ]) {
    const g = golden(name);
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

test('a model without a per-flow decomposition says so in the trace', () => {
  const g = golden('usd_fixed_callable_8y_oas_quantlib');
  const market = core.MarketContext.fromJson(g.market.data);
  const instrument = new ParsedInstrument(g.instrument);
  try {
    const result = instrument.price(market, g.metadata.valuation_date, g.model, null, {
      explain: true,
    });
    const { entries } = result.explanation;
    assert.deepEqual(entries, []);
    assert.match(result.explanation.unavailable_reason, /tree/i);
    assert.equal(result.explanation.total_entries, undefined);
  } finally {
    instrument.free();
    market.free();
  }
});

test('extras rejects a non-boolean explain and an unknown key', () => {
  const g = golden('usd_fixed_10y_risk_free_quantlib');
  for (const extras of [{ explain: 'yes' }, { explian: true }]) {
    assert.throws(
      () =>
        priceInstrument(
          g.instrument,
          g.market.data,
          g.metadata.valuation_date,
          'discounting',
          null,
          extras
        ),
      (error) =>
        error.name === 'FinstackError' &&
        error.kind === 'validation' &&
        error.message.includes('extras:')
    );
  }
  assert.throws(
    () =>
      priceInstrument(
        g.instrument,
        g.market.data,
        g.metadata.valuation_date,
        'discounting',
        null,
        true
      ),
    (error) => error instanceof TypeError && error.kind === 'invalid_type'
  );
});
