// Self-contained fixture loaders and exact risk comparators for WASM facade tests.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';

const data = new URL('../../../finstack-quant/analytics/tests/data/', import.meta.url);
const support = new URL('../../../finstack-quant/analytics/benches/support/', import.meta.url);

export const digest = (value) => createHash('sha256').update(value).digest('hex');

export const manifest = JSON.parse(readFileSync(new URL('risk_v2_manifest.json', data)));
assert.equal(manifest.version, 2);

function sheet(name) {
  const bytes = readFileSync(new URL(name, support));
  assert.equal(digest(bytes), manifest.seed_sha256[name], name);
  return bytes.toString('utf8').trimEnd().split('\n');
}

export function number(text) {
  if (typeof text === 'number') return text;
  if (text === 'inf') return Infinity;
  if (text === '-inf') return -Infinity;
  if (text === 'nan') return NaN;
  assert.equal(typeof text, 'string');
  assert.match(text, /^-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?$/);
  const value = Number(text);
  assert.ok(Number.isFinite(value));
  return value;
}

export function wordValue(word) {
  assert.match(word, /^[0-9a-f]{16}$/);
  return Buffer.from(word, 'hex').readDoubleBE();
}

export const dates = (opening, n) =>
  Array.from({ length: n + 1 }, (_, i) =>
    new Date(Date.parse(opening) + 86400000 * i).toISOString().slice(0, 10)
  );

export function fixture(file) {
  const bytes = readFileSync(new URL(file, data));
  assert.equal(digest(bytes), manifest.sha256[file], file);
  return bytes.toString('utf8');
}

function csv(file) {
  const bytes = readFileSync(new URL(file, data));
  assert.equal(digest(bytes), manifest.legacy_sha256[file], file);
  return bytes.toString('utf8');
}

function columns(text, count, read) {
  const rows = text
    .trimEnd()
    .split('\n')
    .map((line) => {
      const fields = line.split(',');
      assert.equal(fields.length, 2);
      return fields.map(read);
    });
  assert.equal(rows.length, count);
  return [rows.map((row) => row[0]), rows.map((row) => row[1])];
}

function revisedSharpe(name, sharpe) {
  const revised = new Map();
  const legacy = manifest.operations.legacy.includes(name);
  const rows = fixture(legacy ? 'risk_v2_changes.csv' : 'risk_v2_seed_changes.csv')
    .trimEnd()
    .split('\n');
  assert.equal(rows.length, legacy ? 1086 : 4183);
  for (const row of rows) {
    const fields = row.split(',');
    assert.equal(fields.length, 4);
    const [id, index, oldWord, newWord] = fields;
    assert.ok(Object.hasOwn(manifest.changes, id));
    if (id !== name) continue;
    const i = number(index);
    assert.ok(Number.isSafeInteger(i) && !revised.has(i));
    assert.equal(sharpe[i], wordValue(oldWord));
    assert.notEqual(oldWord, newWord);
    revised.set(i, wordValue(newWord));
  }
  assert.equal(revised.size, manifest.changes[name]);
  return sharpe.map((x, i) => revised.get(i) ?? x);
}

export function seedCases() {
  const words = [...sheet('seed17_1.hex'), ...sheet('seed17_2.hex')];
  const targets = [1, 2, 3, 4]
    .flatMap((i) => sheet(`daily_w63_${i}.csv`))
    .map((line) => {
      const fields = line.split(',');
      assert.equal(fields.length, 2);
      return fields.map(number);
    });
  assert.equal(words.length, 40000);
  assert.equal(targets.length, 39938);
  assert.equal(
    digest(`${words.join('\n')}\n`),
    '97e906c70234961b5ada1dbf626576971acb7480bd649ac770a1d14d25c38dc7'
  );
  const sharpe = targets.map((x) => x[0]);
  const revised = revisedSharpe('seed17', sharpe);
  const inputs = words.map(wordValue);
  const grid = dates('2020-01-01', 40000);
  return [2500, 10000].map((n) => ({
    name: `seed17_${n}`,
    width: 63,
    cash: 0.02,
    grid: grid.slice(0, n + 1),
    series: [inputs.slice(0, n)],
    labels: ['X'],
    frequency: 'daily',
    ticker: 0,
    dates: grid.slice(63, n + 1),
    sharpe: sharpe.slice(0, n - 62),
    sharpe_v2: revised.slice(0, n - 62),
    volatility: targets.slice(0, n - 62).map((x) => x[1]),
  }));
}

export function history(name) {
  assert.ok(manifest.operations.legacy.includes(name));
  const price = name === 'price_10000';
  const grid = price ? dates('2000-01-01', 9999) : dates('2024-12-31', 252);
  const width = price ? 63 : 60;
  const series = price
    ? columns(csv('rolling_prices.csv'), 10000, number)
    : columns(fixture('w60_inputs.csv'), 252, wordValue);
  const [sharpe, volatility] = price
    ? columns(csv('rolling_price_targets.csv'), 9937, number)
    : columns(csv('rolling_w60.csv'), 193, number);
  const c = {
    name,
    width,
    cash: 0.02,
    grid,
    series,
    labels: price ? ['ASSET', 'BENCH'] : ['bench', 'benchmark'],
    frequency: 'daily',
    ticker: 0,
    dates: grid.slice(width),
    sharpe,
    volatility,
  };
  c.sharpe_v2 = revisedSharpe(name, sharpe);
  if (price) {
    c.price_return_hashes = [
      'e4004b75a5a45e7017f4e566eda222ba3323cf4e2d27476e54ee470a6b4c9af1',
      '7015528fe78cbb7bb23fb081173d18f2885b3cb9b7054a9e11c3f440003741d3',
    ];
    c.price_returns = columns(fixture('price_returns.csv'), 9999, wordValue);
  }
  return c;
}

export function evictionCases() {
  const rows = sheet('eviction.csv').slice(1);
  assert.equal(rows.length, 68);
  assert.equal(new Set(rows.map((row) => row.split(',')[0])).size, 68);
  return rows.map((line) => {
    assert.equal(line.split(',').length, 8);
    const [name, width, cash, opening, raw, labels, s, v] = line.split(',');
    const xs = raw.split('|').map(number);
    const c = {
      name,
      width: number(width),
      cash: number(cash),
      grid: dates(opening, xs.length),
      series: [xs],
      labels: ['X'],
      frequency: 'daily',
      ticker: 0,
      dates: labels.split('|'),
      sharpe: s.split('|').map(number),
      volatility: v.split('|').map(number),
    };
    if (name === 'w4_cash' || name === 'w63_cash') c.sharpe_v2 = revisedSharpe(name, c.sharpe);
    return c;
  });
}

export function panelSpec(c) {
  const spec = {
    dates: c.grid,
    kind: c.price_return_hashes ? 'prices' : 'returns',
    ticker_names: c.labels,
    series: c.series.map((xs) => xs.map((x) => (x === 'nan' ? NaN : x))),
    frequency: c.frequency,
  };
  if (c.name === 'w60_252') spec.benchmark_ticker = 'benchmark';
  if (c.price_return_hashes) spec.benchmark_ticker = 'BENCH';
  return spec;
}

export function wordBytes(xs) {
  const bytes = Buffer.alloc(xs.length * 8);
  for (let i = 0; i < xs.length; i++) {
    assert.equal(typeof xs[i], 'number');
    bytes.writeDoubleBE(xs[i], i * 8);
  }
  return bytes;
}

export function wordHash(xs) {
  return digest(wordBytes(xs));
}

export function checkPanel(panel, c) {
  const wire = JSON.parse(typeof panel === 'string' ? panel : panel.toJson());
  assert.deepEqual(wire.price_dates, c.grid);
  assert.deepEqual(wire.ticker_names, c.labels);
  assert.equal(wire.frequency, c.frequency);
  assert.equal(wire.returns.length, c.series.length);
  if (c.name === 'w60_252' || c.price_return_hashes) assert.equal(wire.benchmark_idx, 1);
  return c.series.map((col, i) => {
    if (c.price_return_hashes) {
      assert.deepEqual(wire.return_spans[i], { start: 0, end: c.grid.length - 1 });
      const h = wordHash(wire.returns[i]);
      assert.equal(h, c.price_return_hashes[i]);
      return h;
    }
    const start = col.findIndex((x) => x !== null);
    const end = col.findLastIndex((x) => x !== null) + 1;
    assert.deepEqual(wire.return_spans[i], { start, end });
    const h = wordHash(wire.returns[i]);
    assert.equal(h, wordHash(col.slice(start, end)));
    return h;
  });
}

const wordView = new DataView(new ArrayBuffer(8));
const unit = 1n << 1074n;
function normalMagnitude(value) {
  wordView.setFloat64(0, Math.abs(value));
  const bits = wordView.getBigUint64(0);
  const leading = 1n << 52n;
  return (leading | (bits & (leading - 1n))) << ((bits >> 52n) - 1n);
}

export function matchesRisk(x, y, tiny = false) {
  if (typeof x !== 'number' || typeof y !== 'number') return false;
  if (Object.is(x, y)) return true;
  if (!Number.isFinite(x) || !Number.isFinite(y) || x < 0 !== y < 0) return false;
  if (Math.min(Math.abs(x), Math.abs(y)) < 2.2250738585072014e-308) return false;
  const actual = normalMagnitude(x);
  const target = normalMagnitude(y);
  const delta = actual > target ? actual - target : target - actual;
  return withinRiskLimit(delta, target, unit, Math.abs(y), tiny);
}

export function withinRiskLimit(delta, target, denominator, magnitude, tiny = false) {
  if (tiny && delta * 10n ** 32n > 2n * denominator) return false;
  if (magnitude < 1e-12 || magnitude > 1e16) return delta * 10n ** 15n < 4n * target;
  return magnitude < 0.01
    ? delta * 10n ** 14n < 3n * denominator
    : delta * 10n ** 12n < denominator;
}

export function checkSeries(series, c, metric) {
  assert.equal(series.value_column, metric);
  assert.deepEqual(series.dates, c.dates);
  const xs = series.values;
  assert.equal(xs.length, c[metric].length);
  assert.equal(xs.length, c.dates.length);
  const revised = metric === 'sharpe' && c.sharpe_v2 !== undefined;
  if (revised) assert.equal(c.sharpe_v2.length, xs.length);
  for (let i = 0; i < xs.length; i++) {
    const x = xs[i];
    const y = number(c[metric][i]);
    const tiny = c.name === 'w3_tiny' && metric === 'sharpe';
    const historical = matchesRisk(x, y, tiny);
    const expected = historical && revised ? number(c.sharpe_v2[i]) : y;
    if (!historical || (revised && !matchesRisk(x, expected, tiny))) {
      assert.fail(`${c.name} ${metric} ${c.dates[i]}: ${x} vs ${expected}`);
    }
  }
}
