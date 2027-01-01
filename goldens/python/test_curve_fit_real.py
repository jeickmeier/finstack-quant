"""Historical index closes against R. See goldens/data/curve_fit/real_cohorts.md."""

from __future__ import annotations

import pandas as pd
import pytest

from finstack_quant.curve_fit import CurveQuery, ModelSpec, fit

from .fixtures import load


def test_real_cohorts_match_r() -> None:
    panel = load("curve_fit/real_cohorts.json")
    assert [case["id"] for case in panel["cases"]] == [
        "earlier",
        "latest",
        "distant",
        "above_gate",
        "below_gate",
        "freeze_0",
        "freeze_5",
        "freeze_20",
    ]
    for case in panel["cases"]:
        inputs, expected = case["inputs"], case["expected"]
        rows = pd.DataFrame({c["name"]: c["data"]["values"] for c in inputs["data"]["columns"]})
        fitted = fit(ModelSpec(inputs["spec"]), rows)
        published = fitted.publish("2027-01-01")
        assert len(published.cohorts) == 4
        assert len(inputs["grid"]) == 18
        assert expected["refused"] == (case["id"] == "below_gate")
        if not expected["refused"]:
            assert len(expected["curves"]) == 4
        for index, cohort in enumerate(published.cohorts):
            market = inputs["spec"]["cohort"]["levels"][index]
            summary = cohort["summary"]
            assert summary["cohort"] == market
            assert summary["knots"] == expected["knots"]
            if inputs["spec"]["loss"]["kind"] == "squared":
                assert summary["min_pivot"] == pytest.approx(expected["initial_pivot"], rel=0, abs=1e-13)
            if expected["refused"]:
                assert summary["outcome"] == {"status": "unidentified", "check": "pivot"}
                assert cohort["curve"] is None
                continue
            reference = expected["curves"][index]
            assert summary["outcome"] == {"status": "converged"}
            assert summary["cohort"] == reference["cohort"]
            if reference["scale"] is None:
                assert summary["scale"] is None
            else:
                assert summary["scale"] == pytest.approx(reference["scale"], rel=0, abs=1e-7)
            nodes = cohort["curve"]["nodes"]
            assert [n["x"] for n in nodes] == expected["nodes"]
            assert [n["value"] for n in nodes] == pytest.approx(reference["values"], rel=0, abs=expected["tolerance"])
            served = [published.value(CurveQuery(market, x)) for x in inputs["grid"]]
            assert served == pytest.approx(reference["served"], rel=0, abs=expected["tolerance"])
