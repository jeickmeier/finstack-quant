"""Typed CreditDefaultSwap / CdsIndex bindings + CDS typed-vs-JSON comparison."""

from __future__ import annotations

import datetime
import json

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import (
    CdsIndex,
    CdsOption,
    CreditDefaultSwap,
    PremiumLegSpec,
    ProtectionLegSpec,
    TermLoan,
    price_instrument,
)
from tests.tests_typed_helpers import build_cds as _cds, cds_legs as _legs

# Every canonical snake_case serde wire value of the Rust `StubKind` enum.
# Kept in sync manually with
# `finstack-quant/core/src/dates/schedule_iter.rs`; a stub `Literal` that
# drifts from this set is exactly the bug this test guards against.
_VALID_STUB_VALUES = (
    "none",
    "short_front",
    "short_back",
    "long_front",
    "long_back",
)


def _market_json() -> str:
    return json.dumps({
        "schema_version": 1,
        "curves": [
            {
                "type": "discount",
                "id": "USD-OIS",
                "base": "2024-01-01",
                "day_count": "act_360",
                "knot_points": [[0.0, 1.0], [5.0, 0.90], [10.0, 0.80]],
                "interp_style": "monotone_convex",
                "extrapolation": "extend",
            },
            {
                "type": "hazard",
                "id": "ACME-CDS",
                "base": "2024-01-01",
                "knot_points": [[5.0, 0.02]],
                "recovery_rate": 0.4,
                "issuer": None,
                "seniority": None,
                "currency": None,
                "day_count": "act_365f",
            },
        ],
        "fx": None,
        "surfaces": [],
        "prices": {},
        "series": [],
        "inflation_indices": [],
        "dividends": [],
        "credit_indices": [],
        "fx_delta_vol_surfaces": [],
        "vol_cubes": [],
        "hierarchy": None,
    })


def _cds_hand_written_json() -> str:
    """Hand-authored instrument envelope for the same economic CDS as `_cds`.

    Deliberately NOT derived from `CreditDefaultSwap.to_json()` — this is the
    independent side of the typed-vs-JSON comparison. If Rust's envelope
    serializer ever mis-maps a field, this literal (built directly from the
    canonical `PremiumLegSpec`/`ProtectionLegSpec`/`CreditDefaultSwap` struct
    definitions and their canonical serde wire names) will diverge from the
    typed path instead of silently matching it.
    """
    return json.dumps({
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "credit_default_swap",
            "spec": {
                "id": "CDS-1",
                "include_valuation_date_cashflows": False,
                "notional": {"amount": "10000000", "currency": "USD"},
                "side": "pay",
                "convention": "isda_na",
                "premium_leg": {
                    "date_regime": "standard",
                    "start": "2024-03-20",
                    "end": "2029-06-20",
                    "frequency": {"count": 3, "unit": "months"},
                    "stub": "short_front",
                    "business_day_convention": "modified_following",
                    "calendar_id": "usny",
                    "day_count": "act_360",
                    "coupon_bp": "100",
                    "discount_curve_id": "USD-OIS",
                },
                "protection_leg": {
                    "credit_curve_id": "ACME-CDS",
                    "recovery_rate": 0.4,
                    "settlement_delay": 3,
                },
                "valuation_convention": "bloomberg_cdsw_clean",
                "attributes": {},
            },
        },
    })


def _without_timestamp(result: ValuationResult) -> dict[str, object]:
    parsed = json.loads(result.to_json())
    parsed["meta"].pop("timestamp", None)
    return parsed


class TestCreditDefaultSwapTyped:
    def test_envelope_json_and_round_trip(self) -> None:
        payload = json.loads(_cds().to_json())
        assert payload["instrument"]["type"] == "credit_default_swap"
        assert CreditDefaultSwap.from_json(_cds().to_json()).id == "CDS-1"

    @pytest.mark.parametrize("amount", [0.0, -1.0])
    def test_cds_requires_positive_notional(self, amount: float) -> None:
        with pytest.raises(ValueError, match="notional must be finite and positive"):
            _cds().to_builder().notional(Money(amount, Currency("USD"))).build()
        payload = json.loads(_cds_hand_written_json())
        payload["instrument"]["spec"]["notional"]["amount"] = str(amount)
        with pytest.raises(ValueError, match="notional must be finite and positive"):
            CreditDefaultSwap.from_json(json.dumps(payload))

    def test_invalid_convention_raises(self) -> None:
        with pytest.raises(ValueError, match="invalid convention"):
            CreditDefaultSwap.builder().convention("bespoke")

    def test_protection_leg_recovery_validated(self) -> None:
        with pytest.raises(ValueError, match="Recovery rate"):
            ProtectionLegSpec("ACME-CDS", 1.5, 3)

    def test_protection_leg_requires_settlement_delay(self) -> None:
        """Rust ``ProtectionLegSpec::new`` requires the lag; no binding T+3 default (VALA-003)."""
        with pytest.raises(TypeError, match="settlement_delay"):
            ProtectionLegSpec("ACME-CDS", 0.4)  # type: ignore[call-arg]
        with pytest.raises(ValueError, match="settlement_delay"):
            ProtectionLegSpec.from_json('{"credit_curve_id":"ACME-CDS","recovery_rate":0.4}')
        assert ProtectionLegSpec("ACME-CDS", 0.4, 1).settlement_delay == 1
        with pytest.raises(ValueError, match="Recovery rate"):
            ProtectionLegSpec("ACME-CDS", 1.0, 3)

    def test_from_json_rejects_wrong_type(self) -> None:
        with pytest.raises(ValueError, match="credit_default_swap"):
            CreditDefaultSwap.from_json(TermLoan.example().to_json())

    def test_builder_missing_required_field_raises(self) -> None:
        with pytest.raises(ValueError, match="missing required field"):
            CreditDefaultSwap.builder().id("CDS-BAD").build()

    @pytest.mark.parametrize("value", ["pay", "receive"])
    def test_every_side_literal_value_accepted(self, value: str) -> None:
        premium, protection = _legs()
        cds = (
            CreditDefaultSwap
            .builder()
            .include_valuation_date_cashflows(False)
            .id("CDS-SIDE")
            .notional(Money(1_000_000.0, Currency("USD")))
            .side(value)
            .convention("isda_na")
            .premium_leg(premium)
            .protection_leg(protection)
            .build()
        )
        assert cds.id == "CDS-SIDE"

    @pytest.mark.parametrize("value", ["isda_na", "isda_eu", "isda_as", "custom"])
    def test_every_convention_literal_value_accepted(self, value: str) -> None:
        premium, protection = _legs()
        cds = (
            CreditDefaultSwap
            .builder()
            .include_valuation_date_cashflows(False)
            .id("CDS-CONV")
            .notional(Money(1_000_000.0, Currency("USD")))
            .side("pay")
            .convention(value)
            .premium_leg(premium)
            .protection_leg(protection)
            .build()
        )
        assert cds.id == "CDS-CONV"

    @pytest.mark.parametrize(
        "value",
        ["cr14", "mr14", "mm14", "xr14", "isda_na", "isda_eu", "isda_as", "isda_au", "isda_nz", "custom"],
    )
    def test_every_doc_clause_literal_value_accepted(self, value: str) -> None:
        premium, protection = _legs()
        cds = (
            CreditDefaultSwap
            .builder()
            .include_valuation_date_cashflows(False)
            .id("CDS-DOC")
            .notional(Money(1_000_000.0, Currency("USD")))
            .side("pay")
            .convention("isda_na")
            .premium_leg(premium)
            .protection_leg(protection)
            .doc_clause(value)
            .build()
        )
        payload = json.loads(cds.to_json())
        assert payload["instrument"]["spec"]["doc_clause"] == value

    def test_invalid_doc_clause_raises(self) -> None:
        with pytest.raises(ValueError, match="invalid doc_clause"):
            CreditDefaultSwap.builder().doc_clause("bespoke")

    def test_doc_clause_wrong_case_is_rejected(self) -> None:
        with pytest.raises(ValueError, match="invalid doc_clause"):
            CreditDefaultSwap.builder().doc_clause("CR14")

    def test_convention_wrong_case_is_rejected(self) -> None:
        with pytest.raises(ValueError, match="invalid convention"):
            CreditDefaultSwap.builder().convention("ISDA_NA")

    def test_protection_effective_date_setter(self) -> None:
        premium, protection = _legs()
        cds = (
            CreditDefaultSwap
            .builder()
            .include_valuation_date_cashflows(False)
            .id("CDS-FWD")
            .notional(Money(1_000_000.0, Currency("USD")))
            .side("pay")
            .convention("isda_na")
            .premium_leg(premium)
            .protection_leg(protection)
            .protection_effective_date(datetime.date(2024, 6, 20))
            .build()
        )
        payload = json.loads(cds.to_json())
        assert payload["instrument"]["spec"]["protection_effective_date"] == "2024-06-20"

    def test_builder_setters_accept_keyword_value(self) -> None:
        """Every builder setter's `value` parameter name must match its text_signature."""
        premium, protection = _legs()
        cds = (
            CreditDefaultSwap
            .builder()
            .include_valuation_date_cashflows(False)
            .id(value="CDS-KW")
            .notional(value=Money(1_000_000.0, Currency("USD")))
            .side(value="pay")
            .convention(value="isda_na")
            .premium_leg(value=premium)
            .protection_leg(value=protection)
            .build()
        )
        assert cds.id == "CDS-KW"

    def test_typed_pv_equals_json_pv(self) -> None:
        """Payer CDS: typed path and an independently hand-written JSON payload produce identical ValuationResult.

        The JSON side is NOT derived from ``cds.to_json()`` (that would make
        both sides call the same Rust serializer, so a bug inside
        the envelope serializer's own field mapping would be identically wrong on
        both sides and pass). See `_cds_hand_written_json`.
        """
        cds = _cds()
        market = MarketContext.from_json(_market_json())
        typed = price_instrument(cds, market, "2024-01-01", "hazard_rate")
        via_json = price_instrument(json.loads(_cds_hand_written_json()), market, "2024-01-01", "hazard_rate")
        assert _without_timestamp(typed) == _without_timestamp(via_json)
        with pytest.raises(TypeError, match="typed instrument instance or a canonical instrument envelope dict"):
            price_instrument(_cds_hand_written_json(), market, "2024-01-01", "hazard_rate")


class TestPremiumLegSpecTyped:
    @pytest.mark.parametrize("stub", _VALID_STUB_VALUES)
    def test_every_stub_literal_value_accepted(self, stub: str) -> None:
        """Every value in the `stub` Literal (including `"none"`) must be a real accepted wire value."""
        leg = PremiumLegSpec(
            start=datetime.date(2024, 3, 20),
            end=datetime.date(2029, 6, 20),
            frequency=Tenor.quarterly(),
            day_count=DayCount.ACT_360,
            business_day_convention="modified_following",
            coupon_bp="100",
            discount_curve_id="USD-OIS",
            stub=stub,
            date_regime="bespoke",
        )
        assert "coupon_bp=100" in repr(leg)


def test_option_outcome_roundtrip() -> None:
    state = {"status": "expired"}
    option = CdsOption.example().to_builder().outcome({"status": "expired"}).build()
    assert option.outcome == state
    assert CdsOption.from_json(option.to_json()).outcome == state


class TestCdsIndexTyped:
    def test_builder_round_trip(self) -> None:
        premium, protection = _legs()
        index = (
            CdsIndex
            .builder()
            .include_valuation_date_cashflows(False)
            .id("CDX-IG-42")
            .index_name("CDX.NA.IG")
            .series(42)
            .version(1)
            .notional(Money(10_000_000.0, Currency("USD")))
            .index_factor(1.0)
            .side("pay")
            .convention("isda_na")
            .premium_leg(premium)
            .protection_leg(protection)
            .pricing("single_curve")
            .num_constituents(125)
            .build()
        )
        payload = json.loads(index.to_json())
        assert payload["instrument"]["type"] == "cds_index"
        assert CdsIndex.from_json(index.to_json()).id == "CDX-IG-42"

    @pytest.mark.parametrize("value", ["isda_na", "isda_eu", "isda_as", "custom"])
    def test_every_convention_literal_value_accepted(self, value: str) -> None:
        premium, protection = _legs()
        index = (
            CdsIndex
            .builder()
            .include_valuation_date_cashflows(False)
            .id("CDX-CONV")
            .index_name("CDX.NA.IG")
            .series(42)
            .version(1)
            .notional(Money(10_000_000.0, Currency("USD")))
            .index_factor(1.0)
            .side("pay")
            .convention(value)
            .premium_leg(premium)
            .protection_leg(protection)
            .pricing("single_curve")
            .num_constituents(125)
            .build()
        )
        assert index.id == "CDX-CONV"

    @pytest.mark.parametrize("value", ["single_curve", "constituents"])
    def test_every_pricing_literal_value_accepted(self, value: str) -> None:
        premium, protection = _legs()
        builder = (
            CdsIndex
            .builder()
            .include_valuation_date_cashflows(False)
            .id("CDX-PRICING")
            .index_name("CDX.NA.IG")
            .series(42)
            .version(1)
            .notional(Money(10_000_000.0, Currency("USD")))
            .index_factor(1.0)
            .side("pay")
            .convention("isda_na")
            .premium_leg(premium)
            .protection_leg(protection)
            .pricing(value)
        )
        if value == "constituents":
            builder = builder.constituents([
                {
                    "credit": {
                        "reference_entity": "ACME-CORP",
                        "recovery_rate": 0.4,
                        "credit_curve_id": "ACME-HZD",
                    },
                    "weight": 1.0,
                    "defaulted": False,
                }
            ])
        index = builder.build()
        payload = json.loads(index.to_json())
        assert payload["instrument"]["spec"]["pricing"] == value

    def test_index_settlement_snapshot(self) -> None:
        state: dict[str, object] = {"as_of": "2025-08-15", "events": [], "earned": []}
        trade = (
            CdsIndex
            .example()
            .to_builder()
            .index_factor(0.8)
            .settlement({"as_of": "2025-08-15", "events": [], "earned": []})
            .build()
        )
        assert trade.settlement == state
        assert CdsIndex.from_json(trade.to_json()).settlement == state

    def test_defaults_are_keyed_by_constituent(self) -> None:
        # No rates and no hazard: a default pays (1 - R) of its slice and saves
        # the 100 bp premium of the 217 days left after 15 August 2025, up to
        # and including 20 March 2026 (ACT/360).
        as_of = datetime.date(2025, 8, 15)
        market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.0, "act_365f"))
        for curve_id, recovery in (("ACME-HZD", 0.4), ("BETA-HZD", 0.7)):
            knots = [(1.0, 0.0), (10.0, 0.0)]
            market = market.insert(HazardCurve(curve_id, as_of, knots, day_count="act_365f", recovery_rate=recovery))
        spec = json.loads(CdsIndex.example().to_json())
        terms = spec["instrument"]["spec"]
        terms["premium_leg"].update({"start": "2025-03-20", "end": "2026-03-20", "coupon_bp": "100"})
        terms["pricing"] = "constituents"
        terms["constituents"] = [
            {
                "credit": {"reference_entity": name, "recovery_rate": recovery, "credit_curve_id": f"{name}-HZD"},
                "weight": weight,
            }
            for name, recovery, weight in (("ACME", 0.4, 0.25), ("BETA", 0.7, 0.75))
        ]
        with pytest.raises(ValueError, match="requires dated settlement state"):
            price_instrument(CdsIndex.from_json(json.dumps(spec)), market, as_of)
        terms["settlement"] = {"as_of": as_of.isoformat(), "events": [], "earned": []}
        index = CdsIndex.from_json(json.dumps(spec))
        measures = price_instrument(index, market, as_of, metrics=["default_payout", "jump_to_default"]).metrics
        expected = {
            "default_payout::ACME": 1_500_000.0,
            "default_payout::BETA": 2_250_000.0,
            "default_payout": 1_875_000.0,
            "jump_to_default::ACME": 1_515_069.4444444445,
            "jump_to_default::BETA": 2_295_208.3333333335,
            "jump_to_default": 1_905_138.888888889,
        }
        for key, value in expected.items():
            assert measures[key] == pytest.approx(value, abs=1e-6), key

    def test_invalid_pricing_raises(self) -> None:
        with pytest.raises(ValueError, match="invalid pricing"):
            CdsIndex.builder().pricing("SingleCurve")  # schema-rejection-test

    def test_invalid_convention_raises(self) -> None:
        with pytest.raises(ValueError, match="invalid convention"):
            CdsIndex.builder().convention("bespoke")

    def test_from_json_rejects_wrong_type(self) -> None:
        with pytest.raises(ValueError, match="cds_index"):
            CdsIndex.from_json(TermLoan.example().to_json())

    def test_builder_missing_required_field_raises(self) -> None:
        with pytest.raises(ValueError, match="missing required field"):
            CdsIndex.builder().id("CDX-BAD").build()

    def test_builder_setters_accept_keyword_value(self) -> None:
        """Every builder setter's `value` parameter name must match its text_signature."""
        premium, protection = _legs()
        index = (
            CdsIndex
            .builder()
            .include_valuation_date_cashflows(False)
            .id(value="CDX-KW")
            .index_name(value="CDX.NA.IG")
            .series(value=42)
            .version(value=1)
            .notional(value=Money(10_000_000.0, Currency("USD")))
            .index_factor(value=1.0)
            .side(value="pay")
            .convention(value="isda_na")
            .premium_leg(value=premium)
            .protection_leg(value=protection)
            .pricing(value="single_curve")
            .num_constituents(value=125)
            .build()
        )
        assert index.id == "CDX-KW"
