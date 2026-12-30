"""Replay Juniper Packaging's synthetic quarterly forecast decisions.

Run `uv run --no-sync python finstack-quant-py/examples/scripts/quarterly_borrower.py`
from the checkout for the decisions from 2023 with 49 simulations. Add `--full`
for every decision from 2018 with 199 simulations. Use `--json` for the target
schedule, every forecast attempt and the scores. Join each `schedule_id` to
its schedule's `id`. A missing value retains the reason for the failed attempt.
Input and output amounts are USD. Display amounts are USD millions.
"""

import argparse
from collections import Counter
from functools import cache
import json
from pathlib import Path

from numpy.testing import assert_allclose, assert_equal

from finstack_quant import econ

FIXTURE = Path(__file__).resolve().parents[3] / "finstack-quant/econ/examples/quarterly_borrower.json"
ISSUER = "Juniper Packaging"
Q4 = 4 * 2025 + 3
SEPTEMBER = 20361  # 30 September 2025 in days since 1970-01-01
OCTOBER = 20364  # 3 October 2025
AS_OF = 20518  # 6 March 2026, when the Q4 revision was published
MACRO_NAMES = ["output", "cost", "rate"]
PROVIDERS = ["management", "supplied"]
BENCHMARKS = ["management", "seasonal", "supplied"]
SCORED = ["management", "seasonal", "dynamic", "arima", "quantile", "equal", "inverse_mse"]


class Archive:
    """The fixture's dated releases, read only through an information cutoff."""

    def __init__(self, fx):
        """Keep the macro and issuer releases apart so each request sends only its own series."""
        self.fx = fx
        self.macro = [r for r in fx["releases"] if r["entity"] == "macro"]
        self.issuer = [r for r in fx["releases"] if r["entity"] == ISSUER and r["name"] == "fcf"]
        self.calendar = {c["period"]: c["period_end"] for c in fx["calendar"]}
        self.dynamics = next(t for t in fx["targets"] if t["name"] == "fcf")["dynamics"]
        self.snapshot = cache(self._snapshot)

    def _snapshot(self, cutoff):
        """Complete macro rows, filed cash flow and guidance visible at one cutoff."""
        last = self.fx["calendar"][-1]["period"]
        macro = {"releases": self.macro, "entity": "macro", "names": MACRO_NAMES}
        filed = {"releases": self.issuer, "entity": ISSUER, "names": ["fcf"]}
        plans = {"releases": self.fx["guidance"], "entity": ISSUER, "names": [f"fcf_{p}" for p in PROVIDERS]}
        macro, filed, plans = (
            econ.releases_as_of({**spec, "last": last, "cutoff": cutoff}) for spec in (macro, filed, plans)
        )
        return {
            "macro": [(r["period"], r["values"]) for r in macro if None not in r["values"]],
            "filed": [(r["period"], r["values"][0]) for r in filed],
            "filing_ids": {r["period"]: r["ids"][0] for r in filed},
            "plans": {r["period"]: r for r in plans},
        }


def macro_outlook(archive, day, end):
    """Estimate the pending macro quarters, then project the drivers through `end`."""
    fx = archive.fx
    history = archive.snapshot(day["cutoff"])["macro"]
    bridge = econ.nowcast({
        "entity": "macro",
        "targets": MACRO_NAMES,
        "releases": archive.macro,
        "monthly": fx["nowcast"]["monthly"],
        "rules": fx["nowcast"]["rules"],
        "calendar": fx["calendar"],
        "first": history[-1][0] + 1,
        "last": day["origin"],
        "period_end": archive.calendar[day["origin"]],
        "cutoff": day["cutoff"],
        "previous_cutoff": day.get("previous_cutoff"),
        "min_history": fx["nowcast"]["min_history"],
        "min_errors": fx["nowcast"]["min_errors"],
    })
    if bridge["covariance"] is None:
        raise ValueError(f"No joint nowcast uncertainty: {bridge['reason']}")
    return history, econ.conditional_var({
        "names": MACRO_NAMES,
        "history": history,
        "initial": {"mean": bridge["means"], "covariance": bridge["covariance"]},
        "current": day["origin"],
        "end": end,
        "max_lags": fx["max_lags"],
        "scenarios": fx["scenarios"],
    })


def fit_borrower(archive, day, history):
    """Fit Juniper's cash-flow equation on the quarters visible at the cutoff."""
    filed = archive.snapshot(day["cutoff"])["filed"]
    known = dict(filed)
    fit = econ.ardl(
        [row for _, row in history], [known.get(p) for p, _ in history], [p for p, _ in history], archive.dynamics
    )
    return fit, filed


def project(fit, filed, history, path, end, simulation):
    """Project one driver path to a point forecast and simulated percentiles."""
    drivers = econ.splice_drivers({"names": MACRO_NAMES, "drivers": history, "path": path, "end": end})
    point = econ.predict_ardl(fit, {"history": filed, "drivers": drivers, "end": end})
    draws = econ.simulate_ardl({
        "fit": fit,
        "history": filed,
        "drivers": history,
        "path": path,
        "end": end,
        "simulation": simulation,
    })
    return drivers, point, draws


def _quantile(archive, day, horizon):
    """Regress past outcomes on what was visible at the same point of each earlier quarter."""
    now = archive.snapshot(day["cutoff"])
    offset = day["cutoff"] - archive.calendar[day["origin"]]
    filing_lag = day["origin"] - now["filed"][-1][0]
    macro_lag = day["origin"] - now["macro"][-1][0]

    def predictors(origin):
        seen = archive.snapshot(archive.calendar[origin] + offset)
        filed, macro = dict(seen["filed"]), dict(seen["macro"])
        if origin - filing_lag not in filed or origin - macro_lag not in macro:
            return None
        return [filed[origin - filing_lag], *macro[origin - macro_lag]]

    outcomes = dict(now["filed"])
    rows = [
        (x, outcomes[p + horizon])
        for p in archive.calendar
        if p < day["origin"] and p + horizon in outcomes and (x := predictors(p)) is not None
    ]
    names = ["last_fcf", *MACRO_NAMES]
    spec = {"names": names, "intercept": True, "quantiles": [0.1, 0.5, 0.9]}
    fit = econ.quantile([x for x, _ in rows], [y for _, y in rows], spec)
    result = econ.predict_quantile(fit, [predictors(day["origin"])], names)
    low, middle, high = (row[0] for row in result["predictions"])
    if result["crossings"]:
        return {"value": middle, "p50": middle, "crossed": True}
    return {"value": middle, "p10": low, "p50": middle, "p90": high}


def _attempt(estimate):
    """Return the forecast fields, or the reason why there is no forecast."""
    try:
        return estimate()
    except (ValueError, RuntimeError) as error:
        return {"value": None, "reason": str(error)}


def _plan(plan, provider):
    if plan is None or plan["values"][PROVIDERS.index(provider)] is None:
        return {"value": None, "reason": "No guidance published by the cutoff"}
    column = PROVIDERS.index(provider)
    return {"value": plan["values"][column], "issued": plan["available"][column]}


def _year_ago(filed, ids, base):
    if base not in filed:
        return {"value": None, "reason": "No year-ago filing published by the cutoff"}
    return {"value": filed[base], "base_period": base, "base_id": ids[base], "steps": 4}


def _combine(archive, day, item, combination, forecasts, issued):
    """Weight the components on earlier decisions whose outcomes are visible now."""
    models = combination["models"]
    current = [issued[item["id"], m]["value"] for m in models]
    if None in current:
        missing = [m for m, value in zip(models, current, strict=True) if value is None]
        return {"value": None, "reason": f"No forecast from {', '.join(missing)}"}
    outcomes = dict(archive.snapshot(day["cutoff"])["filed"])
    comparable = [
        s
        for s in forecasts
        if s["decision"] < day["decision"]
        and s["slot"] == item["slot"]
        and s["period"] - s["origin"] == item["period"] - item["origin"]
    ]
    result = econ.combine_forecasts({
        "combination": combination,
        "history": [
            {
                "decision": s["decision"],
                "actual": outcomes.get(s["period"]),
                "forecasts": [issued[s["id"], m]["value"] for m in models],
            }
            for s in comparable
        ],
        "current": current,
    })
    if result["point"] is None:
        return {"value": None, "reason": result["fit"]["reason"]}
    return {"value": result["point"]}


def replay(archive, decisions, simulation, schedule=(), forecasts=()):
    """Issue every forecast at each decision, using only releases visible at its cutoff.

    `schedule` and `forecasts` hold earlier decisions, which supply the combination
    weights. Returns both with the new rows appended, ready for `evaluate_forecasts`.
    An attempt without a forecast keeps a null value and its reason.
    """
    schedule, forecasts = list(schedule), list(forecasts)
    issued = {(f["schedule_id"], f["model"]): f for f in forecasts}
    for day in decisions:
        seen = archive.snapshot(day["cutoff"])
        filed = dict(seen["filed"])
        last = seen["filed"][-1][0]
        end = day["origin"] + max(day["horizons"])

        def dynamic(day=day, end=end):
            history, outlook = macro_outlook(archive, day, end)
            fit, filed = fit_borrower(archive, day, history)
            _, point, draws = project(fit, filed, history, outlook["paths"][0], end, simulation)
            steps = zip(point["periods"], point["mean"], draws.steps, strict=True)
            return {p: {"value": mean, "p10": s.p10, "p50": s.p50, "p90": s.p90} for p, mean, s in steps}

        def univariate(filed=seen["filed"], last=last, end=end):
            spec = {"p": 4, "d": 0, "q": 0, "intercept": True, "select_p": True, "horizon": end - last}
            values = econ.arima([value for _, value in filed], spec).forecasts
            return {last + 1 + i: {"value": value} for i, value in enumerate(values)}

        paths = {"dynamic": _attempt(dynamic), "arima": _attempt(univariate)}
        for horizon in day["horizons"]:
            period = day["origin"] + horizon
            item = {
                "id": f"{day['id']}-h{horizon}",
                "issuer": ISSUER,
                "cohort": ISSUER,
                "target": "fcf",
                "unit": "USD",
                "slot": day["slot"],
                "scenario": "base",
                "origin": day["origin"],
                "origin_end": archive.calendar[day["origin"]],
                "period": period,
                "period_end": archive.calendar[period],
                "decision": day["decision"],
                "cutoff": day["cutoff"],
            }
            base = {"base_period": last, "base_id": seen["filing_ids"][last], "steps": period - last}
            attempts = {provider: _plan(seen["plans"].get(period), provider) for provider in PROVIDERS}
            attempts["seasonal"] = _year_ago(filed, seen["filing_ids"], period - 4)
            for model, path in paths.items():
                attempts[model] = {**path.get(period, path), **base}
            attempts["quantile"] = {
                **_attempt(lambda day=day, horizon=horizon: _quantile(archive, day, horizon)),
                **base,
            }

            schedule.append(item)
            for model in archive.fx["models"]:
                row = {"schedule_id": item["id"], "model": model, "issued": day["cutoff"], **attempts[model]}
                issued[item["id"], model] = row
                forecasts.append(row)
            for combination in archive.fx["combinations"]:
                fields = _combine(archive, day, item, combination["spec"], schedule[:-1], issued)
                row = {"schedule_id": item["id"], "model": combination["name"], "issued": day["cutoff"], **fields}
                issued[item["id"], combination["name"]] = row
                forecasts.append(row)
    return schedule, forecasts


def score(archive, schedule, forecasts, models, policy="latest"):
    """Score the named models on their common sample of published outcomes."""
    fields = ("id", "period", "available", "value")
    return econ.evaluate_forecasts({
        "as_of": AS_OF,
        "policy": policy,
        "models": models,
        "schedule": schedule,
        "forecasts": [f for f in forecasts if f["model"] in models],
        "actuals": [{"issuer": ISSUER, "target": "fcf", **{k: r[k] for k in fields}} for r in archive.issuer],
    })


def _explain(archive, study, forecasts):
    """Explain the guidance change and both misses for Q4 2025."""
    september, october = (
        {f["model"]: f["value"] for f in forecasts if f["schedule_id"] == key}
        for key in ("2025-09-30-h1", "2025-10-03-h0")
    )
    first, latest = sorted((r for r in archive.issuer if r["period"] == Q4), key=lambda r: r["available"])
    outcome = {
        "first": first["value"],
        "first_day": first["available"],
        "latest": latest["value"],
        "latest_day": latest["available"],
    }
    frozen = {"target": "Juniper Packaging FCF (USD)", "period": Q4, "decision": SEPTEMBER}

    update = econ.explain_forecast({
        **frozen,
        "components": [{"model": "management", "weight": 1, "forecast": september["management"]}],
        "update": {
            "decision": OCTOBER,
            "components": [
                {
                    "model": "management",
                    "weight": 1,
                    "forecast": october["management"],
                    "assumptions": october["management"],
                }
            ],
        },
    })
    assert update.update is not None
    assert_allclose(update.update["assumptions"], -2e6)
    print(f"Management guidance changed by ${update.update['change'] / 1e6:+.2f}m on 3 October.")

    miss = econ.explain_forecast({
        **frozen,
        "components": [
            {"model": "management", "weight": 0.8, "forecast": september["management"]},
            {"model": "supplied", "weight": 0.2, "forecast": september["supplied"]},
        ],
        "actual": outcome,
    })
    assert miss.error is not None
    assert_allclose(
        [miss.forecast, miss.error["first_error"], miss.error["latest_error"]],
        [9.2e6, 5.2e6, 6.2e6],
    )
    print(
        f"Prescribed 80/20 forecast ${miss.forecast / 1e6:.2f}m, "
        f"first error {miss.error['first_error'] / 1e6:+.2f}m, "
        f"revised error {miss.error['latest_error'] / 1e6:+.2f}m."
    )

    last = study["filed"][-1][0]
    dynamic = econ.explain_forecast({
        **frozen,
        "components": [
            {
                "model": "dynamic",
                "weight": 1,
                "forecast": september["dynamic"],
                "projection": {
                    "fit": study["fit"],
                    "initial": {
                        "last_period": last,
                        "history": [v for _, v in study["filed"]],
                        "drivers": [row for p, row in study["drivers"] if p <= Q4],
                    },
                    "realized": [row for p, row in archive.snapshot(AS_OF)["macro"] if last < p <= Q4],
                },
            }
        ],
        "actual": outcome,
    })
    assert dynamic.error is not None
    parts = {k: dynamic.error[k] / 1e6 for k in ("driver_error", "residual_error", "revision")}
    assert_allclose(sum(parts.values()), dynamic.error["latest_error"] / 1e6)
    print("Dynamic forecast miss ($m)", {k: round(v, 2) for k, v in parts.items()})


def _september(archive, simulation):
    """Compare the base and downside paths at the 30 September review."""
    day = next(d for d in archive.fx["decisions"] if d["decision"] == SEPTEMBER)
    end = day["origin"] + max(day["horizons"])
    history, outlook = macro_outlook(archive, day, end)
    fit, filed = fit_borrower(archive, day, history)
    keep = {**simulation, "retain_draws": True}
    points, draws, drivers = {}, {}, {}
    for path in outlook["paths"]:
        names, name = path["names"], path["name"]
        print(f"{name} macro path in decimal units, columns {names}")
        drivers[name], point, sample = project(fit, filed, history, path, end, keep)
        for period, row in drivers[name][len(history) :]:
            print(period, [round(v, 4) for v in row])
        step = point["periods"].index(Q4)
        points[name] = point["mean"][step]
        draws[name] = sample.steps[step].distribution.draws
    blend = econ.combine_forecasts({
        "combination": {"models": list(points), "method": "equal", "window": 2},
        "current": list(points.values()),
        "draws": list(draws.values()),
        "probabilities": [0.1, 0.5, 0.9],
    })
    print(
        f"Q4 FCF base ${points['base'] / 1e6:,.2f}m, downside ${points['downside'] / 1e6:,.2f}m, "
        f"equal mixture ${blend['point'] / 1e6:,.2f}m"
    )
    return {"fit": fit, "filed": filed, "drivers": drivers["base"]}


def _report(archive, schedule, forecasts):
    """Print the attempts, the scores by horizon and how the Q4 forecast moved."""
    counts = Counter((f["model"], f.get("reason") or "issued") for f in forecasts)
    print("Attempts by model and outcome")
    for (model, outcome), number in counts.items():
        print(f"  {model:<12}{number:>5}  {outcome}")

    print("Errors at quarter-end reviews on the common sample, USD millions")
    for group in score(archive, schedule, forecasts, SCORED).summaries:
        if group.slot != "close" or not group.scores:
            continue
        print(f"  {group.horizon} quarters ahead, {group.matched} reviews")
        for model in SCORED:
            result = group.scores[model]
            line = f"    {model:<12} mean absolute error {result['mae'] / 1e6:5.2f}, bias {result['bias'] / 1e6:+5.2f}"
            interval = result["interval"]
            if interval is not None:
                low, _, high = result["quantiles"]
                above = high["count"] - high["below"] - high["ties"]
                line += (
                    f", 80% range covered {interval['coverage']:.0%} of outcomes with {low['below']} below and {above} above, "
                    f"mean width {interval['width'] / 1e6:.2f}"
                )
            print(line)

    periods = {s["id"]: s for s in schedule}
    print("Q4 2025 dynamic FCF as information arrived, USD millions")
    for row in forecasts:
        item = periods[row["schedule_id"]]
        if row["model"] == "dynamic" and item["period"] == Q4 and item["decision"] >= SEPTEMBER:
            print(" ", row["schedule_id"][:10], f"{row['value'] / 1e6:,.2f}")


def main():
    """Replay the schedule, then study the September 2025 review."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--full", action="store_true", help="run the complete decision schedule and 199 draws")
    parser.add_argument(
        "--json", action="store_true", help="print the schedule, all forecast attempts and scores as JSON"
    )
    args = parser.parse_args()

    fx = json.loads(FIXTURE.read_text(encoding="utf-8"))
    archive = Archive(fx)
    decisions = fx["decisions"] if args.full else [d for d in fx["decisions"] if d["id"] >= "2023-01-01"]
    simulation = fx["simulation"] if args.full else {**fx["simulation"], "replications": 49}
    schedule, forecasts = replay(archive, decisions, simulation)
    if args.json:
        scores = score(archive, schedule, forecasts, SCORED)
        print(json.dumps({"schedule": schedule, "forecasts": forecasts, "scores": json.loads(scores.to_json())}))
        return

    print(f"{ISSUER}: {len(decisions)} decisions, {len(schedule)} targets, {len(forecasts)} forecast attempts")
    study = _september(archive, simulation)
    review = [s for s in schedule if s["id"] == "2025-09-30-h1"]
    issued = [f for f in forecasts if f["schedule_id"] == "2025-09-30-h1"]
    for policy, expected in [("first", [6, 8, 2]), ("latest", [7, 9, 3])]:
        result = score(archive, review, issued, BENCHMARKS, policy)
        assert_equal(result.matched, 1)
        errors = [result.summaries[0].scores[m]["bias"] / 1e6 for m in BENCHMARKS]
        assert_allclose(errors, expected)
        print(f"September errors for Q4 against the {policy} report, $m: {dict(zip(BENCHMARKS, errors, strict=True))}")
    _explain(archive, study, forecasts)
    _report(archive, schedule, forecasts)


if __name__ == "__main__":
    main()
