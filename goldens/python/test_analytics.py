"""Goldens for ``finstack_quant.analytics``."""

from __future__ import annotations

from typing import Any

import numpy as np
import pandas as pd
import pytest

from finstack_quant.analytics import Performance, max_drawdown

from .fixtures import load

SUITE = load("analytics/performance.json")
(CASE,) = SUITE["cases"]
BOUND = SUITE["meta"]["extra"]["tolerance"]["absolute"]


@pytest.fixture(scope="module")
def performance() -> Performance:
    """The ten-fund panel of the fixture."""
    panel = CASE["panel"]
    returns = pd.DataFrame(
        dict(zip(panel["ticker_names"], panel["series"], strict=True)), index=pd.to_datetime(panel["dates"][1:])
    )
    return Performance.from_returns(returns, initial_date=panel["dates"][0], frequency=panel["frequency"])


def _approx(value: Any) -> Any:
    return pytest.approx(value, rel=0, abs=BOUND)


def test_correlation_matrix_matches_exact_products(performance: Performance) -> None:
    result = performance.correlation_matrix()
    assert result.n_obs == len(CASE["panel"]["series"][0])
    assert list(result.tickers) == CASE["panel"]["ticker_names"]
    assert np.asarray(result.matrix) == _approx(np.asarray(CASE["correlation"]))


def test_three_factor_regression_matches_the_exact_normal_equations(performance: Performance) -> None:
    series, expected = CASE["panel"]["series"], CASE["regression"]
    result = performance.multi_factor_greeks(len(series) - 1, series[:3], 0.0)
    assert result.n_obs == expected["n_obs"]
    assert list(result.betas) == _approx(expected["betas"])
    for name in ("alpha", "r_squared", "adjusted_r_squared", "residual_vol"):
        assert getattr(result, name) == _approx(expected[name]), name


def test_drawdown_path_matches_its_decimal_wealth(performance: Performance) -> None:
    assert performance.get_drawdown_series()[0] == _approx(CASE["drawdown"])
    assert performance.max_drawdown().to_list()[0] == _approx(CASE["max_drawdown"])
    assert max_drawdown(CASE["panel"]["series"][0]) == _approx(CASE["max_drawdown"])


def test_monthly_statistics_match_compounded_months(performance: Performance) -> None:
    result = performance.period_stats(0, "monthly")
    for name, expected in CASE["monthly"].items():
        assert getattr(result, name) == (_approx(expected) if isinstance(expected, float) else expected), name
