"""Checks for the anonymized credit workflow coverage report."""

import csv
import json
from pathlib import Path

import pytest

from scripts.ci.measure_credit_coverage import main, measure

EXAMPLE = Path(__file__).resolve().parents[2] / "docs/examples/credit-coverage.csv"
PILOT = EXAMPLE.with_name("credit-pilot.csv")


def _rows() -> list[dict[str, str]]:
    with EXAMPLE.open(encoding="utf-8", newline="") as stream:
        return list(csv.DictReader(stream))


def _write(path: Path, rows: list[dict[str, str]]) -> Path:
    with path.open("w", encoding="utf-8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=rows[0].keys())
        writer.writeheader()
        writer.writerows(rows)
    return path


def test_example_reports_coverage_and_actual_time_by_team(capsys) -> None:
    """Failed and unsupported tasks consume time even when they earn zero credit."""
    assert main([str(EXAMPLE)]) == 0
    text = capsys.readouterr().out
    assert "T0001" not in text
    report = json.loads(text)
    assert report["sample"] == "synthetic"
    assert not report["evidence_gate_passed"]
    holdout = report["periods"]["holdout"]
    assert holdout["meets_period_criteria"]
    assert (holdout["cases"], holdout["accepted_cases"]) == (5, 4)
    assert (holdout["accepted_baseline_minutes"], holdout["baseline_minutes"]) == (340, 400)
    assert (holdout["coverage"], holdout["actual_minutes"], holdout["minutes_saved"]) == (0.85, 330, 70)
    assert (holdout["funded_coverage"], holdout["committed_coverage"]) == (0.85, 0.8)
    assert holdout["decisions"]["unsupported"]["uncovered_minutes"] == 60
    assert holdout["teams"]["credit"]["baseline_share"] == 0.35
    assert holdout["teams"]["specialist"]["minutes_saved"] == -10
    shadow = report["periods"]["shadow"]
    assert (shadow["coverage"], shadow["current_coverage"], shadow["coverage_change"]) == (0.65, 0.825, -0.175)
    assert shadow["decisions"]["escalation"]["accepted_cases"] == 1
    assert shadow["missing_accepted_areas"] == ["portfolio"]
    assert shadow["material_failures"] == {"mandate": 1}
    assert main([str(EXAMPLE), "--check"]) == 1


def test_pilot_example_passes_the_replay_and_misses_the_live_quarter() -> None:
    """The worked pilot scores as its notebook says and is never evidence."""
    report = measure(PILOT)
    holdout, shadow = (report["periods"][period] for period in ("holdout", "shadow"))
    assert (holdout["accepted_cases"], holdout["cases"]) == (17, 19)
    assert (holdout["accepted_baseline_minutes"], holdout["baseline_minutes"]) == (2670, 3240)
    assert (holdout["minutes_saved"], holdout["funded_coverage"]) == (1690, 1.0)
    assert holdout["meets_period_criteria"]
    assert (shadow["accepted_cases"], shadow["cases"]) == (16, 19)
    assert (shadow["accepted_baseline_minutes"], shadow["baseline_minutes"]) == (2540, 3310)
    assert (shadow["minutes_saved"], shadow["funded_coverage"]) == (1625, 75 / 85)
    assert not shadow["meets_coverage_target"]
    assert report["sample"] == "synthetic"
    assert not report["evidence_gate_passed"]


def test_gate_requires_both_observed_periods_at_eighty_percent(tmp_path: Path) -> None:
    """Avoid rounding and pooled pass rates, and keep synthetic evidence separate."""
    rows = _rows()
    rows[8].update(result="accepted", independent_review="yes", material_failure="none")
    rows[9]["baseline_minutes"] = "90"  # 360 of 450 minutes
    path = _write(tmp_path / "tasks.csv", rows)
    assert not measure(path)["evidence_gate_passed"]
    for row in rows:
        row.update(sample="observed", funded="0", committed="0")
    passing = measure(_write(path, rows))
    assert passing["evidence_gate_passed"]
    assert passing["periods"]["shadow"]["coverage"] == 0.8
    assert passing["periods"]["holdout"]["committed_coverage"] is None
    assert main([str(path), "--check"]) == 0
    rows[9]["baseline_minutes"] = "91"
    assert not measure(_write(path, rows))["evidence_gate_passed"]
    missing = measure(_write(path, rows[:5]))
    assert missing["periods"]["shadow"]["coverage"] is None
    assert not missing["evidence_gate_passed"]


@pytest.mark.parametrize("failure", ["mandate", "reconciliation", "look_ahead", "missing_input", "stale_input"])
def test_material_failures_block_even_on_uncovered_tasks(tmp_path: Path, failure: str) -> None:
    """No single unresolved material issue can be offset by higher coverage."""
    rows = _rows()
    rows[4]["material_failure"] = failure
    holdout = measure(_write(tmp_path / "tasks.csv", rows))["periods"]["holdout"]
    assert holdout["meets_coverage_target"]
    assert not holdout["meets_period_criteria"]
    assert holdout["material_failures"] == {failure: 1}


@pytest.mark.parametrize(
    "change",
    [
        {"result": "escalated"},
        {"result": "unavailable"},
        {"result": "abandoned"},
        {"decision": "unsupported"},
        {"independent_review": "no"},
        {"material_failure": "stale_input"},
    ],
)
def test_allocation_must_be_independently_accepted(tmp_path: Path, change: dict[str, str]) -> None:
    """A small unaccepted allocation blocks period qualification even above target."""
    rows = _rows()
    rows[3].update(baseline_minutes="5", **change)
    rows[4]["baseline_minutes"] = "5"
    holdout = measure(_write(tmp_path / "tasks.csv", rows))["periods"]["holdout"]
    assert holdout["meets_coverage_target"]
    assert holdout["missing_accepted_areas"] == ["portfolio"]
    assert not holdout["meets_period_criteria"]


@pytest.mark.parametrize(
    ("change", "message"),
    [
        ({"task_id": "T0001"}, "duplicate"),
        ({"task_id": "non_anonymous"}, "anonymous"),
        ({"as_of": "2026-10-03"}, "cannot follow"),
        ({"sample": "observed", "decision_date": "9999-12-31"}, "in the future"),
        ({"decision_date": "2026-02-29"}, "valid YYYY-MM-DD"),
        ({"decision_date": "20261002"}, "use YYYY-MM-DD"),
        ({"as_of": "2026-09-01", "decision_date": "2026-09-15"}, "must precede"),
        ({"sample": "observed"}, "either synthetic or observed"),
        ({"baseline_minutes": "0"}, "positive"),
        ({"actual_minutes": "-1"}, "nonnegative"),
        ({"committed": "NaN"}, "nonnegative"),
        ({"funded": "101"}, "include funded"),
        ({"material_failure": ""}, "material_failure"),
    ],
)
def test_reject_bad_rows(tmp_path: Path, change: dict[str, str], message: str) -> None:
    """Require valid dates, unique tasks, explicit controls and comparable units."""
    rows = _rows()
    rows[5].update(change)
    with pytest.raises(ValueError, match=message):
        measure(_write(tmp_path / "tasks.csv", rows))


def test_cli_rejects_extra_columns_without_reprinting_values(tmp_path: Path, capsys) -> None:
    """Keep unreviewed free text out of the measurement and error report."""
    rows = _rows()
    rows[0]["unexpected"] = "private_content"
    path = _write(tmp_path / "tasks.csv", rows)
    with pytest.raises(SystemExit) as error:
        main([str(path)])
    assert error.value.code == 2
    assert "private_content" not in capsys.readouterr().err
