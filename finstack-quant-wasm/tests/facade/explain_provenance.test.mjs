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

function load(name) {
  return JSON.parse(
    readFileSync(
      new URL(`../../../finstack-quant/valuations/tests/fixtures/${name}.json`, import.meta.url)
    )
  );
}

const { ParsedInstrument, priceInstrument } = valuations.instruments;

test('every priced result records how it was produced', () => {
  const bond = load('fixed_bond_inputs');
  const asOf = bond.valuation_date;
  const result = priceInstrument(bond.instrument, bond.market, asOf, 'discounting');

  assert.equal(result.explanation, undefined);
  assert.equal(result.provenance.model, 'discounting');
  assert.equal(result.provenance.requested_as_of, asOf);
  assert.ok(result.provenance.market_dependencies.curves.discount_curves.length > 0);
  assert.equal(result.provenance.sensitivity_bumps, undefined);

  const withRisk = priceInstrument(bond.instrument, bond.market, asOf, 'discounting', ['dv01'], {
    metric_pricing_overrides: { bump_config: { rate_bump_bp: 5 } },
  });
  assert.equal(withRisk.provenance.sensitivity_bumps.rate_bump_bp, 5);
  assert.equal(withRisk.provenance.sensitivity_bumps.vol_bump_decimal, 0.01);
});

test('a model without a per-flow decomposition says so in the trace', () => {
  const bond = load('callable_bond_inputs');
  const market = core.MarketContext.fromJson(bond.market);
  const instrument = new ParsedInstrument(bond.instrument);
  try {
    const result = instrument.price(market, bond.valuation_date, bond.model, null, {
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
  const bond = load('fixed_bond_inputs');
  for (const extras of [{ explain: 'yes' }, { explian: true }]) {
    assert.throws(
      () =>
        priceInstrument(
          bond.instrument,
          bond.market,
          bond.valuation_date,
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
      priceInstrument(bond.instrument, bond.market, bond.valuation_date, 'discounting', null, true),
    (error) => error instanceof TypeError && error.kind === 'invalid_type'
  );
});
