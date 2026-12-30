from datetime import date
import json
from pathlib import Path

import pytest

from finstack_quant.core.market_data import ScalarTimeSeries
from finstack_quant.valuations.instruments import (
    CommodityAsianOption,
    CommodityForward,
    CommodityFuture,
    CommodityFutureOption,
    CommoditySpotOption,
    CommoditySpreadOption,
    CommoditySwap,
    CommoditySwaption,
    EquityTotalReturnFuture,
    EquityTotalReturnSwap,
    FiIndexTotalReturnSwap,
    FxSpot,
    FxVarianceSwap,
    VarianceSwap,
)


@pytest.mark.parametrize(
    "instrument_type",
    [
        CommodityAsianOption,
        CommodityForward,
        CommodityFuture,
        CommodityFutureOption,
        CommoditySpotOption,
        CommoditySpreadOption,
        CommoditySwap,
        CommoditySwaption,
        EquityTotalReturnFuture,
        EquityTotalReturnSwap,
        FiIndexTotalReturnSwap,
        FxSpot,
        FxVarianceSwap,
        VarianceSwap,
    ],
)
def test_native_builder_copies_full_contract_and_wire_data(
    instrument_type: type[
        CommodityAsianOption
        | CommodityForward
        | CommodityFuture
        | CommodityFutureOption
        | CommoditySpotOption
        | CommoditySpreadOption
        | CommoditySwap
        | CommoditySwaption
        | EquityTotalReturnFuture
        | EquityTotalReturnSwap
        | FiIndexTotalReturnSwap
        | FxSpot
        | FxVarianceSwap
        | VarianceSwap
    ],
) -> None:
    existing = instrument_type.example()
    copy = existing.to_builder().id("EDITED-CONTRACT").build()
    assert copy.to_dict() == {**existing.to_dict(), "id": "EDITED-CONTRACT"}
    assert instrument_type.from_json(copy.to_json()).to_dict() == copy.to_dict()


def test_commodity_asian_builder_accepts_datetime_fixings() -> None:
    asian = CommodityAsianOption.example()
    assert all(isinstance(day, date) for day in asian.fixing_dates)
    with pytest.raises(ValueError, match=r"duplicate|strict|order|increasing"):
        asian.to_builder().fixing_dates([asian.fixing_dates[0]] * 2).build()


def test_typed_series_and_builder_round_trip() -> None:
    authority = {"source": "admin", "version": "v2", "basis": "raw"}
    series = ScalarTimeSeries("CLOSE", [("2025-01-06", 1.1)], "step", "error", authority=authority)
    assert ScalarTimeSeries.from_json(series.to_json()).authority == authority
    publication = {**authority, "as_of": "2025-01-06", "phase": "before_close"}
    payment = {"status": "discharged", "date": "2026-01-08"}
    for kind in (VarianceSwap, FxVarianceSwap):
        contract = (
            kind.example().to_builder().settlement_date("2026-01-08").publication(publication).payment(payment).build()
        )
        loaded = kind.from_json(contract.to_json())
        assert loaded.publication == publication
        assert loaded.payment == payment
    spot = FxVarianceSwap.example().to_builder().fixing_value_lag_days(2).build()
    assert spot.fixing_value_lag_days == 2


@pytest.mark.parametrize(("tag", "kind"), [("variance_swap", VarianceSwap), ("fx_variance_swap", FxVarianceSwap)])
def test_restore_rejects_impossible_variance_terms(tag: str, kind: type[VarianceSwap | FxVarianceSwap]) -> None:
    root = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests"
    inputs = json.loads((root / "fixtures/variance_observations_inputs.json").read_text())
    contract = json.loads((root / "instruments/json_examples" / f"{tag}.json").read_text())
    spec = contract["instrument"]["spec"]
    spec.update(inputs["terms"])
    restored = kind.from_json(json.dumps(contract))
    assert restored.settlement_date == date(2026, 1, 8)
    contract["instrument"]["spec"] = {k: v for k, v in spec.items() if k != "realized_var_method"}
    with pytest.raises(ValueError, match="realized_var_method"):
        kind.from_json(json.dumps(contract))
    diagnostics = {
        "null_settlement_date": "null",
        "early_settlement": "settlement date",
        "null_publication": "null",
        "missing_version": "version",
        "invalid_phase": "assumed",
        "empty_basis": "basis",
        "null_payment": "null",
        "early_discharge": "discharge",
        "payment_without_evidence": "date",
        "contradictory_payment": "residual",
        "wrong_currency": "currency",
    }
    for label, fields in inputs["invalid_terms"].items():
        contract["instrument"]["spec"] = {**spec, **fields}
        with pytest.raises(ValueError, match=diagnostics[label]):
            kind.from_json(json.dumps(contract))


def test_fx_fixing_value_lag_wire_domain() -> None:
    path = (
        Path(__file__).resolve().parents[2]
        / "finstack-quant/valuations/tests/instruments/json_examples/fx_variance_swap.json"
    )
    contract = json.loads(path.read_text())
    spec = contract["instrument"]["spec"]
    del spec["fixing_value_lag_days"]
    assert FxVarianceSwap.from_json(json.dumps(contract)).fixing_value_lag_days == 0
    for lag in (None, -1, 1.5, "two", 4_294_967_295):
        spec["fixing_value_lag_days"] = lag
        with pytest.raises(ValueError, match="invalid instrument envelope"):
            FxVarianceSwap.from_json(json.dumps(contract))


def test_authority_restoration_validates_provenance() -> None:
    path = (
        Path(__file__).resolve().parents[2]
        / "finstack-quant/valuations/tests/fixtures/variance_observations_inputs.json"
    )
    series = json.loads(path.read_text())["market"]["series"][0]
    series["authority"] = None
    assert ScalarTimeSeries.from_json(json.dumps(series)).authority is None
    for field in ("source", "version", "basis"):
        series["authority"] = {"source": "admin", "version": "v1", "basis": "raw", field: " "}
        with pytest.raises(ValueError, match="authority"):
            ScalarTimeSeries.from_json(json.dumps(series))
