/**
 * Cross-host fixture for `scenarios.applicationReportEffectiveAsOf`.
 *
 * The Python twin is
 * `finstack-quant-py/tests/test_application_report_effective_as_of_parity.py`:
 * both hosts apply the same pinned scenarios and compare to the same dates.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { facade } from './statements_parity_support.mjs';

const CASES = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant-py/tests/fixtures/application_report_effective_as_of.json',
      import.meta.url
    )
  )
);

for (const { name, scenario, as_of: asOf, effective, applied, days } of CASES) {
  test(`applicationReportEffectiveAsOf matches the date pinned for both hosts: ${name}`, () => {
    const market = new facade.core.MarketContext();
    try {
      const { report } = facade.scenarios.applyScenario(scenario, market.toJson(), asOf);
      assert.equal(report.operations_applied, applied);
      assert.equal(report.time_roll?.days, days);
      assert.equal(facade.scenarios.applicationReportEffectiveAsOf(report, asOf), effective);
    } finally {
      market.free();
    }
  });
}
