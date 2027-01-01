"""Goldens for ``finstack_quant.core``."""

from __future__ import annotations

import json
import pickle
import re
from typing import Any

import pytest

from finstack_quant.core.dates import Schedule
from finstack_quant.core.market_data import InflationCurve
from finstack_quant.core.math.stats import realized_variance_ohlc
from finstack_quant.models.correlation import cholesky_psd, nearest_correlation

from .fixtures import load

VARIANCE_CASES = load("core/realized_variance.json")["cases"]
RESTORE_CASES = [case for case in load("core/schedule_formula.json")["cases"] if "schedule" in case]


@pytest.mark.parametrize("case", RESTORE_CASES, ids=lambda case: case["id"])
def test_schedule_restoration(case: dict[str, Any]) -> None:
    """Replay the stored grids, including payment collisions and malformed arrays."""
    expected = case["expected"]
    payload = json.dumps(case["schedule"])
    if expected.get("accepted") is True:
        schedule = Schedule.from_json(payload)
        assert json.loads(schedule.to_json()) == case["schedule"]
        restored = pickle.loads(pickle.dumps(schedule))  # noqa: S301 - bytes produced above in this test
        assert json.loads(restored.to_json()) == case["schedule"]
    else:
        assert expected["error"] == "wire"
        with pytest.raises(ValueError, match=re.escape(expected["message"]) or r".+"):
            Schedule.from_json(payload)


@pytest.mark.parametrize("case", VARIANCE_CASES, ids=lambda case: case["id"])
def test_realized_variance_matches_the_cited_formulas(case: dict[str, Any]) -> None:
    """Each OHLC estimator reproduces its published formula."""
    expected = case["expected"]["annualized_variance"]
    assert expected["tolerance"]["type"] == "abs"
    assert realized_variance_ohlc(case["inputs"]) == pytest.approx(
        expected["value"], rel=0, abs=expected["tolerance"]["value"]
    )


def test_rank_deficient_correlation_factor_matches_numpy() -> None:
    """The pivoted factor keeps rows and columns in input order."""
    suite = load("core/correlation_factor.json")
    (case,) = suite["cases"]
    factor = cholesky_psd(case["matrix"], case["n"], case["pivot_tolerance"])
    entries = [entry for row in factor for entry in row]
    assert entries == pytest.approx(case["factor"], rel=0, abs=suite["meta"]["extra"]["tolerance"]["absolute"])


def test_nearest_correlation_matches_numpy_projections() -> None:
    """The projection has a unit diagonal and no negative eigenvalue."""
    suite = load("core/nearest_correlation.json")
    bound = suite["meta"]["extra"]["tolerance"]["absolute"]
    assert len(suite["cases"]) == 2
    for case in suite["cases"]:
        rows = nearest_correlation(case["matrix"], case["n"], case["options"])
        entries = [entry for row in rows for entry in row]
        assert entries == pytest.approx(case["nearest"], rel=0, abs=bound), case["id"]


def test_cpi_between_knots_matches_its_closed_form() -> None:
    """Log-linear CPI follows constant annual growth between its knots."""
    suite = load("core/interpolation.json")
    case = next(case for case in suite["cases"] if case["curve"] == "cpi")
    knots = [(t, level) for t, level in case["knots"]]
    curve = InflationCurve(
        "US-CPI",
        "2025-01-01",
        knots,
        series={
            "series_id": "US-CPI-U",
            "reference_base": "fixture=100",
            "seasonally_adjusted": False,
            "currency": "USD",
            "selection": "first",
        },
        day_count="act_365f",
        interp="log_linear",
        extrapolation="extend",
    )
    for time, expected in case["queries"]:
        assert curve.cpi(time) == pytest.approx(expected, rel=suite["meta"]["extra"]["tolerance"]["relative"], abs=0)
