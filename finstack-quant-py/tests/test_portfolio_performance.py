"""Portfolio performance binding tests."""

from __future__ import annotations

import json
from pathlib import Path

import pandas as pd
import pytest

LINKED_RETURN_CASES = (
    Path(__file__).resolve().parents[2] / "finstack-quant/portfolio/tests/data/linked_return_status.json"
)


def test_twrr_modified_dietz_binding_matches_single_contribution_example() -> None:
    """The Python binding exposes Modified-Dietz TWRR from a ``TwrrPeriod`` dict."""
    from finstack_quant.portfolio import twrr_modified_dietz

    # A contribution on day 4 of a 10-day period keeps 6/10 of the period.
    period = {
        "start": "2024-01-01",
        "end": "2024-01-11",
        "beginning_market_value": 10_000_000.0,
        "ending_market_value": 10_500_000.0,
        "cashflows": [{"date": "2024-01-05", "amount": 1_000_000.0}],
    }

    assert twrr_modified_dietz(period) == pytest.approx(
        -0.04716981132075472,
        abs=1e-12,
    )


def test_twrr_linked_binding_geometrically_links_returns() -> None:
    """The Python binding exposes geometric TWRR linking."""
    from finstack_quant.portfolio import twrr_linked

    result = json.loads(twrr_linked([0.05, 0.03], ["2021-01-01", "2022-01-01", "2023-01-01"]).to_json())

    assert result["start"] == "2021-01-01"
    assert result["end"] == "2023-01-01"
    assert result["cumulative"] == pytest.approx(0.0815, abs=1e-12)
    assert result["annualised"] == pytest.approx(0.039951921965626254, abs=1e-12)
    assert result["is_annualised"] is True
    assert result["terminal_loss"] is False
    assert result["num_periods"] == 2

    leap = twrr_linked([0.10], ["2023-03-01", "2024-02-29"])
    assert leap.is_annualised is False
    assert leap.annualised is None


def test_linked_return_status_survives_json_and_frames() -> None:
    """The loss flag is independent of display rounding, including after restoration."""
    from finstack_quant.portfolio import LinkedReturn, twrr_linked

    for case in json.loads(LINKED_RETURN_CASES.read_text(encoding="utf-8")):
        expected = case["expected"]
        linked = twrr_linked(case["returns"], case["dates"])
        for result in (linked, LinkedReturn.from_json(linked.to_json())):
            assert result.start.isoformat() == expected["start"]
            assert result.end.isoformat() == expected["end"]
            assert result.cumulative == expected["cumulative"]
            assert result.is_annualised is expected["is_annualised"]
            assert result.terminal_loss is expected["terminal_loss"]
            assert result.num_periods == expected["num_periods"]
            annual = expected["annualised"]
            target = annual if annual in (None, -1.0, 1e-17) else pytest.approx(annual, abs=4e-16, rel=0.0)
            assert result.annualised == target
            wire = json.loads(result.to_json())
            assert wire == {**expected, "annualised": target}
            for row in (
                result.to_pyarrow().to_pylist()[0],
                result.to_polars().row(0, named=True),
                result.to_pandas().iloc[0].to_dict(),
            ):
                assert row["start"].isoformat() == expected["start"]
                assert row["end"].isoformat() == expected["end"]
                assert row["cumulative"] == expected["cumulative"]
                assert row["is_annualised"] == expected["is_annualised"]
                assert row["terminal_loss"] == expected["terminal_loss"]
                assert row["num_periods"] == expected["num_periods"]
                if annual is None:
                    assert pd.isna(row["annualised"])
                else:
                    assert row["annualised"] == target

    with pytest.raises(ValueError, match="terminal_loss"):
        LinkedReturn.from_json(
            '{"start":"2021-01-01","end":"2022-01-01","cumulative":0.1,"annualised":0.1,'
            '"terminal_loss":true,"is_annualised":true,"num_periods":1}'
        )


def test_dietz_scalar_rejects_rounded_partial_loss() -> None:
    from finstack_quant.portfolio import twrr_modified_dietz

    with pytest.raises(RuntimeError, match="partial loss"):
        twrr_modified_dietz({
            "start": "2024-01-01",
            "end": "2024-01-11",
            "beginning_market_value": 1.0,
            "ending_market_value": 1e-20,
        })
    assert (
        twrr_modified_dietz({
            "start": "2024-01-01",
            "end": "2024-01-11",
            "beginning_market_value": 1.0,
            "ending_market_value": 0.0,
        })
        == -1.0
    )


def test_twrr_modified_dietz_weights_dated_flows_by_calendar_days() -> None:
    """USD 900 on 1 July 2024 keeps 184 of 366 days: r = 200 / (100 + 900 * 184/366) = 366/1011."""
    from finstack_quant.portfolio import twrr_modified_dietz

    period = {
        "start": "2024-01-01",
        "end": "2025-01-01",
        "beginning_market_value": 100.0,
        "ending_market_value": 1200.0,
        "cashflows": [{"date": "2024-07-01", "amount": 900.0}],
    }
    assert twrr_modified_dietz(period) == 0.3620178041543027
    with pytest.raises(ValueError, match="outside the period"):
        twrr_modified_dietz({**period, "cashflows": [{"date": "2025-01-02", "amount": 900.0}]})


def test_twrr_linked_rejects_invalid_date_grid() -> None:
    """Mismatched, unsorted, or empty grids raise ValueError / TypeError."""
    from finstack_quant.portfolio import twrr_linked

    with pytest.raises(ValueError, match="valuation_dates"):
        twrr_linked([0.05, 0.03], ["2024-01-01", "2025-01-01"])
    with pytest.raises(ValueError, match="ascending order"):
        twrr_linked([0.05, 0.03], ["2024-01-01", "2024-01-01", "2025-01-01"])
    with pytest.raises(TypeError, match="sequence of dates"):
        twrr_linked([0.05], "2024-01-01")
    with pytest.raises(ValueError, match="final terminal -1"):
        twrr_linked([-1.0, 0.1], ["2021-01-01", "2021-07-01", "2022-01-01"])
    with pytest.raises(RuntimeError, match="total return calculation is not representable"):
        twrr_linked([1e308, 1e308], ["2021-01-01", "2021-07-01", "2022-01-01"])
    with pytest.raises(RuntimeError, match="underflow"):
        twrr_linked([5e-324], ["2021-01-01", "2024-01-01"])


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
