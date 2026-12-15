"""Run three synthetic Econ studies with the Rust and WASM examples' inputs.

Run from the repository root with
`uv run --no-sync python finstack-quant-py/examples/scripts/applied_research.py`.
The small samples illustrate the estimators and timing conventions. Their
p-values do not establish forecast superiority on an actual portfolio.
"""

import json
from pathlib import Path

from numpy.testing import assert_allclose, assert_equal

from finstack_quant import econ

FIXTURE = Path(__file__).resolve().parents[3] / "finstack-quant/econ/examples/applied_research.json"


def _compare(quarter_ends, target, unit, scenario, paths, outcomes):
    # Synthetic quarter-end decisions use inputs from the prior day. Each
    # realized outcome is immediately observable at the next quarter end.
    assert_equal(len(quarter_ends), len(outcomes) + 1)
    schedule = []
    forecasts = []
    issuer = "Synthetic holdout"
    # The first two decisions need pre-holdout releases to verify their bases.
    # These synthetic zeroes document timing and never enter the scored outcomes.
    actuals = [
        {
            "id": f"{target}-release-{period}",
            "issuer": issuer,
            "target": target,
            "period": period,
            "available": available,
            "value": 0.0,
        }
        for period, available in enumerate([quarter_ends[0] - 90, quarter_ends[0]])
    ]
    for i, value in enumerate(outcomes):
        decision, period_end = quarter_ends[i : i + 2]
        origin, period = i + 1, i + 2
        schedule_id = f"{target}-{origin}"
        schedule.append({
            "id": schedule_id,
            "issuer": issuer,
            "target": target,
            "unit": unit,
            "origin": origin,
            "origin_end": decision,
            "period": period,
            "period_end": period_end,
            "decision": decision,
            "cutoff": decision - 1,
            "slot": "close",
            "scenario": scenario,
            "cohort": "holdout",
        })
        for model, path in paths.items():
            assert_equal(len(path), len(outcomes))
            forecasts.append({
                "schedule_id": schedule_id,
                "issued": decision - 1,
                "model": model,
                "value": path[i],
                "base_period": origin - 1,
                "base_id": f"{target}-release-{origin - 1}",
                "steps": 2,
            })
        actuals.append({
            "id": f"{target}-release-{period}",
            "issuer": issuer,
            "target": target,
            "period": period,
            "available": period_end,
            "value": value,
        })
    result = econ.evaluate_forecasts({
        "as_of": quarter_ends[-1],
        "frequency": "quarterly",
        "policy": "first",
        "models": list(paths),
        "schedule": schedule,
        "forecasts": forecasts,
        "actuals": actuals,
    })
    assert_equal(result["matched"], len(outcomes))
    assert_equal(result["summaries"][0]["tested_depth"], 2)
    return result["summaries"][0]


def _credit(c):
    fit = econ.logit(c["signals"], c["downgrades"], c["logit"])
    probabilities = econ.predict_logit(fit, c["new_signals"], c["logit"]["names"])
    incumbent = c["incumbent"]
    challenger = [{**row, "probability": p} for row, p in zip(incumbent["rows"], probabilities, strict=True)]
    base = econ.evaluate_events(incumbent)["overall"]
    logit = econ.evaluate_events({**incumbent, "rows": challenger})["overall"]
    # The fourth issuer's downgrade arrived after the March scoring cutoff.
    assert_equal([base["count"], logit["count"]], [3, 3])
    assert_allclose([base["brier"], logit["brier"]], [0.25, 0.0625])

    # Absorb issuer intercepts and cluster uncertainty by issuer and quarter.
    within = econ.fixed_effects(c["leverage"], c["spread_bp"], c["within"])
    cd = econ.panel_dependence(within)
    slope = within["fit"]["coefficients"][0]
    assert_allclose(slope, 30.0)
    assert_allclose(within["fit"]["covariance"][0][0], 223 / 14)
    assert_equal(cd["valid_pairs"], 3)
    print(
        f"Downgrade Brier {logit['brier']:.4f} vs {base['brier']:.4f}, "
        f"spread {slope:.1f} bp per leverage turn, two-way SE {within['fit']['std_errors'][0]:.2f}, "
        f"CD {cd['cd']:.2f}"
    )


def _cash(c, quarter_ends):
    # Eleven firms have two observations apiece. Each bootstrap draw keeps a
    # firm's observations together. This demonstration uses 99 draws for speed.
    x, y = c["growth"], c["cash_flow_m"]
    new_x, names = c["new_growth"], c["quantile"]["names"]
    quantiles = econ.quantile(x, y, c["quantile"])
    forecast = econ.predict_quantile(quantiles, new_x, names)
    downside, median = forecast["predictions"]
    assert_equal(forecast["crossings"], 0)
    assert_allclose([downside[0], median[0]], [6.0, 10.0], atol=1e-6)
    uncertainty = quantiles["uncertainty"]
    assert_equal(uncertainty["cluster_count"], 11)
    assert_equal(len(uncertainty["std_errors"]), 4)
    # Bootstrap entries follow quantile order, then coefficient order.
    print(
        f"At −1% sales growth, cash flow ($m) P10 {downside[0]:.2f}, median {median[0]:.2f}. "
        f"P10 slope SE {uncertainty['std_errors'][1]:.2f} per percentage point"
    )

    # Compare a robust fit with ordinary regression after a one-off $40m receipt.
    huber = econ.robust(x, y, c["robust"])
    assert_equal(huber["weights"][10] < 0.25, True)
    paths = {
        "median": median,
        "management": c["management_m"],
        "huber": econ.predict_robust(huber, new_x, names),
        "ols": econ.predict(econ.linear(x, y, c["ols"]), new_x, names)["mean"],
    }
    evaluation = _compare(quarter_ends, "cash_flow", "USD millions", "supplied_growth", paths, c["actual_m"])
    scores = evaluation["scores"]
    assert_equal(len(evaluation["comparisons"]), 6)
    assert_allclose(scores["median"]["mae"], 10 / 6, atol=1e-6)
    assert_allclose(evaluation["comparisons"][0]["mean_difference"], -2.0, atol=1e-6)
    # For the two-step forecasts, the Bartlett variance is 23/3. R gives 2*pt(-sqrt(40/23), 5).
    assert_allclose(evaluation["comparisons"][0]["p_value"], 0.244419000965796, atol=1e-6)
    assert_allclose(scores["management"]["calibration"]["slope"], 17 / 12)
    print(
        "Cash flow MAE ($m) under supplied growth · "
        + ", ".join(f"{model} {scores[model]['mae']:.2f}" for model in paths)
        + f". Management calibration p {scores['management']['calibration']['p_value']:.3e}, "
        f"median vs management DM p {evaluation['comparisons'][0]['p_value']:.3f}"
    )
    flat = econ.predict_quantile(quantiles, [[0.0] for _ in new_x], names)
    flat_paths = {"median": flat["predictions"][1], "management": c["management_m"]}
    sensitivity = _compare(quarter_ends, "cash_flow", "USD millions", "flat_growth", flat_paths, c["actual_m"])
    flat_scores = sensitivity["scores"]
    assert_allclose(flat_scores["median"]["mae"], 4.0, atol=1e-6)
    assert_allclose(flat_scores["management"]["mae"], scores["management"]["mae"])
    print(
        f"With flat growth the median MAE is ${flat_scores['median']['mae']:.2f}m. "
        "Both estimates condition on assumed growth."
    )


def _portfolio(p, quarter_ends):
    # Estimate the common spread move on the training period alone. Cluster
    # adjacent training rows in pairs when fitting next period's excess return.
    factors = econ.pca(p["changes_bp"], p["pca"])
    exposure = econ.linear(factors["scores"], p["next_return_bp"], p["exposure"])
    projected = econ.project_pca(factors, p["new_changes_bp"], p["pca"]["names"])
    common = econ.reconstruct_pca(factors, projected)
    assert_allclose(common[1][0], -6)
    forecast = econ.predict(exposure, projected, p["exposure"]["names"])
    paths = {"pc1": forecast["mean"], "flat": [0.0] * len(projected)}
    scores = _compare(quarter_ends, "excess_return", "bp", "base", paths, p["actual_bp"])["scores"]
    assert_allclose([scores["pc1"]["mae"], scores["flat"]["mae"]], [7 / 6, 17 / 6])
    print(
        f"PC1 explains {factors['explained_variance'][0]:.1%} of training variance. "
        f"Exposure {exposure['coefficients'][1]:.3f}, clustered SE {exposure['std_errors'][1]:.3f}. "
        f"Holdout MAE {scores['pc1']['mae']:.2f} vs {scores['flat']['mae']:.2f} bp"
    )


if __name__ == "__main__":
    study = json.loads(FIXTURE.read_text(encoding="utf-8"))
    _credit(study["credit"])
    _cash(study["cash"], study["quarter_ends"])
    _portfolio(study["portfolio"], study["quarter_ends"])
