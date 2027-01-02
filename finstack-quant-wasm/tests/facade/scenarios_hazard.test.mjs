import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { calibration, core, scenarios } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

function issuer() {
  const root = new URL('../../../finstack-quant/', import.meta.url);
  const fixture = JSON.parse(
    readFileSync(new URL('scenarios/tests/data/hazard_replay.json', root), 'utf8')
  );
  const envelope = JSON.parse(
    readFileSync(
      new URL('calibration/examples/market_bootstrap/03_single_name_hazard.json', root),
      'utf8'
    )
  );
  const source = calibration.calibrate(envelope).result.final_market;
  return { fixture, source };
}

test('horizon credit replay reprices the qualified par quotes', () => {
  const { fixture, source } = issuer();
  const result = scenarios.applyScenario(fixture.scenario, source, fixture.as_of);
  const market = core.MarketContext.fromJson(result.market);
  const curve = market.getHazard('ISSUER-A-CDS');
  try {
    assert.equal(result.report.time_roll.new_date, '2026-06-08');
    const delivery = result.report.actions[3].curve.par_spreads;
    assert.equal(delivery.length, 5);
    assert.equal(delivery.length, fixture.controls.length);
    // Independent horizon quote and survival budgets from the Rust controls.
    for (const [i, [quoteId, date, bp, survival]] of fixture.controls.entries()) {
      assert.equal(delivery[i].id, quoteId);
      assert.equal(delivery[i].pillar_date, date);
      assert.ok(Math.abs(delivery[i].delta_bp - 25) < 1e-8);
      assert.ok(Math.abs(delivery[i].after_bp - bp) < 1e-4);
      assert.ok(Math.abs(curve.sp(date) - survival) < 1e-6);
    }
  } finally {
    curve.free();
    market.free();
  }
});

test('a recovery replay archives exact calibration numbers for c2 admission', () => {
  const { fixture, source } = issuer();
  const scenario = {
    id: 'recovery',
    operations: [
      {
        kind: 'hazard_replay',
        curve_id: 'ISSUER-A-CDS',
        action: {
          kind: 'recovery_replay',
          discount_curve_id: 'USD-OIS',
          recovery_rate: 0.3,
        },
      },
    ],
  };
  const wire = scenarios.applyScenarioJson(
    scenario,
    source,
    fixture.as_of,
    undefined,
    undefined,
    undefined,
    { replay_build_id: 'credit-archive-build' }
  );
  assert.equal(typeof wire, 'string');
  const restored = scenarios.parseApplicationResult(wire);
  const replayed = scenarios.applicationResultReplay(wire, 'credit-archive-build');
  // SCENARIOS-007 independent USD-OIS bootstrap and daily quadrature
  // at 30% recovery, holding 80/110/130/145/155 bp and discounting fixed.
  for (const result of [restored, replayed]) {
    const market = core.MarketContext.fromJson(result.market);
    const curve = market.getHazard('ISSUER-A-CDS');
    try {
      assert.ok(Math.abs(curve.sp('2027-06-20') - 0.9872163481589) < 1e-8);
      assert.ok(Math.abs(curve.sp('2036-06-20') - 0.7904636994741) < 1e-8);
    } finally {
      curve.free();
      market.free();
    }
  }
  // CORE-NUMERICS-24 preserves integer and floating tokens in untyped
  // records. Use the original text for archival storage.
  const changed = wire.replace('"hazard_hard_max":10.0', '"hazard_hard_max":10');
  assert.notEqual(changed, wire);
  assert.throws(() => scenarios.parseApplicationResult(changed), /mismatched snapshot identity/);
  assert.throws(
    () => scenarios.parseApplicationResult(JSON.stringify(restored)),
    /mismatched snapshot identity/
  );
});
