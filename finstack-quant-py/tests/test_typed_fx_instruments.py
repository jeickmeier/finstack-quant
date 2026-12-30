"""Typed FxForward / FxOption bindings."""

from __future__ import annotations

import datetime
import json

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import FxForward, FxOption
from tests.tests_typed_helpers import build_fx_forward as _forward


class TestFxForwardTyped:
    def test_envelope_json_and_round_trip(self) -> None:
        payload = json.loads(_forward().to_json())
        assert payload["instrument"]["type"] == "fx_forward"
        assert FxForward.from_json(_forward().to_json()).id == "EURUSD-FWD-6M"

    def test_same_base_and_quote_currency_rejected(self) -> None:
        with pytest.raises(ValueError, match="must differ from quote_currency"):
            (
                FxForward
                .builder()
                .spot_basis({"type": "cash"})
                .id("BAD")
                .base_currency(Currency("USD"))
                .quote_currency(Currency("USD"))
                .maturity(datetime.date(2025, 6, 15))
                .notional(Money(1.0, Currency("USD")))
                .domestic_discount_curve_id("USD-OIS")
                .foreign_discount_curve_id("USD-OIS")
                .build()
            )


class TestFxOptionTyped:
    def test_builder_round_trip(self) -> None:
        option = (
            FxOption
            .builder()
            .spot_basis({"type": "cash"})
            .delivery({"type": "cash_at_expiry"})
            .id("EURUSD-CALL-1Y")
            .base_currency(Currency("EUR"))
            .quote_currency(Currency("USD"))
            .strike(1.12)
            .option_type("call")
            .delta_convention({"premium_currency": "USD"})
            .expiry(datetime.date(2025, 12, 15))
            .notional(Money(1_000_000.0, Currency("EUR")))
            .domestic_discount_curve_id("USD-OIS")
            .foreign_discount_curve_id("EUR-OIS")
            .vol_surface_id("EURUSD-VOL")
            .build()
        )
        payload = json.loads(option.to_json())
        assert payload["instrument"]["type"] == "fx_option"
        assert FxOption.from_json(option.to_json()).id == "EURUSD-CALL-1Y"

    def test_invalid_option_type_raises(self) -> None:
        with pytest.raises(ValueError, match="invalid option_type"):
            FxOption.builder().option_type("straddle")

    def test_delta_convention_unknown_key_is_rejected(self) -> None:
        with pytest.raises(ValueError, match="invalid FxDeltaConvention"):
            FxOption.builder().delta_convention({"premium_currency": "USD", "venue": "test"})

    def test_delta_convention_getter_round_trips_into_setter(self) -> None:
        example = FxOption.example()
        for convention in (example.delta_convention, json.loads(json.dumps(example.delta_convention))):
            rebuilt = (
                FxOption
                .builder()
                .id(example.id)
                .spot_basis(example.spot_basis)
                .delivery(example.delivery)
                .base_currency(example.base_currency)
                .quote_currency(example.quote_currency)
                .strike(example.strike)
                .option_type(example.option_type)
                .expiry(example.expiry)
                .notional(example.notional)
                .domestic_discount_curve_id(example.domestic_discount_curve_id)
                .foreign_discount_curve_id(example.foreign_discount_curve_id)
                .vol_surface_id(example.vol_surface_id)
                .delta_convention(convention)
                .build()
            )
            assert rebuilt.delta_convention == example.delta_convention
        with pytest.raises(ValueError, match="invalid FxDeltaConvention: invalid type: string"):
            FxOption.builder().delta_convention(json.dumps(example.delta_convention))
