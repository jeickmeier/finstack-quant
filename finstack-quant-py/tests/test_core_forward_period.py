"""Interval forward queries use Rust validation in every host."""

import math

import pytest

from finstack_quant.core.market_data import ForwardCurve


def _curve() -> ForwardCurve:
    return ForwardCurve.flat("USD-SOFR-3M", "2025-01-01", 0.04, "act_360")


@pytest.mark.parametrize(
    ("start", "end"),
    [(1.0, 0.5), (1.0, 1.0), (math.nan, 1.0), (0.0, math.nan), (-math.inf, 1.0), (0.0, math.inf)],
)
def test_rate_between_rejects_invalid_interval(start: float, end: float) -> None:
    with pytest.raises(ValueError, match=r"requires finite t1 < t2"):
        _curve().rate_between(start, end, 0.25)


@pytest.mark.parametrize("accrual", [0.0, -0.25, math.nan, math.inf])
def test_rate_between_rejects_invalid_accrual(accrual: float) -> None:
    with pytest.raises(ValueError, match="accrual_year_fraction"):
        _curve().rate_between(0.0, 0.25, accrual)


# Simple forwards from a 4% continuous flat curve. Binary64 rounding allowance.
@pytest.mark.parametrize(
    ("start", "end", "tau", "expected"),
    [
        (0.0, 1.0, 1.0, 0.040810774192388224),
        (-1.0, -0.5, 0.5, 0.04040268005351162),
        (2.0, 2.25, 0.25, 0.040200668336672234),
    ],
)
def test_rate_between_on_flat_curve_includes_pre_base_intervals(
    start: float, end: float, tau: float, expected: float
) -> None:
    assert _curve().rate_between(start, end, tau) == pytest.approx(expected, rel=1e-13)
