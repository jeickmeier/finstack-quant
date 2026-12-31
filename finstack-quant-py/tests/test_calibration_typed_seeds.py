"""Typed calibration seeds, credit-index descriptions, quote coordinates and path strong error."""

import pytest

from finstack_quant.calibration import (
    CalibrationEnvelope,
    CalibrationPlan,
    CalibrationStep,
    DiscountCurveParams,
    RateQuote,
    calibrate,
    quote_coordinates,
)
from finstack_quant.core.market_data import BaseCorrelationCurve, CreditIndexState, HazardCurve


def test_typed_seeds_and_index_description_travel_as_their_wire_records() -> None:
    hazard = HazardCurve.flat("CDX-HAZ", "2025-01-15", 0.02, 0.4, "act_365f")
    correlation = BaseCorrelationCurve("CDX-BASE-CORR", [(3.0, 0.25), (100.0, 0.25)])
    index = CreditIndexState(
        id="CDX-INDEX-DATA",
        composition={"mode": "homogeneous", "num_constituents": 125, "recovery_rate": 0.4},
        index_credit_curve_id="CDX-HAZ",
        base_correlation_curve_id="CDX-BASE-CORR",
        correlation_bindings=[],
    )
    envelope = CalibrationEnvelope(CalibrationPlan([], id="seeds"), [index], prior_market=[hazard, correlation])
    assert [(seed["kind"], seed["id"]) for seed in envelope.prior_market] == [
        ("hazard_curve", "CDX-HAZ"),
        ("base_correlation_curve", "CDX-BASE-CORR"),
    ]
    assert envelope.market_data == [
        {
            "kind": "credit_index",
            "id": "CDX-INDEX-DATA",
            "composition": {"mode": "homogeneous", "num_constituents": 125, "recovery_rate": 0.4},
            "index_credit_curve_id": "CDX-HAZ",
            "base_correlation_curve_id": "CDX-BASE-CORR",
        }
    ]
    restored = calibrate(envelope).market.get_credit_index("CDX-INDEX-DATA")
    assert (restored.num_constituents, restored.index_credit_curve.id) == (125, "CDX-HAZ")


def test_quote_coordinates_report_the_executed_deposit_maturities() -> None:
    # Spot is two business days after Wednesday 15 January 2025: Friday 17 January.
    # The 3M and 6M deposits mature on 17 April and 17 July, both business days.
    quotes = [
        RateQuote.deposit("DEP-3M", "USD-SOFR-OIS", "3M", 0.052),
        RateQuote.deposit("DEP-6M", "USD-SOFR-OIS", "6M", 0.051),
    ]
    step = CalibrationStep(
        "USD-OIS", DiscountCurveParams(curve_id="USD-OIS", currency="USD", base_date="2025-01-15"), quote_set="ois"
    )
    market = calibrate(
        CalibrationEnvelope(CalibrationPlan([step], quote_sets={"ois": ["DEP-3M", "DEP-6M"]}), quotes)
    ).market
    assert quote_coordinates(market=market, curve_id="USD-OIS") == [
        {"quote_id": "DEP-3M", "pillar_date": "2025-04-17"},
        {"quote_id": "DEP-6M", "pillar_date": "2025-07-17"},
    ]
    with pytest.raises(ValueError, match="records its quotes"):
        quote_coordinates(market, "NO-SUCH-CURVE")


def test_strong_error_is_zero_against_itself_and_rejects_another_grid() -> None:
    from finstack_quant.models.monte_carlo import simulate_paths

    def gbm(num_steps: int) -> dict:
        return {
            "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": 0.20},
            "scheme": "exact",
            "use_parallel": False,
            "antithetic": False,
            "initial_state": [100.0],
            "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": num_steps},
            "num_paths": 64,
            "seed": "7",
        }

    exact = simulate_paths(gbm(4))
    assert exact.strong_error(reference=exact, factor=0) == 0.0
    with pytest.raises(ValueError, match="same stored paths"):
        exact.strong_error(simulate_paths(gbm(8)))
    with pytest.raises(IndexError, match="out of bounds"):
        exact.strong_error(exact, factor=3)
