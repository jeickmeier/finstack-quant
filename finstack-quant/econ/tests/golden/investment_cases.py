"""Derive Juniper replay obligations from dated inputs, independent of any Rust run.

Run with --write after intentional study changes, or --test TRACE to check both
public host scripts against an actual export and its corrupted variants.
"""

import argparse
from collections.abc import Iterator
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from investment import FIRST, _study
from quarterly_borrower import OUTPUT

MANIFEST = Path(__file__).with_suffix(".json")
ROOT = MANIFEST.parents[4]
CUTOFF = 20360  # 2025-09-29 inclusive
ORIGIN = 2025 * 4 + 1  # last released credit grade


def _opening(firm: dict) -> int | None:
    """Require a verified surviving grade and an independently confirmed loan."""
    grades = firm["grades"]
    visible = [r for r in grades if r["period"] == ORIGIN and max(r["available"], r["observed"]) <= CUTOFF]
    if not visible or visible[0]["grade"] == 3:
        return None
    openings = {r["facility"] for r in grades if r["period"] == ORIGIN + 1 and r["confirmed"] <= CUTOFF}
    loans = [
        row["start"] for row in firm["loans"] if row["opened"] <= CUTOFF < row["reported"] and row["start"] in openings
    ]
    if not loans:
        return None
    (start,) = loans
    return start


def _cases(expanded: bool) -> dict:
    archive = json.loads(OUTPUT.read_bytes())
    sample = _study(expanded)
    firms = sample["issuers"]
    peers = [f["name"] for f in firms[:12]]
    decisions = [d for d in archive["decisions"] if d["slot"] == "close" and d["origin"] >= 2023 * 4]
    last_cutoff = max(d["cutoff"] for d in decisions)
    listed = [f["name"] for f in firms if any(m["available"] <= last_cutoff for m in f["membership"])]
    markets = {"as_of": 2027 * 12 - 1, "horizons": [1, 3, 6, 12]}
    cases = {
        "regime/macro/volatility": {"train_rows": 96, "y.length": 188},
        "local_projection/macro/shock": {"rows.0.period": FIRST * 3, "rows.length": 92},
        "news/macro/output": {
            "nowcast.model.cutoff": CUTOFF,
            "previous_cutoff": CUTOFF - 30,
            "nowcast.target": "output",
        },
        "event_study/filings/2025H1": {"assets.0.issuer": peers[0], "assets.length": 3},
        "forecast/credit/peers": {
            "decisions.length": 1,
            "decisions.0.cutoff": CUTOFF,
            "decisions.0.horizons": list(range(11)),
            "issuers": peers,
            "scenarios.0.name": "downside",
        },
        "forecast/selection/forecasts": {
            "issuers": listed,
            "decisions.length": 12,
            **{f"decisions.{i}.cutoff": d["cutoff"] for i, d in enumerate(decisions)},
        },
        "penalized/Juniper Packaging/development/2022Q4": {
            "splits.as_of": 2022 * 4 + 3,
            "splits.rows.0.entity": peers[0],
        },
        "predict_penalized/Juniper Packaging/holdout/2023-25": {"x.length": 12, "names": ["latest", "seasonal"]},
        "migration/train/grades": {"as_of": ORIGIN},
        "evaluate_signals/rotation/cash": {**markets, "benchmark": "cash", "signal": "forecast", "signals.length": 48},
    }
    for asset in ("investment_grade", "equity"):
        cases[f"evaluate_signals/selection/{asset}"] = {**markets, "benchmark": asset, "signal": "fcf_gap"}
    for d in decisions:
        month = d["origin"] * 3 + 2
        history = [m for m in sample["market"] if m["available"] <= d["cutoff"]]
        cases[f"bvar/rotation/{month}"] = {
            "model.horizon": month + 1 - history[-1]["period"],
            "x.length": 4 * len(history),
            f"x.{4 * len(history) - 1}": history[-1]["returns"][3],
        }
    for method, prefix in (("evaluate_forecasts", ""), ("model_confidence_set", "evaluation.")):
        cases[f"{method}/Juniper Packaging/holdout/2023-25"] = {
            prefix + "as_of": 20818,
            prefix + "schedule.0.issuer": peers[0],
            **{f"{prefix}schedule.{i}.cutoff": d["cutoff"] for i, d in enumerate(decisions)},
        }
    for population in ("borrower", "facility"):
        cases[f"survival/train/{population}"] = {"population": population, "as_of": ORIGIN}
        cases[f"competing_risks/train/{population}"] = {"sample.population": population, "sample.as_of": ORIGIN}

    # Identify issuers by two public FCF observations in APIs without name fields.
    issuers = []
    for f in firms:
        start = _opening(f)
        if start is None:
            continue
        issuer = f["name"]
        issuers.append(issuer)
        filings = {}
        for r in sorted(f["extra_fcf"] or archive["releases"], key=lambda row: row["available"]):
            if r["available"] <= CUTOFF and r["entity"] == issuer and r["name"] == "fcf":
                filings.setdefault(r["period"], r["value"] / 10_000_000)
        loan = f"loan-{start}"
        for scenario in ("base", "downside"):
            name = f"{issuer}/{scenario}"
            inputs = {
                "scenario": scenario,
                "fit.as_of": ORIGIN,
                "x.length": 12 if issuer == peers[0] else 4,
                "x.0.0": filings[ORIGIN - 1],
                "x.1.0": filings[ORIGIN],
            }
            cases[f"predict_survival/{name}/borrower"] = {
                **inputs,
                "fit.population": "borrower",
                "entry": ORIGIN + 2 - FIRST,
            }
            cases[f"predict_survival/{name}/{loan}"] = {
                **inputs,
                "fit.population": "facility",
                "entry": ORIGIN + 2 - start,
            }
            cases[f"predict_migration/{name}/grades"] = {**inputs, "default_risk.scenario": scenario}
            cases[f"facility_path/{name}/{loan}"] = {
                "issuer": issuer,
                "owner": issuer,
                "facility": loan,
                "start": start,
                "entry": ORIGIN + 2 - start,
                "maturity_age": 16,
                "borrower.scenario": scenario,
                "conditional.scenario": scenario,
                "borrower.as_of": ORIGIN,
            }
    if len(issuers) != (205 if expanded else 12):
        raise ValueError("Review credit eligibility changes before updating the manifest")
    cohorts = {"peers": peers}
    if expanded:
        cases["forecast/credit/expanded"] = {
            "decisions.0.cutoff": CUTOFF,
            "decisions.0.horizons": [0, 1],
            "decisions.length": 1,
            "scenarios.0.name": "downside",
            "issuers": [name for name in issuers if name not in peers],
        }
        cohorts["expanded"] = issuers
    for cohort, members in cohorts.items():
        window = {"as_of": ORIGIN + 4, "horizon": 4, "rows.0.origin": ORIGIN, "rows.length": len(members)}
        cases[f"evaluate_migration/{cohort}/grades"] = window
        cases[f"evaluate_survival/{cohort}/borrower"] = {**window, "population": "borrower", "cause": "default"}
        for cause in ("default", "maturity", "refinancing", "prepayment"):
            cases[f"evaluate_survival/{cohort}/facility/{cause}"] = {**window, "population": "facility", "cause": cause}
    identities = {(case.partition("/")[0], json.dumps(fields, sort_keys=True)) for case, fields in cases.items()}
    if len(identities) != len(cases):
        raise ValueError("Argument checks must distinguish every case within each method")
    return cases


def _mutations(calls: list[dict]) -> Iterator[tuple[str, list[dict]]]:
    # Reproduce the legacy reduction, retaining just one call for each of the original 18 methods.
    yield "one-per-method", list({c["method"]: c for c in calls if c["method"] != "facility_path"}.values())
    yield "duplicate", [calls[1], *calls[1:]]
    yield "unknown-id", [{**calls[0], "id": calls[0]["id"] + "/unknown"}, *calls[1:]]
    focus = next(c for c in calls if c["id"].endswith("/forecast/credit/peers"))
    day = focus["args"][0]["decisions"][0]
    day["cutoff"] -= 1
    yield "earlier-cutoff", calls
    day["cutoff"] += 1
    base, stress = [
        next(c for c in calls if c["id"].endswith(f"/predict_survival/Juniper Packaging/{s}/borrower"))
        for s in ("base", "downside")
    ]
    base["id"], stress["id"] = stress["id"], base["id"]
    yield "swapped-scenarios", calls
    base["id"], stress["id"] = stress["id"], base["id"]
    yield "missing-rotation", [c for c in calls if not c["id"].endswith("/bvar/rotation/24278")]


def _test(trace: Path) -> None:
    hosts = (
        [sys.executable, "finstack-quant-py/examples/scripts/investment.py"],
        ["node", "finstack-quant-wasm/examples/investment.mjs"],
    )
    for host in hosts:
        subprocess.run([*host, trace.resolve()], cwd=ROOT, check=True)  # noqa: S603 - fixed host scripts, no shell.
    with TemporaryDirectory() as tmp:
        for name, calls in _mutations(json.loads(trace.read_bytes())):
            path = Path(tmp) / f"{name}.json"
            path.write_text(json.dumps(calls, separators=(",", ":")))
            for host in hosts:
                result = subprocess.run([*host, path], cwd=ROOT, text=True, capture_output=True, check=False)  # noqa: S603 - fixed host scripts, no shell.
                if not result.returncode or "Invalid investment replay" not in result.stderr:
                    raise ValueError(f"{host[1]} did not reject {name} at the identity check: {result.stderr[-500:]}")
            sys.stdout.write(f"Both hosts rejected {name}\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--test", type=Path)
    args = parser.parse_args()
    design = {f"{panel}@{CUTOFF}": _cases(panel == "expanded") for panel in ("compact", "expanded")}
    if args.write:
        MANIFEST.write_text(json.dumps(design, separators=(",", ":")).replace("},", "},\n") + "\n")
    elif json.loads(MANIFEST.read_bytes()) != design:
        raise SystemExit("Replay manifest differs from the experiment design")
    if args.test:
        _test(args.test)
