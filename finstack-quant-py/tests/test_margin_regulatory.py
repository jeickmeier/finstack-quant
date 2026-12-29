"""Behavioral tests for regulatory-capital Python bindings."""

from __future__ import annotations

import datetime as dt
import json
import pickle
import struct

import pandas as pd
import pytest

from finstack_quant.margin import (
    ClearingStatus,
    EadResult,
    FrtbSbaEngine,
    FrtbSbaResult,
    FrtbSensitivities,
    NettingSetId,
    SaCcrEngine,
    SaCcrNettingSetConfig,
    SaCcrTrade,
)


def unmargined_config(as_of: str = "2025-01-15") -> SaCcrNettingSetConfig:
    """Zero-collateral bilateral netting set for the shared fixtures."""
    return SaCcrNettingSetConfig.unmargined(NettingSetId.bilateral("CPTY", "CSA"), 0.0, as_of)


def linear_trade_payload() -> dict[str, object]:
    """Return a complete canonical linear-trade payload."""
    return {
        "trade_id": "IRS-1",
        "asset_class": "interest_rate",
        "notional": 1_000_000.0,
        "start_date": "2025-01-15",
        "end_date": "2030-01-15",
        "underlier": "USD-SOFR",
        "hedging_set": "USD-IR",
        "direction": 1.0,
        "supervisory_delta": 1.0,
        "mtm": 10_000.0,
        "is_option": False,
        "option_type": None,
    }


def test_sa_ccr_trade_keyword_constructor_matches_json() -> None:
    payload = linear_trade_payload()
    from_json = SaCcrTrade.from_json(json.dumps(payload))
    typed = SaCcrTrade(
        trade_id="IRS-1",
        asset_class="interest_rate",
        notional=1_000_000.0,
        start_date=dt.date(2025, 1, 15),
        end_date="2030-01-15",
        underlier="USD-SOFR",
        hedging_set="USD-IR",
        direction=1.0,
        supervisory_delta=1.0,
        mtm=10_000.0,
        is_option=False,
    )

    assert typed.to_json() == from_json.to_json()
    assert typed.trade_id == "IRS-1"
    assert typed.asset_class == "interest_rate"
    assert typed.notional == pytest.approx(1_000_000.0)
    assert typed.start_date == dt.date(2025, 1, 15)
    assert typed.end_date == dt.date(2030, 1, 15)
    assert typed.underlier == "USD-SOFR"
    assert typed.hedging_set == "USD-IR"
    assert typed.direction == 1.0
    assert typed.supervisory_delta == 1.0
    assert typed.is_option is False
    assert typed.option_type is None

    with pytest.raises(ValueError, match="agree in sign"):
        SaCcrTrade(
            trade_id="X",
            asset_class="credit",
            notional=1.0,
            start_date="2025-01-15",
            end_date="2026-01-15",
            underlier="ACME",
            hedging_set="HS",
            direction=1.0,
            supervisory_delta=-1.0,
            mtm=0.0,
            is_option=False,
            supervisory_category="credit_bbb",
        )


def test_sa_ccr_trade_dataframe_round_trip() -> None:
    trade = SaCcrTrade.from_json(json.dumps(linear_trade_payload()))
    frame = trade.to_pandas()
    assert list(frame.columns)[:3] == ["trade_id", "asset_class", "notional"]
    assert frame.iloc[0]["start_date"] == dt.date(2025, 1, 15)
    assert trade.to_arrow().column_names()[:3] == ["trade_id", "asset_class", "notional"]

    tape = pd.concat([frame, frame.assign(trade_id="IRS-2", direction=-1.0, supervisory_delta=-1.0)])
    trades = SaCcrTrade.from_dataframe(tape)
    assert [t.trade_id for t in trades] == ["IRS-1", "IRS-2"]
    assert trades[1].direction == -1.0


def test_sa_ccr_trade_from_json_validates_regulatory_semantics() -> None:
    option_payload = linear_trade_payload()
    option_payload["is_option"] = True
    option_payload["option_type"] = "call_long"
    option_payload["supervisory_delta"] = 0.6
    option_payload["option_maturity_date"] = "2026-01-15"
    option = SaCcrTrade.from_json(json.dumps(option_payload))
    assert json.loads(option.to_json())["option_type"] == "call_long"

    payload = linear_trade_payload()
    payload["supervisory_delta"] = 0.5
    with pytest.raises(ValueError, match="linear trade supervisory_delta must be"):
        SaCcrTrade.from_json(json.dumps(payload))

    payload = linear_trade_payload()
    payload["is_option"] = True
    payload["option_type"] = None
    payload["option_maturity_date"] = "2026-01-15"
    with pytest.raises(ValueError, match="requires option_type"):
        SaCcrTrade.from_json(json.dumps(payload))

    payload = linear_trade_payload()
    payload["supervisory_factor"] = 0.05
    with pytest.raises(ValueError, match="unknown field"):
        SaCcrTrade.from_json(json.dumps(payload))


def test_sa_ccr_engine_accepts_only_active_configuration() -> None:
    with pytest.raises(TypeError, match="reporting_currency"):
        SaCcrEngine(reporting_currency="EUR")


def test_sa_ccr_engine_returns_typed_result() -> None:
    """`calculate_ead` returns the full `EadResult`, not a lossy 3-tuple."""
    trade = SaCcrTrade.from_json(json.dumps(linear_trade_payload()))

    result = SaCcrEngine().calculate_ead([trade], unmargined_config())

    assert isinstance(result, EadResult)
    # CRE52. 1826 ACT/365F days, 50 bp supervisory factor,
    # uncapped duration 4.42611789321023, unmargined USD exposure.
    assert result.rc == 10000.0
    assert result.pfe == pytest.approx(22130.589466051133, abs=1e-7)
    assert result.ead == pytest.approx(44982.825252471586, abs=1e-7)
    # Fields the old (rc, pfe, ead) tuple dropped entirely.
    assert result.alpha == pytest.approx(1.4)
    assert result.multiplier == 1.0
    assert result.maturity_factor == 1.0
    assert result.add_on_aggregate == pytest.approx(22130.589466051133, abs=1e-7)
    assert result.add_on_by_asset_class == pytest.approx({"interest_rate": 22130.589466051133}, abs=1e-7)


def test_ead_result_wire_and_frame_surfaces() -> None:
    trade = SaCcrTrade.from_json(json.dumps(linear_trade_payload()))
    result = SaCcrEngine().calculate_ead([trade], unmargined_config())

    round_tripped = EadResult.from_json(result.to_json())
    assert round_tripped.ead == pytest.approx(result.ead)
    assert pickle.loads(pickle.dumps(result)).ead == pytest.approx(  # noqa: S301
        result.ead
    )
    assert "EadResult(" in repr(result)

    frame = result.to_pandas()
    assert list(frame.columns) == [
        "ead",
        "rc",
        "pfe",
        "multiplier",
        "add_on_aggregate",
        "alpha",
        "maturity_factor",
        "pre_cap_ead",
        "unmargined_cap",
        "is_capped",
    ]
    assert len(frame) == 1
    assert str(frame["ead"].dtype) == "float64"
    assert result.pre_cap_ead == pytest.approx(result.ead)
    assert result.unmargined_cap is None
    assert result.is_capped is False
    assert frame["unmargined_cap"].isna().iloc[0]
    assert bool(frame["is_capped"].iloc[0]) is False

    add_ons = result.to_add_on_table().to_pandas()
    assert list(add_ons.columns) == ["asset_class", "add_on"]
    assert add_ons["asset_class"].tolist() == ["interest_rate"]
    assert str(add_ons["add_on"].dtype) == "float64"


def test_sa_ccr_engine_calculate_ead_returns_typed_result() -> None:
    config = unmargined_config()

    result = SaCcrEngine(alpha=1.5).calculate_ead([], config)

    assert isinstance(result, EadResult)
    assert result.alpha == pytest.approx(1.5)
    assert result.ead == pytest.approx(0.0)
    assert result.add_on_by_asset_class == {}


def sample_sensitivities() -> FrtbSensitivities:
    sens = FrtbSensitivities("USD")
    sens.add_girr_delta("USD", "USD-OIS", "5Y", 25_000.0)
    sens.add_equity_delta("ACME", 1, 12_000.0)
    sens.add_rrao_position("EXOTIC-1", 5_000_000.0, True)
    return sens


def test_frtb_sba_engine_returns_typed_result() -> None:
    result = FrtbSbaEngine().calculate(sample_sensitivities())

    assert isinstance(result, FrtbSbaResult)
    # MAR21 USD 5Y at 1.1, equity bucket 1 at 55 and 1% residual risk.
    assert result.total == pytest.approx(737500.0)
    assert result.rrao == pytest.approx(50000.0)
    assert result.drc == 0.0
    assert result.binding_scenario in {"low", "medium", "high"}
    assert result.scenario_charges == pytest.approx({"low": 687500.0, "medium": 687500.0, "high": 687500.0})
    assert result.delta_by_risk_class == pytest.approx({"girr": 27500.0, "equity": 660000.0})


def test_frtb_sba_result_wire_and_frame_surfaces() -> None:
    result = FrtbSbaEngine().calculate(sample_sensitivities())

    assert isinstance(result, FrtbSbaResult)
    round_tripped = FrtbSbaResult.from_json(result.to_json())
    assert round_tripped.total == pytest.approx(result.total)
    assert pickle.loads(pickle.dumps(result)).total == pytest.approx(  # noqa: S301
        result.total
    )
    assert "FrtbSbaResult(" in repr(result)

    frame = result.to_pandas()
    assert list(frame.columns) == ["total", "drc", "rrao", "binding_scenario"]
    assert len(frame) == 1
    assert str(frame["total"].dtype) == "float64"

    breakdown = result.to_breakdown_table().to_pandas()
    assert list(breakdown.columns) == ["component", "risk_class", "charge"]
    assert set(breakdown["component"]) <= {"delta", "vega", "curvature"}
    assert str(breakdown["charge"].dtype) == "float64"


def test_frtb_scenario_selection_still_honoured() -> None:
    only_low = FrtbSbaEngine(scenarios=["low"]).calculate(sample_sensitivities())

    assert only_low.binding_scenario == "low"
    assert set(only_low.scenario_charges) == {"low"}


def test_margined_config_getters_and_engine_alpha() -> None:
    trade = SaCcrTrade.from_json(json.dumps(linear_trade_payload()))
    config = SaCcrNettingSetConfig.margined(
        NettingSetId.cleared("LCH"),
        collateral=250_000.0,
        threshold=100_000.0,
        mta=50_000.0,
        nica=0.0,
        mpor_days=5,
        as_of=dt.date(2025, 1, 15),
    )
    assert config.netting_set_id == NettingSetId.cleared("LCH")
    assert config.netting_set_id.is_cleared
    assert config.as_of == dt.date(2025, 1, 15)
    assert (config.threshold, config.mta, config.nica, config.mpor_days) == (100_000.0, 50_000.0, 0.0, 5)
    assert "mpor_days=5" in repr(config)

    result = SaCcrEngine(alpha=1.5).calculate_ead([trade], config)
    assert SaCcrEngine(alpha=1.5).alpha == 1.5
    assert result.alpha == 1.5
    assert result.meta["numeric_mode"] is not None

    with pytest.raises(ValueError, match="MPOR"):
        SaCcrNettingSetConfig.margined(NettingSetId.bilateral("A", "B"), 0.0, 0.0, 0.0, 0.0, 0, "2025-01-15")


def test_sa_ccr_netting_set_json_validates_threshold() -> None:
    wire = json.loads(unmargined_config().to_json())
    wire["threshold"] = -1.0
    with pytest.raises(ValueError, match="threshold must be non-negative"):
        SaCcrNettingSetConfig.from_json(json.dumps(wire))


def test_clearing_status_pickle_preserves_the_variant_and_ccp() -> None:
    for status in (ClearingStatus.bilateral(), ClearingStatus.cleared("LCH")):
        restored = pickle.loads(pickle.dumps(status))  # noqa: S301
        assert restored == status
        assert str(restored) == str(status)


def test_clearing_status_is_hashable_in_sets_and_dicts() -> None:
    bilateral = ClearingStatus.bilateral()
    lch = ClearingStatus.cleared("LCH")
    cme = ClearingStatus.cleared("CME")

    assert hash(bilateral) == hash(ClearingStatus.bilateral())
    assert hash(lch) == hash(ClearingStatus.cleared("LCH"))
    assert hash(cme) == hash(ClearingStatus.cleared("CME"))

    unique = {bilateral, ClearingStatus.bilateral(), lch, ClearingStatus.cleared("LCH"), cme}
    assert len(unique) == 3
    assert ClearingStatus.bilateral() in unique
    assert ClearingStatus.cleared("LCH") in unique
    assert ClearingStatus.cleared("CME") in unique

    labels = {bilateral: "otc", lch: "lch", cme: "cme"}
    assert labels[ClearingStatus.bilateral()] == "otc"
    assert labels[ClearingStatus.cleared("LCH")] == "lch"
    assert labels[ClearingStatus.cleared("CME")] == "cme"


def test_netting_set_id_is_hashable_and_picklable() -> None:
    lch = NettingSetId.cleared("LCH")
    assert lch == NettingSetId.cleared("LCH")
    assert {lch: 1}[NettingSetId.cleared("LCH")] == 1
    assert pickle.loads(pickle.dumps(lch)) == lch  # noqa: S301
    assert NettingSetId.from_json(lch.to_json()) == lch


def test_frtb_engine_configuration_and_scenario_frame() -> None:
    engine = FrtbSbaEngine(scenarios=["high"], risk_classes=["girr", "equity"])
    assert engine.scenarios == ["high"]
    assert engine.risk_classes == ["girr", "equity"]
    result = engine.calculate(sample_sensitivities())
    frame = result.to_scenario_table().to_pandas()
    assert list(frame.columns) == ["scenario", "charge", "binding"]
    assert frame["scenario"].tolist() == ["high"]
    assert bool(frame["binding"].iloc[0]) is True
    assert result.meta["numeric_mode"] is not None

    with pytest.raises(ValueError, match=r"unknown variant `extreme`"):
        FrtbSbaEngine(scenarios=["extreme"])


def test_frtb_sensitivities_adders_and_dataframe_round_trip() -> None:
    sens = FrtbSensitivities("USD")
    sens.add_girr_delta("USD", "USD-OIS", "5Y", 25_000.0)
    sens.add_girr_inflation_delta("USD", 1_000.0)
    sens.add_girr_xccy_basis_delta("EUR", 500.0)
    sens.add_girr_vega("USD", "1Y", "5Y", 2_000.0)
    sens.add_girr_curvature("USD", 300.0, -200.0)
    sens.add_csr_nonsec_delta("ACME", 3, "5Y", "bond", 4_000.0)
    sens.add_csr_nonsec_vega("ACME", 3, "1Y", 400.0)
    sens.add_csr_nonsec_curvature("ACME", 3, 50.0, -40.0)
    sens.add_csr_sec_ctp_delta("CDX-T", 1, "5Y", "bond", 1_000.0)
    sens.add_csr_sec_ctp_vega("CDX-T", 1, "1Y", 100.0)
    sens.add_csr_sec_ctp_curvature("CDX-T", 1, 10.0, -8.0)
    sens.add_csr_sec_nonctp_delta("ABS-1", 1, "5Y", "bond", 1_000.0)
    sens.add_csr_sec_nonctp_vega("ABS-1", 1, "1Y", 100.0)
    sens.add_csr_sec_nonctp_curvature("ABS-1", 1, 10.0, -8.0)
    sens.add_equity_delta("ACME", 1, 12_000.0)
    sens.add_equity_vega("ACME", 1, "1Y", 600.0)
    sens.add_equity_curvature("ACME", 1, 70.0, -60.0)
    sens.add_commodity_delta("WTI", 2, "1Y", "location", 3_000.0)
    sens.add_commodity_vega("WTI", 2, "1Y", 300.0)
    sens.add_commodity_curvature("WTI", 2, 30.0, -20.0)
    sens.add_fx_delta("EUR", "USD", 9_000.0)
    sens.add_fx_vega("EUR", "USD", "1Y", 900.0)
    sens.add_fx_curvature("EUR", "USD", 90.0, -80.0)
    sens.add_rrao_position("EXOTIC-1", 5_000_000.0, True)
    sens.add_rrao_position("PLAIN-1", 5_000_000.0, False)
    sens.validate()

    restored = FrtbSensitivities.from_dataframe(sens.to_pandas(), "USD")
    assert restored.to_json() == sens.to_json()
    assert "delta=9" in repr(sens)

    sens.add_drc_position({
        "issuer": "ACME",
        "jtd_amount": 1_000_000.0,
        "rating_bucket": 3,
        "sector": "corporate",
        "seniority": "senior_unsecured",
        "maturity_years": 1.0,
        "pnl_adjustment": 0.0,
    })
    charged = FrtbSbaEngine().calculate(sens)
    assert charged.drc == pytest.approx(22500.0)  # MAR22, 75% LGD and 3% A rating.
    with_drc = FrtbSensitivities.from_dataframe(sens.to_arrow(), "USD")
    assert with_drc.to_json() == sens.to_json()

    empty = FrtbSbaEngine().calculate(FrtbSensitivities("USD"))
    assert repr(empty.rrao) == "0.0"


def test_frtb_basis_repo_and_option_categories_round_trip() -> None:
    sens = FrtbSensitivities("USD")
    sens.add_csr_nonsec_delta("ACME", 3, "5Y", "bond", 100.0)
    sens.add_csr_nonsec_delta("ACME", 3, "5Y", "cds", -100.0)
    sens.add_commodity_delta("WTI", 2, "1Y", "Cushing", 100.0)
    sens.add_commodity_delta("WTI", 2, "1Y", "Houston", -100.0)
    sens.add_equity_repo_delta("ACME", 3, 1_000.0)
    assert FrtbSensitivities.from_dataframe(sens.to_polars(), "USD").to_json() == sens.to_json()
    # Low correlation 0.998 on both offsets, plus equity repo weight 0.45.
    assert FrtbSbaEngine().calculate(sens).total == pytest.approx(702.9822128134705, abs=1e-8)
    option = SaCcrTrade(
        trade_id="OPT",
        asset_class="equity",
        notional=1e6,
        start_date="2025-01-15",
        end_date="2030-01-15",
        underlier="ACME",
        hedging_set="EQ",
        direction=1.0,
        supervisory_delta=0.6,
        mtm=0.0,
        is_option=True,
        option_type="call_long",
        supervisory_category="equity_single_name",
        option_maturity_date="2026-01-15",
    )
    assert SaCcrTrade.from_dataframe(option.to_arrow())[0].to_json() == option.to_json()
    assert option.option_maturity_date == dt.date(2026, 1, 15)
    assert option.supervisory_category == "equity_single_name"


def test_frtb_dataframe_round_trips_drc_positions_and_base_currency() -> None:
    """MSAF-002: ``drc`` rows carry every position field, so the frame round-trips."""
    sens = FrtbSensitivities("EUR")
    sens.add_girr_delta("EUR", "EUR-ESTR", "5Y", 25_000.0)
    sens.add_drc_position({
        "issuer": "ACME",
        "jtd_amount": 1_000_000.0,
        "rating_bucket": 3,
        "sector": "corporate",
        "seniority": "senior_unsecured",
        "maturity_years": 0.5,
        "pnl_adjustment": -2_500.0,
    })
    sens.add_drc_position({
        "issuer": "STATE",
        "jtd_amount": -400_000.0,
        "rating_bucket": 2,
        "sector": "sovereign",
        "seniority": "senior_unsecured",
        "maturity_years": 3.0,
        "pnl_adjustment": 0.0,
    })
    frame = sens.to_pandas()
    assert list(frame.columns)[6:] == ["curve_id", "sector", "seniority", "maturity_years", "pnl_adjustment"]
    drc = frame[frame["risk_class"] == "drc"]
    assert set(drc["sector"]) == {"corporate", "sovereign"}

    restored = FrtbSensitivities.from_dataframe(frame, "EUR")
    assert restored.base_currency == "EUR"
    assert FrtbSbaEngine().calculate(restored).total == FrtbSbaEngine().calculate(sens).total
    restored_positions = sorted(json.loads(restored.to_json())["drc_positions"], key=lambda p: p["issuer"])
    original_positions = sorted(json.loads(sens.to_json())["drc_positions"], key=lambda p: p["issuer"])
    assert restored_positions == original_positions

    with pytest.raises(ValueError, match="maturity_years"):
        FrtbSensitivities.from_dataframe(drc.drop(columns=["maturity_years"]), "EUR")
    with pytest.raises(ValueError, match="unsupported FRTB"):
        FrtbSensitivities.from_dataframe(frame.assign(kind="gamma"), "EUR")


def test_regulatory_inputs_have_no_binding_defaults() -> None:
    """MSAF-004: base currency, the RRAO exotic flag and ``is_option`` are required."""
    with pytest.raises(TypeError):
        FrtbSensitivities()  # type: ignore[call-arg]
    with pytest.raises(TypeError):
        FrtbSensitivities.from_dataframe(FrtbSensitivities("EUR").to_pandas())  # type: ignore[call-arg]
    sens = FrtbSensitivities("USD")
    with pytest.raises(TypeError):
        sens.add_rrao_position("X", 1_000_000.0)  # type: ignore[call-arg]
    with pytest.raises(ValueError, match="missing field `is_option`"):
        SaCcrTrade(
            trade_id="X",
            asset_class="interest_rate",
            notional=1.0,
            start_date="2025-01-15",
            end_date="2026-01-15",
            underlier="USD",
            hedging_set="HS",
            direction=1.0,
            supervisory_delta=1.0,
            mtm=0.0,
        )  # type: ignore[call-arg]

    tape = SaCcrTrade.from_json(json.dumps(linear_trade_payload())).to_pandas()
    with pytest.raises(ValueError, match="is_option"):
        SaCcrTrade.from_dataframe(tape.drop(columns=["is_option"]))


def test_girr_requires_explicit_risk_currency() -> None:
    """Reporting currency does not select the currency of a shocked curve."""
    sens = FrtbSensitivities("USD")
    with pytest.raises(TypeError):
        sens.add_girr_delta("5Y", 100.0)  # type: ignore[call-arg,arg-type]
    sens.add_girr_delta("EUR", "EUR-ESTR", "5Y", 100.0)
    assert json.loads(sens.to_json())["girr_delta"] == [["EUR", "EUR-ESTR", "5Y", 100.0]]


def test_structured_drc_input_uses_complete_rust_validation() -> None:
    """The host conversion rejects invalid terms before populating the builder."""
    sens = FrtbSensitivities("USD")
    position = {
        "issuer": "ACME",
        "jtd_amount": 1_000_000.0,
        "rating_bucket": 4,
        "sector": "corporate",
        "seniority": "senior_unsecured",
        "maturity_years": 2.0,
    }
    for change in [
        {"maturity_years": -1.0},
        {"rating_bucket": 0},
        {"seniority": "equity", "sector": "sovereign"},
        {"asset_type": "corporate"},
    ]:
        with pytest.raises(ValueError, match=r"invalid DRC|unknown field"):
            sens.add_drc_position(position | change)
    assert json.loads(sens.to_json())["drc_positions"] == []
    sens.add_drc_position(position)
    assert FrtbSbaEngine().calculate(sens).drc == 45_000.0


def test_frtb_sensitivities_from_json_validates_payload() -> None:
    base = json.loads(FrtbSensitivities("USD").to_json())
    bad_bucket = base | {"equity_delta": [["ACME", 99, 1000.0]]}
    with pytest.raises(ValueError, match="unknown bucket 99"):
        FrtbSensitivities.from_json(json.dumps(bad_bucket))
    bad_drc = base | {
        "drc_positions": [
            {
                "issuer": "ACME",
                "jtd_amount": 1_000_000.0,
                "rating_bucket": 0,
                "sector": "corporate",
                "seniority": "senior_unsecured",
                "maturity_years": 2.0,
            }
        ]
    }
    with pytest.raises(ValueError, match="DRC"):
        FrtbSensitivities.from_json(json.dumps(bad_drc))


def test_slice4_frtb_and_saccr_validation_determinism_and_overflow() -> None:
    """Slice 4: tenor grids, FX pair rules, atomic adders, duplicate JSON keys, and overflow."""
    # H8: commodity 0Y spot accepted (bucket 2 RW = 35%), unknown tenor rejected.
    spot = FrtbSensitivities("USD")
    spot.add_commodity_delta("WTI", 2, "0Y", "cushing", 10_000.0)
    assert FrtbSbaEngine(scenarios=["medium"], risk_classes=["commodity"]).calculate(spot).total == pytest.approx(
        350_000.0, abs=1e-8
    )
    with pytest.raises(ValueError, match="unknown tenor"):
        spot.add_commodity_delta("WTI", 2, "6M", "cushing", 10_000.0)

    # H8: CSR 5-pt delta grid and 5-pt vega grid enforced eagerly and atomically.
    sens = FrtbSensitivities("USD")
    with pytest.raises(ValueError, match="unknown tenor"):
        sens.add_csr_nonsec_delta("ACME", 3, "2Y", "bond", 100.0)
    with pytest.raises(ValueError, match="unknown tenor"):
        sens.add_equity_vega("AAPL", 1, "0.25Y", 100.0)
    with pytest.raises(ValueError, match="unknown bucket 99"):
        sens.add_equity_delta("AAPL", 99, 100.0)
    with pytest.raises(ValueError, match="instrument_id"):
        sens.add_rrao_position("   ", 100.0, True)
    assert json.loads(sens.to_json())["equity_delta"] == []

    # H8: FX self-pair and reciprocal-pair rejection across delta, vega, and curvature.
    with pytest.raises(ValueError, match="distinct currencies"):
        sens.add_fx_delta("USD", "USD", 100.0)
    with pytest.raises(ValueError, match="distinct currencies"):
        sens.add_fx_vega("USD", "USD", "1Y", 100.0)
    with pytest.raises(ValueError, match="distinct currencies"):
        sens.add_fx_curvature("USD", "USD", 10.0, -5.0)

    sens.add_fx_delta("EUR", "USD", 100.0)
    with pytest.raises(ValueError, match="reciprocal"):
        sens.add_fx_delta("USD", "EUR", 50.0)
    sens.add_fx_vega("EUR", "USD", "1Y", 100.0)
    with pytest.raises(ValueError, match="reciprocal"):
        sens.add_fx_vega("USD", "EUR", "5Y", 50.0)
    sens.add_fx_curvature("EUR", "USD", 10.0, -5.0)
    with pytest.raises(ValueError, match="reciprocal"):
        sens.add_fx_curvature("USD", "EUR", 5.0, -2.0)

    # H8: duplicate JSON wire keys rejected across non-GIRR maps too.
    base = json.loads(FrtbSensitivities("USD").to_json())
    dup_eq = base | {"equity_delta": [["AAPL", 1, 100.0], ["AAPL", 1, 200.0]]}
    with pytest.raises(ValueError, match="duplicate FRTB equity_delta"):
        FrtbSensitivities.from_json(json.dumps(dup_eq))
    dup_fx = base | {"fx_delta": [["EUR", "USD", 100.0], ["EUR", "USD", 50.0]]}
    with pytest.raises(ValueError, match="duplicate FRTB fx_delta"):
        FrtbSensitivities.from_json(json.dumps(dup_fx))

    # H1: FX 1e200 scales without overflow; 1e308 * RW=15 overflows to ValueError.
    huge_fx = FrtbSensitivities("USD")
    huge_fx.add_fx_delta("EUR", "USD", 1e200)
    huge_fx.add_fx_delta("GBP", "USD", -1e200)
    res_huge = FrtbSbaEngine(scenarios=["medium"], risk_classes=["fx"]).calculate(huge_fx)
    assert res_huge.total == pytest.approx(1.3416407864998738e201, rel=1e-13)

    ovf_fx = FrtbSensitivities("USD")
    ovf_fx.add_fx_delta("EUR", "USD", 1e308)
    with pytest.raises(ValueError, match="invalid charge"):
        FrtbSbaEngine().calculate(ovf_fx)

    # H1: SA-CCR rejects MtM overflow as ValueError.
    t1 = SaCcrTrade.from_json(json.dumps(linear_trade_payload() | {"mtm": 1e308}))
    t2 = SaCcrTrade.from_json(json.dumps(linear_trade_payload() | {"trade_id": "T2", "mtm": 1e308}))
    cfg = SaCcrNettingSetConfig.unmargined(NettingSetId.bilateral("BANK", "CSA"), 0.0, dt.date(2025, 1, 15))
    with pytest.raises(ValueError, match="replacement cost"):
        SaCcrEngine().calculate_ead([t1, t2], cfg)


def _f64_bits(value: float) -> int:
    return int(struct.unpack("!Q", struct.pack("!d", value))[0])


def test_slice4_half_ulp_permutation_bit_determinism() -> None:
    """H2: slice-backed FRTB DRC/RRAO and SA-CCR reductions are bit-identical across permutations."""
    half_ulp = 2.0**-53
    tail = 2.0**-106
    terms = [1.0, half_ulp, tail, tail, tail]
    rev_terms = list(reversed(terms))
    frtb_engine = FrtbSbaEngine()

    # FRTB DRC same-obligor seniority: exact sum rounds to 1 + 2^-52 (0x3ff0000000000001).
    def _drc_sens(values: list[float]) -> FrtbSensitivities:
        sens = FrtbSensitivities("USD")
        for jtd in values:
            sens.add_drc_position({
                "issuer": "CO",
                "jtd_amount": jtd,
                "rating_bucket": 9,
                "sector": "corporate",
                "seniority": "subordinated",
                "maturity_years": 1.0,
                "pnl_adjustment": 0.0,
            })
        return sens

    drc_fwd = frtb_engine.calculate(_drc_sens(terms))
    drc_rev = frtb_engine.calculate(_drc_sens(rev_terms))
    assert _f64_bits(drc_fwd.drc) == 0x3FF0000000000001
    assert _f64_bits(drc_fwd.drc) == _f64_bits(drc_rev.drc)

    # FRTB RRAO exotic positions (weight 0.01, notional = v * 100.0).
    def _rrao_sens(values: list[float]) -> FrtbSensitivities:
        sens = FrtbSensitivities("USD")
        for idx, val in enumerate(values):
            sens.add_rrao_position(f"EXOTIC_{idx}", val * 100.0, True)
        return sens

    rrao_fwd = frtb_engine.calculate(_rrao_sens(terms))
    rrao_rev = frtb_engine.calculate(_rrao_sens(rev_terms))
    assert _f64_bits(rrao_fwd.rrao) == 0x3FF0000000000001
    assert _f64_bits(rrao_fwd.rrao) == _f64_bits(rrao_rev.rrao)

    cfg = unmargined_config("2025-01-15")
    saccr = SaCcrEngine()

    # SA-CCR IR same-HS / same-bucket half-ULP add-on (recalibrated for exp_m1 SD).
    ir_notionals = [
        1.0252083246532944,
        2.2764197741349398e-16,
        *[2.5273336469566086e-32] * 8,
    ]
    ir_trades = [
        SaCcrTrade(
            trade_id=f"IR_{i}",
            asset_class="interest_rate",
            notional=notional,
            start_date="2025-01-15",
            end_date="2026-01-15",
            underlier="USD",
            hedging_set="USD",
            direction=1.0,
            supervisory_delta=1.0,
            mtm=0.0,
            is_option=False,
        )
        for i, notional in enumerate(ir_notionals)
    ]
    ir_fwd = saccr.calculate_ead(ir_trades, cfg)
    ir_rev = saccr.calculate_ead(list(reversed(ir_trades)), cfg)
    assert _f64_bits(ir_fwd.add_on_aggregate) == 0x3F747AE147AE147C
    assert _f64_bits(ir_fwd.add_on_aggregate) == _f64_bits(ir_rev.add_on_aggregate)
    assert _f64_bits(ir_fwd.ead) == _f64_bits(ir_rev.ead)

    # SA-CCR FX same-underlier half-ULP add-on (SF=0.04, notional = v * 25.0).
    fx_trades = [
        SaCcrTrade(
            trade_id=f"FX_{i}",
            asset_class="fx",
            notional=val * 25.0,
            start_date="2025-01-15",
            end_date="2026-01-15",
            underlier="EURUSD",
            hedging_set="EURUSD",
            direction=1.0,
            supervisory_delta=1.0,
            mtm=0.0,
            is_option=False,
        )
        for i, val in enumerate(terms)
    ]
    fx_fwd = saccr.calculate_ead(fx_trades, cfg)
    fx_rev = saccr.calculate_ead(list(reversed(fx_trades)), cfg)
    assert _f64_bits(fx_fwd.add_on_aggregate) == 0x3FF0000000000001
    assert _f64_bits(fx_fwd.add_on_aggregate) == _f64_bits(fx_rev.add_on_aggregate)

    # SA-CCR RC V - C half-ULP MtM sum.
    rc_trades = [
        SaCcrTrade(
            trade_id=f"RC_{i}",
            asset_class="fx",
            notional=1.0,
            start_date="2025-01-15",
            end_date="2026-01-15",
            underlier=f"PAIR{i}",
            hedging_set=f"PAIR{i}",
            direction=1.0,
            supervisory_delta=1.0,
            mtm=val,
            is_option=False,
        )
        for i, val in enumerate(terms)
    ]
    rc_fwd = saccr.calculate_ead(rc_trades, cfg)
    rc_rev = saccr.calculate_ead(list(reversed(rc_trades)), cfg)
    assert _f64_bits(rc_fwd.rc) == 0x3FF0000000000001
    assert _f64_bits(rc_fwd.rc) == _f64_bits(rc_rev.rc)

    # SA-CCR PFE negative V - C half-ULP MtM sum.
    pfe_trades = [
        SaCcrTrade(
            trade_id=f"PFE_{i}",
            asset_class="fx",
            notional=1.0,
            start_date="2025-01-15",
            end_date="2026-01-15",
            underlier=f"PAIR{i}",
            hedging_set=f"PAIR{i}",
            direction=1.0,
            supervisory_delta=1.0,
            mtm=-val,
            is_option=False,
        )
        for i, val in enumerate(terms)
    ]
    pfe_fwd = saccr.calculate_ead(pfe_trades, cfg)
    pfe_rev = saccr.calculate_ead(list(reversed(pfe_trades)), cfg)
    assert _f64_bits(pfe_fwd.multiplier) == _f64_bits(pfe_rev.multiplier)
    assert _f64_bits(pfe_fwd.pfe) == _f64_bits(pfe_rev.pfe)
    assert _f64_bits(pfe_fwd.ead) == _f64_bits(pfe_rev.ead)
    assert pfe_fwd.multiplier == pytest.approx(0.1183665067446368, abs=1e-14)
    assert pfe_fwd.pfe == pytest.approx(0.023673301348927363, abs=1e-14)


def test_slice5_regulatory_unknown_fields_and_partial_frtb_json() -> None:
    """Slice 5 (H10, F15): strict unknown-field rejection and partial FRTB sensitivity payloads."""
    # F15: minimal and partial FrtbSensitivities JSON succeed.
    empty = FrtbSensitivities.from_json('{"base_currency": "USD"}')
    assert empty.base_currency == "USD"
    assert FrtbSbaEngine().calculate(empty).total == 0.0

    partial = FrtbSensitivities.from_json(
        json.dumps({
            "base_currency": "USD",
            "equity_delta": [["AAPL", 1, 1_000.0]],
        })
    )
    assert partial.base_currency == "USD"
    partial_res = FrtbSbaEngine(scenarios=["medium"], risk_classes=["equity"]).calculate(partial)
    assert partial_res.total == pytest.approx(55_000.0, abs=1e-8)

    # F15/H10: missing base_currency, unknown fields, duplicate keys, bad tenors still fail.
    for bad_payload, pattern in [
        ("{}", "missing field `base_currency`"),
        (json.dumps({"base_currency": "USD", "unknown_field": []}), "unknown field"),
        (
            json.dumps({"base_currency": "USD", "equity_delta": [["AAPL", 1, 100.0], ["AAPL", 1, 200.0]]}),
            "duplicate FRTB equity_delta",
        ),
        (
            json.dumps({"base_currency": "USD", "girr_delta": [["USD", "USD-OIS", "7Y", 100.0]]}),
            "unknown tenor",
        ),
        (
            json.dumps({
                "base_currency": "USD",
                "rrao_exotic_notionals": [
                    {"instrument_id": "EXOTIC-1", "notional": 1000.0, "is_exotic": True, "extra": 1}
                ],
            }),
            "unknown field",
        ),
    ]:
        with pytest.raises(ValueError, match=pattern):
            FrtbSensitivities.from_json(bad_payload)

    # H10: FrtbSbaResult, EadResult, and ClearingStatus reject unknown fields.
    frtb_wire = json.loads(partial_res.to_json())
    frtb_wire["unknown_field"] = 1
    with pytest.raises(ValueError, match="unknown field"):
        FrtbSbaResult.from_json(json.dumps(frtb_wire))

    ead_res = SaCcrEngine().calculate_ead([], unmargined_config())
    ead_wire = json.loads(ead_res.to_json())
    ead_wire["unknown_field"] = 1
    with pytest.raises(ValueError, match="unknown field"):
        EadResult.from_json(json.dumps(ead_wire))

    with pytest.raises(ValueError, match="unknown field"):
        ClearingStatus.from_json('{"cleared": {"ccp": "LCH", "extra": 1}}')
    assert ClearingStatus.from_json('{"cleared": {"ccp": "LCH"}}') == ClearingStatus.cleared("LCH")


def test_slice7_frtb_fx_curvature_and_vega_and_saccr_reconciliations() -> None:
    """Slice 7 (B1, B2, B3, B4/F12): FRTB FX bucketing/2-level vega and SA-CCR SD floor/cap diagnostics."""
    # B1: FRTB FX curvature per-pair bucketing across Low / Medium / High scenarios.
    fx_curv = FrtbSensitivities("USD")
    fx_curv.add_fx_curvature("EUR", "USD", 100.0, 0.0)
    fx_curv.add_fx_curvature("USD", "JPY", 0.0, 100.0)
    for scenario, expected in [
        ("low", 159.37377450509229),
        ("medium", 164.92422502470643),
        ("high", 170.29386365926402),
    ]:
        res = FrtbSbaEngine(scenarios=[scenario], risk_classes=["fx"]).calculate(fx_curv)
        assert res.total == pytest.approx(expected, abs=1e-10)

    # B1: Loss + 2 gain buckets (psi blocks gain x gain inflation).
    fx_curv_psi = FrtbSensitivities("USD")
    fx_curv_psi.add_fx_curvature("EUR", "USD", 100.0, 0.0)
    fx_curv_psi.add_fx_curvature("USD", "JPY", -50.0, -80.0)
    fx_curv_psi.add_fx_curvature("GBP", "USD", -40.0, -60.0)
    assert FrtbSbaEngine(scenarios=["medium"], risk_classes=["fx"]).calculate(fx_curv_psi).total == pytest.approx(
        59.32958789676530, abs=1e-10
    )

    # B2: FRTB FX vega 2-level per-pair aggregation (distinct pairs mixed expiries + MAR21.6 retry).
    fx_vega = FrtbSensitivities("USD")
    fx_vega.add_fx_vega("EUR", "USD", "1Y", 100.0)
    fx_vega.add_fx_vega("USD", "JPY", "5Y", -100.0)
    for scenario, expected in [
        ("low", 104.88088481701516),
        ("medium", 89.44271909999159),
        ("high", 70.71067811865476),
    ]:
        res = FrtbSbaEngine(scenarios=[scenario], risk_classes=["fx"]).calculate(fx_vega)
        assert res.total == pytest.approx(expected, abs=1e-10)

    fx_vega_retry = FrtbSensitivities("USD")
    for tenor, w in [("0.5Y", 50.0), ("1Y", -30.0), ("3Y", -50.0), ("5Y", -25.0), ("10Y", 75.0)]:
        fx_vega_retry.add_fx_vega("EUR", "USD", tenor, w)
        fx_vega_retry.add_fx_vega("USD", "JPY", tenor, -w)
    assert FrtbSbaEngine(scenarios=["medium"], risk_classes=["fx"]).calculate(fx_vega_retry).total == pytest.approx(
        6.56260755583601, abs=1e-10
    )

    # B3: SA-CCR rejects start_date > end_date across constructors and applies 10-bd SD floor (0.04).
    reversed_payload = linear_trade_payload() | {"start_date": "2030-01-16", "end_date": "2030-01-15"}
    with pytest.raises(ValueError, match="start_date"):
        SaCcrTrade(**reversed_payload)
    with pytest.raises(ValueError, match="start_date"):
        SaCcrTrade.from_json(json.dumps(reversed_payload))

    one_day_ir = SaCcrTrade(
        trade_id="IR-1D",
        asset_class="interest_rate",
        notional=10_000_000.0,
        start_date="2025-01-15",
        end_date="2025-01-16",
        underlier="USD-SOFR",
        hedging_set="USD",
        direction=1.0,
        supervisory_delta=1.0,
        mtm=0.0,
        is_option=False,
    )
    unm_1d = SaCcrEngine().calculate_ead([one_day_ir], unmargined_config("2025-01-15"))
    assert unm_1d.add_on_aggregate == pytest.approx(400.0, abs=1e-10)
    assert unm_1d.ead == pytest.approx(560.0, abs=1e-10)
    assert unm_1d.is_capped is False
    assert unm_1d.unmargined_cap is None

    # B4 / F12: Unmargined cap excludes collected VM, retains NICA & posted VM, exposes diagnostics.
    ns = NettingSetId.bilateral("BANK_A", "CSA-B4")
    as_of = "2025-01-15"

    def _fx_trade(mtm: float) -> SaCcrTrade:
        return SaCcrTrade(
            trade_id="FX1",
            asset_class="fx",
            notional=25_000_000.0,
            start_date=as_of,
            end_date="2026-01-15",
            underlier="EURUSD",
            hedging_set="EURUSD",
            direction=1.0,
            supervisory_delta=1.0,
            mtm=mtm,
            is_option=False,
        )

    # Case A (REVIEW_REPORT §2 B4): collected VM excluded -> unmargined_cap = 15.4M, not capped, ead = 8.82M.
    cfg_a = SaCcrNettingSetConfig.margined(ns, 10_000_000.0, 5_000_000.0, 1_000_000.0, 0.0, 10, as_of)
    res_a = SaCcrEngine().calculate_ead([_fx_trade(10_000_000.0)], cfg_a)
    assert res_a.rc == pytest.approx(6_000_000.0, abs=1e-6)
    assert res_a.pfe == pytest.approx(300_000.0, abs=1e-6)
    assert res_a.pre_cap_ead == pytest.approx(8_820_000.0, abs=1e-6)
    assert res_a.unmargined_cap == pytest.approx(15_400_000.0, abs=1e-6)
    assert res_a.ead == pytest.approx(8_820_000.0, abs=1e-6)
    assert res_a.is_capped is False

    # Case B: High TH -> cap binds at 15.4M while rc/pfe/pre_cap_ead retain pre-cap margined values.
    cfg_b = SaCcrNettingSetConfig.margined(ns, 10_000_000.0, 15_000_000.0, 1_000_000.0, 0.0, 10, as_of)
    res_b = SaCcrEngine().calculate_ead([_fx_trade(10_000_000.0)], cfg_b)
    assert res_b.pre_cap_ead == pytest.approx(22_820_000.0, abs=1e-6)
    assert res_b.unmargined_cap == pytest.approx(15_400_000.0, abs=1e-6)
    assert res_b.ead == pytest.approx(15_400_000.0, abs=1e-6)
    assert res_b.is_capped is True
    assert EadResult.from_json(res_b.to_json()).is_capped is True
    b_frame = res_b.to_pandas()
    assert b_frame["unmargined_cap"].iloc[0] == pytest.approx(15_400_000.0, abs=1e-6)
    assert bool(b_frame["is_capped"].iloc[0]) is True

    # Case C (positive NICA retained) & Case D (posted VM < 0 retained).
    cfg_c = SaCcrNettingSetConfig.margined(ns, 6_000_000.0, 15_000_000.0, 1_000_000.0, 4_000_000.0, 10, as_of)
    res_c = SaCcrEngine().calculate_ead([_fx_trade(10_000_000.0)], cfg_c)
    assert res_c.unmargined_cap == pytest.approx(9_800_000.0, abs=1e-6)
    assert res_c.ead == pytest.approx(9_800_000.0, abs=1e-6)
    assert res_c.is_capped is True

    cfg_d = SaCcrNettingSetConfig.margined(ns, -4_000_000.0, 15_000_000.0, 0.0, 0.0, 10, as_of)
    res_d = SaCcrEngine().calculate_ead([_fx_trade(-2_000_000.0)], cfg_d)
    assert res_d.unmargined_cap == pytest.approx(4_200_000.0, abs=1e-6)
    assert res_d.ead == pytest.approx(4_200_000.0, abs=1e-6)
    assert res_d.is_capped is True
