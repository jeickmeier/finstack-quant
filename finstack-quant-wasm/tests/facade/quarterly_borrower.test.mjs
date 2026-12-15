import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';
import { runQuarterlyBorrower } from '../../examples/quarterly-borrower.mjs';

const fixture = new URL(
  '../../../finstack-quant/econ/examples/quarterly_borrower.json',
  import.meta.url
);
const binary = new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url);
await init({ module_or_path: readFileSync(binary) });

function borrowerInputs(day, target, models) {
  const spec = JSON.parse(readFileSync(fixture, 'utf8'));
  spec.decisions = spec.decisions.filter((d) => d.id === day);
  spec.targets = spec.targets.filter((t) => t.name === target);
  spec.models = models;
  spec.combinations = [];
  spec.scenarios = [];
  spec.simulation = null;
  return spec;
}

test('Juniper debt-only forecasts preserve one fit per model without macro releases', () => {
  const spec = borrowerInputs('2025-12-30', 'fcf', ['mixed', 'nardl']);
  spec.decisions[0].horizons = [0];
  spec.targets[0].interactions = [];
  spec.targets[0].dynamics = { names: ['debt'], orders: [{ p: 1, q: 0 }], seasonal: true };
  const reference = econ.forecast(spec);
  spec.releases = spec.releases.filter((r) => r.entity !== 'macro');
  const run = econ.forecast(spec);
  assert.deepEqual(run.rows, reference.rows);
  assert.ok(run.rows.every(({ point }) => Number.isFinite(point.value)));
  const fits = new Map(run.decisions[0].fits.map((fit) => [fit.model, fit.evidence]));
  assert.equal(fits.get('nardl').kind, 'dynamic');
  assert.deepEqual(fits.get('nardl').equation.order, { p: 1, q: 0 });
  assert.equal(fits.get('mixed').kind, 'panel');
  assert.ok(fits.get('mixed').random);
});

test('Juniper cash interest excludes debt before the training window', () => {
  const spec = borrowerInputs('2025-09-30', 'cash_interest', ['dynamic', 'pooled', 'within']);
  spec.decisions[0].horizons = [1];
  spec.window = 16;
  const run = econ.forecast(spec);
  assert.equal(run.decisions[0].start, 8086);
  const base = new Map(run.rows.map(({ point }) => [point.model, point.value]));
  assert.equal(base.size, 3);
  for (const model of spec.models) assert.ok(Number.isFinite(base.get(model)));
  spec.releases.find((r) => r.id === 'r0.45.60').value *= 2;
  assert.deepEqual(econ.forecast(spec).rows, run.rows);
  spec.releases.find((r) => r.id === 'r0.46.60').value *= 2;
  for (const { point } of econ.forecast(spec).rows) {
    if (point.model === 'pooled' || point.model === 'within') {
      assert.ok(Number.isFinite(point.value));
      assert.notEqual(point.value, base.get(point.model));
    }
  }
});

test('Juniper ARIMA preserves published output and cost when rates are late', () => {
  const spec = borrowerInputs('2025-10-03', 'growth', ['arima']);
  Object.assign(spec.decisions[0], { id: '2025-10-27', decision: 20388, cutoff: 20387 });
  const [base] = econ.forecast(spec).rows;
  assert.ok(Math.abs(base.level - 116599063.65760973) < 0.01);
  const rate = spec.releases.find((r) => r.id === 'q62.2');
  rate.available = 20390;
  const [delayed] = econ.forecast(spec).rows;
  assert.deepEqual(delayed.projection.drivers.at(-2), [0.0239106661, -0.0060465517]);
  assert.equal(delayed.level, base.level);
  spec.releases.find((r) => r.id === 'q62.0p').value = 0.1;
  const [edited] = econ.forecast(spec).rows;
  assert.ok(Number.isFinite(edited.level));
  assert.notEqual(edited.level, base.level);
  rate.available = 20384;
  assert.equal(econ.forecast(spec).rows[0].level, edited.level);
});

test('Juniper direct fits trace revised data and exclude late forward reviews', () => {
  const spec = borrowerInputs('2025-09-30', 'fcf', ['quantile']);
  const [decision] = spec.decisions;
  decision.horizons = [1];
  const old = spec.releases.find((r) => r.id === 'q56.0');
  spec.releases.push({ ...old, id: 'revision', available: 19911 });
  const before = econ.forecast(spec);
  old.value = -0.12;
  spec.releases.reverse();
  const after = econ.forecast(spec);
  assert.notEqual(before.rows[0].point.p10, after.rows[0].point.p10);
  assert.equal(after.rows[0].distribution, null);
  const report = after.decisions[0];
  assert.ok(report.source_ids.includes('revision') && !report.source_ids.includes(old.id));
  assert.equal(report.fits[0].evidence.kind, 'direct');
  const { lineage: direct } = report.fits[0].evidence;
  assert.ok(direct.features.flat().some((i) => direct.release_ids[i] === old.id));
  const archive = new Map(spec.releases.map((r) => [r.id, r]));
  direct.features.forEach((row, j) => {
    for (const i of row) {
      assert.ok(archive.get(direct.release_ids[i]).available <= direct.cutoffs[j]);
    }
    assert.ok(archive.get(direct.release_ids[direct.labels[j]]).available <= decision.cutoff);
  });
  Object.assign(decision, { id: '2025-08-08', slot: 'filing', cutoff: 20307, decision: 20308 });
  archive.get('r0.56.00').available = 19913;
  const late = econ.forecast(spec).decisions[0].fits[0].evidence.lineage;
  assert.equal(late.exclusions[57], 'invalid_slot');
  assert.ok(!late.calendar_rows.includes(57));
  assert.equal(late.release_ids[late.current_filing], 'r0.61.00');
});

test('issuer names survive forecast maps and JSON round trips', () => {
  const spec = borrowerInputs('2025-09-30', 'fcf', ['within']);
  spec.decisions[0].horizons = [1];
  const labels = new Map([
    ['Alder', '__proto__'],
    ['BoxCo', 'constructor'],
    ['Mill', 'toString'],
    ['Ore', '東京'],
  ]);
  // Retain all four training issuers but exclude them from the peer comparison.
  for (const row of spec.membership) {
    if (labels.has(row.entity)) row.comparable = 'other';
  }
  const original = econ.forecast(spec);
  for (const row of [...spec.membership, ...spec.releases]) {
    if (labels.has(row.entity)) row.entity = labels.get(row.entity);
  }
  const result = econ.forecast(spec);
  const { intercepts, issuer_count } = result.decisions[0].fits[0].evidence;
  const { excluded } = result.rows[0].comparison;
  assert.equal(issuer_count, 11);
  assert.equal(Object.keys(intercepts).length, issuer_count);
  for (const group of [intercepts, excluded]) {
    assert.equal(Object.getPrototypeOf(group), Object.prototype);
    assert.deepEqual(JSON.parse(JSON.stringify(group)), group);
    for (const label of labels.values()) assert.ok(Object.hasOwn(group, label));
  }
  for (const [name, label] of labels) {
    const expected = original.decisions[0].fits[0].evidence.intercepts[name];
    assert.ok(Math.abs(intercepts[label] - expected) < 1e-6);
    assert.equal(excluded[label], original.rows[0].comparison.excluded[name]);
  }
});

test('Juniper borrower forecast keeps scenarios, guidance and published outcomes distinct', () => {
  const spec = JSON.parse(readFileSync(fixture, 'utf8'));
  const report = runQuarterlyBorrower(spec);
  assert.deepEqual(report.first_errors_usd, { management: 6e6, seasonal: 8e6, supplied: 2e6 });
  assert.deepEqual(report.revised_errors_usd, { management: 7e6, seasonal: 9e6, supplied: 3e6 });
  assert.equal(report.guidance_change, -2e6);
  assert.equal(report.prescribed_weights.unattributed, 5.2e6);
  assert.equal(report.prescribed_weights.revision, 1e6);
  const { peers } = report.ebitda_margin_peers;
  assert.ok(peers.length > 0 && !peers.includes(report.issuer));
  const dynamic = report.fcf_outlook_usd.filter((r) => r.model === 'dynamic' && r.horizon === 1);
  const base = dynamic.find((r) => r.scenario === 'base');
  const stressed = dynamic.find((r) => r.scenario === 'downside');
  assert.ok(Number.isFinite(base.forecast));
  assert.ok(Number.isFinite(stressed.forecast));
  assert.equal(stressed.change_from_base, stressed.forecast - base.forecast);
  assert.ok(Number.isFinite(base.p10) && base.p10 <= base.p50 && base.p50 <= base.p90);
  assert.ok(base.negative_frequency >= 0 && base.negative_frequency <= 1);
  assert.deepEqual(
    report.q4_fcf_updates.map((r) => r.decision).filter((d) => d >= 20361),
    [20361, 20364, 20396, 20452, 20469]
  );
});
