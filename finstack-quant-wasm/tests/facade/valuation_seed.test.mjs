/**
 * Every payload that embeds a `ValuationResult` is plain JSON data: the
 * 64-bit Monte Carlo `seed` is a canonical decimal string, exactly as
 * `priceInstrument` returns it, and no value is a `bigint`.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core as portfolioCore, portfolio, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const golden = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/valuations/tests/golden/data/pricing/quantlib/fx_barrier_option/eurusd_up_out_call_3m_quantlib.json',
      import.meta.url
    )
  )
);
const AS_OF = '2026-04-30';
const MARKET = JSON.stringify(golden.market.data);

/** Discretely monitored barrier: its default model is Monte Carlo GBM. */
function discreteBarrier() {
  const envelope = structuredClone(golden.instrument);
  Object.assign(envelope.instrument.spec, {
    monitoring: {
      type: 'discrete',
      observation_dates: ['2026-05-29', '2026-06-30', '2026-07-30'],
    },
    monitoring_start_date: '2026-05-29',
    instrument_pricing_overrides: { model_config: { mc_paths: 256 } },
  });
  return envelope;
}

function portfolioSpec() {
  const envelope = discreteBarrier();
  return JSON.stringify({
    id: 'mc_book',
    name: 'MC book',
    base_currency: 'USD',
    as_of: AS_OF,
    entities: { E: { id: 'E', name: null, meta: {} } },
    positions: [
      {
        position_id: 'BARRIER',
        entity_id: 'E',
        instrument_id: envelope.instrument.spec.id,
        instrument_spec: envelope.instrument,
        quantity: 1,
        unit: 'units',
      },
    ],
  });
}

/** JSON paths of every `bigint` in a structured result. */
function bigintPaths(value, path = '$', out = []) {
  if (typeof value === 'bigint') {
    out.push(path);
  } else if (Array.isArray(value)) {
    value.forEach((item, i) => bigintPaths(item, `${path}[${i}]`, out));
  } else if (value && typeof value === 'object') {
    for (const [key, item] of Object.entries(value)) bigintPaths(item, `${path}.${key}`, out);
  }
  return out;
}

/** Every Monte Carlo seed in a structured result. */
function seeds(value, out = []) {
  if (Array.isArray(value)) value.forEach((item) => seeds(item, out));
  else if (value && typeof value === 'object') {
    if (value.type === 'monte_carlo' && value.data) out.push(value.data.seed);
    for (const item of Object.values(value)) seeds(item, out);
  }
  return out;
}

const SEED = /^(?:0|[1-9][0-9]{0,19})$/;

function assertPlainJson(result, label) {
  assert.deepEqual(bigintPaths(result), [], `${label}: no value may be a bigint`);
  const found = seeds(result);
  assert.ok(found.length > 0, `${label}: expected a Monte Carlo seed`);
  for (const seed of found) assert.match(seed, SEED, `${label}: seed is a decimal string`);
  assert.deepEqual(JSON.parse(JSON.stringify(result)), result, `${label}: JSON round trip`);
}

test('typed FX price returns the same valuation as priceInstrument', () => {
  const json = JSON.stringify(discreteBarrier());
  const generic = valuations.instruments.priceInstrument(
    json,
    MARKET,
    AS_OF,
    'monte_carlo_gbm',
    []
  );
  const typed = valuations.instruments.FxBarrierOption.fromJson(json).price(
    MARKET,
    AS_OF,
    'monte_carlo_gbm'
  );
  assert.equal(generic.details.type, 'monte_carlo');
  assert.match(typed.details.data.seed, SEED);
  // The default seed is a 64-bit hash: a JSON number could not carry it.
  assert.ok(BigInt(typed.details.data.seed) > BigInt(Number.MAX_SAFE_INTEGER));
  assert.deepEqual(typed.value, generic.value);
  assert.deepEqual(typed.details, generic.details);
  const extras = { capture: { paths: { mode: 'sample', count: 4, seed: '7' } }, explain: true };
  const observed = valuations.instruments.priceInstrument(
    json,
    MARKET,
    AS_OF,
    'monte_carlo_gbm',
    [],
    JSON.stringify(extras)
  );
  assert.deepEqual(observed.value, generic.value);
  assert.deepEqual(observed.details, generic.details);
  assert.equal(observed.capture.error, null);
  assert.equal(observed.capture.paths.paths.length, 4);
  assert.equal(observed.capture.paths.request.seed, '7');
  assert.ok(observed.explanation);
  assertPlainJson(observed, 'captured FX price');
  assert.deepEqual(JSON.parse(valuations.valuationResultToJson(observed)), observed);
});

test('valuationResultToJson writes the canonical JSON with an exact seed', () => {
  const json = JSON.stringify(discreteBarrier());
  const result = valuations.instruments.priceInstrument(json, MARKET, AS_OF, 'monte_carlo_gbm', []);
  const text = valuations.valuationResultToJson(result);
  assert.ok(text.includes(`"seed":"${result.details.data.seed}"`), 'seed digits are exact');
  assert.equal(valuations.valuationResultToJson(text), text);
  assert.equal(valuations.valuationResultToJson(JSON.stringify(result)), text);
  assert.throws(
    () => valuations.valuationResultToJson(text.replace(/"seed":"(\d+)"/, '"seed":$1')),
    /seed/
  );
});

test('portfolio valuation is plain JSON with decimal-string seeds', () => {
  const book = portfolio.Portfolio.fromSpec(portfolioSpec());
  const market = portfolioCore.MarketContext.fromJson(MARKET);
  try {
    const valuation = portfolio.valuePortfolio(book, market, false, []);
    assertPlainJson(valuation, 'valuePortfolio');
    const report = portfolio.valuePortfolioWithMetrics(book, market, false, []);
    assertPlainJson(report, 'valuePortfolioWithMetrics');
    assert.deepEqual(report.valuation, valuation);
    assert.deepEqual(report.metrics, portfolio.aggregateMetrics(valuation));
  } finally {
    book.free();
    market.free();
  }
});

test('scenario revaluation is plain JSON with decimal-string seeds', () => {
  const out = portfolio.applyScenarioAndRevalue(
    portfolio.Portfolio.fromSpec(portfolioSpec()),
    JSON.stringify({ id: 's', operations: [] }),
    portfolioCore.MarketContext.fromJson(MARKET)
  );
  assertPlainJson(out, 'applyScenarioAndRevalue');
  assert.equal(typeof out.report.operations_applied, 'number');
});

test('replay is plain JSON with decimal-string seeds', () => {
  const market = JSON.parse(MARKET);
  const snapshots = JSON.stringify([
    { date: AS_OF, market },
    { date: '2026-05-01', market },
  ]);
  const config = JSON.stringify({ mode: 'pv_only', attribution_method: 'parallel' });
  const replay = portfolio.replayPortfolio(
    portfolio.Portfolio.fromSpec(portfolioSpec()),
    snapshots,
    config
  );
  assertPlainJson(replay, 'replayPortfolio');
  assert.equal(replay.summary.num_steps, 2);
});
