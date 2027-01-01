"""Typed EquityOption / CdsTranche / ConvertibleBond bindings."""

from __future__ import annotations

import datetime
import json

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import (
    CdsTranche,
    ConvertibleBond,
    EquityOption,
)
from tests.tests_typed_helpers import (
    TRANCHE_SETTLEMENT,
    build_cds_tranche as _cds_tranche,
    build_convertible as _convertible,
    build_equity_option as _equity_option,
)


class TestEquityOptionTyped:
    def test_builder_round_trip(self) -> None:
        option = _equity_option()
        payload = json.loads(option.to_json())
        assert payload["instrument"]["type"] == "equity_option"
        assert EquityOption.from_json(option.to_json()).id == "AAPL-C-200"

    def test_invalid_option_type_raises(self) -> None:
        with pytest.raises(ValueError, match="invalid option_type"):
            EquityOption.builder().option_type("butterfly")

    def test_put_option_type_and_american_exercise_style(self) -> None:
        option = (
            EquityOption
            .builder()
            .id("AAPL-P-180")
            .underlying_ticker("AAPL")
            .strike(180.0)
            .option_type("put")
            .exercise_style("american")
            .expiry(datetime.date(2025, 6, 20))
            .day_count("act_365f")
            .settlement("cash")
            .quantity(100.0)
            .currency("USD")
            .discount_curve_id("USD-OIS")
            .spot_id("AAPL")
            .vol_surface_id("AAPL-VOL")
            .build()
        )
        payload = json.loads(option.to_json())
        assert payload["instrument"]["type"] == "equity_option"

    def test_invalid_exercise_style_raises(self) -> None:
        with pytest.raises(ValueError, match="invalid exercise_style"):
            EquityOption.builder().exercise_style("bahamian")

    def test_div_yield_id_and_discrete_dividends_and_exercise_schedule(self) -> None:
        option = (
            EquityOption
            .builder()
            .id("AAPL-C-200-DIV")
            .underlying_ticker("AAPL")
            .strike(200.0)
            .option_type("call")
            .exercise_style("bermudan")
            .expiry(datetime.date(2025, 6, 20))
            .day_count("act_365f")
            .settlement("cash")
            .quantity(100.0)
            .currency("USD")
            .discount_curve_id("USD-OIS")
            .spot_id("AAPL")
            .vol_surface_id("AAPL-VOL")
            .div_yield_id("AAPL-DIVYIELD")
            .discrete_dividends([
                {
                    "event_id": "div-1",
                    "ex_date": "2025-03-01",
                    "pay_date": "2025-03-01",
                    "amount": {"amount": "0.5", "currency": "USD"},
                }
            ])
            .exercise_dates([datetime.date(2025, 3, 20), datetime.date(2025, 6, 20)])
            .build()
        )
        payload = json.loads(option.to_json())
        assert payload["instrument"]["type"] == "equity_option"
        assert EquityOption.from_json(option.to_json()).id == "AAPL-C-200-DIV"

    def test_settlement_and_exercise_lifecycle_round_trip(self) -> None:
        expiry = datetime.date(2025, 6, 20)
        settlement = datetime.date(2025, 6, 23)
        option = (
            EquityOption
            .builder()
            .id("AAPL-C-200-EXERCISED")
            .underlying_ticker("AAPL")
            .strike(200.0)
            .option_type("call")
            .exercise_style("european")
            .expiry(expiry)
            .day_count("act_365f")
            .settlement("physical")
            .exercise(expiry, 215.0, settlement, True)
            .quantity(100.0)
            .currency("USD")
            .discount_curve_id("USD-OIS")
            .spot_id("AAPL")
            .vol_surface_id("AAPL-VOL")
            .build()
        )

        payload = json.loads(option.to_json())["instrument"]["spec"]
        assert payload["settlement"] == "physical"
        # `theta_day_basis` is a metric pricing override, not an EquityOption field.
        assert "theta_day_basis" not in payload
        assert payload["exercise"] == {
            "date": "2025-06-20",
            "spot": 215.0,
            "settlement_date": "2025-06-23",
            "exercised": True,
            "discharged": False,
        }
        assert EquityOption.from_json(option.to_json()).id == "AAPL-C-200-EXERCISED"


class TestCdsTrancheTyped:
    def test_builder_round_trip(self) -> None:
        tranche = _cds_tranche()
        payload = json.loads(tranche.to_json())
        assert payload["instrument"]["type"] == "cds_tranche"
        assert CdsTranche.from_json(tranche.to_json()).id == "CDX-IG-42-3-7"

    def test_sell_protection_side_and_overrides(self) -> None:
        tranche = (
            CdsTranche
            .builder()
            .id("CDX-IG-42-0-3")
            .index_name("CDX.NA.IG")
            .series(42)
            .attach_pct(0.0)
            .detach_pct(3.0)
            .notional(Money(5_000_000.0, Currency("USD")))
            .maturity(datetime.date(2029, 6, 20))
            .coupon_bp(500.0)
            .schedule({"type": "quarterly", "first_accrual_day": "2024-06-20", "calendar_id": "NYSE"})
            .first_covered_day(datetime.date(2024, 6, 20))
            .settlement(TRANCHE_SETTLEMENT)
            .discount_curve_id("USD-OIS")
            .credit_index_id("CDX-IG-42-CURVE")
            .side("receive")
            .credit_events([{"date": "2024-01-02", "loss": 0.01, "recovered": 0.0, "exited_issuers": []}])
            .copula({"type": "explicit", "spec": {"type": "gaussian"}})
            .index_version(1)
            .build()
        )
        payload = json.loads(tranche.to_json())
        assert payload["instrument"]["type"] == "cds_tranche"

    def test_invalid_side_case_raises(self) -> None:
        with pytest.raises(ValueError, match="invalid side"):
            CdsTranche.builder().side("buy_protection")  # schema-rejection-test: now "pay"


class TestConvertibleBondTyped:
    def test_builder_with_conversion_round_trips(self) -> None:
        bond = _convertible()
        payload = json.loads(bond.to_json())
        assert payload["instrument"]["type"] == "convertible_bond"
        assert ConvertibleBond.from_json(bond.to_json()).id == "CONV-1"

    def test_invalid_conversion_raises(self) -> None:
        with pytest.raises(ValueError, match="invalid conversion"):
            ConvertibleBond.builder().conversion("{nope")

    def test_conversion_pascal_case_enum_raises(self) -> None:
        conversion = {
            "ratio": 20.0,
            "price": None,
            "policy": "Voluntary",  # schema-rejection-test
            "anti_dilution": "FullRatchet",  # schema-rejection-test
            "dividend_adjustment": "none",
            "dilution_events": [],
        }
        with pytest.raises(ValueError, match="invalid conversion"):
            ConvertibleBond.builder().conversion(conversion)

    def test_credit_curve_and_recovery_and_settlement_days(self) -> None:
        conversion = {
            "ratio": None,
            "price": 50.0,
            "policy": "voluntary",
            "anti_dilution": "none",
            "dividend_adjustment": "adjust_ratio",
            "dilution_events": [],
        }
        bond = (
            ConvertibleBond
            .builder()
            .id("CONV-2")
            .notional(Money(1_000.0, Currency("USD")))
            .issue_date(datetime.date(2024, 1, 15))
            .maturity(datetime.date(2029, 1, 15))
            .quote_compounding("semi_annual")
            .discount_curve_id("USD-OIS")
            .credit_curve_id("USD-CREDIT-BBB")
            .conversion(conversion)
            .cashflow_spec(ConvertibleBond.example().cashflow_spec)
            .spot_id("ACME")
            .vol_surface_id("ACME-VOL")
            .settlement_days(2)
            .recovery_rate(0.4)
            .build()
        )
        payload = json.loads(bond.to_json())
        assert payload["instrument"]["type"] == "convertible_bond"

    def test_resolved_settlement_builder_and_replay(self) -> None:
        original = _convertible()
        claim = {
            "exercise_date": "2025-01-15",
            "delivery_date": "2025-01-20",
            "shares": 20.0,
            "cash": {"amount": "25", "currency": "USD"},
            "recovery_basis": {"amount": "0", "currency": "USD"},
        }
        bond = (
            ConvertibleBond
            .builder()
            .id("RESOLVED-CONVERTIBLE")
            .notional(original.notional)
            .issue_date(original.issue_date)
            .maturity(original.maturity)
            .quote_compounding("semi_annual")
            .discount_curve_id(original.discount_curve_id)
            .conversion(original.conversion)
            .cashflow_spec(original.cashflow_spec)
            .spot_id(original.spot_id)
            .vol_surface_id(original.vol_surface_id)
            .resolved_settlement(claim)
            .build()
        )
        assert bond.resolved_settlement == claim
        assert ConvertibleBond.from_json(bond.to_json()).resolved_settlement == claim
        assert original.resolved_settlement is None
        with pytest.raises(ValueError, match="resolved_settlement"):
            ConvertibleBond.builder().resolved_settlement({"shares": 20.0})
