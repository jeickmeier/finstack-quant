"""Cross-host fixture for ``ApplicationReport.effective_as_of``.

The WASM twin is
``finstack-quant-wasm/tests/facade/application_report_effective_as_of_parity.test.mjs``:
both hosts apply the same pinned scenarios and compare to the same dates.
"""

from __future__ import annotations

import datetime
import json
from pathlib import Path

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.scenarios import ApplicationReport, ScenarioSpec, apply_scenario

CASES = json.loads((Path(__file__).parent / "fixtures" / "application_report_effective_as_of.json").read_text())


@pytest.mark.parametrize("case", CASES, ids=[case["name"] for case in CASES])
def test_matches_the_date_pinned_for_both_hosts(case: dict[str, object]) -> None:
    spec = ScenarioSpec.from_json(json.dumps(case["scenario"]))
    result = apply_scenario(spec, MarketContext(), str(case["as_of"]))
    report = ApplicationReport.from_json(result.report.to_json())
    assert report.operations_applied == case["applied"]
    if "days" in case:
        assert report.time_roll is not None
        assert report.time_roll["days"] == case["days"]
    else:
        assert report.time_roll is None
    assert report.effective_as_of(case["as_of"]) == datetime.date.fromisoformat(str(case["effective"]))


def test_rejects_a_string_that_is_not_a_date() -> None:
    spec = ScenarioSpec.from_json(json.dumps(CASES[0]["scenario"]))
    report = apply_scenario(spec, MarketContext(), CASES[0]["as_of"]).report
    with pytest.raises(ValueError, match=r"(?i)date"):
        report.effective_as_of("not-a-date")
