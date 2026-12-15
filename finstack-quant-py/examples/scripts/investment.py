"""Replay Juniper's synthetic macro, credit and market decisions against Rust.

From the workspace root, build the Python binding, then run
`uv run --no-sync python finstack-quant-py/examples/scripts/investment.py`.
Use an optional path to a trace saved with
`cargo run -p finstack-quant-econ --example investment -- --export > target/investment-replay.json`.
Without a path the script runs the Rust example in memory.

Each call uses the frozen inputs from Rust, including those derived from
earlier estimates. The comparisons check host agreement on synthetic data.
"""

import json
import math
from pathlib import Path
import subprocess
import sys

from finstack_quant import econ

_ROOT = Path(__file__).resolve().parents[3]
_MANIFEST = _ROOT / "finstack-quant/econ/tests/golden/investment_cases.json"


def _calls():
    if len(sys.argv) > 1:
        return json.loads(Path(sys.argv[1]).read_bytes())
    return json.loads(
        subprocess.check_output(
            ["cargo", "run", "--quiet", "-p", "finstack-quant-econ", "--example", "investment", "--", "--export"],
            cwd=_ROOT,
        )
    )


def _check(actual, expected, path):
    """Check every key, date, count, missing result and reason against Rust."""
    if isinstance(expected, dict) and isinstance(actual, dict):
        if actual.keys() != expected.keys():
            raise ValueError(f"{path} keys differ by {actual.keys() ^ expected.keys()}")
        for key, item in expected.items():
            _check(actual[key], item, f"{path}.{key}")
        return
    if isinstance(expected, list) and isinstance(actual, list):
        if len(actual) != len(expected):
            raise ValueError(f"{path} expected {len(expected)} entries, got {len(actual)}")
        for index, (a, b) in enumerate(zip(actual, expected, strict=True)):
            _check(a, b, f"{path}[{index}]")
        return
    if isinstance(expected, float) and isinstance(actual, float):
        if math.isfinite(actual) and abs(actual - expected) <= 1e-10 + 1e-8 * abs(expected):
            return
    elif type(actual) is type(expected) and actual == expected:
        return
    raise ValueError(f"{path} expected {expected!r}, got {actual!r}")


def _number(value):
    return "unavailable" if value is None else f"{value:.5f}"


def _validate(calls):
    """Check coverage and dated input identities before running any estimator."""
    error = "Invalid investment replay"
    manifest = json.loads(_MANIFEST.read_bytes())
    if not calls or not isinstance(calls, list):
        raise ValueError(f"{error}, expected calls")
    panel = calls[0].get("id", "").split("/", 1)[0]
    if panel not in manifest:
        raise ValueError(f"{error}, unknown panel or cutoff {panel!r}")
    pending = manifest[panel]
    for call in calls:
        identity = call.get("id", "")
        prefix, _, case = identity.partition("/")
        if prefix != panel or case not in pending or case.partition("/")[0] != call["method"] or len(call["args"]) != 1:
            raise ValueError(f"{error}, unexpected or duplicate case {identity!r}")
        for path, expected in pending.pop(case).items():
            value = call["args"][0]
            for field in path.split("."):
                if isinstance(value, list):
                    value = len(value) if field == "length" else value[int(field)]
                else:
                    value = value.get(field)
            if value != expected:
                raise ValueError(f"{error}, {identity} expects {path} = {expected!r}, got {value!r}")
    if pending:
        raise ValueError(f"{error}, missing {len(pending)} cases including {next(iter(pending))}")


def _report(case, result):
    if case == "news/macro/output":
        print(f"Output nowcast in log growth {_number(result['current'])}, news {_number(result['news'])}")
    elif case == "forecast/credit/peers":
        for row in result["rows"]:
            if (
                row["issuer"] == "Juniper Packaging"
                and row["horizon"] == 1
                and row["scenario"] == "base"
                and row["target"] == "fcf"
            ):
                point = row["point"]
                value = point["value"]
                amount = point["reason"] if value is None else f"USD {value / 1e6:.2f}m"
                print(f"{row['issuer']} next-quarter FCF ({point['model']}) {amount}")
    elif case.startswith("facility_path/Juniper Packaging/") or (
        case.startswith("predict_survival/Juniper Packaging/") and case.endswith("/borrower")
    ):
        cause = "default" if case.endswith("/borrower") else "refinancing"
        index = result["causes"].index(cause)
        point = next(row for row in result["curve"] if row["quarter"] == 4)
        print(f"{case} 4Q {cause} probability {point['incidence'][index]:.2%}")
    elif case.startswith("model_confidence_set/"):
        for group in result["groups"]:
            models = group["unavailable"] or ", ".join(group["retained"])
            print(f"Forecast confidence set over {len(group['sample']['rows'])} dates — {models}")
    elif case.startswith("evaluate_signals/"):
        for study in result["horizons"]:
            signal = study["study"]["spec"]["signal"]
            rank = study["study"]["delays"][0]["rank_ic"]
            print(
                f"{signal} vs {result['benchmark']} over {study['horizon']} months, "
                f"rank IC {_number(rank['mean'])} across {rank['n_dates']} dates"
            )
    elif case == "event_study/filings/2025H1":
        print(f"Mean cumulative abnormal return across {result['matched']} filings {_number(result['mean_car'])}")


def _credit_report(scores):
    for case, result in scores.items():
        method, cohort, _ = case.split("/", 2)
        population = 12 if cohort == "peers" else 240
        if method == "evaluate_migration":
            # The same verified borrower follow-up drives grades and default.
            pending = scores[f"evaluate_survival/{cohort}/borrower"]["pending"]
            censored = result["unavailable"] - pending
            scored = len(result["scored_rows"])
        else:
            pending, censored = result["pending"], result["censored"]
            scored = result["count"] - censored
        forecast = scored + pending + censored
        print(
            f"{case} base 4Q Brier {_number(result['brier'])}, eligible {forecast}, excluded {population - forecast}, "
            f"forecast {forecast}, censored {censored}, pending {pending}, scored {scored}"
        )


def _main():
    calls = _calls()
    _validate(calls)
    print(
        "Synthetic Juniper research at 2025-09-29. Credit conditional on Q2 2025 survival and an open loan at the "
        "start of Q3 2025. Four quarters end Q2 2026. Decimal returns."
    )
    scores = {}
    for call in calls:
        name = call["method"]
        result = getattr(econ, name)(*call["args"])
        _check(result, call["expected"], call["id"])
        case = call["id"].split("/", 1)[1]
        if name in ("evaluate_survival", "evaluate_migration"):
            scores[case] = result
        else:
            _report(case, result)
    _credit_report(scores)
    print(f"Matched {len(calls)} Rust calls across {len({c['method'] for c in calls})} Econ methods")


if __name__ == "__main__":
    _main()
