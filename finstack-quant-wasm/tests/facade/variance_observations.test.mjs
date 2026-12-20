import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const { priceInstrument, instrumentCashflows } = valuations.instruments;
const root = new URL('../../../finstack-quant/valuations/tests/', import.meta.url);

function fixture(kind) {
  const inputs = JSON.parse(
    readFileSync(new URL('fixtures/variance_observations_host.json', root))
  );
  const contract = JSON.parse(
    readFileSync(new URL(`instruments/json_examples/${kind}.json`, root))
  );
  Object.assign(contract.instrument.spec, inputs.terms);
  return { ...inputs, contract };
}

for (const kind of ['variance_swap', 'fx_variance_swap']) {
  test(`${kind} settles the released claim without spot, carry or volatility`, () => {
    const { contract, market, expected } = fixture(kind);
    const result = priceInstrument(contract, market, '2025-01-08', 'discounting', [
      'variance_expected',
      'variance_realized',
      'variance_vega',
      'vega',
      'dv01',
      'bucketed_dv01',
    ]);
    assert.ok(Math.abs(Number(result.value.amount) - expected.pv) < 1e-8);
    assert.ok(Math.abs(result.measures.variance_expected - expected.variance) < 1e-15);
    assert.ok(Math.abs(result.measures.variance_realized - expected.variance) < 1e-15);
    assert.equal(result.measures.variance_vega, 0);
    assert.equal(result.measures.vega, 0);
    for (const key of ['dv01', 'bucketed_dv01', 'bucketed_dv01::USD-OIS::1y']) {
      assert.ok(Math.abs(result.measures[key] - expected.dv01) < 1e-9);
    }
    const { flows } = instrumentCashflows(contract, market, '2025-01-08', 'discounting');
    assert.equal(flows.length, 1);
    const [row] = flows;
    assert.equal(row.date, '2026-01-08');
    assert.equal(row.kind, 'derivative_settlement');
    assert.equal(row.currency, 'USD');
    assert.deepEqual(row.settlement_source, expected.source);
    assert.ok(Math.abs(row.amount - expected.cash) < 1e-8);
    assert.ok(Math.abs(Number(row.native_pv.amount) - expected.pv) < 1e-8);
    const due = priceInstrument(contract, market, '2026-01-08', 'discounting', []);
    assert.ok(Math.abs(Number(due.value.amount) - expected.cash) < 1e-8);
    assert.throws(
      () => priceInstrument(contract, market, '2026-01-09', 'discounting', []),
      /overdue/
    );
    const spec = contract.instrument.spec;
    spec.payment = {
      status: 'residual',
      amount: { amount: '25', currency: 'USD' },
      due: '2026-01-09',
    };
    assert.equal(
      Number(priceInstrument(contract, market, '2026-01-09', 'discounting', []).value.amount),
      25
    );
    spec.payment = { status: 'discharged', date: '2026-01-09' };
    assert.throws(
      () => priceInstrument(contract, market, '2026-01-08', 'discounting', []),
      /discharge/
    );
    assert.equal(
      Number(priceInstrument(contract, market, '2026-01-09', 'discounting', []).value.amount),
      0
    );
    assert.equal(
      instrumentCashflows(contract, market, '2026-01-09', 'discounting').flows.length,
      0
    );
  });

  test(`${kind} rolls the live mark and preserves official history`, () => {
    const { contract, market, terms, live, expected } = fixture(kind);
    const spec = contract.instrument.spec;
    Object.assign(spec, live.terms);
    const restored = core.MarketContext.fromJson({ ...market, ...live.market });
    const result = priceInstrument(contract, restored.toJson(), '2025-01-07', 'discounting', [
      'variance_expected',
      'variance_realized',
      'variance_vega',
      'theta',
    ]);
    assert.ok(Math.abs(Number(result.value.amount) - live.pv) < 1e-6);
    assert.ok(Math.abs(result.measures.theta - live.theta) < 1e-6);
    assert.ok(Math.abs(result.measures.variance_realized - live.realized) < 1e-15);
    assert.ok(Math.abs(result.measures.variance_expected - live.variance) < 1e-12);
    assert.ok(Math.abs(result.measures.variance_vega - live.variance_vega) < 1e-8);
    const series = restored.getSeries('CLOSE');
    assert.deepEqual(series.authority, expected.source.authority);
    assert.equal(series.getValueExact('2025-01-08'), 1.12);
    assert.throws(
      () => instrumentCashflows(contract, restored.toJson(), '2025-01-07', 'discounting'),
      /contingent/
    );
    assert.throws(
      () => priceInstrument(contract, restored.toJson(), '2025-01-08', 'discounting', []),
      /publication/
    );
    spec.publication = terms.publication;
    const actual = priceInstrument(contract, restored.toJson(), '2025-01-08', 'discounting', []);
    assert.ok(Math.abs(Number(actual.value.amount) - expected.cash) < 1e-8);
    series.free();
    restored.free();
  });

  test(`${kind} admits the opening move only after publication`, () => {
    const { contract, market, live } = fixture(kind);
    const spec = contract.instrument.spec;
    Object.assign(spec, live.terms, { start_date: '2025-01-07' });
    const snapshot = { ...market, ...live.market };
    for (const [phase, expected] of Object.entries(live.opening_variance)) {
      spec.publication.phase = phase;
      const result = priceInstrument(contract, snapshot, '2025-01-07', 'discounting', [
        'variance_expected',
      ]);
      assert.ok(Math.abs(result.measures.variance_expected - expected) < 1e-12);
    }
    spec.publication.phase = 'unpublished';
    assert.throws(
      () => priceInstrument(contract, snapshot, '2025-01-07', 'discounting', []),
      /unresolved opening/
    );
    spec.publication.phase = 'released';
    snapshot.series[0].observations.splice(1, 1);
    assert.throws(
      () => priceInstrument(contract, snapshot, '2025-01-07', 'discounting', []),
      /missing exact variance fixing/
    );
  });

  test(`${kind} rejects settlement with an unpublished stored close`, () => {
    const { contract, market } = fixture(kind);
    contract.instrument.spec.publication.phase = 'unpublished';
    assert.throws(
      () => instrumentCashflows(contract, market, '2025-01-08', 'discounting'),
      /no positive remaining horizon/
    );
  });

  for (const field of ['source', 'version', 'basis']) {
    test(`${kind} rejects a different ${field}`, () => {
      const { contract, market } = fixture(kind);
      market.series[0].authority[field] = 'other';
      assert.throws(
        () => priceInstrument(contract, market, '2025-01-08', 'discounting', []),
        /authority/
      );
    });
  }

  for (const index of [0, 1, 2]) {
    test(`${kind} requires exact close ${index}`, () => {
      const { contract, market } = fixture(kind);
      market.series[0].observations.splice(index, 1);
      assert.throws(
        () => priceInstrument(contract, market, '2025-01-08', 'discounting', []),
        /missing exact variance fixing/
      );
    });
  }

  for (const field of ['settlement_date', 'payment', 'publication']) {
    test(`${kind} requires explicit ${field}`, () => {
      const { contract, market } = fixture(kind);
      delete contract.instrument.spec[field];
      assert.throws(
        () => priceInstrument(contract, market, '2025-01-08', 'discounting', []),
        new RegExp(field)
      );
    });
  }

  test(`${kind} rejects official observations missing authority`, () => {
    const { contract, market } = fixture(kind);
    delete market.series[0].authority;
    const restored = core.MarketContext.fromJson(market);
    const series = restored.getSeries('CLOSE');
    assert.equal(series.authority, null);
    assert.throws(
      () => priceInstrument(contract, restored.toJson(), '2025-01-08', 'discounting', []),
      /authority/
    );
    series.free();
    restored.free();
  });
}
