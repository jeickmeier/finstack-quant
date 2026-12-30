/**
 * The `*Table` exports turn a plain result object into the `TableEnvelope`
 * Python's `to_dataframe` reads (Rust `to_table`): the columns in order, one
 * row per result row, and each cell the result's own value. Risk ladders use
 * live valuations. Other results use `valuations_parity.golden.json`.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, scenarios, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const golden = JSON.parse(
  readFileSync(new URL('./valuations_parity.golden.json', import.meta.url), 'utf8')
);
const { instruments } = valuations;

/** Column name -> values, in table order. */
const columns = (table) =>
  Object.fromEntries(table.columns.map((column) => [column.name, column.data.values]));

test('riskLadder accepts percentage shifts and reports derivatives per spot unit', () => {
  const equity = instruments.Equity.example();
  const market = new core.MarketContext();
  try {
    const spot = 200;
    market.insertPrice('AAPL-SPOT', spot, 'USD');
    const reprice = (pct) => {
      const operation = { kind: 'equity_price_pct', ids: ['AAPL-SPOT'], pct };
      const shifted = scenarios.applyScenario(
        JSON.stringify({ id: 'equity', operations: [operation] }),
        market.toJson(),
        '2025-01-02'
      );
      return equity.price(JSON.stringify(shifted.market), '2025-01-02');
    };
    const ladder = instruments.riskLadder(reprice, spot, new Float64Array([5, -5, 0]));
    assert.equal(ladder.instrument_id, equity.id);
    assert.equal(ladder.as_of, '2025-01-02');
    assert.equal(ladder.currency, 'USD');
    assert.equal(ladder.shock_unit, 'percent');
    assert.equal(ladder.step, 0.1);
    assert.deepEqual(ladder.shock, [-5, 0, 5]);
    assert.deepEqual(ladder.pnl, [-1000, 0, 1000]);
    const cells = columns(instruments.riskLadderTable(ladder));
    assert.throws(() => instruments.riskLadderTable({ ...ladder, gamma: [] }), {
      kind: 'validation',
    });
    assert.throws(() => instruments.riskLadderTable({ ...ladder, shock_unit: 'bp' }), {
      kind: 'validation',
    });
    assert.deepEqual(cells.instrument_id, Array(3).fill(equity.id));
    assert.deepEqual(cells.as_of, Array(3).fill('2025-01-02'));
    assert.deepEqual(cells.currency, Array(3).fill('USD'));
    assert.deepEqual(cells.shock_unit, Array(3).fill('percent'));
    assert.deepEqual(cells.shock, [-5, 0, 5]);
    assert.deepEqual(cells.step, [0.1, 0.1, 0.1]);
    assert.deepEqual(cells.spot, [190, 200, 210]);
    assert.deepEqual(cells.pv, [19000, 20000, 21000]);
    assert.deepEqual(cells.pnl, [-1000, 0, 1000]);
    assert.ok(cells.delta.every((d) => Math.abs(d - 100) < 1e-8));
    assert.ok(cells.gamma.every((g) => Math.abs(g) < 1e-8));
    const envelope = JSON.parse(equity.toJson());
    envelope.instrument.spec.id = 'OTHER';
    const other = instruments.Equity.fromJson(JSON.stringify(envelope));
    try {
      const alternate = other.price(market.toJson(), '2025-01-02');
      assert.throws(
        () => instruments.riskLadder((pct) => (pct === 0 ? reprice(0) : alternate), spot),
        { kind: 'validation' }
      );
    } finally {
      other.free();
    }
  } finally {
    market.free();
    equity.free();
  }
});

test('riskLadder defaults to bp and permits a local step independent of the grid', () => {
  const bond = instruments.Bond.example();
  const market = new core.MarketContext();
  try {
    const curve = core.DiscountCurve.flat(bond.discountCurveId, '2025-01-02', 0.04, 'act_365f');
    market.insert(curve);
    curve.free();
    const reprice = (bp) => {
      const operation = {
        kind: 'curve_parallel_bp',
        curve_kind: 'discount',
        curve_id: bond.discountCurveId,
        bp,
      };
      const shifted = scenarios.applyScenario(
        JSON.stringify({ id: 'rates', operations: [operation] }),
        market.toJson(),
        '2025-01-02'
      );
      return bond.price(JSON.stringify(shifted.market), '2025-01-02');
    };
    // Offline 48-digit Decimal ACT/365F DCF of $21,250 coupons and $1m
    // principal on QuantLib US settlement dates. Allow cancellation in USD.
    const check = (actual, expected) => {
      for (const [column, values] of Object.entries(expected)) {
        assert.equal(actual[column].length, values.length);
        values.forEach((target, index) => {
          const value = actual[column][index];
          assert.ok(Number.isFinite(value) && Math.abs(value - target) < 1e-8, column);
        });
      }
    };
    const ladder = instruments.riskLadder(reprice);
    assert.deepEqual(ladder.spot, Array(9).fill(null));
    const grid = columns(instruments.riskLadderTable(ladder));
    assert.deepEqual(grid.shock, [-50, -25, -10, -5, 0, 5, 10, 25, 50]);
    assert.deepEqual(grid.shock_unit, Array(9).fill('bp'));
    assert.deepEqual(grid.step, Array(9).fill(1));
    assert.deepEqual(grid.spot, Array(9).fill(null));
    const custom = instruments.riskLadder(reprice, null, [-5, 0, 5], 5);
    const cells = columns(instruments.riskLadderTable(custom));
    assert.deepEqual(cells.step, [5, 5, 5]);
    check(grid, {
      pv: [
        1074647.0297402258, 1054682.765272209, 1042905.9650097549, 1039013.551823957,
        1035137.611353798, 1031278.071638866, 1027434.8610372253, 1016002.4922400833,
        997268.5312495326,
      ],
      pnl: [
        39509.41838642788, 19545.15391841099, 7768.353655956915, 3875.9404701590724, 0.0,
        -3859.539714931969, -7702.7503165725875, -19135.119113714736, -37869.08010426537,
      ],
      delta: [
        -807.0759261734464, -790.1272881784461, -780.1348186524789, -776.8330577531513,
        -773.5457208805548, -770.2727441971982, -767.0140641499783, -757.3231725332621,
        -741.4517691468868,
      ],
      gamma: [
        0.6853960556335602, 0.6705497836068136, 0.6617988097976226, 0.6589076018701441,
        0.6560291899639181, 0.653163517073795, 0.6503105264495318, 0.6418270844691164,
        0.6279364362163208,
      ],
    });
    check(cells, {
      pv: [1039013.551823957, 1035137.611353798, 1031278.071638866],
      pnl: [3875.9404701590724, 0.0, -3859.539714931969],
      delta: [-776.8353655956914, -773.5480185091042, -770.2750316572588],
      gamma: [0.658908625550779, 0.656030209084146, 0.6531645316540082],
    });
  } finally {
    market.free();
    bond.free();
  }
});

test('riskLadder preserves exceptions and rejects invalid callbacks and host inputs', () => {
  const { riskLadder } = instruments;
  const failure = new Error('missing quote');
  const fail = () => {
    throw failure;
  };
  assert.throws(
    () => riskLadder(fail),
    (error) => error === failure
  );
  for (const reprice of [null, async () => 1, () => Promise.resolve(1), () => 1]) {
    assert.throws(() => riskLadder(reprice), { kind: 'invalid_type' });
  }
  assert.throws(() => riskLadder(() => ({})), { kind: 'validation' });
  assert.throws(() => riskLadder(fail, '100'), { kind: 'invalid_type' });
  assert.throws(() => riskLadder(fail, null, ['0']), { kind: 'invalid_type' });
  assert.throws(() => riskLadder(fail, null, [0], false), { kind: 'invalid_type' });
  assert.throws(() => riskLadder(fail, null, [0, 0]), { kind: 'validation' });
  assert.throws(() => riskLadder(fail, 200, [-99], 1), { kind: 'validation' });
});

test('bondFutureBasisTable has one row per deliverable', () => {
  const { basis } = golden.bond_future_basis.cases[0];
  const cells = columns(instruments.bondFutureBasisTable(basis));
  assert.deepEqual(Object.keys(cells), [
    'bond_id',
    'clean_price',
    'dirty_price',
    'conversion_factor',
    'invoice_price',
    'gross_basis',
    'carry',
    'net_basis',
    'implied_repo',
    'is_ctd',
  ]);
  assert.deepEqual(
    cells.bond_id,
    basis.rows.map((row) => row.bond_id)
  );
  assert.deepEqual(
    cells.is_ctd,
    basis.rows.map((row) => row.is_ctd)
  );
});

test('bondWorkoutLadderTable has one row per exit', () => {
  const { ladder } = golden.bond_workout_ladder.cases[0];
  const table = instruments.bondWorkoutLadderTable(ladder);
  const cells = columns(table);
  assert.deepEqual(Object.keys(cells), [
    'date',
    'kind',
    'redemption_price_pct',
    'redemption_amount',
    'currency',
    'make_whole',
    'yield_rate',
    'i_spread',
    'is_worst',
  ]);
  assert.equal(table.row_count, ladder.rows.length);
  assert.deepEqual(
    cells.kind,
    ladder.rows.map((row) => row.kind)
  );
  assert.deepEqual(
    cells.is_worst,
    ladder.rows.map((row) => row.is_worst)
  );
  assert.deepEqual(
    cells.yield_rate,
    ladder.rows.map((row) => row.yield_rate)
  );
  assert.deepEqual(
    cells.redemption_amount,
    ladder.rows.map((row) => Number(row.redemption_amount.amount))
  );
  assert.equal(table.columns.find((column) => column.name === 'make_whole').data.type, 'boolean');
});

test('bondQuoteSetTable is one row, a quote that does not apply null', () => {
  const { quotes } = golden.compute_quotes.cases[0];
  const table = instruments.bondQuoteSetTable(quotes);
  assert.equal(table.row_count, 1);
  assert.deepEqual(
    columns(table),
    Object.fromEntries(Object.entries(quotes).map(([name, value]) => [name, [value]]))
  );
});

test('convertibleSpotLadderTable has one row per share price', () => {
  const ladder = golden.convertible_spot_ladder.supplied;
  const cells = columns(instruments.convertibleSpotLadderTable(ladder));
  assert.deepEqual(Object.keys(cells), Object.keys(ladder.rows[0]));
  for (const name of Object.keys(cells)) {
    assert.deepEqual(
      cells[name],
      ladder.rows.map((row) => row[name]),
      name
    );
  }
});

test('poolReportTable stacks obligor, industry and rating rows', () => {
  const { report } = golden.structured.pool_report;
  const cells = columns(instruments.poolReportTable(report));
  const rows = [
    ...report.by_obligor.map((row) => ['obligor', row]),
    ...report.by_industry.map((row) => ['industry', row]),
    ...report.by_rating.map((row) => ['rating', row]),
  ];
  assert.deepEqual(Object.keys(cells), [
    'dimension',
    'key',
    'balance',
    'currency',
    'balance_pct',
    'asset_count',
  ]);
  assert.deepEqual(
    cells.dimension,
    rows.map(([dimension]) => dimension)
  );
  assert.deepEqual(
    cells.key,
    rows.map(([, row]) => row.key)
  );
  assert.deepEqual(
    cells.balance_pct,
    rows.map(([, row]) => row.balance_pct)
  );
  assert.deepEqual(
    cells.asset_count.map(Number),
    rows.map(([, row]) => row.asset_count)
  );
});

test('a table export rejects an object that is not its result', () => {
  for (const table of [
    instruments.bondFutureBasisTable,
    instruments.bondWorkoutLadderTable,
    instruments.bondQuoteSetTable,
    instruments.convertibleSpotLadderTable,
    instruments.poolReportTable,
  ]) {
    assert.throws(
      () => table({}),
      (error) => error.kind === 'validation'
    );
  }
});
