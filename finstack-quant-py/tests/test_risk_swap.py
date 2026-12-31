"""Independent adjacent-factor and two-sided zero-shock IRS controls."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
from finstack_quant.valuations.instruments import InterestRateSwap, instrument_cashflows, price_instrument

_CONTROLS = (
    Path(__file__).resolve().parents[2] / "finstack-quant/valuations/rates/tests/irs/metrics/adjacent_projection.json"
)


def test_adjacent_projection_parallel_and_bucketed_coupon_controls() -> None:
    """Check adjacent-rate admission, eight shocked prices and the flat key rates."""
    controls = json.loads(_CONTROLS.read_text(encoding="utf-8"))
    as_of = controls["as_of"]
    swap = InterestRateSwap.from_json(json.dumps(controls["swap"]))
    assert len(controls["markets"]) == 13
    assert len(controls["flat_metrics"]) == 24
    for label, case in controls["markets"].items():
        market = MarketContext()
        market.insert(
            DiscountCurve(
                "USD-DISC",
                as_of,
                [(0.0, 1.0), (0.5, case["df"])],
                interp="log_linear",
                extrapolation="extend",
                day_count="act_360",
            )
        )
        market.insert(
            ForwardCurve(
                "USD-TERM",
                as_of,
                [(0.0, 1.0), (0.25, case["start"]), (0.5, case["end"])],
                interp="log_linear",
                extrapolation="extend",
                day_count="act_360",
            )
        )
        if "unadmitted_rate" in case:
            rate = market.get_forward("USD-TERM").rate_between(0.25, 0.5, 0.25)
            assert abs(rate - case["unadmitted_rate"]) < 2e-31, label
            with pytest.raises(ValueError, match="Decimal conversion overflow"):
                instrument_cashflows(swap, market, as_of, "discounting")
            for requested in ([], ["pv_float"], ["pv_float", "dv01", "bucketed_dv01"]):
                with pytest.raises(ValueError, match="Decimal conversion overflow"):
                    price_instrument(swap, market, as_of, "discounting", requested)
            continue
        schedule = instrument_cashflows(swap, market, as_of, "discounting")
        (floating,) = [flow for flow in schedule.flows if flow["kind"] == "floating"]
        assert floating["date"] == "2025-04-02"
        assert abs(floating["amount"] - case["coupon"]) < case["tolerance"], label
        plain = price_instrument(swap, market, as_of, "discounting", ["pv_float"])
        assert abs(plain.price - case["price"]) < 2e-10, label
        assert abs(plain.metrics["pv_float"] - case["pv_float"]) < case["tolerance"], label
        risk = ["pv_float", "dv01", "bucketed_dv01"]
        if "residual_rate" in case:
            with pytest.raises(ValueError, match="Decimal conversion overflow"):
                price_instrument(swap, market, as_of, "discounting", risk)
            continue
        result = price_instrument(swap, market, as_of, "discounting", risk)
        measures = result.metrics
        assert abs(measures["pv_float"] - case["pv_float"]) < case["tolerance"], label
        assert abs(result.price - case["price"]) < 2e-10, label
        if label == "flat":
            for key, target in controls["flat_metrics"].items():
                if target == 0.0:
                    assert measures[key] == 0.0, key
                else:
                    assert abs(measures[key] - target) < (4e-11 if key == "dv01" else 2e-12), key
