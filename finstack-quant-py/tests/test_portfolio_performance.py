"""Portfolio performance binding tests."""

from __future__ import annotations

import json

import pytest


def test_twrr_modified_dietz_binding_matches_gips_example() -> None:
    """The Python binding exposes Modified-Dietz TWRR from a ``TwrrPeriod`` dict."""
    from finstack_quant.portfolio import twrr_modified_dietz

    period = {
        "beginning_market_value": 10_000_000.0,
        "ending_market_value": 10_500_000.0,
        "cashflows": [
            {
                "amount": 1_000_000.0,
                "fraction_of_period_remaining": 0.60,
            }
        ],
    }

    assert twrr_modified_dietz(period) == pytest.approx(
        -500_000.0 / 10_600_000.0,
        abs=1e-12,
    )


def test_twrr_linked_binding_geometrically_links_returns() -> None:
    """The Python binding exposes geometric TWRR linking."""
    from finstack_quant.portfolio import twrr_linked

    result = json.loads(twrr_linked([0.05, 0.03], ["2021-01-01", "2022-01-01", "2023-01-01"]).to_json())

    assert result["start"] == "2021-01-01"
    assert result["end"] == "2023-01-01"
    assert result["cumulative"] == pytest.approx(0.0815, abs=1e-12)
    assert result["annualised"] == pytest.approx(1.0815**0.5 - 1.0, abs=1e-12)
    assert result["is_annualised"] is True
    assert result["terminal_loss"] is False
    assert result["num_periods"] == 2

    leap = twrr_linked([0.10], ["2023-03-01", "2024-02-29"])
    assert leap.is_annualised is False
    assert leap.annualised is None


def test_twrr_linked_rejects_invalid_date_grid() -> None:
    """Mismatched, unsorted, or empty grids raise ValueError / TypeError."""
    from finstack_quant.portfolio import twrr_linked

    with pytest.raises(ValueError, match="valuation_dates"):
        twrr_linked([0.05, 0.03], ["2024-01-01", "2025-01-01"])
    with pytest.raises(ValueError, match="ascending order"):
        twrr_linked([0.05, 0.03], ["2024-01-01", "2024-01-01", "2025-01-01"])
    with pytest.raises(TypeError, match="sequence of dates"):
        twrr_linked([0.05], "2024-01-01")


def test_mwr_xirr_binding_solves_money_weighted_return() -> None:
    """The Python binding exposes money-weighted return from dated cashflows."""
    from finstack_quant.portfolio import mwr_xirr

    cashflows = [
        {"date": "2025-01-01", "amount": -100.0},
        {"date": "2026-01-01", "amount": 110.0},
    ]

    assert mwr_xirr(cashflows) == pytest.approx(0.10, abs=1e-6)


def test_mwr_xirr_preserves_cashflow_amount_errors() -> None:
    from typing import cast

    from finstack_quant.portfolio import mwr_xirr

    class InvalidAmount:
        def __float__(self) -> float:
            raise RuntimeError("cashflow amount failed")

    with pytest.raises(RuntimeError, match="cashflow amount failed"):
        mwr_xirr([("2025-01-01", -100.0), ("2026-01-01", cast("float", InvalidAmount()))])
