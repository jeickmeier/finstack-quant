import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { runInNewContext } from 'node:vm';
import init, { core, models, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const market = {
  spot: 100,
  strike: 100,
  rate: 0.03,
  dividend_yield: 0.01,
  volatility: 0.2,
  time_to_expiry: 1,
  option_type: 'call',
};
const grid = { type: 'times', times: [0, 0.1, 0.8, 1] };
const sample = { mode: 'sample', count: 5, seed: '18446744073709551615', payoffs: true };
const column = (table, name) => table.columns.find((col) => col.name === name).data.values;

test('GBM capture retains physical IDs and exact coordinates without mutating the pricer', () => {
  const pricer = new models.monteCarlo.EuropeanPricer(32, '11', false, false);
  const base = pricer.priceGbm(market, grid, 'USD');
  const result = pricer.priceGbm(market, grid, 'USD', sample);
  assert.deepEqual(result.estimate, base.estimate);
  assert.deepEqual(pricer.priceGbm(market, grid, 'USD'), base);
  assert.equal(result.capture.error, null);
  const paths = result.capture.paths;
  assert.equal(paths.request.seed, sample.seed);
  assert.equal(paths.paths.length, 5);
  assert.equal(paths.distribution.count, 5);
  assert.equal(models.capture.pathIsComplete(paths), false);
  const ids = paths.paths.map((p) => p.path_id);
  assert.deepEqual(
    ids,
    ids.toSorted((a, b) => a - b)
  );
  assert.deepEqual(column(paths.outcomesTable(), 'path_id'), ids);
  assert.deepEqual(column(paths.outcomesTable(), 'group'), ids);
  assert.deepEqual(
    column(paths.pointsTable(), 'time'),
    paths.paths.flatMap(() => grid.times)
  );
  assert.deepEqual(models.capture.path(paths, ids[0]), paths.paths[0]);
  assert.equal(models.capture.path(paths, 100), null);
  assert.deepEqual(models.capture.pathEventsTable(paths), paths.eventsTable());
  assert.deepEqual(column(paths.simulationTable(), 'path_id'), []);
  assert.deepEqual(models.capture.pathCashflowsTable(paths), paths.cashflowsTable());
  const restored = models.monteCarlo.monteCarloResult(JSON.stringify(result));
  assert.deepEqual(restored, result);
  assert.deepEqual(restored.capture.paths.pointsTable(), paths.pointsTable());
  const obsolete = structuredClone(result);
  obsolete.paths = obsolete.capture.paths;
  assert.throws(() => models.monteCarlo.monteCarloResult(obsolete));
  const serialized = JSON.stringify(paths);
  assert.deepEqual(models.capture.pathPointsTable(serialized), paths.pointsTable());
  assert.deepEqual(models.capture.pathOutcomesTable(structuredClone(paths)), paths.outcomesTable());
  assert.equal(Object.keys(paths).includes('pointsTable'), false);
  const dense = models.capture.pathDense(paths);
  assert.ok(dense.values instanceof Float64Array);
  assert.ok(dense.mask instanceof Uint8Array);
  assert.equal(dense.steps, 4);
  assert.equal(dense.mask.length, 20);
  assert.ok(dense.mask.every((v) => v === 1));
  assert.deepEqual(
    Array.from(dense.values),
    paths.paths.flatMap((p) => p.states)
  );
  assert.deepEqual(
    models.capture.pathTerminalValues(paths, 0),
    models.capture.pathTerminalValues(paths, paths.factors[0].name)
  );
  assert.throws(() => models.capture.pathTerminalValues(paths, 'missing'));
  assert.throws(() => models.capture.pathPointsTable({ ...paths, paths: paths.paths.slice(1) }));
  assert.throws(() => pricer.priceGbm(market, grid, 'USD', { ...sample, count: 33 }));
  pricer.free();
});

test('restoring MC diagnostics checks individual observations and estimator identities', () => {
  const pricer = new models.monteCarlo.EuropeanPricer(32, '11', false, false);
  const result = pricer.priceGbm(market, grid, 'USD', sample);
  const validate = (mutate) => {
    const copy = structuredClone(result);
    mutate(copy.capture.paths.paths[0]);
    assert.throws(() => models.monteCarlo.monteCarloResult(JSON.stringify(copy)));
  };
  validate((row) => row.states[0]++);
  validate((row) => row.group++);
  validate((row) => row.events[0].step++);
  validate((row) => {
    row.payoffs[row.payoffs.length - 1] = null;
  });
  validate((row) => {
    row.outcomes.path_id = 2;
  });

  const payoffs = pricer.priceGbm(market, grid, 'USD', { ...sample, states: false });
  assert.deepEqual(models.monteCarlo.monteCarloResult(payoffs), payoffs);
  const missingStep = structuredClone(payoffs);
  const first = missingStep.capture.paths.paths[0];
  first.times.splice(1, 1);
  first.payoffs.splice(1, 1);
  assert.throws(() => models.monteCarlo.monteCarloResult(missingStep));
  pricer.free();
});

test('restoring GBM paths checks each PV, settlement and payment even with unchanged summaries', () => {
  const pricer = new models.monteCarlo.EuropeanPricer(32, '11', false, false);
  const price = (options) => pricer.priceGbm(market, grid, 'USD', { ...sample, ...options });
  const reject = (result, mutate) => {
    const copy = structuredClone(result);
    mutate(copy.capture.paths.paths);
    assert.throws(() => models.monteCarlo.monteCarloResult(JSON.stringify(copy)));
    assert.throws(() => models.capture.pathOutcomesTable(copy.capture.paths));
  };
  const swapPvs = ([a, b]) => {
    assert.notEqual(a.pv, b.pv);
    [a.pv, b.pv] = [b.pv, a.pv];
  };
  const result = price();
  reject(result, swapPvs);
  assert.equal(result.capture.paths.paths[0].cashflows.length, 1);
  reject(result, ([row]) => {
    row.cashflows[0].amount.amount = '42';
  });
  reject(result, ([row]) => {
    row.cashflows[0].discount_factor = 0.8;
  });
  const scalars = price({ states: false, payoffs: false, events: false, cashflows: false });
  assert.deepEqual(models.monteCarlo.monteCarloResult(scalars), scalars);
  assert.deepEqual(scalars.capture.paths.outcomesTable(), result.capture.paths.outcomesTable());
  reject(scalars, swapPvs);
  pricer.free();
});

test('full exports deliver ordered chunks from one execution and isolate consumer errors', () => {
  const pricer = new models.monteCarlo.EuropeanPricer(100001, '11', false, false);
  const collect = () =>
    pricer.priceGbm(market, { type: 'times', times: [0, 1] }, 'USD', {
      mode: 'all',
      states: false,
      events: false,
      cashflows: false,
    });
  assert.throws(collect, /budget|100000/);
  let next = 0;
  let calls = 0;
  const result = models.capture.withPathChunks((chunk) => {
    calls++;
    assert.equal(chunk.chunk_start, next);
    if (calls === 1) {
      assert.equal(chunk.distribution.population, 'export_chunk');
      assert.equal(models.capture.pathIsComplete(chunk), false);
      assert.deepEqual(
        column(chunk.outcomesTable(), 'pv'),
        chunk.paths.map((p) => p.pv)
      );
    }
    for (const p of chunk.paths) {
      assert.equal(p.path_id, next++);
      assert.equal(p.states.length, 0);
      assert.ok(Number.isFinite(p.pv));
    }
  }, collect);
  assert.equal(result.capture.error, null);
  assert.ok(calls > 1);
  assert.equal(result.capture.streamed_paths, 100001);
  assert.equal(result.capture.streamed_paths, next);
  assert.equal(result.capture.paths, null);
  assert.throws(collect, /budget|100000/);
  pricer.free();

  assert.throws(() => models.capture.withPathChunks(null, collect), TypeError);
  const small = new models.monteCarlo.EuropeanPricer(8, '7', false, false);
  const price = () => small.priceGbm(market, grid, 'USD', { mode: 'all' });
  const failed = models.capture.withPathChunks(() => {
    throw new Error('consumer closed');
  }, price);
  const full = price();
  assert.deepEqual(failed.estimate, full.estimate);
  assert.match(failed.capture.error, /delivery failed/);
  assert.equal(failed.capture.paths, null);
  assert.ok(models.capture.pathIsComplete(full.capture.paths));
  small.free();
});

test('chunk callbacks reject async results without leaking rejected promises', async () => {
  const pricer = new models.monteCarlo.EuropeanPricer(8, '7', false, false);
  const price = () => pricer.priceGbm(market, grid, 'USD', { mode: 'all' });
  const base = price();
  const { withPathChunks } = models.capture;
  let starts = 0;
  const asyncCallback = async () => {
    starts++;
    throw new Error('must never start');
  };
  const failed = withPathChunks(asyncCallback, price);
  assert.deepEqual(failed.estimate, base.estimate);
  assert.match(failed.capture.error, /asynchronous/);
  assert.equal(failed.capture.streamed_paths, 0);
  assert.throws(() => withPathChunks(() => {}, asyncCallback), TypeError);
  assert.equal(starts, 0);

  for (const pending of [
    () => Promise.resolve(),
    () => Promise.reject(new Error('rejected')),
    () => runInNewContext("Promise.reject(new Error('foreign promise'))"),
    () => ({ then: (_, reject) => reject(new Error('rejected thenable')) }),
  ]) {
    let called = 0;
    const callback = () => {
      called++;
      return pending();
    };
    const result = withPathChunks(callback, price);
    assert.match(result.capture.error, /asynchronous/);
    assert.equal(result.capture.streamed_paths, 0);
    assert.equal(result.capture.paths, null);
    assert.deepEqual(result.estimate, base.estimate);
    assert.throws(() => withPathChunks(() => {}, callback), TypeError);
    assert.equal(called, 2);
  }
  // A leaked rejection fails node:test on the turn following the synchronous call.
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(withPathChunks(() => {}, price).capture.streamed_paths, 8);
  pricer.free();
});

test('direct and wrapped generator callbacks never count as delivered chunks or completed prices', () => {
  const pricer = new models.monteCarlo.EuropeanPricer(8, '7', false, false);
  const price = () => pricer.priceGbm(market, grid, 'USD', { mode: 'all' });
  const base = price();
  const { withPathChunks } = models.capture;
  let starts = 0;
  function* callback() {
    yield starts++;
  }
  async function* asyncCallback() {
    yield starts++;
  }
  for (const generator of [
    callback,
    asyncCallback,
    runInNewContext('(function* () { yield 1; })'),
    runInNewContext('(async function* () { yield 1; })'),
  ]) {
    for (const deferred of [generator, () => generator()]) {
      const result = withPathChunks(deferred, price);
      assert.deepEqual(result.estimate, base.estimate);
      assert.match(result.capture.error, /generator/);
      assert.equal(result.capture.streamed_paths, 0);
      assert.equal(result.capture.paths, null);
      assert.throws(() => withPathChunks(() => {}, deferred), {
        name: 'TypeError',
        message: /price.*generator/,
      });
    }
  }
  assert.equal(starts, 0);
  assert.equal(withPathChunks(() => {}, price).capture.streamed_paths, 8);
  pricer.free();
});

test('nested prices and subsequent failures cannot append to the first export', () => {
  const pricer = new models.monteCarlo.EuropeanPricer(8, '11', false, false);
  const price = () => pricer.priceGbm(market, grid, 'USD', { mode: 'all' });
  const { withPathChunks } = models.capture;
  const outer = [];
  const inner = [];
  const result = withPathChunks((chunk) => {
    outer.push(...chunk.paths.map((p) => p.path_id));
    assert.equal(price().capture.paths.paths.length, 8);
    const nested = withPathChunks((part) => inner.push(...part.paths.map((p) => p.path_id)), price);
    assert.equal(nested.capture.streamed_paths, 8);
  }, price);
  assert.equal(result.capture.error, null);
  assert.equal(result.capture.streamed_paths, 8);
  assert.deepEqual(outer, [0, 1, 2, 3, 4, 5, 6, 7]);
  assert.deepEqual(inner, outer);
  let attempts = 0;
  const failed = withPathChunks(
    () => {
      attempts++;
      throw new Error('closed');
    },
    () => {
      assert.match(price().capture.error, /delivery failed/);
      return price();
    }
  );
  assert.ok(failed.capture.error);
  assert.equal(failed.capture.streamed_paths, 0);
  assert.equal(attempts, 1);
  pricer.free();
});

test('Heston and paired Asian capture preserve full-sample pricing and coordinates', () => {
  const contract = { ...market };
  delete contract.volatility;
  const heston = { v0: 0.04, kappa: 2, theta: 0.04, vol_of_vol: 0.3, rho: -0.7 };
  const controls = {
    time_grid: grid,
    num_paths: 32,
    seed: '7',
    currency: 'USD',
    antithetic: false,
    use_parallel: false,
  };
  const price = (settings) => models.monteCarlo.priceHeston(contract, heston, settings);
  const observed = price({ ...controls, capture: sample });
  assert.deepEqual(observed.estimate, price(controls).estimate);
  assert.equal(observed.capture.paths.factors.length, 2);
  assert.equal(models.capture.pathDense(observed.capture.paths).values.length, 40);
  const asian = new models.monteCarlo.PathDependentPricer(32, '7', false, true);
  const settings = {
    time_grid: grid,
    averaging: 'geometric',
    history: [],
    fixings: [
      { step: 2, multiplier: 1 },
      { step: 3, multiplier: 1 },
    ],
  };
  const paired = asian.priceAsian(market, settings, 'USD', sample);
  assert.deepEqual(paired.estimate, asian.priceAsian(market, settings, 'USD').estimate);
  assert.equal(paired.capture.paths.num_paths_total, 64);
  for (const p of paired.capture.paths.paths) {
    assert.equal(p.partner, p.path_id ^ 1);
    assert.equal(p.group, Math.floor(p.path_id / 2));
    assert.equal(p.antithetic, p.path_id % 2 === 1);
  }
  const ten = new models.monteCarlo.PathDependentPricer(5, '7', false, true);
  const subset = ten.priceAsian(market, settings, 'USD', { mode: 'sample', count: 3, seed: '17' });
  const legs = subset.capture.paths.paths;
  assert.deepEqual(
    legs.map((p) => p.path_id),
    [2, 3, 5]
  );
  assert.deepEqual(
    legs.map((p) => p.partner),
    [3, 2, 4]
  );
  ten.free();
  asian.free();
});

test('typed, JSON and prepared routes expose the same actual lattice window', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_equity.json',
        import.meta.url
      )
    )
  );
  const json = JSON.stringify(fixture.instrument);
  const marketJson = JSON.stringify(fixture.market);
  const prepared = new valuations.instruments.ParsedInstrument(json);
  const equity = valuations.instruments.EquityOption.fromJson(json);
  const context = core.MarketContext.fromJson(marketJson);
  const options = { capture: { tree: { start_step: 2, levels: 3 } } };
  const args = [fixture.as_of, 'black76', [], options];
  const base = equity.price(marketJson, fixture.as_of, 'black76');
  const typed = equity.price(marketJson, ...args);
  assert.deepEqual(typed.value, base.value);
  assert.equal(typed.capture.error, null);
  const tree = typed.capture.tree;
  assert.deepEqual(
    valuations.instruments.priceInstrument(json, marketJson, ...args).capture.tree,
    tree
  );
  assert.deepEqual(prepared.price(context, ...args).capture.tree, tree);
  assert.equal(tree.start_step, 2);
  assert.equal(tree.end_step, 4);
  assert.equal(tree.truncated, true);
  assert.deepEqual([...new Set(column(tree.nodesTable(), 'step'))], [2, 3, 4]);
  assert.deepEqual([...new Set(column(tree.edgesTable(), 'step'))], [2, 3]);
  const nodes = tree.nodesTable();
  for (const name of ['cash_discount_factor', 'call_friction', 'call_probability', 'recovery']) {
    assert.deepEqual(
      column(nodes, name),
      tree.nodes.map((node) => node[name] ?? null)
    );
  }
  assert.deepEqual(
    column(tree.edgesTable(), 'log_probability'),
    tree.edges.map((edge) => edge.log_probability ?? null)
  );
  assert.deepEqual(tree.eventsTable(), models.capture.treeEventsTable(tree));
  const restored = models.capture.pricingCapture(JSON.stringify(typed.capture));
  assert.deepEqual(restored.tree.nodesTable(), tree.nodesTable());
  const broken = structuredClone(typed.capture);
  broken.tree.edges[0].child = 1000000;
  assert.throws(() => models.capture.pricingCapture(broken));
  const missingSibling = structuredClone(tree);
  missingSibling.edges.shift();
  missingSibling.edges[0].probability = 1;
  missingSibling.edges[0].log_probability = 0;
  assert.throws(() => models.capture.treeEdgesTable(missingSibling));
  assert.deepEqual(JSON.parse(valuations.valuationResultToJson(typed)), typed);
  assert.throws(() =>
    equity.price(marketJson, fixture.as_of, 'black76', [], {
      capture: { tree: { levels: 0 } },
    })
  );
  assert.throws(
    () => prepared.metricValues(context, fixture.as_of, ['delta'], 'black76', options),
    /capture/i
  );
  assert.throws(
    () =>
      valuations.instruments.standardOptionGreeks(
        json,
        marketJson,
        fixture.as_of,
        'black76',
        options
      ),
    /capture/i
  );
  prepared.free();
  equity.free();
  context.free();
});
