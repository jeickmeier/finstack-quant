"""Typed asset-backed facility (warehouse line) surface.

The facility is a synthetic two-class structured-credit deal; the typed class
must expose the borrowing base, the projection and the registry metrics with
the same numbers the generic pricing entry point produces.
"""

from __future__ import annotations

import datetime
import json
import pickle

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.valuations.composite import CompositeLegSpec
from finstack_quant.valuations.instruments import (
    AssetBackedFacility,
    AssetBackedFacilityBuilder,
    Bond,
    FacilityProjection,
    StructuredCredit,
    list_standard_metrics,
    price_instrument,
)

CLOSE = datetime.date(2024, 1, 15)
USD = Currency("USD")


def _market() -> MarketContext:
    return MarketContext().insert(DiscountCurve.flat("USD-OIS", CLOSE, 0.04, "act_365f"))


def _metric(facility: AssetBackedFacility, metric_id: str) -> float:
    return price_instrument(facility, _market(), CLOSE, metrics=[metric_id])[metric_id]


def _facility(drawn: float = 60_000_000.0) -> AssetBackedFacility:
    built = (
        AssetBackedFacility
        .builder()
        .id("WH-1")
        .collateral(AssetBackedFacility.example().collateral)
        .borrowing_base_rules({
            "advance_rates": [{"asset_class": "*", "rate": 0.8}],
            "concentration_limits": [{"scope": "obligor", "max_pct": 20.0}],
        })
        .commitment(Money(80_000_000.0, USD))
        .drawn(Money(drawn, "USD"))
        .rate(0.06)
        .commitment_fee_bp(50.0)
        .closing_date(CLOSE)
        .revolving_end(datetime.date(2026, 1, 15))
        .maturity(datetime.date(2030, 1, 15))
        .frequency("3M")
        .quote_compounding("quarterly")
        .day_count("act_360")
        .calendar_id("nyse")
        .term_out(24)
        .liquidation_price_pct(100.0)
        .discount_curve_id("USD-OIS")
        .credit_model(AssetBackedFacility.example().credit_model)
        .build()
    )
    doc = json.loads(built.to_json())
    doc["instrument"]["spec"]["reinvestment"] = {
        "end": "2026-01-15",
        "is_active": True,
        "criteria": {"max_price_pct": 100.0, "min_yield": 0.0},
        "assumptions": {"price_pct": 100.0, "spread_bp": 700.0, "maturity_months": 60},
    }
    return AssetBackedFacility.from_json(json.dumps(doc))


def test_example_round_trips_through_json_dict_and_pickle() -> None:
    facility = AssetBackedFacility.example()
    assert facility.id == "ABF-EXAMPLE"
    again = AssetBackedFacility.from_json(facility.to_json())
    assert again.to_dict() == facility.to_dict()
    assert pickle.loads(pickle.dumps(facility)).to_json() == facility.to_json()  # noqa: S301
    assert facility.to_dict()["commitment"]["currency"] == "USD"
    assert facility.default_model == "discounting"
    assert facility.market_dependencies()["curves"]["discount_curves"] == ["USD-OIS"]
    with pytest.raises(ValueError, match="asset_backed_facility"):
        AssetBackedFacility.from_json(Bond.example().to_json())


def test_builder_exposes_every_field_and_rejects_an_overdrawn_line() -> None:
    facility = _facility()
    assert isinstance(AssetBackedFacility.builder(), AssetBackedFacilityBuilder)
    assert facility.commitment.amount == 80_000_000.0
    assert facility.drawn.amount == 60_000_000.0
    assert facility.undrawn.amount == 20_000_000.0
    assert facility.rate == {"fixed": {"rate": "0.06"}}
    assert facility.commitment_fee_bp == 50.0
    assert facility.closing_date == CLOSE
    assert facility.revolving_end == datetime.date(2026, 1, 15)
    assert facility.effective_revolving_end == datetime.date(2026, 1, 15)
    assert facility.repayment_date == datetime.date(2028, 1, 15)
    assert facility.maturity == datetime.date(2030, 1, 15)
    assert str(facility.frequency) == "3M"
    assert str(facility.day_count) == "act_360"
    assert facility.calendar_id == "nyse"
    assert facility.amortization_events == []
    assert facility.term_out is not None
    assert facility.term_out.months == 24
    assert facility.liquidation_price_pct == 100.0
    assert facility.discount_curve_id == "USD-OIS"
    assert facility.borrowing_base_rules.advance_rates[0].rate == 0.8
    assert facility.credit_model["prepayment_spec"] == json.loads(facility.prepayment_spec.to_json())
    assert facility.collateral.id == AssetBackedFacility.example().collateral.id

    with pytest.raises(ValueError, match="drawn"):
        _facility(drawn=90_000_000.0)

    builder = AssetBackedFacility.builder().id("WH-2")
    with pytest.raises(ValueError, match="required"):
        builder.build()
    with pytest.raises(ValueError, match="consumed"):
        builder.id("WH-3")


def test_credit_model_setter_takes_the_getters_dict_and_refuses_an_unknown_key() -> None:
    builder = AssetBackedFacility.builder()
    assert builder.credit_model(AssetBackedFacility.example().credit_model) is builder
    with pytest.raises(ValueError, match="missing field `prepayment_spec`"):
        builder.credit_model({})
    with pytest.raises(ValueError, match="unknown field `recovery_spce`"):
        builder.credit_model({"recovery_spce": {"curve": "constant", "rate": 0.5, "lag_months": 6}})


def test_amortization_events_pull_the_revolving_end_forward() -> None:
    facility = (
        AssetBackedFacility
        .builder()
        .id("WH-EV")
        .collateral(AssetBackedFacility.example().collateral)
        .borrowing_base_rules({"advance_rates": [{"asset_class": "*", "rate": 0.8}]})
        .commitment(Money(80_000_000.0, "USD"))
        .drawn(Money(60_000_000.0, "USD"))
        .rate(0.06)
        .closing_date(CLOSE)
        .revolving_end(datetime.date(2026, 1, 15))
        .maturity(datetime.date(2030, 1, 15))
        .frequency("3M")
        .quote_compounding("quarterly")
        .calendar_id("nyse")
        .amortization_events([
            {"kind": "date", "date": "2025-01-15"},
            {"kind": "cumulative_loss", "max_cumulative_loss": 0.05},
        ])
        .discount_curve_id("USD-OIS")
        .credit_model(AssetBackedFacility.example().credit_model)
        .build()
    )
    assert facility.effective_revolving_end == datetime.date(2025, 1, 15)
    assert facility.repayment_date == datetime.date(2030, 1, 15)
    assert [event.kind for event in facility.amortization_events] == ["date", "cumulative_loss"]


def test_borrowing_base_report_matches_the_registry_metric() -> None:
    facility = _facility()
    report = facility.borrowing_base()
    # Eligible USD 100m with an 80% advance and USD 60m drawn.
    assert float(report["eligible_collateral"]["amount"]) == 100_000_000
    assert float(report["borrowing_base"]["amount"]) == 80_000_000
    assert _metric(facility, "abf_borrowing_base") == 80_000_000
    assert _metric(facility, "abf_advance_rate_utilization") == pytest.approx(0.75)
    assert _metric(facility, "abf_borrowing_base_cushion") == pytest.approx(25.0)


def test_projection_reconciles_with_the_lender_cashflows_and_the_price() -> None:
    facility = _facility()
    projection = facility.project(_market(), CLOSE)
    assert isinstance(projection, FacilityProjection)
    frame = projection.to_pandas()
    assert list(frame.columns) == [
        "date",
        "interest",
        "principal",
        "commitment_fee",
        "draw",
        "lender_total",
        "residual",
    ]
    # Check every exported lender payment against the native cashflow records.
    # Post-liquidation recovery-release dates flow to residual with zero lender total.
    lender_by_date = {when.isoformat(): money.amount for when, money in projection.lender_cashflows}
    frame_by_date = dict(zip(frame["date"], frame["lender_total"], strict=True))
    assert set(lender_by_date) <= set(frame_by_date)
    for when, amount in lender_by_date.items():
        assert frame_by_date[when] == pytest.approx(amount)
    for when, amount in frame_by_date.items():
        if when not in lender_by_date:
            assert amount == 0.0
    # ACT/360, USD 20m available at 50bp. Commitment expires in January 2026.
    fees = [
        25_277.777777777777,
        25_277.777777777777,
        25_555.555555555555,
        25_555.555555555555,
        25_000.0,
        25_277.777777777777,
        25_555.555555555555,
        25_555.555555555555,
    ]
    assert [amount.amount for _, amount in projection.commitment_fees] == pytest.approx(fees)
    assert list(frame["commitment_fee"]) == pytest.approx([*fees, *([0.0] * (len(frame) - len(fees)))])
    assert list(frame["principal"][:8]) == [0.0] * 8
    assert projection.facility.total_principal.amount == pytest.approx(60_000_000.0, rel=1e-9)
    # The liquidation row (index 15) includes scheduled principal and the maturity balloon;
    # subsequent rows carry post-liquidation recovery releases to residual only.
    assert list(frame["principal"][8:15]) == pytest.approx([
        money.amount for _, money in projection.facility.principal_flows[:-2]
    ])
    assert frame["date"].iloc[15] == "2028-01-18"
    assert frame["principal"].iloc[15] > 0
    assert list(frame["principal"][16:]) == [0.0] * (len(frame) - 16)
    assert (frame["residual"].iloc[16:] > 0).all()
    assert projection.facility.tranche_id == "FACILITY"
    assert projection.residual.tranche_id == "RESIDUAL"
    assert projection.diagnostics.periods
    assert FacilityProjection.from_json(projection.to_json()).to_json() == projection.to_json()
    assert pickle.loads(pickle.dumps(projection)).to_json() == projection.to_json()  # noqa: S301

    irr = facility.facility_irr(_market(), CLOSE)
    assert 0.055 < irr < 0.075
    assert _metric(facility, "abf_facility_irr") == pytest.approx(irr)

    typed = price_instrument(facility, _market(), CLOSE, metrics=["dv01"])
    wire = price_instrument(json.loads(facility.to_json()), _market(), CLOSE, metrics=["dv01"])
    assert float(typed.price) == pytest.approx(float(wire.price))
    assert typed.metrics["dv01"] == pytest.approx(wire.metrics["dv01"])
    assert float(typed.price) > 0.0


def test_projection_frame_lender_total_comes_from_rust_lender_cashflows() -> None:
    """``lender_total`` is the Rust ``lender_cashflows`` amount, not a binding sum (VALB-002)."""
    doc = json.loads(_facility().project(_market(), CLOSE).to_json())
    # Perturb only facility.cashflows, the input Rust lender_cashflows sums.
    first_date, first_money = doc["facility"]["cashflows"][0]
    first_money["amount"] = "1910000"
    tampered = FacilityProjection.from_json(json.dumps(doc))
    frame = tampered.to_pandas()
    rust = {date.isoformat(): money.amount for date, money in tampered.lender_cashflows}
    row = frame.loc[frame["date"] == first_date, "lender_total"]
    assert float(row.iloc[0]) == pytest.approx(rust[first_date])
    frame_by_date = dict(zip(frame["date"], frame["lender_total"], strict=True))
    for when, amount in rust.items():
        assert frame_by_date[when] == pytest.approx(amount)
    for when, amount in frame_by_date.items():
        if when not in rust:
            assert amount == 0.0


def test_projection_frame_keeps_the_rust_currency_check() -> None:
    doc = json.loads(_facility().project(_market(), CLOSE).to_json())
    doc["commitment_fees"][0][1]["currency"] = "EUR"
    tampered = FacilityProjection.from_json(json.dumps(doc))
    with pytest.raises(ValueError, match="Currency mismatch"):
        tampered.to_pandas()


def test_facility_is_accepted_as_a_typed_composite_leg() -> None:
    facility = _facility()
    typed = CompositeLegSpec(facility.id, facility, 1.0)
    serialized = CompositeLegSpec(facility.id, json.loads(facility.to_json()), 1.0)
    assert json.loads(typed.to_json()) == json.loads(serialized.to_json())


def test_synthesized_deal_is_a_two_class_structure_with_a_borrowing_base_test() -> None:
    deal = _facility().synthesized_deal()
    assert isinstance(deal, StructuredCredit)
    ids = [tranche.id for tranche in deal.tranches.tranches]
    assert ids == ["RESIDUAL", "FACILITY"]
    kinds = {test["kind"] for test in deal.create_waterfall().coverage_tests()}
    assert "borrowing_base" in kinds


def test_facility_metrics_are_registered() -> None:
    metrics = set(list_standard_metrics())
    assert {
        "abf_borrowing_base",
        "abf_borrowing_base_cushion",
        "abf_advance_rate_utilization",
        "abf_facility_irr",
        "abf_residual_irr",
    } <= metrics


def test_every_amortization_event_kind_projects_with_documented_units() -> None:
    """Decimal loss thresholds, an excess-spread floor and a dated event all project."""
    base = _facility()
    for events in (
        [{"kind": "cumulative_loss", "max_cumulative_loss": 0.04}],
        [{"kind": "excess_spread", "min_excess_spread_3m": 0.01}],
        [{"kind": "date", "date": "2025-01-15"}],
    ):
        facility = (
            AssetBackedFacility
            .builder()
            .id("WH-EVT")
            .collateral(base.collateral)
            .borrowing_base_rules(base.borrowing_base_rules)
            .commitment(base.commitment)
            .drawn(base.drawn)
            .rate(0.06)
            .commitment_fee_bp(50.0)
            .closing_date(CLOSE)
            .revolving_end(datetime.date(2026, 1, 15))
            .maturity(datetime.date(2030, 1, 15))
            .frequency("3M")
            .quote_compounding("quarterly")
            .calendar_id("nyse")
            .term_out(24)
            .liquidation_price_pct(100.0)
            .amortization_events(events)
            .discount_curve_id("USD-OIS")
            .credit_model(base.credit_model)
            .build()
        )
        projection = facility.project(_market(), CLOSE)
        assert projection.facility.total_principal.amount > 0.0
    dated = facility
    assert dated.effective_revolving_end == datetime.date(2025, 1, 15)
    assert all(date <= datetime.date(2025, 4, 30) for date, _ in projection.commitment_fees)


def test_draws_fees_and_readvance_round_trip_and_project() -> None:
    """Scheduled draws lift the facility balance; the projection reports them."""
    base = _facility()
    facility = (
        AssetBackedFacility
        .builder()
        .id("WH-DRAW")
        .collateral(base.collateral)
        .borrowing_base_rules(base.borrowing_base_rules)
        .commitment(base.commitment)
        .drawn(base.drawn)
        .rate(0.06)
        .closing_date(CLOSE)
        .revolving_end(datetime.date(2026, 1, 15))
        .maturity(datetime.date(2030, 1, 15))
        .frequency("3M")
        .quote_compounding("quarterly")
        .calendar_id("nyse")
        .term_out(24)
        .liquidation_price_pct(100.0)
        .draws([{"date": "2025-01-15", "amount": {"amount": "5000000", "currency": "USD"}}])
        .readvance_to_borrowing_base(False)
        .discount_curve_id("USD-OIS")
        .credit_model(base.credit_model)
        .build()
    )
    assert facility.draws[0]["amount"] == {"amount": "5000000", "currency": "USD"}
    assert facility.readvance_to_borrowing_base is False
    assert facility.fees is None
    again = AssetBackedFacility.from_json(facility.to_json())
    assert again.to_dict() == facility.to_dict()
    projection = facility.project(_market(), CLOSE)
    assert len(projection.draws) == 1
    assert projection.draws[0][1].amount == 5_000_000.0
    frame = projection.to_pandas()
    assert "draw" in frame.columns
    assert projection.to_arrow().num_rows == len(frame)
    assert projection.diagnostics.early_amortization_date is None
    assert [amount.amount for _, _, amount in projection.diagnostics.tranche_draws] == [5_000_000.0]


def test_term_out_rejects_boolean_months_and_list_encodings() -> None:
    from finstack_quant.valuations.instruments import TermOutSpec

    for value in (True, [1]):
        with pytest.raises(TypeError):
            TermOutSpec(value)
        with pytest.raises(TypeError):
            AssetBackedFacility.builder().term_out(value)
    for text in ("[1]", '{"months": true}'):
        with pytest.raises(ValueError, match=r"months|u32"):
            TermOutSpec.from_json(text)
    assert TermOutSpec.from_json('{"months": 1}').months == 1
