"""Direct parameter moves on the actual curve clock (SCENARIOS 005, 006, 008)."""

from datetime import date

import pytest

from finstack_quant.core.market_data import DiscountCurve, InflationCurve, MarketContext, PriceCurve
from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario

AS_OF = date(2025, 1, 15)


def test_exact_factor_coordinates_and_an_unmatched_calendar_anniversary() -> None:
    market = MarketContext()
    market.insert(
        DiscountCurve(
            "USD-OIS",
            AS_OF,
            [(0.0, 1.0), (0.5, 0.98), (1.0, 0.96), (2.0, 0.92)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    # 181 days to Jul 15, so the calendar anniversary cannot address 0.5.
    missing = OperationSpec.curve_node_bp("discount", "USD-OIS", [("6M", 0.0)], "exact")
    with pytest.raises(KeyError, match="6M"):
        apply_scenario(ScenarioSpec("missing", [missing]), market, AS_OF)
    nodes = OperationSpec.curve_node_bp("discount", "USD-OIS", [("time:0.5", 50.0), ("2025-01-15+2Y", 25.0)], "exact")
    result = apply_scenario(ScenarioSpec("mixed", [nodes]), market, AS_OF)
    curve = result.market.get_discount("USD-OIS")
    assert curve.bucket_times == [0.0, 0.5, 1.0, 2.0]
    # Fifty-digit Decimal values of D exp(-t s), with s in decimal rates.
    # Permit binary64 interpolation and exponential rounding only.
    assert abs(curve.df(0.5) - 0.9775530599495109) < 1e-14
    assert abs(curve.df(1.0) - 0.96) < 1e-14
    assert abs(curve.df(2.0) - 0.9154114808572677) < 1e-14


def test_cpi_nodes_shift_annual_growth_and_preserve_the_anchor() -> None:
    market = MarketContext()
    market.insert(
        InflationCurve(
            "US-CPI",
            AS_OF,
            [(0.0, 100.0), (1.0, 102.0), (2.0, 104.04)],
            series={
                "series_id": "US-CPI-U",
                "reference_base": "fixture=100",
                "seasonally_adjusted": False,
                "currency": "USD",
                "selection": "first",
            },
            day_count="act_365f",
            interp="log_linear",
            extrapolation="flat",
        )
    )
    anchor = OperationSpec.curve_node_bp("inflation", "US-CPI", [("time:0", 0.0)], "exact")
    with pytest.raises(KeyError, match="time:0"):
        apply_scenario(ScenarioSpec("anchor", [anchor]), market, AS_OF)
    up = OperationSpec.curve_node_bp("inflation", "US-CPI", [("2027-01-15", 100.0)], "exact")
    result = apply_scenario(ScenarioSpec("growth", [up]), market, AS_OF)
    cpi = result.market.get_inflation_curve("US-CPI").cpi_levels
    # Two annual periods at 3% instead of 2%, applied to 100. Allow a few
    # binary64 ulps in the annualization and level reconstruction.
    assert cpi[:2] == [100.0, 102.0]
    assert abs(cpi[2] - 106.09) < 1e-13


def test_signed_commodity_and_eligible_zero_index_pillars() -> None:
    market = MarketContext()
    market.insert(
        PriceCurve(
            "WTI",
            AS_OF,
            [(0.0, -10.0), (1.0, 17.0)],
            kind="price",
            day_count="act_365f",
            interp="linear",
            extrapolation="flat",
        )
    )
    market.insert(
        PriceCurve(
            "VIX",
            AS_OF,
            [(0.0, 15.0), (1.0, 20.0)],
            kind="vol_index",
            day_count="act_365f",
            interp="linear",
            extrapolation="flat",
        )
    )
    spec = ScenarioSpec(
        "levels",
        [
            OperationSpec.commodity_curve_node_pct("WTI", [("time:0", -150.0), ("2026-01-15", -100.0)], "exact"),
            OperationSpec.vol_index_node_pts("VIX", [("2025-01-15", -15.0)], "interpolate"),
        ],
    )
    result = apply_scenario(spec, market, AS_OF)
    # SCENARIOS-008 controls. Relative sign reversal and literal zero for WTI.
    # A single point request is flat across the VIX parameters.
    assert result.market.get_price_curve("WTI").prices == [5.0, 0.0]
    assert result.market.get_vol_index_curve("VIX").prices == [0.0, 5.0]
