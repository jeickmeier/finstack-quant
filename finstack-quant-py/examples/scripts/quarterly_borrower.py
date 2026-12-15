"""Replay Juniper Packaging's synthetic quarterly forecast decisions.

Run `uv run --no-sync python finstack-quant-py/examples/scripts/quarterly_borrower.py`
from the checkout. Add `--full` to include every measure, origin and simulation draw.
Input and output amounts are USD. Display amounts are USD millions.
"""

import argparse
import json
from pathlib import Path

from numpy.testing import assert_allclose, assert_equal

from finstack_quant import econ

FIXTURE = Path(__file__).resolve().parents[3] / "finstack-quant/econ/examples/quarterly_borrower.json"
ISSUER = "Juniper Packaging"
Q4 = 4 * 2025 + 3
SEPTEMBER = 20361  # 30 September 2025 in days since 1970-01-01
OCTOBER = 20364  # 3 October 2025
MODELS = ["management", "seasonal", "supplied"]


def _forecast(full):
    spec = json.loads(FIXTURE.read_text(encoding="utf-8"))
    if not full:
        # Preserve the full histories used for estimation and the peer panel.
        spec["decisions"] = [d for d in spec["decisions"] if d["id"] >= "2023-01-01"]
        spec["targets"] = [t for t in spec["targets"] if t["name"] in {"fcf", "ebitda_margin"}]
        spec["simulation"]["replications"] = 49
    return spec, econ.forecast(spec)


def _scores(run, policy):
    (review,) = [
        s
        for s in run["schedule"]
        if s["issuer"] == ISSUER
        and s["target"] == "fcf"
        and s["period"] == Q4
        and s["decision"] == SEPTEMBER
        and s["scenario"] == "base"
    ]
    points = (row["point"] for row in run["rows"])
    result = econ.evaluate_forecasts({
        "as_of": 20518,  # 6 March 2026, after both publications
        "policy": policy,
        "models": MODELS,
        "schedule": [review],
        "forecasts": [f for f in points if f["schedule_id"] == review["id"] and f["model"] in MODELS],
        "actuals": run["actuals"],
    })
    assert_equal(result["matched"], 1)
    return [result["summaries"][0]["scores"][model]["bias"] / 1e6 for model in MODELS]


def _explain(spec, run, review):
    q4 = {
        (r["decision"], r["point"]["model"]): r["point"]["value"]
        for r in run["rows"]
        if r["issuer"] == ISSUER and r["target"] == "fcf" and r["period"] == Q4 and r["scenario"] == "base"
    }
    releases = [a for a in run["actuals"] if a["issuer"] == ISSUER and a["target"] == "fcf" and a["period"] == Q4]
    first, latest = sorted(releases, key=lambda a: a["available"])
    original, revised = q4[SEPTEMBER, "management"], q4[OCTOBER, "management"]
    frozen = {"target": "Juniper Packaging FCF (USD)", "period": Q4, "decision": SEPTEMBER}
    update = econ.explain_forecast({
        **frozen,
        "components": [{"model": "management", "weight": 1, "forecast": original}],
        "update": {
            "decision": OCTOBER,
            "components": [{"model": "management", "weight": 1, "forecast": revised, "assumptions": revised}],
        },
    })
    assert_allclose(update["assumptions"], -2e6)
    print(f"Management guidance changed by ${update['change'] / 1e6:+.2f}m on 3 October.")

    # These two prescribed weights illustrate attribution separately from
    # the inverse-MSE combination estimated from past matched decisions.
    outcome = {
        "first": first["value"],
        "first_day": first["available"],
        "latest": latest["value"],
        "latest_day": latest["available"],
    }
    miss = econ.explain_forecast({
        **frozen,
        "components": [
            {"model": "management", "weight": 0.8, "forecast": original},
            {"model": "supplied", "weight": 0.2, "forecast": q4[SEPTEMBER, "supplied"]},
        ],
        "actual": outcome,
    })
    assert_allclose([miss["forecast"], miss["first_error"], miss["latest_error"]], [9.2e6, 5.2e6, 6.2e6])
    print(
        f"Prescribed 80/20 forecast ${miss['forecast'] / 1e6:.2f}m, "
        f"first error {miss['first_error'] / 1e6:+.2f}m, revised error {miss['latest_error'] / 1e6:+.2f}m."
    )

    # Rerun the frozen equation using first macro releases only. Do this after
    # scoring so the new observations never enter the original decision.
    fit = next(
        f["evidence"]["equation"]
        for f in review["fits"]
        if f["evidence"]["kind"] == "dynamic"
        and f["issuer"] == ISSUER
        and f["model"] == "ardl"
        and f["target"] == "fcf"
    )
    initial = next(
        r["projection"]
        for r in run["rows"]
        if r["decision"] == SEPTEMBER
        and r["issuer"] == ISSUER
        and r["period"] == Q4
        and r["target"] == "fcf"
        and r["point"]["model"] == "dynamic"
        and r["scenario"] == "base"
    )
    prints = {}
    for release in sorted(spec["releases"], key=lambda r: r["available"]):
        if release["entity"] == "macro":
            prints.setdefault((release["period"], release["name"]), release["value"])
    realized = [[prints[t, name] for name in fit["spec"]["names"]] for t in range(initial["last_period"] + 1, Q4 + 1)]
    dynamic = econ.explain_forecast({
        **frozen,
        "components": [
            {
                "model": "dynamic",
                "weight": 1,
                "forecast": q4[SEPTEMBER, "dynamic"],
                "projection": {"fit": fit, "initial": initial, "realized": realized},
            }
        ],
        "actual": outcome,
    })
    parts = {k: dynamic[k] / 1e6 for k in ("driver_error", "borrower_error", "revision")}
    assert_allclose(sum(parts.values()), dynamic["latest_error"] / 1e6)
    print("Dynamic forecast miss ($m)", {k: round(v, 2) for k, v in parts.items()})


def _rolling_scores(run):
    # Compare a common sample of regular one-quarter forecasts. The downside
    # case is a sensitivity and must stay out of the baseline comparison.
    models = ["management", "seasonal", "dynamic"]
    schedule = [
        s
        for s in run["schedule"]
        if s["issuer"] == ISSUER
        and s["target"] == "fcf"
        and s["scenario"] == "base"
        and s["slot"] == "close"
        and s["period"] == s["origin"] + 1
        and s["decision"] >= 19358
    ]  # 1 January 2023
    ids = {s["id"] for s in schedule}
    points = (row["point"] for row in run["rows"])
    scores = econ.evaluate_forecasts({
        "as_of": 20908,
        "policy": "first",
        "models": models,
        "schedule": schedule,
        "forecasts": [f for f in points if f["schedule_id"] in ids and f["model"] in models],
        "actuals": run["actuals"],
    })
    print(f"One-quarter FCF across {scores['matched']} matched decisions, {scores['excluded']} excluded.")
    for group in scores["summaries"]:
        print(group["inference_unavailable"] or f"Verified forecast depth {group['tested_depth']} quarters")
        for model, score in group["scores"].items():
            print(f"  {model} MAE ${score['mae'] / 1e6:.2f}m")
            if score["interval"]:
                interval = score["interval"]
                print(f"  Central 80% coverage {interval['coverage']:.1%} on {interval['count']} observations")


def _amount(value):
    return "–" if value is None else f"{value / 1e6:,.2f}"


def main():
    """Display frozen outlooks, changing guidance and signed forecast errors."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--full", action="store_true", help="run the complete panel study")
    spec, run = _forecast(parser.parse_args().full)
    review = next(d for d in run["decisions"] if d["id"] == "2025-09-30")
    print(f"{ISSUER}, 30 September 2025. {len(run['decisions'])} scheduled decisions.")
    for path in review["paths"]:
        names = path["names"]
        print(f"{path['name']} macro path in decimal units, columns {names}")
        for i in range(0, len(path["mean"]), len(names)):
            print(path["first"] + i // len(names), [round(v, 4) for v in path["mean"][i : i + len(names)]])
    print("Dynamic borrower outlook, current and forward quarters")
    units = {t["name"]: t["unit"] for t in spec["targets"]}
    for r in run["rows"]:
        if (
            r["issuer"] != ISSUER
            or r["decision"] != SEPTEMBER
            or r["point"]["model"] != "dynamic"
            or r["target"] == "fcf"
        ):
            continue
        target, v = r["target"], r["point"]["value"]
        value = r["point"]["reason"] if v is None else f"${v / 1e6:.2f}m" if units[target] == "USD" else f"{v:.2%}"
        level = "" if r["level"] is None else f", revenue ${r['level'] / 1e6:.2f}m"
        print(f"+{r['horizon']} {r['scenario']:9} {target:24} {value}{level}")
    print("Free cash flow ($m), gap to guidance and change from base, P10 / P50 / P90")
    for row in run["rows"]:
        if row["issuer"] != ISSUER or row["decision"] != SEPTEMBER:
            continue
        point = row["point"]
        if (
            row["target"] == "ebitda_margin"
            and row["scenario"] == "base"
            and row["period"] == Q4
            and point["model"] == "pooled"
        ):
            peers = row["comparison"]
            if peers and peers["difference"] is not None:
                print(f"Q4 EBITDA margin vs {peers['count']} peers {peers['difference'] * 100:+.2f} pp")
        if row["target"] != "fcf":
            continue
        label = f"+{row['horizon']} {row['scenario']:9} {point['model']:12}"
        if point["value"] is None:
            print(label, point["reason"])
            continue
        dist = row["distribution"] or {}
        print(
            label,
            _amount(point["value"]),
            _amount(row["guidance_gap"]),
            _amount(row["base_delta"]),
            " / ".join(_amount(point.get(key)) for key in ("p10", "p50", "p90")),
        )
        if dist.get("negative_frequency") is not None:
            print(f"  Negative cash flow in {dist['negative_frequency']:.1%} of simulated paths")
        if weights := row["combination"]:
            print("  Weights", dict(zip(weights["models"], weights["weights"], strict=True)))
    print("Q4 2025 dynamic FCF as information arrived, USD millions")
    dates = {d["decision"]: d["id"] for d in spec["decisions"]}
    for r in run["rows"]:
        if (
            r["issuer"] == ISSUER
            and r["decision"] >= SEPTEMBER
            and r["period"] == Q4
            and r["target"] == "fcf"
            and r["point"]["model"] == "dynamic"
            and r["scenario"] == "base"
        ):
            print(dates[r["decision"]], r["point"]["reason"] or _amount(r["point"]["value"]))
    first, latest = _scores(run, "first"), _scores(run, "latest")
    assert_allclose(first, [6, 8, 2])
    assert_allclose(latest, [7, 9, 3])
    print(f"Q4 errors (forecast minus actual, $m) for {MODELS}\nFirst {first}, revised {latest}")
    _rolling_scores(run)
    _explain(spec, run, review)


if __name__ == "__main__":
    main()
