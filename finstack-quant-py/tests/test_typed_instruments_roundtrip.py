"""Interop guarantee for typed instruments.

typed -> to_json -> from_json -> to_json is stable, and typed and JSON
inputs price identically, for every typed instrument.
"""

from __future__ import annotations

from collections.abc import Callable
import datetime
import json
from typing import Any

import pytest

from finstack_quant.core.market_data import MarketContext, ScalarTimeSeries
from finstack_quant.valuations import instruments

# Builders reused from the per-family test modules (import the helpers).
from tests.tests_typed_helpers import (
    build_capfloor,
    build_cds,
    build_cds_index,
    build_cds_tranche,
    build_convertible,
    build_equity_option,
    build_fx_forward,
    build_fx_option,
    build_irs,
    build_structured_credit,
    build_swaption,
)

ALL_TYPED = [
    ("RevolvingCredit", instruments.RevolvingCredit.example),
    ("InterestRateSwap", build_irs),
    ("Swaption", build_swaption),
    ("CapFloor", build_capfloor),
    ("CreditDefaultSwap", build_cds),
    ("CdsIndex", build_cds_index),
    ("FxForward", build_fx_forward),
    ("FxOption", build_fx_option),
    ("EquityOption", build_equity_option),
    ("CdsTranche", build_cds_tranche),
    ("ConvertibleBond", build_convertible),
    ("StructuredCredit", build_structured_credit),
]

PUBLIC_TYPED_JSON_TAGS = {
    "Bond": "bond",
    "TermLoan": "term_loan",
    **{name: json.loads(factory().to_json())["instrument"]["type"] for name, factory in ALL_TYPED},
}


@pytest.mark.parametrize(("name", "factory"), ALL_TYPED)
def test_from_json_requires_canonical_instrument_envelope(name: str, factory: Callable[[], Any]) -> None:
    cls = getattr(instruments, name)
    original = factory().to_json()
    envelope = json.loads(original)
    assert envelope["schema"] == "finstack_quant.instrument/1"

    assert json.loads(cls.from_json(original).to_json()) == envelope
    parsed = cls.from_json(json.dumps(envelope))
    assert json.loads(parsed.to_json()) == envelope

    with pytest.raises(ValueError, match=r"schema|envelope"):
        cls.from_json(json.dumps(envelope["instrument"]))


@pytest.mark.parametrize(("name", "type_tag"), PUBLIC_TYPED_JSON_TAGS.items())
def test_public_from_json_runtime_docs_describe_shared_contract(name: str, type_tag: str) -> None:
    doc = getattr(instruments, name).from_json.__doc__
    assert doc
    assert "canonical v1 envelope" in doc
    assert "envelope" in doc
    assert "Bare payloads" in doc
    assert "16 MiB" in doc
    assert f'"{type_tag}"' in doc
    assert "ValueError" in doc
    assert "validated" in doc


@pytest.mark.parametrize(("name", "factory"), ALL_TYPED)
def test_empty_market_identifies_the_missing_input(name: str, factory: Callable[[], Any]) -> None:
    """Both dispatch paths must report the fixture's actual missing dependency."""
    expected = {
        # The facility fixes two SOFR business days before January 1.
        # A published reset must be supplied before a future curve is read.
        "RevolvingCredit": (ValueError, "2023-12-28.*FIXING:USD-SOFR-3M"),
        "InterestRateSwap": (KeyError, "USD-OIS"),
        "Swaption": (RuntimeError, "Curve not found: USD-OIS"),
        "CapFloor": (KeyError, "USD-SOFR-3M"),
        "CreditDefaultSwap": (KeyError, "USD-OIS"),
        "CdsIndex": (KeyError, "USD-OIS"),
        "FxForward": (KeyError, "USD-OIS"),
        "FxOption": (KeyError, "fx_matrix"),
        "EquityOption": (RuntimeError, "Curve not found: USD-OIS"),
        # Live tranche pricing resolves the exact pool and law before
        # looking up discount factors for the resulting cash rows.
        "CdsTranche": (KeyError, "Credit index 'CDX-IG-42-CURVE' required for tranche 'CDX-IG-42-3-7'"),
        "ConvertibleBond": (RuntimeError, "Requested item not found: ACME"),
        "StructuredCredit": (KeyError, "USD-SOFR-DISC"),
    }
    error, message = expected[name]
    instance = factory()
    for trade in (instance, json.loads(instance.to_json())):
        with pytest.raises(error, match=message):
            instruments.price_instrument(trade, MarketContext(), "2024-01-01", "default")


def test_revolver_requires_the_projection_curve_only_after_published_fixings() -> None:
    facility = instruments.RevolvingCredit.example()
    market = MarketContext()
    market.insert_series(ScalarTimeSeries("FIXING:USD-SOFR-3M", [(datetime.date(2023, 12, 28), 0.05)], "step", "error"))
    for trade in (facility, json.loads(facility.to_json())):
        with pytest.raises(KeyError, match="USD-SOFR-3M"):
            instruments.price_instrument(trade, market, "2024-01-01", "default")


@pytest.mark.parametrize(
    "cls",
    [
        instruments.AssetBackedFacility,
        instruments.CdsIndex,
        instruments.CdsOption,
        instruments.CdsTranche,
        instruments.CreditDefaultSwap,
        instruments.FxForward,
        instruments.FxOption,
        instruments.StructuredCredit,
    ],
)
def test_to_builder_changes_only_the_requested_field(cls: type) -> None:
    """Round-trip the Rust builder without resetting terms or mutating the source."""
    original = cls.example()
    before = json.loads(original.to_json())
    edited = original.to_builder().id("EDITED-ID").build()
    expected = json.loads(original.to_json())
    expected["instrument"]["spec"]["id"] = "EDITED-ID"
    assert json.loads(edited.to_json()) == expected
    assert json.loads(original.to_json()) == before
