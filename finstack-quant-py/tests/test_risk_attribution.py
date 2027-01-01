"""Independent linked-attribution and fixed-leg controls for the public Python API."""

from __future__ import annotations

from decimal import Decimal

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import (
    DiscountCurve,
    InflationCurve,
    InflationExpectedRelease,
    InflationIndex,
    MarketContext,
)
from finstack_quant.core.money import Money
from finstack_quant.portfolio import PortfolioError, brinson_linked
from finstack_quant.valuations.instruments import InflationSwap, price_instrument

_USD_SERIES = {
    "series_id": "US-CPI-U",
    "reference_base": "fixture=100",
    "seasonally_adjusted": False,
    "currency": "USD",
    "selection": "first",
}


def _sector(name: str, wp: str, wb: str, rp: float | None, rb: float | None) -> dict[str, str | float | None]:
    return {
        "sector": name,
        "portfolio_weight": wp,
        "benchmark_weight": wb,
        "portfolio_return": rp,
        "benchmark_return": rb,
    }


def _period(start: str, end: str, *sectors: dict[str, str | float | None]) -> dict[str, object]:
    return {
        "config": {
            "start": start,
            "end": end,
            "currency": "USD",
            "basis": {
                "portfolio_series_id": "PORT",
                "benchmark_series_id": "BENCH",
                "return_policy": "total_return",
                "valuation": "eod",
                "fx": "USD",
                "fees": "gross",
            },
        },
        "sectors": list(sectors),
    }


def test_brinson_linked_one_sector() -> None:
    # Exact dyadic gross returns 45/32 and 17/16 leave 11/32 in selection.
    report = brinson_linked([
        _period("2025-01-01", "2025-02-01", _sector("A", "1", "1", 0.125, 0.0625)),
        _period("2025-02-01", "2025-03-01", _sector("A", "1", "1", 0.25, 0.0)),
    ])
    assert report.portfolio_return_compounded == 0.40625
    assert report.benchmark_return_compounded == 0.0625
    assert report.active_return_compounded == 0.34375
    assert abs(report.linked_selection - 0.34375) < 1e-14
    assert report.linked_interaction == 0.0
    assert report.linked_allocation == 0.0


def test_brinson_linked_equal_growth() -> None:
    # Cariño (1999), portfolio/src/brinson.rs. The horizon coefficient is one.
    # The two period coefficients are ln(2) and 2 ln(2), with effects 1 and -1/2.
    report = brinson_linked([
        _period("2025-01-01", "2025-02-01", _sector("A", "1", "0", 1.0, None), _sector("B", "0", "1", None, 0.0)),
        _period("2025-02-01", "2025-03-01", _sector("A", "0", "0", None, None), _sector("B", "1", "1", -0.5, 0.0)),
    ])
    assert report.active_return_compounded == 0.0
    assert abs(report.linked_interaction - 0.6931471805599453) < 1e-14
    assert abs(report.linked_selection - (-0.6931471805599453)) < 1e-14
    assert abs(report.linked_allocation) < 1e-15


def test_brinson_linked_near_total_loss() -> None:
    # Exact dyadic growth factors 2^-106 and 2^-105. The two displayed returns
    # each round to -1, but their active difference is exactly -2^-106.
    report = brinson_linked([
        _period("2025-01-01", "2025-02-01", _sector("A", "1", "1", -0.9999999999999999, -0.9999999999999998)),
        _period("2025-02-01", "2025-03-01", _sector("A", "1", "1", -0.9999999999999999, -0.9999999999999999)),
    ])
    assert report.portfolio_return_compounded == -1.0
    assert report.benchmark_return_compounded == -1.0
    assert report.active_return_compounded == -1.232595164407831e-32
    assert abs(report.linked_selection - (-1.232595164407831e-32)) < 1.75e-46
    assert report.linked_allocation == 0.0
    assert report.linked_interaction == 0.0


@pytest.mark.parametrize(("rp", "rb"), [(-1.0, 0.0), (0.0, -1.5)])
def test_brinson_linked_rejects_nonpositive_growth(rp: float, rb: float) -> None:
    with pytest.raises(PortfolioError, match="strictly positive growth"):
        brinson_linked([_period("2025-01-01", "2025-02-01", _sector("A", "1", "1", rp, rb))])


def _swap(quote: str) -> InflationSwap:
    return (
        InflationSwap
        .builder()
        .id("INFL-SWAP")
        .notional(Money(1_000_000_000_000_000.0, Currency("USD")))
        .start_date("2025-01-01")
        .maturity("2026-01-01")
        .fixed_rate(Decimal(quote))
        .inflation_index_id("US-CPI")
        .inflation_series(_USD_SERIES)
        .discount_curve_id("USD-OIS")
        .day_count("act_365f")
        .business_day_convention("unadjusted")
        .side("pay")
        .lag("none")
        .interpolation("step")
        .base_cpi(100.0)
        .attributes({})
        .build()
    )


@pytest.mark.parametrize(
    ("quote", "expected"),
    [("0.02", 20_000_000_000_000.0), ("0.00000000000000001", 0.01), ("-0.00000000000000001", -0.01)],
)
def test_inflation_fixed_leg(quote: str, expected: float) -> None:
    # rates/src/inflation_swap/tests.rs. One ACT/365F year, unit DF and
    # USD 10^15 notional give exactly one signed cent at the tiny quotes.
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2025-01-01", 0.0, "act_365f"))
    market.insert(
        InflationCurve(
            "US-CPI",
            "2025-01-01",
            [(0.0, 100.0), (1.0, 100.0), (2.0, 100.0)],
            series=_USD_SERIES,
            day_count="act_365f",
            interp="linear",
            extrapolation="flat",
        )
    )
    market.insert_inflation_index(
        InflationIndex("US-CPI", [], _USD_SERIES, "2025-01-01").with_expected_releases([
            InflationExpectedRelease("2026-01-01", "2026-02-12", "2025-01-01")
        ])
    )
    result = price_instrument(_swap(quote), market, "2025-01-01", metrics=["pv_fixed"])
    assert abs(result["pv_fixed"] - expected) < 1e-17


def test_inflation_rejects_nonpositive_fixed_growth() -> None:
    with pytest.raises(ValueError, match=r"fixed_rate .*must be greater than -1"):
        _swap("-1")
