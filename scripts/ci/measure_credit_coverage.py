"""Measure decision coverage on a frozen holdout and a later live shadow cycle.

Run "uv run --no-sync python scripts/ci/measure_credit_coverage.py scripts/tests/fixtures/credit-coverage.csv".
The example is synthetic. Keep live files outside the repository. Use the same
header, one row per unique task, anonymous T-number keys and no personal data.

Use sample=observed only for a predeclared blind replay and live shadow sample.
Record the latest input as_of and decision_date as YYYY-MM-DD. Include all work,
including abandoned, unsupported and failed tasks. Allocate exposure once per
period in whole units of one reporting currency. Committed includes funded.
Record original baseline_minutes and actual_minutes including review and manual
fallback. current_accepted records whether today's process met the same criteria.

An independent_review of yes attests that a separate reviewer reproduced the
decision, reconciled inputs and explained exceptions without unplanned manual
calculations. Record a completed decision as accepted. Only an explicit
escalation task can earn credit for an escalated outcome. A safe abstention
is unavailable. Record an unresolved material failure even on an unaccepted
task. Decisions require current, complete material inputs.

Each period requires at least 80% of baseline minutes accepted, at least
one accepted task each in statements, credit and portfolio, and no unresolved
material failures. The JSON report uses fractions and null for undefined
coverage. The command cannot verify sampling, task independence, attestations,
model efficacy or approval.
"""

from __future__ import annotations

import argparse
from collections import Counter
import csv
from dataclasses import dataclass
from datetime import date
import json
from pathlib import Path
import re

PERIODS = ("holdout", "shadow")
AREAS = {
    "statements": "statements",
    "underwriting": "credit",
    "surveillance": "credit",
    "downside": "credit",
    "recovery": "credit",
    "escalation": "credit",
    "allocation": "portfolio",
}
CHOICES = {
    "sample": ("synthetic", "observed"),
    "period": PERIODS,
    "team": ("statements", "credit", "portfolio", "specialist"),
    "decision": (*AREAS, "unsupported"),
    "current_accepted": ("yes", "no"),
    "result": ("accepted", "escalated", "rejected", "unavailable", "unsupported", "abandoned", "incomplete"),
    "independent_review": ("yes", "no"),
    "material_failure": ("none", "reconciliation", "look_ahead", "mandate", "missing_input", "stale_input", "other"),
}
AMOUNTS = ("baseline_minutes", "actual_minutes", "funded", "committed")
FIELDS = {*CHOICES, *AMOUNTS, "task_id", "as_of", "decision_date"}


@dataclass(frozen=True)
class _Task:
    period: str
    decision_date: date
    team: str
    decision: str
    result: str
    failure: str
    current: bool
    accepted: bool
    baseline: int
    actual: int
    funded: int
    committed: int


def _task(row: dict[str, str]) -> _Task:
    for key, choices in CHOICES.items():
        if row[key] not in choices:
            raise ValueError(f"{key} must be one of {', '.join(choices)}")
    for key in AMOUNTS:
        if not re.fullmatch(r"[0-9]{1,18}", row[key]):
            raise ValueError(f"{key} must be a nonnegative whole number of up to 18 digits")
    baseline, actual, funded, committed = (int(row[key]) for key in AMOUNTS)
    if baseline == 0 or funded > committed:
        raise ValueError("baseline_minutes must be positive and committed must include funded")
    try:
        as_of, decision_date = (date.fromisoformat(row[key]) for key in ("as_of", "decision_date"))
    except ValueError:
        raise ValueError("as_of and decision_date must be valid YYYY-MM-DD dates") from None
    if as_of.isoformat() != row["as_of"] or decision_date.isoformat() != row["decision_date"]:
        raise ValueError("as_of and decision_date must use YYYY-MM-DD")
    if as_of > decision_date:
        raise ValueError("as_of cannot follow decision_date")
    if row["sample"] == "observed" and decision_date > date.today():
        raise ValueError("observed decision_date cannot be in the future")
    decision = row["decision"]
    accepted = (
        decision in AREAS
        and row["result"] == ("escalated" if decision == "escalation" else "accepted")
        and row["independent_review"] == "yes"
        and row["material_failure"] == "none"
    )
    return _Task(
        row["period"],
        decision_date,
        row["team"],
        decision,
        row["result"],
        row["material_failure"],
        row["current_accepted"] == "yes",
        accepted,
        baseline,
        actual,
        funded,
        committed,
    )


def _read(path: Path) -> tuple[str, list[_Task]]:
    tasks: list[_Task] = []
    ids: set[str] = set()
    samples: set[str] = set()
    with path.open(encoding="utf-8-sig", newline="") as stream:
        reader = csv.DictReader(stream, strict=True)
        header = reader.fieldnames or []
        if set(header) != FIELDS or len(header) != len(FIELDS):
            raise ValueError(f"expected each column exactly once in any order: {', '.join(sorted(FIELDS))}")
        for row in reader:
            if None in row or None in row.values():
                raise ValueError(f"line {reader.line_num}: wrong column count")
            key = row["task_id"]
            if not re.fullmatch(r"T[0-9]+", key) or key in ids:
                raise ValueError(
                    f"line {reader.line_num}: duplicate or invalid anonymous task_id (use T followed by digits)"
                )
            ids.add(key)
            samples.add(row["sample"])
            try:
                tasks.append(_task(row))
            except ValueError as error:
                raise ValueError(f"line {reader.line_num}: {error}") from error
    if len(samples) != 1:
        raise ValueError("require a nonempty file of either synthetic or observed tasks")
    return samples.pop(), tasks


def _share(value: int, total: int) -> float | None:
    return value / total if total else None


def _totals(tasks: list[_Task]) -> dict:
    accepted = [task for task in tasks if task.accepted]
    baseline = sum(task.baseline for task in tasks)
    actual = sum(task.actual for task in tasks)
    covered = sum(task.baseline for task in accepted)
    current = sum(task.baseline for task in tasks if task.current)
    return {
        "cases": len(tasks),
        "accepted_cases": len(accepted),
        "baseline_minutes": baseline,
        "baseline_hours": baseline / 60,
        "accepted_baseline_minutes": covered,
        "uncovered_minutes": baseline - covered,
        "coverage": _share(covered, baseline),
        "current_coverage": _share(current, baseline),
        "coverage_change": _share(covered - current, baseline),
        "actual_minutes": actual,
        "actual_hours": actual / 60,
        "minutes_saved": baseline - actual,
        "funded_coverage": _share(sum(t.funded for t in accepted), sum(t.funded for t in tasks)),
        "committed_coverage": _share(sum(t.committed for t in accepted), sum(t.committed for t in tasks)),
    }


def _period(tasks: list[_Task]) -> dict:
    stats = _totals(tasks)
    failures = Counter(t.failure for t in tasks if t.failure != "none")
    missing = set(AREAS.values()) - {AREAS[t.decision] for t in tasks if t.accepted}
    minutes = stats["baseline_minutes"]
    # Gate on exact whole minutes, including at the 80% boundary.
    target = minutes > 0 and 5 * stats["accepted_baseline_minutes"] >= 4 * minutes
    teams = {}
    for team in sorted({t.team for t in tasks}):
        totals = _totals([t for t in tasks if t.team == team])
        teams[team] = {**totals, "baseline_share": _share(totals["baseline_minutes"], minutes)}
    return {
        **stats,
        "teams": teams,
        "decisions": {
            decision: _totals([t for t in tasks if t.decision == decision])
            for decision in sorted({t.decision for t in tasks})
        },
        "reported_results": Counter(t.result for t in tasks),
        "material_failures": failures,
        "missing_accepted_areas": sorted(missing),
        "meets_coverage_target": target,
        "meets_period_criteria": target and not failures and not missing,
    }


def measure(path: Path) -> dict:
    """Summarize one anonymized CSV by period without exposing row identifiers."""
    sample, tasks = _read(path)
    groups = {period: [t for t in tasks if t.period == period] for period in PERIODS}
    if all(groups.values()) and max(t.decision_date for t in groups["holdout"]) >= min(
        t.decision_date for t in groups["shadow"]
    ):
        raise ValueError("holdout decisions must precede all shadow decisions")
    periods = {period: _period(group) for period, group in groups.items()}
    return {
        "sample": sample,
        "periods": periods,
        "evidence_gate_passed": sample == "observed" and all(p["meets_period_criteria"] for p in periods.values()),
        "scope": "Reported workflow coverage only. Sampling and independent review require verification. Efficacy is untested.",
    }


def main(argv: list[str] | None = None) -> int:
    """Print a report, with exit 2 for bad input and optional exit 1 for a failed gate."""
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("csv", type=Path, help="CSV with both evaluation periods")
    parser.add_argument("--check", action="store_true", help="exit 1 for synthetic data or unmet evidence criteria")
    args = parser.parse_args(argv)
    try:
        report = measure(args.csv)
    except (OSError, ValueError, csv.Error) as error:
        parser.error(str(error))
    print(json.dumps(report, indent=2, sort_keys=True, allow_nan=False))
    return int(args.check and not report["evidence_gate_passed"])


if __name__ == "__main__":
    raise SystemExit(main())
