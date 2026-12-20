"""Independent adjacent-factor and two-sided zero-shock IRS controls."""

from __future__ import annotations

import json
from pathlib import Path

from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
from finstack_quant.valuations.instruments import InterestRateSwap, instrument_cashflows, price_instrument

_CONTROLS = (
    Path(__file__).resolve().parents[2] / "finstack-quant/valuations/rates/tests/irs/metrics/adjacent_projection.json"
)


def test_adjacent_projection_parallel_and_bucketed_coupon_controls() -> None:
    """Pin both coupon signs, eight shocked prices and all base key rates in USD."""
    controls = json.loads(_CONTROLS.read_text(encoding="utf-8"))
    as_of = controls["as_of"]
    swap = InterestRateSwap.from_json(json.dumps(controls["swap"]))
    assert len(controls["markets"]) == 10
    assert len(controls["base_metrics"]) == 24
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
        schedule = instrument_cashflows(swap, market, as_of, "discounting")
        (floating,) = [flow for flow in schedule.flows if flow["kind"] == "floating"]
        assert floating["date"] == "2025-04-02"
        assert abs(floating["amount"] - case["coupon"]) < case["tolerance"], label
        result = price_instrument(swap, market, as_of, "discounting", ["pv_float", "dv01", "bucketed_dv01"])
        measures = result.metrics
        assert abs(measures["pv_float"] - case["pv_float"]) < case["tolerance"], label
        assert abs(result.price - case["price"]) < 2e-10, label
        if label == "base":
            for key, target in controls["base_metrics"].items():
                if target == 0.0:
                    assert measures[key] == 0.0, key
                else:
                    assert abs(measures[key] - target) < (4e-11 if key == "dv01" else 2e-12), key
