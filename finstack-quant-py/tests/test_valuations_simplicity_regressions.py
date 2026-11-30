"""Acceptance and table contracts after the valuations simplicity changes."""

import datetime
import json

import pandas as pd
import pytest

from finstack_quant.core.dates import BusinessDayConvention, DayCount
from finstack_quant.valuations import instruments
from finstack_quant.valuations.instruments import AdvanceRate, TrancheCashflows


def _reject_json(*_args: object, **_kwargs: object) -> str:
    raise AssertionError("builder scalar inputs should be decoded directly")


@pytest.mark.parametrize(
    ("instrument", "setter_name"),
    [
        (instruments.CommoditySwaption, "business_day_convention"),
        (instruments.VarianceSwap, "observation_business_day_convention"),
        (instruments.CommoditySwap, "business_day_convention"),
        (instruments.FxVarianceSwap, "observation_business_day_convention"),
        (instruments.InflationSwap, "business_day_convention"),
        (instruments.Repo, "business_day_convention"),
        (instruments.YoYInflationSwap, "business_day_convention"),
        (instruments.InflationCapFloor, "business_day_convention"),
        (instruments.CommodityForward, "settlement_business_day_convention"),
    ],
)
def test_builder_conventions_are_decoded_without_json(
    instrument: type, setter_name: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    builder = instrument.builder()
    setter = getattr(builder, setter_name)
    monkeypatch.setattr(json, "dumps", _reject_json)
    assert setter("modified_following") is builder
    assert setter(" MODIFIED_FOLLOWING ") is builder
    assert setter(BusinessDayConvention.MODIFIED_FOLLOWING) is builder
    with pytest.raises(ValueError, match="business day"):
        setter("MF")
    if instrument is instruments.CommodityForward:
        assert setter(None) is builder


def test_future_builder_scalars_are_decoded_without_json(monkeypatch: pytest.MonkeyPatch) -> None:
    equity = instruments.EquityFuture.example().to_builder()
    rates = instruments.InterestRateFuture.example().to_builder()
    monkeypatch.setattr(json, "dumps", _reject_json)

    equity.underlying_ticker("INDEX").discount_curve_id("USD-OIS").spot_id("INDEX-SPOT")
    equity.div_yield_id("INDEX-DIV").vol_surface_id(None).vol_surface_id("INDEX-VOL")
    with pytest.raises(TypeError):
        equity.spot_id(17)
    equity_future = equity.build()
    assert equity_future.underlying_ticker == "INDEX"
    assert equity_future.discount_curve_id == "USD-OIS"
    assert equity_future.spot_id == "INDEX-SPOT"
    assert equity_future.div_yield_id == "INDEX-DIV"
    assert equity_future.vol_surface_id == "INDEX-VOL"

    rates.fixing_date(None).period_start(None).period_end(None)
    rates.fixing_date(datetime.date(2025, 3, 17)).period_start("2025-03-19").period_end("2025-06-18")
    rates.day_count("act_360").day_count(DayCount.ACT_360)
    rates.discount_curve_id("USD-OIS").forward_curve_id("USD-SOFR-3M")
    rates.index_id("USD-SOFR").fixing_calendar_id(None).vol_surface_id(None)
    with pytest.raises(ValueError, match="day-count"):
        rates.day_count("ACT/360")
    for bad_date in ("2025-03-17T00:00:00", " 2025-03-17 ", datetime.datetime(2025, 3, 17)):
        with pytest.raises(ValueError, match="fixing_date"):
            rates.fixing_date(bad_date)
    rate_future = rates.build()
    assert rate_future.fixing_date == datetime.date(2025, 3, 17)
    assert rate_future.period_start == datetime.date(2025, 3, 19)
    assert rate_future.period_end == datetime.date(2025, 6, 18)
    assert rate_future.day_count == DayCount.ACT_360
    assert rate_future.discount_curve_id == "USD-OIS"
    assert rate_future.forward_curve_id == "USD-SOFR-3M"
    assert rate_future.index_id == "USD-SOFR"
    assert rate_future.fixing_calendar_id is None
    assert rate_future.vol_surface_id is None


def test_advance_rate_reconstruction_uses_construction_validation() -> None:
    rate = AdvanceRate("*", 0.8)
    reconstruct, args = rate.__reduce__()
    assert reconstruct(*args).rate == 0.8
    payload = json.loads(rate.to_json())
    payload["rate"] = 1.1
    with pytest.raises(ValueError, match="advance rate"):
        AdvanceRate("*", 1.1)
    with pytest.raises(ValueError, match="advance rate"):
        AdvanceRate.from_json(json.dumps(payload))


def empty_tranche() -> dict:
    zero = {"amount": "0", "currency": "USD"}
    return {
        "tranche_id": "EMPTY",
        "cashflows": [],
        "detailed_flows": [],
        "accrual_periods": [],
        "interest_flows": [],
        "principal_flows": [],
        "pik_flows": [],
        "deferred_flows": [],
        "writedown_flows": [],
        "final_balance": zero,
        "total_interest": zero,
        "total_principal": zero,
        "total_pik": zero,
        "total_deferred": zero,
        "total_writedown": zero,
    }


def test_empty_tranche_table_keeps_columns_and_numeric_dtypes() -> None:
    tranche = TrancheCashflows.from_json(json.dumps(empty_tranche()))
    frame = tranche.to_pandas()
    assert frame.empty
    assert list(frame.columns) == ["date", "cashflow", "interest", "principal", "pik", "deferred", "writedown"]
    assert pd.api.types.is_string_dtype(frame["date"].dtype)
    assert all(pd.api.types.is_float_dtype(frame[name].dtype) for name in frame.columns[1:])
    assert tranche.to_arrow().num_rows == 0


def test_tranche_table_rejects_mixed_currency_component() -> None:
    payload = empty_tranche()
    payload["interest_flows"] = [["2025-01-02", {"amount": "1", "currency": "EUR"}]]
    cashflows = TrancheCashflows.from_json(json.dumps(payload))
    with pytest.raises(ValueError, match=r"currency|Currency"):
        cashflows.to_pandas()
