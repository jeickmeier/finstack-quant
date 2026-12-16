"""Replay Juniper Packaging's synthetic quarterly forecast decisions.

Run `uv run --no-sync python finstack-quant-py/examples/scripts/quarterly_borrower.py`
from the checkout. Add `--full` to include every origin and full simulation replications.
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
MACRO_NAMES = ["output", "cost", "rate"]
MODELS = ["management", "seasonal", "supplied"]


def _visible_macro_rows(releases, max_period, cutoff):
    latest = {}
    for r in releases:
        if r["entity"] != "macro" or r["period"] > max_period or r["available"] > cutoff or r["name"] not in MACRO_NAMES:
            continue
        col = MACRO_NAMES.index(r["name"])
        key = (r["period"], col)
        cand = (r["available"], r["id"], r["value"])
        if key not in latest or cand[:2] > latest[key][:2]:
            latest[key] = cand
    by_period = {}
    for (period, col), (_, _, value) in latest.items():
        row = by_period.setdefault(period, [None, None, None])
        row[col] = value
    return [(p, row) for p, row in sorted(by_period.items()) if all(v is not None for v in row)]


def _visible_entity_series(releases, entity, name, max_period, cutoff):
    latest = {}
    for r in releases:
        if r["entity"] == entity and r["name"] == name and r["period"] <= max_period and r["available"] <= cutoff:
            cand = (r["available"], r["id"], r["value"])
            if r["period"] not in latest or cand[:2] > latest[r["period"]][:2]:
                latest[r["period"]] = cand
    return dict(sorted(latest.items()))


def _visible_guidance(guidance, name, period, cutoff, model):
    matches = [
        g
        for g in guidance
        if g["entity"] == ISSUER and g["name"] == name and g["period"] == period and g["model"] == model and g["available"] <= cutoff
    ]
    return max(matches, key=lambda g: (g["available"], g["id"]))


def _path_drivers(macro_history, path, end):
    k = len(path["names"])
    rows = {p: list(vals) for p, vals in macro_history if p < path["first"]}
    for step in range(end - path["first"] + 1):
        rows[path["first"] + step] = list(path["mean"][step * k : (step + 1) * k])
    return sorted(rows.items())


def _macro_fit(fx, dec, end):
    macro_history = _visible_macro_rows(fx["releases"], dec["origin"] - 1, dec["cutoff"])
    last_macro = macro_history[-1][0]
    pending_first = last_macro + 1 if last_macro + 1 <= dec["origin"] else dec["origin"]
    end_map = {c["period"]: c["period_end"] for c in fx["calendar"]}
    bridge = econ.nowcast({
        "entity": "macro",
        "targets": MACRO_NAMES,
        "releases": fx["releases"],
        "monthly": fx["nowcast"]["monthly"],
        "rules": fx["nowcast"]["rules"],
        "calendar": fx["calendar"],
        "first": pending_first,
        "last": dec["origin"],
        "period_end": end_map.get(dec["origin"], dec["period_end"]),
        "cutoff": dec["cutoff"],
        "previous_cutoff": dec.get("previous_cutoff"),
        "min_history": fx["nowcast"]["min_history"],
        "min_errors": fx["nowcast"]["min_errors"],
    })
    history = [(p, row) for p, row in macro_history if p < pending_first]
    initial = (
        {"mean": bridge["means"], "covariance": bridge["covariance"]}
        if pending_first <= dec["origin"] and bridge["covariance"] is not None and all(v is not None for v in bridge["means"])
        else None
    )
    var_fit = econ.conditional_var({
        "names": MACRO_NAMES,
        "history": history,
        "initial": initial,
        "current": dec["origin"],
        "end": end,
        "max_lags": fx["max_lags"],
        "scenarios": fx["scenarios"],
    })
    return bridge, history, var_fit


def _fit_ardl(releases, macro_history, cutoff, dynamics):
    last_macro = macro_history[-1][0]
    series = _visible_entity_series(releases, ISSUER, "fcf", last_macro, cutoff)
    periods = [p for p, _ in macro_history]
    x = [row for _, row in macro_history]
    y = [series[p][2] if p in series else None for p in periods]
    fit = econ.ardl(x, y, periods, {
        "names": dynamics["names"],
        "orders": dynamics["orders"],
        "seasonal": dynamics["seasonal"],
    })
    history = [(p, series[p][2]) for p in periods if p in series]
    return fit, history


def _build_actuals(releases, end_map):
    return [
        {
            "id": r["id"],
            "issuer": ISSUER,
            "target": "fcf",
            "period": r["period"],
            "available": max(r["available"], end_map.get(r["period"], r["period_end"])),
            "value": r["value"],
        }
        for r in releases
        if r["entity"] == ISSUER and r["name"] == "fcf"
    ]


def _scores(sep, fcf_series, guidance, actuals, policy):
    schedule = [{
        "id": f"q4-{sep['id']}",
        "issuer": ISSUER,
        "cohort": ISSUER,
        "target": "fcf",
        "unit": "USD",
        "origin": sep["origin"],
        "origin_end": sep["period_end"],
        "period": Q4,
        "period_end": 20453,
        "decision": SEPTEMBER,
        "cutoff": sep["cutoff"],
        "scenario": "base",
        "slot": sep["slot"],
    }]
    base_av, base_id, base_val = fcf_series[Q4 - 4]
    mgmt = _visible_guidance(guidance, "fcf", Q4, sep["cutoff"], "management")
    supp = _visible_guidance(guidance, "fcf", Q4, sep["cutoff"], "supplied")
    points = [
        {"schedule_id": schedule[0]["id"], "model": "management", "issued": mgmt["available"], "value": mgmt["value"]},
        {
            "schedule_id": schedule[0]["id"],
            "model": "seasonal",
            "issued": sep["cutoff"],
            "value": base_val,
            "base_id": base_id,
            "base_period": Q4 - 4,
            "steps": 4,
        },
        {"schedule_id": schedule[0]["id"], "model": "supplied", "issued": supp["available"], "value": supp["value"]},
    ]
    result = econ.evaluate_forecasts({
        "as_of": 20518,
        "policy": policy,
        "models": MODELS,
        "schedule": schedule,
        "forecasts": points,
        "actuals": actuals,
    })
    assert_equal(result["matched"], 1)
    return [result["summaries"][0]["scores"][model]["bias"] / 1e6 for model in MODELS], {
        p["model"]: p["value"] for p in points
    }


def _explain(spec, sep, sep_fit, sep_history, base_drivers, base_dynamic_q4, sep_points, actuals):
    q4_actuals = sorted((a for a in actuals if a["period"] == Q4), key=lambda a: a["available"])
    first, latest = q4_actuals
    oct_dec = next(d for d in spec["decisions"] if d["decision"] == OCTOBER)
    revised_mgmt = _visible_guidance(spec["guidance"], "fcf", Q4, oct_dec["cutoff"], "management")["value"]
    frozen = {"target": "Juniper Packaging FCF (USD)", "period": Q4, "decision": SEPTEMBER}

    update = econ.explain_forecast({
        **frozen,
        "components": [{"model": "management", "weight": 1, "forecast": sep_points["management"]}],
        "update": {
            "decision": OCTOBER,
            "components": [{"model": "management", "weight": 1, "forecast": revised_mgmt, "assumptions": revised_mgmt}],
        },
    })
    assert update["update"] is not None
    assert_allclose(update["update"]["assumptions"], -2e6)
    print(f"Management guidance changed by ${update['update']['change'] / 1e6:+.2f}m on 3 October.")

    outcome = {
        "first": first["value"],
        "first_day": first["available"],
        "latest": latest["value"],
        "latest_day": latest["available"],
    }
    miss = econ.explain_forecast({
        **frozen,
        "components": [
            {"model": "management", "weight": 0.8, "forecast": sep_points["management"]},
            {"model": "supplied", "weight": 0.2, "forecast": sep_points["supplied"]},
        ],
        "actual": outcome,
    })
    assert miss["error"] is not None
    assert_allclose(
        [miss["forecast"], miss["error"]["first_error"], miss["error"]["latest_error"]],
        [9.2e6, 5.2e6, 6.2e6],
    )
    print(
        f"Prescribed 80/20 forecast ${miss['forecast'] / 1e6:.2f}m, "
        f"first error {miss['error']['first_error'] / 1e6:+.2f}m, "
        f"revised error {miss['error']['latest_error'] / 1e6:+.2f}m."
    )

    realized = [row for p, row in _visible_macro_rows(spec["releases"], Q4, 20500) if sep_history[-1][0] < p <= Q4]
    dynamic = econ.explain_forecast({
        **frozen,
        "components": [{
            "model": "dynamic",
            "weight": 1,
            "forecast": base_dynamic_q4,
            "projection": {
                "fit": sep_fit,
                "initial": {
                    "last_period": sep_history[-1][0],
                    "history": [v for _, v in sep_history],
                    "drivers": [row for p, row in base_drivers if p <= Q4],
                },
                "realized": realized,
            },
        }],
        "actual": outcome,
    })
    assert dynamic["error"] is not None
    parts = {k: dynamic["error"][k] / 1e6 for k in ("driver_error", "residual_error", "revision")}
    assert_allclose(sum(parts.values()), dynamic["error"]["latest_error"] / 1e6)
    print("Dynamic forecast miss ($m)", {k: round(v, 2) for k, v in parts.items()})


def main():
    """Compose promoted econ kernels for Juniper Packaging's Q4 2025 outlook."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--full", action="store_true", help="run the complete decision schedule and 199 draws")
    full = parser.parse_args().full

    spec = json.loads(FIXTURE.read_text(encoding="utf-8"))
    decisions = spec["decisions"] if full else [d for d in spec["decisions"] if d["id"] >= "2023-01-01"]
    fcf_dynamics = next(t for t in spec["targets"] if t["name"] == "fcf")["dynamics"]
    replications = spec["simulation"]["replications"] if full else 49
    end_map = {c["period"]: c["period_end"] for c in spec["calendar"]}
    actuals = _build_actuals(spec["releases"], end_map)

    sep = next(d for d in spec["decisions"] if d["id"] == "2025-09-30")
    sep_end = sep["origin"] + max(sep["horizons"])
    _bridge, sep_macro, sep_var = _macro_fit(spec, sep, sep_end)
    sep_fit, sep_history = _fit_ardl(spec["releases"], sep_macro, sep["cutoff"], fcf_dynamics)
    print(f"{ISSUER}, 30 September 2025. {len(decisions)} scheduled decisions.")
    for path in sep_var["paths"]:
        names = path["names"]
        print(f"{path['name']} macro path in decimal units, columns {names}")
        for i in range(0, len(path["mean"]), len(names)):
            print(path["first"] + i // len(names), [round(v, 4) for v in path["mean"][i : i + len(names)]])

    base_drivers = _path_drivers(sep_macro, sep_var["paths"][0], sep_end)
    down_drivers = _path_drivers(sep_macro, sep_var["paths"][1], sep_end)
    pred_base = econ.predict_ardl(sep_fit, {"history": sep_history, "drivers": base_drivers, "end": sep_end})
    pred_down = econ.predict_ardl(sep_fit, {"history": sep_history, "drivers": down_drivers, "end": sep_end})

    pre_drivers = [(p, row) for p, row in sep_macro if p < sep_var["paths"][0]["first"]]
    k = len(MACRO_NAMES)
    var_n = sep_var["paths"][0]["n_obs"]
    first_innov = pre_drivers[-1][0] - var_n + 1
    macro_innov = [(first_innov + i, sep_var["paths"][0]["innovations"][i * k : (i + 1) * k]) for i in range(var_n)]
    sim_base = econ.simulate_ardl({
        "fit": sep_fit,
        "history": sep_history,
        "drivers": pre_drivers,
        "path": sep_var["paths"][0],
        "end": sep_end,
        "macro_innovations": macro_innov,
        "simulation": {**spec["simulation"], "replications": replications, "retain_draws": True},
    })
    sim_down = econ.simulate_ardl({
        "fit": sep_fit,
        "history": sep_history,
        "drivers": pre_drivers,
        "path": sep_var["paths"][1],
        "end": sep_end,
        "macro_innovations": None,
        "simulation": {**spec["simulation"], "replications": replications, "retain_draws": True},
    })

    q4_idx = pred_base["periods"].index(Q4)
    base_dynamic_q4 = pred_base["mean"][q4_idx]
    down_dynamic_q4 = pred_down["mean"][q4_idx]
    blend = econ.combine_forecasts({
        "combination": {"models": ["dynamic", "downside"], "method": "equal", "window": 2, "distribution": True},
        "history": [],
        "current": [base_dynamic_q4, down_dynamic_q4],
        "draws": [sim_base["steps"][q4_idx]["distribution"]["draws"], sim_down["steps"][q4_idx]["distribution"]["draws"]],
        "probabilities": [0.1, 0.5, 0.9],
    })
    print(f"Q4 FCF dynamic base ${base_dynamic_q4 / 1e6:,.2f}m vs downside ${down_dynamic_q4 / 1e6:,.2f}m (50/50 blend ${blend['point'] / 1e6:,.2f}m)")

    fcf_series = _visible_entity_series(spec["releases"], ISSUER, "fcf", sep["origin"], sep["cutoff"])
    first, sep_points = _scores(sep, fcf_series, spec["guidance"], actuals, "first")
    latest, _ = _scores(sep, fcf_series, spec["guidance"], actuals, "latest")
    assert_allclose(first, [6, 8, 2])
    assert_allclose(latest, [7, 9, 3])
    print(f"Q4 errors (forecast minus actual, $m) for {MODELS}\nFirst {first}, revised {latest}")

    print("Q4 2025 dynamic FCF as information arrived, USD millions")
    for dec in decisions:
        if dec["decision"] < SEPTEMBER:
            continue
        _b, macro_h, var_f = _macro_fit(spec, dec, Q4)
        fit_d, hist_d = _fit_ardl(spec["releases"], macro_h, dec["cutoff"], fcf_dynamics)
        pred_d = econ.predict_ardl(fit_d, {"history": hist_d, "drivers": _path_drivers(macro_h, var_f["paths"][0], Q4), "end": Q4})
        print(dec["id"], f"{pred_d['mean'][pred_d['periods'].index(Q4)] / 1e6:,.2f}")

    _explain(spec, sep, sep_fit, sep_history, base_drivers, base_dynamic_q4, sep_points, actuals)


if __name__ == "__main__":
    main()
