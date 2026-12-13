"""Typed ``RevolvingCredit`` class, builder and per-path Monte Carlo result.

Mirrors the Rust ``revolving_credit`` surface: envelope round trips, the
builder one setter per Rust setter, deterministic and stochastic pricing, the
path-retaining ``price_with_paths`` and the draw option cost metric.
"""

from __future__ import annotations

import datetime
import json
import pickle

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import (
    DiscountCurve,
    HazardCurve,
    MarketContext,
    ScalarTimeSeries,
)
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import (
    EnhancedMonteCarloResult,
    RevolvingCredit,
    RevolvingCreditBuilder,
    instrument_cashflows,
    price_instrument,
)
from tests.tests_typed_helpers import projection_curve

AS_OF = datetime.date(2024, 1, 15)
MATURITY = datetime.date(2027, 1, 15)
HAZARD_ID = "BORROWER-HZ"


def market() -> MarketContext:
    """Flat 3% OIS discounting, a flat 4% SOFR-3M index with its fixings and a rising hazard curve."""
    fixings = [(AS_OF - datetime.timedelta(days=days), 0.04) for days in range(24, -1, -1)]
    ctx = (
        MarketContext()
        .insert(DiscountCurve.flat("USD-OIS", AS_OF, 0.03, "act_365f"))
        .insert(projection_curve("USD-SOFR-3M", AS_OF, [(10.0, 0.04)]))
        .insert(
            HazardCurve(
                HAZARD_ID, AS_OF, [(1.0, 0.04), (3.0, 0.10), (5.0, 0.14)], recovery_rate=0.4, day_count="act_365f"
            )
        )
    )
    ctx.insert_series(ScalarTimeSeries("FIXING:USD-SOFR-3M", fixings, "step", "error"))
    return ctx


def stochastic_spec(volatility: float, spread: dict[str, object], *, credit: bool) -> dict[str, object]:
    return {
        "stochastic": {
            "utilization_process": {
                "mean_reverting": {
                    "theta": 0.6,
                    "kappa": 1.0,
                    "sigma": volatility,
                    "spread_sensitivity": 0.0,
                }
            },
            "mc_config": {
                "correlation_matrix": None,
                "credit_spread_process": spread,
                "interest_rate_process": None,
                "util_credit_corr": 0.5 if credit else None,
            },
        }
    }


def builder(draw_repay_spec: dict[str, object] | None = None, *, credit: bool = False) -> RevolvingCreditBuilder:
    """Floating SOFR + 250bp facility, USD 50M committed, USD 10M drawn."""
    b = (
        RevolvingCredit
        .builder()
        .id("RCF-PY")
        .commitment(Money(50_000_000.0, Currency("USD")))
        .drawn(Money(10_000_000.0, "USD"))
        .issue_date(AS_OF)
        .maturity(MATURITY)
        .rate(RevolvingCredit.example().rate)
        .day_count("act_360")
        .yield_basis("act_360")
        .frequency("3M")
        .quote_compounding("quarterly")
        .fees({
            "commitment_fee_tiers": [{"threshold": "0", "bp": "25"}],
            "usage_fee_tiers": [{"threshold": "0", "bp": "10"}],
            "facility_fee_bp": 5.0,
        })
        .draw_repay_spec(draw_repay_spec if draw_repay_spec is not None else {"deterministic": []})
        .discount_curve_id("USD-OIS")
        .recovery_rate(0.4)
        .leq(0.5 if credit else 0.0)
    )
    if credit:
        b = b.credit_curve_id(HAZARD_ID)
    return b


def with_sampling(facility: RevolvingCredit, *, mc_paths: int = 8) -> RevolvingCredit:
    """Price with ``mc_paths`` antithetic estimators (``2 * mc_paths`` simulated paths)."""
    envelope = json.loads(facility.to_json())
    envelope["instrument"]["spec"]["instrument_pricing_overrides"] = {
        "model_config": {"mc_paths": mc_paths, "mc_antithetic": True}
    }
    return RevolvingCredit.from_json(json.dumps(envelope))


def market_anchored() -> dict[str, object]:
    return {
        "market_anchored": {
            "credit_curve_id": HAZARD_ID,
            "kappa": 0.5,
            "implied_vol": 0.4,
            "tenor_years": None,
        }
    }


def test_example_round_trips_through_the_envelope_and_pickle() -> None:
    facility = RevolvingCredit.example()
    assert facility.id == "RCF-USD-3Y"
    assert not facility.is_stochastic
    envelope = json.loads(facility.to_json())
    assert envelope["instrument"]["type"] == "revolving_credit"
    again = RevolvingCredit.from_json(facility.to_json())
    assert json.loads(again.to_json()) == envelope
    restored = pickle.loads(pickle.dumps(facility))  # noqa: S301 - trusted in-process round trip
    assert json.loads(restored.to_json()) == envelope
    assert facility.to_dict()["id"] == "RCF-USD-3Y"
    assert "revolving_credit" not in facility.to_dict()


def test_from_json_rejects_other_instrument_types() -> None:
    from finstack_quant.valuations.instruments import TermLoan

    with pytest.raises(ValueError, match="revolving_credit"):
        RevolvingCredit.from_json(TermLoan.example().to_json())
    with pytest.raises(ValueError, match=r"(?i)json"):
        RevolvingCredit.from_json("{not json")


def test_builder_sets_every_field_and_getters_read_them_back() -> None:
    facility = builder(credit=True).build()
    assert facility.id == "RCF-PY"
    assert facility.commitment == Money(50_000_000.0, Currency("USD"))
    assert facility.drawn == Money(10_000_000.0, Currency("USD"))
    assert facility.issue_date == AS_OF
    assert facility.maturity == MATURITY
    assert "floating" in facility.rate
    assert str(facility.day_count) == "act_360"
    assert str(facility.frequency) == "3M"
    assert facility.fees["facility_fee_bp"] == 5.0
    assert facility.draw_repay_spec == {"deterministic": []}
    assert facility.discount_curve_id == "USD-OIS"
    assert facility.credit_curve_id == HAZARD_ID
    assert facility.recovery_rate == 0.4
    assert facility.leq == 0.5
    assert str(facility.stub) == "short_front"
    assert facility.expiry in (None, MATURITY)
    assert isinstance(facility.default_model, str)
    deps = facility.market_dependencies()
    assert "USD-OIS" in json.dumps(deps)
    assert "RevolvingCreditBuilder" in repr(RevolvingCredit.builder().id("X"))
    assert "RCF-PY" in repr(facility)


def test_builder_accepts_a_bare_fixed_rate_and_is_consumed_by_build() -> None:
    b = builder().rate(0.06)
    facility = b.build()
    assert facility.rate == {"fixed": {"rate": 0.06}}
    with pytest.raises(ValueError, match="consumed"):
        b.build()


def test_builder_reports_missing_required_fields() -> None:
    with pytest.raises(ValueError, match=r"(?i)missing|required"):
        RevolvingCredit.builder().id("RCF-MISSING").build()


def test_deterministic_facility_prices_the_same_typed_and_as_json() -> None:
    facility = RevolvingCredit.example()
    ctx = market()
    typed = price_instrument(facility, ctx, AS_OF, metrics=["dv01"])
    via_json = price_instrument(json.loads(facility.to_json()), ctx, AS_OF, "default", metrics=["dv01"])
    assert typed.value.amount == pytest.approx(via_json.value.amount, rel=1e-12)
    assert typed.metrics["dv01"] == pytest.approx(via_json.metrics["dv01"], rel=1e-9)
    with pytest.raises(TypeError, match="typed instrument instance or a canonical instrument envelope dict"):
        price_instrument(facility.to_json(), ctx, AS_OF, "default", metrics=["dv01"])
    # A deterministic schedule has no simulated draws, hence no draw option cost.
    assert price_instrument(facility, ctx, AS_OF, metrics=["draw_option_cost"])["draw_option_cost"] == 0.0
    with pytest.raises(ValueError, match="stochastic"):
        facility.price_with_paths(ctx, AS_OF)


def test_raw_cashflow_schedule_matches_the_json_schedule() -> None:
    facility = RevolvingCredit.example()
    ctx = market()
    schedule = facility.raw_cashflow_schedule(ctx, AS_OF)
    frame = schedule.to_pandas()
    assert not frame.empty
    assert not schedule.to_polars().is_empty()
    envelope = json.loads(facility.to_json())
    via_json = json.loads(instrument_cashflows(envelope, ctx, AS_OF, "discounting").to_json())
    assert len(json.loads(schedule.to_json())["flows"]) == len(via_json["flows"])


def test_price_with_paths_returns_every_path_and_the_option_cost() -> None:
    facility = with_sampling(builder(stochastic_spec(0.25, market_anchored(), credit=True), credit=True).build())
    assert facility.is_stochastic
    ctx = market()
    result = facility.price_with_paths(ctx, AS_OF)
    assert isinstance(result, EnhancedMonteCarloResult)
    assert result.num_simulated_paths == 16
    assert result.num_paths == 8  # antithetic pairs
    assert result.pv.currency == Currency("USD")
    assert len(result.path_pvs) == 16
    assert len(result.path_draw_option_costs) == 16
    assert len(result.utilization_paths) == 16
    assert len(result.credit_spread_paths) == 16
    assert len(result.observation_dates) == len(result.utilization_paths[0])
    # Draws at a margin below a widening fair spread cost the lender.
    assert result.draw_option_cost.amount < 0.0
    assert result.draw_option_cost_std_error is not None
    assert result.pv_std_error is not None
    assert result.draw_option_cost_ci_95 is not None
    assert result.pv_ci_95 is not None
    low, high = result.draw_option_cost_ci_95
    assert low.amount <= result.draw_option_cost.amount <= high.amount
    wire = json.loads(result.to_json())
    assert wire["mc_result"]["estimate"]["sampling"]["type"] == "antithetic"
    assert wire["draw_option_cost"]["sampling"]["type"] == "antithetic"
    assert result.pv_ci_95[0].amount <= result.pv.amount <= result.pv_ci_95[1].amount

    frame = result.to_pandas()
    assert list(frame.columns) == ["path", "pv", "draw_option_cost"]
    assert len(frame) == 16
    assert frame["draw_option_cost"].mean() == pytest.approx(sum(result.path_draw_option_costs) / 16)
    assert result.to_arrow().num_rows == 16
    assert result.to_polars().height == 16

    # JSON, dict and pickle round trips.
    again = EnhancedMonteCarloResult.from_json(result.to_json())
    assert again.draw_option_cost == result.draw_option_cost
    restored = pickle.loads(pickle.dumps(result))  # noqa: S301 - trusted in-process round trip
    assert restored.pv == result.pv
    assert set(json.loads(result.to_json())) == {"mc_result", "path_results", "draw_option_cost"}
    assert "EnhancedMonteCarloResult" in repr(result)

    # The metric reports the same Monte Carlo mean.
    metric = price_instrument(facility, ctx, AS_OF, metrics=["draw_option_cost"])["draw_option_cost"]
    assert metric == pytest.approx(result.draw_option_cost.amount, rel=1e-9)


def test_constant_spread_at_the_margin_has_zero_option_cost() -> None:
    facility = with_sampling(builder(stochastic_spec(0.25, {"constant": 0.025}, credit=False)).build())
    result = facility.price_with_paths(market(), AS_OF)
    assert all(cost == 0.0 for cost in result.path_draw_option_costs)
    assert result.draw_option_cost.amount == 0.0


def test_builder_accepts_dated_commitment_margin_and_fee_steps() -> None:
    fees = {
        "upfront_fee": None,
        "commitment_fee_tiers": [{"threshold": "0", "bp": "50"}],
        "usage_fee_tiers": [],
        "facility_fee_bp": 0.0,
        "steps": [{"date": "2026-01-15", "commitment_delta_bp": 25.0, "usage_delta_bp": 0.0, "facility_delta_bp": 0.0}],
    }
    facility = (
        builder()
        .fees(fees)
        .commitment_steps([
            {"date": "2026-07-15", "amount": {"amount": "30000000", "currency": "USD"}, "reduction_fee_bp": "25"}
        ])
        .margin_steps([{"date": "2026-01-15", "delta_bp": "100"}])
        .build()
    )
    assert facility.commitment_steps[0]["amount"]["amount"] == "30000000"
    assert facility.margin_steps == [{"date": "2026-01-15", "delta_bp": "100"}]
    assert facility.fees["steps"][0]["commitment_delta_bp"] == 25.0
    round_trip = RevolvingCredit.from_json(facility.to_json())
    assert round_trip.commitment_steps == facility.commitment_steps
    # A step below the drawn balance is a build-time error naming the step.
    with pytest.raises(ValueError, match="below the drawn balance"):
        builder().commitment_steps([
            {"date": "2026-07-15", "amount": {"amount": "5000000", "currency": "USD"}, "reduction_fee_bp": "0"}
        ]).build()


def test_builder_accepts_a_letter_of_credit_sublimit() -> None:
    lc = {
        "sublimit": {"amount": "4000000", "currency": "USD"},
        "outstanding": {"amount": "2000000", "currency": "USD"},
        "events": [{"date": "2026-01-15", "amount": {"amount": "1000000", "currency": "USD"}, "is_issue": True}],
        "fee_bp": None,
        "fronting_fee_bp": 12.5,
        "leq": 0.5,
    }
    facility = builder().lc(lc).build()
    assert facility.lc["fronting_fee_bp"] == 12.5
    assert facility.lc["events"][0]["is_issue"] is True
    assert builder().lc(None).build().lc is None
    with pytest.raises(ValueError, match="sublimit"):
        builder().lc({**lc, "outstanding": {"amount": "5000000", "currency": "USD"}}).build()


def test_builder_accepts_percentage_upfront_scheduled_fees_and_oid_switch() -> None:
    fees = {
        "upfront_fee": {"fraction_of_commitment": 0.02},
        "commitment_fee_tiers": [{"threshold": "0", "bp": "50"}],
        "usage_fee_tiers": [],
        "facility_fee_bp": 0.0,
        "steps": [],
    }
    facility = (
        builder()
        .fees(fees)
        .scheduled_fees([{"date": "2026-03-01", "amount": {"amount": "100000", "currency": "USD"}}])
        .oid_eir({"include_fees": False})
        .build()
    )
    assert facility.fees["upfront_fee"] == {"fraction_of_commitment": 0.02}
    assert facility.scheduled_fees[0]["amount"]["amount"] == "100000"
    assert facility.oid_eir == {"include_fees": False}
    assert builder().oid_eir(None).build().oid_eir is None
    without_fees = price_instrument(facility, market(), AS_OF, metrics=["oid_eir_amortization"]).metrics["oid_eir_rate"]
    with_fees = price_instrument(
        builder().fees(fees).oid_eir({"include_fees": True}).build(),
        market(),
        AS_OF,
        metrics=["oid_eir_amortization"],
    ).metrics["oid_eir_rate"]
    # The 2% upfront fee and the running fees lift the origination effective rate.
    assert with_fees > without_fees
