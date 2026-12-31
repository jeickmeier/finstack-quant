"""Run each pricing fixture through its registered Python runner."""

from __future__ import annotations

import csv
import json
from typing import TYPE_CHECKING

import pytest

from finstack_quant.valuations.instruments import (
    CdsIndex,
    CdsIndexParams,
    CreditDefaultSwap,
    instrument_cashflows,
    price_instrument,
)

from .pricing import resolve_market, run_pricing_fixture
from .pricing_validation import requested_metrics, validated_instrument_json
from .runner import discover_fixtures, fixture_path, pricing_fixtures, run_golden
from .schema import GoldenFixture

if TYPE_CHECKING:
    from finstack_quant._wire.valuations import CdsTradeParams, InstrumentEnvelope


@pytest.mark.parametrize(
    "golden_path",
    [
        # Full key-rate risk recalibrates the 50Y curve twice per quote.
        pytest.param(path, marks=pytest.mark.timeout(600))
        if path.endswith("usd_swaption_1y_into_5y_receiver_20261216_2144.json")
        else pytest.param(path, marks=pytest.mark.timeout(180))
        if "/structured_credit/" in path
        else path
        for path in pricing_fixtures()
    ],
    # Automatic pytest IDs replace paths over 100 characters with a positional index.
    ids=str,
)
def test_pricing(golden_path: str) -> None:
    run_golden(golden_path)


@pytest.mark.parametrize(
    "path",
    discover_fixtures("pricing/bloomberg/bond")
    + discover_fixtures("pricing/bloomberg/fra")
    + discover_fixtures("pricing/bloomberg/cds_option")
    + ["pricing/bloomberg/swaption/usd_swaption_1y_into_5y_payer_5pct_20261216.json"],
)
def test_pricing_runner_returns_unmodified_instrument_results(path: str) -> None:
    """Changing reference values must leave every price and metric equal to the native result."""
    fixture = GoldenFixture.from_path(fixture_path(path))
    _assert_unmodified_instrument_results(fixture, validated_instrument_json(fixture.body["instrument"]))


@pytest.mark.parametrize(
    "path", discover_fixtures("pricing/bloomberg/cds") + discover_fixtures("pricing/bloomberg/cds_index")
)
def test_cds_runner_returns_unmodified_instrument_results(path: str) -> None:
    """Compare with an unlabelled standard trade built without any screen metadata or overrides."""
    fixture = GoldenFixture.from_path(fixture_path(path))
    instrument = fixture.body["instrument"]["instrument"]
    spec = instrument["spec"]
    premium = spec["premium_leg"]
    protection = spec["protection_leg"]
    trade: CdsTradeParams = {
        "id": "STANDARD-TRADE",
        "notional": spec["notional"],
        "side": spec["side"],
        "start": premium["start"],
        "end": premium["end"],
        "include_valuation_date_cashflows": spec["include_valuation_date_cashflows"],
        "recovery_rate": protection["recovery_rate"],
        "discount_curve_id": premium["discount_curve_id"],
        "credit_curve_id": protection["credit_curve_id"],
    }
    coupon = float(premium["coupon_bp"])
    if instrument["type"] == "credit_default_swap":
        contract = CreditDefaultSwap.from_convention(spec["convention"], coupon, trade)
    else:
        preset = CdsIndexParams(
            spec["index_name"], spec["series"], spec["version"], coupon, spec["convention"], spec["num_constituents"]
        )
        contract = CdsIndex.from_preset(preset, trade).to_builder().settlement(spec["settlement"]).build()
    _assert_unmodified_instrument_results(fixture, contract)


def _assert_unmodified_instrument_results(
    fixture: GoldenFixture, instrument: InstrumentEnvelope | CreditDefaultSwap | CdsIndex
) -> None:
    for key in fixture.expected:
        fixture.expected[key] = float("nan")
    direct = price_instrument(
        instrument,
        resolve_market(fixture.body["market"]),
        fixture.metadata.valuation_date,
        model=fixture.body["model"],
        metrics=requested_metrics(fixture.expected),
    )
    assert run_pricing_fixture(fixture) == {
        key: direct.price if key == "npv" else direct.metrics[key] for key in fixture.expected
    }


@pytest.mark.parametrize("path", discover_fixtures("pricing/bloomberg/fra"))
def test_swpm_fra_cashflow(path: str) -> None:
    """Compare the instrument's exported settlement directly with the archived cashflow."""
    source = fixture_path(path)
    fixture = GoldenFixture.from_path(source)
    with source.with_name("cashflows.csv").open(newline="") as file:
        (expected,) = [row for row in csv.DictReader(file) if row["fixture"] == source.stem]
    (row,) = instrument_cashflows(
        validated_instrument_json(fixture.body["instrument"]),
        resolve_market(fixture.body["market"]),
        fixture.metadata.valuation_date,
        fixture.body["model"],
    ).flows
    assert row["date"] == row["accrual_start"] == expected["pay_date"]
    assert row["reset_date"] == expected["reset_date"]
    assert row["accrual_end"] == expected["accrual_end"]
    assert row["accrual_day_count"] == "act_360"
    assert row["accrual_factor"] == float(expected["accrual_factor"])
    assert row["discount_factor"] == pytest.approx(float(expected["discount_factor"]), abs=5e-7, rel=0)
    assert row["index_rate"] == pytest.approx(
        fixture.expected["par_rate"], abs=fixture.tolerances["par_rate"].abs, rel=0
    )
    assert row["amount"] == pytest.approx(float(expected["amount"]), abs=fixture.tolerances["npv"].abs, rel=0)
    assert row["pv"] == pytest.approx(fixture.expected["npv"], abs=fixture.tolerances["npv"].abs, rel=0)


@pytest.mark.parametrize("fixture", discover_fixtures("pricing/term_loan"))
def test_registered_term_loan_metrics_cross_python_json_boundary(fixture: str) -> None:
    """Loan-specific registered metrics remain requestable from Python."""
    body = json.loads(fixture_path(fixture).read_text(encoding="utf-8"))
    result = price_instrument(
        validated_instrument_json(body["instrument"]),
        resolve_market(body["market"]),
        body["metadata"]["valuation_date"],
        model=body["model"],
        metrics=["all_in_rate", "yt2y"],
    )
    assert "all_in_rate" in result.metrics
    assert "yt2y" in result.metrics
