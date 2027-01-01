"""Typed ``RevolvingCredit`` class, builder and per-path Monte Carlo result.

Mirrors the Rust ``revolving_credit`` surface: envelope round trips, the
builder one setter per Rust setter, deterministic and stochastic pricing, the
path retention via ``price_instrument`` and the draw option cost metric.
"""

from __future__ import annotations

import datetime
from decimal import Decimal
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
from finstack_quant.models.capture import PathDataset, with_path_chunks
from finstack_quant.models.monte_carlo import MoneyEstimate
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.composite import CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod
from finstack_quant.valuations.instruments import (
    PriceExtras,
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
        .business_day_convention("modified_following")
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
    if draw_repay_spec is not None and "stochastic" in draw_repay_spec:
        b = b.instrument_pricing_overrides({
            "model_config": {"mc_paths": 8, "mc_antithetic": True, "mc_seed_scenario": "base"}
        })
    return b


def with_sampling(facility: RevolvingCredit, *, mc_paths: int = 8, antithetic: bool = True) -> RevolvingCredit:
    """Request independent estimator groups with paired legs by default."""
    envelope = json.loads(facility.to_json())
    envelope["instrument"]["spec"]["instrument_pricing_overrides"] = {
        "model_config": {"mc_paths": mc_paths, "mc_antithetic": antithetic, "mc_seed_scenario": "base"}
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
    assert type(facility.rate).__name__ == "FloatingRateSpec"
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
    assert facility.rate == Decimal("0.06")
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
    assert price_instrument(facility, ctx, AS_OF, metrics=["draw_spread_attribution"])["draw_spread_attribution"] == 0.0
    requested = price_instrument(facility, ctx, AS_OF, extras={"capture": {"paths": {"mode": "all"}}})
    assert requested.price == typed.price
    assert requested.capture is not None
    assert requested.capture.error
    assert requested.capture.paths is None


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


def test_capture_returns_every_path_and_the_option_cost() -> None:
    facility = with_sampling(builder(stochastic_spec(0.25, market_anchored(), credit=True), credit=True).build())
    assert facility.is_stochastic
    ctx = market()
    extras = PriceExtras(capture={"paths": {"mode": "all"}})
    assert extras.capture["paths"]["mode"] == "all"
    result = price_instrument(facility, ctx, AS_OF, metrics=["draw_spread_attribution"], extras=extras)
    ordinary = price_instrument(facility, ctx, AS_OF, metrics=["draw_spread_attribution"])
    assert ordinary.capture is None
    assert result.details == ordinary.details
    assert result.details["type"] == "revolving_credit"
    data = result.details["data"]
    pv = MoneyEstimate.from_json(json.dumps(data["pv"]))
    cost = MoneyEstimate.from_json(json.dumps(data["draw_spread_attribution"]))
    assert pv.num_paths == cost.num_paths == 8
    assert pv.num_simulated_paths == cost.num_simulated_paths == 16
    assert pv.mean.currency == Currency("USD")
    assert pv.mean.amount == result.price == ordinary.price
    assert cost.mean.amount == result["draw_spread_attribution"] == ordinary["draw_spread_attribution"]
    assert pv.sampling == cost.sampling == {"type": "antithetic"}

    # Deterministic 16-path (8 antithetic pairs, mc_seed_scenario="base") Record 11 §3
    # weekly OU grid regression pins, including paired estimator standard errors.
    assert pv.mean.amount == pytest.approx(7_817_709.407915902, rel=1e-12)
    assert cost.mean.amount == pytest.approx(-1_204_341.8466745052, rel=1e-12)
    assert pv.stderr == pytest.approx(65_219.822690681634, rel=1e-12)
    assert cost.stderr == pytest.approx(48_420.20513076695, rel=1e-12)
    for estimate in (pv, cost):
        assert estimate.ci_lower.amount < estimate.mean.amount < estimate.ci_upper.amount

    assert result.capture is not None
    assert result.capture.error is None
    paths = result.capture.paths
    assert paths is not None
    assert paths.is_complete()
    assert paths.num_paths_total == 16
    # This floating facility projects the index from its market forward curve.
    assert [factor["name"] for factor in paths.factors] == ["utilization", "forward_rate", "credit_spread"]
    states = paths.to_numpy()
    assert states.shape[0] == 16
    assert states.shape[2] == 3
    path = paths.path(0)
    assert paths.as_of == AS_OF
    assert paths.simulation_factors == paths.factors
    simulation = paths.simulation_table().to_pandas()
    first = simulation[simulation.path_id == 0]
    assert first.time.tolist() == path["simulation_times"]
    assert len(first) == paths.run["num_steps"] + 1
    columns = [factor["name"] for factor in paths.simulation_factors]
    assert first[columns].to_numpy().ravel().tolist() == path["simulation_states"]
    assert path["dates"][0] == AS_OF.isoformat()
    assert len(path["dates"]) == len(path["times"]) == states.shape[1]
    assert set(path["schedule"]) == {"flows", "opening", "meta"}
    assert paths.cashflows_table().num_rows > 0
    assert paths.points_table().num_rows == 16 * states.shape[1]
    table = paths.outcomes_table()
    frame = table.to_pandas()
    assert table.num_rows == table.to_polars().height == 16
    assert list(frame["path_id"]) == list(range(16))
    assert list(frame["partner"]) == [i ^ 1 for i in range(16)]
    assert list(frame["pv"][:3]) == pytest.approx(
        [8_368_403.150679211, 7_545_732.545125921, 8_317_302.918717509], rel=1e-12
    )
    assert list(frame["draw_spread_attribution"][:3]) == pytest.approx(
        [-794_441.5524824973, -1_332_812.7380476915, -780_065.5047200271], rel=1e-12
    )
    assert frame["pv"].mean() == pytest.approx(pv.mean.amount, rel=1e-12)
    assert frame["draw_spread_attribution"].mean() == pytest.approx(cost.mean.amount, rel=1e-12)

    again = ValuationResult.from_json(result.to_json())
    assert again.capture.paths.path(0) == path
    wrong_count = json.loads(result.to_json())
    wrong_count["capture"] = {"streamed_paths": 1}
    with pytest.raises(ValueError, match=r"capture|path"):
        ValuationResult.from_json(json.dumps(wrong_count))
    restored = pickle.loads(pickle.dumps(result))  # noqa: S301 - trusted in-process round trip
    assert restored.capture.paths.to_json() == paths.to_json()


def test_composite_capture_identifies_one_leg_and_closes_failed_delivery() -> None:
    def stochastic(name: str) -> RevolvingCredit:
        return with_sampling(
            builder(stochastic_spec(0.25, market_anchored(), credit=True), credit=True).id(name).build()
        )

    ctx = market()
    first = stochastic("FIRST")

    def price(other: RevolvingCredit) -> ValuationResult:
        spec = CompositeSpec(
            "FACILITIES",
            "USD",
            Money(100.0, "USD"),
            [CompositeLegSpec(leg.id, leg, 1.0) for leg in (first, other)],
            WeightingMethod.fixed_quantity(),
            RebalanceRule.manual(),
        )
        instrument = spec.initialize(ctx, AS_OF).instrument
        return price_instrument(instrument, ctx, AS_OF, extras={"capture": {"paths": {"mode": "all"}}})

    unique = price(builder().id("DETERMINISTIC").build())
    assert unique.capture.source == first.id
    assert ValuationResult.from_json(unique.to_json()).capture.source == first.id
    assert unique.capture.paths.is_complete()
    calls = []

    def reject(block: PathDataset) -> None:
        calls.append(block.chunk_start)
        raise ValueError("stop after the first leg")

    second = stochastic("SECOND")
    result = with_path_chunks(reject, lambda: price(second))
    assert result.price == price(second).price
    assert calls == [0]
    assert "stop after the first leg" in result.capture.error
    assert result.capture.streamed_paths == 0
    assert result.capture.paths is None


def test_constant_spread_rejects_unresolved_antithetic_pv_interval() -> None:
    # MC-01 section 7 rejects a MoneyEstimate whose 95% interval collapses onto
    # the mean despite positive stderr, while the refined weekly antithetic run
    # at a constant spread resolves its PV interval and keeps zero draw cost.
    collapsed = {
        "sampling": {"type": "antithetic"},
        "mean": {"amount": "10000000", "currency": "USD"},
        "stderr": 1e-10,
        "ci_95": [
            {"amount": "10000000", "currency": "USD"},
            {"amount": "10000000", "currency": "USD"},
        ],
        "num_paths": 8,
        "num_simulated_paths": 16,
        "std_dev": 2.8284271247461903e-10,
    }
    with pytest.raises(ValueError, match="inconsistent Monte Carlo path counts or confidence statistics"):
        MoneyEstimate.from_json(json.dumps(collapsed))

    facility = with_sampling(builder(stochastic_spec(0.25, {"constant": 0.025}, credit=False)).build())
    result = price_instrument(
        facility,
        market(),
        AS_OF,
        metrics=["draw_spread_attribution"],
        extras={"capture": {"paths": {"mode": "all"}}},
    )
    pv = MoneyEstimate.from_json(json.dumps(result.details["data"]["pv"]))
    assert pv.ci_lower.amount < pv.mean.amount < pv.ci_upper.amount
    assert result["draw_spread_attribution"] == 0.0
    assert (result.capture.paths.outcomes_table().to_pandas()["draw_spread_attribution"] == 0.0).all()


def test_constant_spread_at_the_margin_has_zero_option_cost() -> None:
    # Independent legs resolve the PV interval. Constant spread at the
    # contractual margin has exactly zero draw cost on every realized path.
    facility = with_sampling(
        builder(stochastic_spec(0.25, {"constant": 0.025}, credit=False)).build(), antithetic=False
    )
    result = price_instrument(
        facility, market(), AS_OF, metrics=["draw_spread_attribution"], extras={"capture": {"paths": {"mode": "all"}}}
    )
    assert result.capture.paths.num_paths_total == 8
    assert (result.capture.paths.outcomes_table().to_pandas()["draw_spread_attribution"] == 0.0).all()
    assert result["draw_spread_attribution"] == 0.0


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
        .oid_eir({"integral_fees": []})
        .build()
    )
    assert facility.fees["upfront_fee"] == {"fraction_of_commitment": 0.02}
    assert facility.scheduled_fees[0]["amount"]["amount"] == "100000"
    assert facility.oid_eir == {"integral_fees": []}
    assert builder().oid_eir(None).build().oid_eir is None
    without_fees = price_instrument(facility, market(), AS_OF, metrics=["effective_interest_adjustment"]).metrics[
        "oid_eir_rate"
    ]
    with_fees = price_instrument(
        builder()
        .fees(fees)
        .oid_eir({"integral_fees": ["upfront_and_origination", "commitment", "usage", "facility"]})
        .build(),
        market(),
        AS_OF,
        metrics=["effective_interest_adjustment"],
    ).metrics["oid_eir_rate"]
    # The 2% upfront fee and the running fees lift the origination effective rate.
    assert with_fees > without_fees
