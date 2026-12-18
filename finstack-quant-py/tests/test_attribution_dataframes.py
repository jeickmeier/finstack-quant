"""Tests for `PnlAttribution` long/typed DataFrame accessors.

Covers ``to_long_dataframe()``, ``to_carry_detail_dataframe()`` and
``to_credit_factor_dataframe()``.

Each accessor runs on a report loaded by the production wire reader.
The amounts below are authored reporting examples in USD. No report
is generated or modified by a test-side attribution calculation.
"""

from __future__ import annotations

import json
from pathlib import Path

import pandas as pd
import pytest

from finstack_quant.attribution import PnlAttribution

BASELINE_PATH = Path(__file__).parent / "fixtures" / "attribution_baseline.json"


def _usd(amount: str) -> dict[str, str]:
    return {"amount": amount, "currency": "USD"}


def _table_input(
    total: str,
    *,
    instrument_id: str = "FIXTURE-BOND",
    method: object = "parallel",
    carry: str = "0",
    credit: str = "0",
    rates: str = "0",
    vol: str = "0",
    cross: str = "0",
    **details: object,
) -> PnlAttribution:
    """Load a reporting example with explicit amounts and optional detail rows."""
    return PnlAttribution.from_json(
        json.dumps({
            "total_pnl": _usd(total),
            "mark_to_market_pnl": _usd(total),
            "carry": _usd(carry),
            "credit_curves_pnl": _usd(credit),
            "rates_curves_pnl": _usd(rates),
            "vol_pnl": _usd(vol),
            "cross_factor_pnl": _usd(cross),
            "inflation_curves_pnl": _usd("0"),
            "correlations_pnl": _usd("0"),
            "fx_pnl": _usd("0"),
            "fx_translation_pnl": _usd("0"),
            "model_params_pnl": _usd("0"),
            "market_scalars_pnl": _usd("0"),
            "residual": _usd("0"),
            "result_invalid": False,
            "meta": {
                "instrument_id": instrument_id,
                "method": method,
                "t0": "2025-01-15",
                "t1": "2025-01-16",
                "num_repricings": 0,
                "tolerance_abs": 1.0,
                "tolerance_pct": 0.01,
                "residual_pct": 0.0,
                "rounding": {
                    "mode": "bankers",
                    "ingest_scale_by_currency": {},
                    "output_scale_by_currency": {},
                    "tolerances": {"generic_epsilon": 1e-10},
                    "version": 1,
                },
                "notes": [],
            },
            **details,
        })
    )


def test_to_long_dataframe_is_empty_when_no_details() -> None:
    """No detail blocks populated → zero rows; schema columns must exist."""
    attr = PnlAttribution.from_json(BASELINE_PATH.read_text())
    table = attr.to_long_table()
    df = table.to_pandas()
    assert isinstance(df, pd.DataFrame)
    assert len(df) == 0
    assert table.to_polars().height == 0


def test_to_long_dataframe_carries_cross_factor_by_pair() -> None:
    """The wire labels use the multiplication sign between factor names."""
    cross_detail = {
        "total": {"amount": "10", "currency": "USD"},
        "by_pair": {
            "Rates×Credit": {"amount": "7", "currency": "USD"},
            "Spot×Vol": {"amount": "3", "currency": "USD"},
        },
    }
    attr = _table_input(
        "10",
        cross="10",
        cross_factor_detail=cross_detail,
    )
    df = attr.to_long_table().to_pandas()

    cross_rows = df[df["factor"] == "cross_factor"]
    assert len(cross_rows) == 2
    assert cross_rows.set_index("key_a")["amount"].to_dict() == {"Rates×Credit": 7.0, "Spot×Vol": 3.0}


def test_to_carry_detail_dataframe_breakdown() -> None:
    """Carry detail with coupon_income + pull_to_par + roll_down + funding_cost.

    The typed accessor must return only ``carry.*`` rows.
    ``carry.theta`` is no longer emitted; the component lines partition ``total``.
    """
    carry_detail = {
        "total": {"amount": "15", "currency": "USD"},
        "coupon_income": {
            "total": {"amount": "12", "currency": "USD"},
        },
        "pull_to_par": {"amount": "2", "currency": "USD"},
        "roll_down": {
            "total": {"amount": "1", "currency": "USD"},
        },
        "funding_cost": {"amount": "0", "currency": "USD"},
    }
    attr = _table_input(
        "15",
        carry="15",
        carry_detail=carry_detail,
    )
    df = attr.to_carry_detail_table().to_pandas()

    # Every row in the carry-detail DF must have factor == "carry".
    assert (df["factor"] == "carry").all()

    kinds = set(df["kind"])
    assert "carry.total" in kinds
    assert "carry.theta" not in kinds
    assert "carry.coupon_income" in kinds
    assert "carry.pull_to_par" in kinds
    assert "carry.roll_down" in kinds
    assert "carry.funding_cost" in kinds

    coupon_row = df[df["kind"] == "carry.coupon_income"].iloc[0]
    assert coupon_row["amount"] == 12.0

    assert df.set_index("kind")["amount"].to_dict() == {
        "carry.total": 15.0,
        "carry.coupon_income": 12.0,
        "carry.pull_to_par": 2.0,
        "carry.roll_down": 1.0,
        "carry.funding_cost": 0.0,
    }


def test_to_credit_factor_dataframe_includes_generic_levels_adder_curve_shape() -> None:
    """Credit-factor detail with generic + 2 levels + adder + curve_shape.

    The typed accessor must surface all four kinds + the per-level rows.
    """
    credit_factor_detail = {
        "model_id": "test-model/abcdef0123456789",
        "generic_pnl": {"amount": "40", "currency": "USD"},
        "levels": [
            {
                "level_name": "rating",
                "total": {"amount": "30", "currency": "USD"},
                "by_bucket": {},
            },
            {
                "level_name": "region",
                "total": {"amount": "15", "currency": "USD"},
                "by_bucket": {},
            },
        ],
        "adder_pnl_total": {"amount": "10", "currency": "USD"},
        "curve_shape_pnl": {"amount": "5", "currency": "USD"},
        "adder_magnitude": {"amount": "10", "currency": "USD"},
    }
    attr = _table_input(
        "100",
        credit="100",
        credit_factor_detail=credit_factor_detail,
    )
    df = attr.to_credit_factor_table().to_pandas()

    assert (df["factor"] == "credit_factor").all()

    kinds = set(df["kind"])
    assert {
        "credit_factor.generic",
        "credit_factor.level",
        "credit_factor.adder",
        "credit_factor.curve_shape",
    } <= kinds

    levels = df[df["kind"] == "credit_factor.level"]
    assert len(levels) == 2
    level_names = set(levels["key_a"])
    assert level_names == {"rating", "region"}

    assert levels.set_index("key_a")["amount"].to_dict() == {"rating": 30.0, "region": 15.0}
    assert df[df["kind"] != "credit_factor.level"].set_index("kind")["amount"].to_dict() == {
        "credit_factor.generic": 40.0,
        "credit_factor.adder": 10.0,
        "credit_factor.curve_shape": 5.0,
    }


def test_to_credit_factor_dataframe_is_empty_when_no_credit_model() -> None:
    """The baseline carries no credit_factor_detail → empty DataFrame."""
    attr = PnlAttribution.from_json(BASELINE_PATH.read_text())
    df = attr.to_credit_factor_table().to_pandas()
    assert len(df) == 0


def test_to_long_dataframe_folds_in_carry_and_credit_factor_rows() -> None:
    """``to_long_table()`` is a union of every detail breakdown.

    Must include the carry and credit-factor rows alongside the by-curve
    breakdowns. ``carry.theta`` is no longer emitted; roll_down absorbs any
    residual so the component rows still partition total.
    """
    carry_detail = {
        "total": {"amount": "10", "currency": "USD"},
        "roll_down": {
            "total": {"amount": "10", "currency": "USD"},
        },
    }
    credit_factor_detail = {
        "model_id": "test-model/aaaaaaaaaaaaaaaa",
        "generic_pnl": {"amount": "50", "currency": "USD"},
        "levels": [],
        "adder_pnl_total": {"amount": "0", "currency": "USD"},
        "curve_shape_pnl": {"amount": "0", "currency": "USD"},
    }
    attr = _table_input(
        "60",
        carry="10",
        carry_detail=carry_detail,
        credit="50",
        credit_factor_detail=credit_factor_detail,
    )
    df = attr.to_long_table().to_pandas()

    factors = set(df["factor"])
    assert "carry" in factors
    assert "credit_factor" in factors

    # theta must not appear; roll_down should partition total.
    carry_kinds = set(df[df["factor"] == "carry"]["kind"])
    assert "carry.theta" not in carry_kinds
    assert df[df["factor"] == "carry"].set_index("kind")["amount"].to_dict() == {
        "carry.total": 10.0,
        "carry.roll_down": 10.0,
    }


def test_payload_without_audit_fields_reads_as_absent() -> None:
    """A result written before the endpoint/step fields existed still loads."""
    attr = PnlAttribution.from_json(BASELINE_PATH.read_text())
    assert attr.pv_t0 is None
    assert attr.pv_t1 is None
    assert attr.waterfall_steps == []
    assert attr.sensitivity_steps == []

    wide = attr.to_pandas()
    assert {"pv_t0", "pv_t1"} <= set(wide.columns)
    assert wide["pv_t0"].isna().all()
    assert {"pv_t0", "pv_t1"} <= set(attr.to_polars().columns)
    assert {"pv_t0", "pv_t1"} <= set(attr.to_arrow().column_names())

    steps = attr.to_waterfall_steps_table().to_pandas()
    assert list(steps.columns) == ["step_index", "factor", "pv_before", "pv_after", "step_pnl", "currency"]
    assert len(steps) == 0
    assert attr.to_sensitivity_steps_table().num_rows == 0


def test_step_dataframes_flatten_waterfall_and_sensitivity_rows() -> None:
    """Endpoint and step fields surface as floats, with bucket rows carrying no P&L."""
    attr = _table_input(
        "1000",
        method={"waterfall": ["rates_curves"]},
        rates="1000",
        pv_t0=_usd("99000"),
        pv_t1=_usd("100000"),
        waterfall_steps=[
            {
                "step_index": 0,
                "factor": "rates_curves",
                "pv_before": _usd("99000"),
                "pv_after": _usd("100000"),
                "step_pnl": _usd("1000"),
            }
        ],
    )
    sensitivity_report = _table_input(
        "1302.5",
        method="metrics_based",
        rates="1002.5",
        vol="300",
        sensitivity_steps=[
            {
                "factor": "Rates:USD-OIS",
                "move_unit": "basis_point",
                "buckets": [
                    {"tenor_years": 2.0, "sensitivity": _usd("-20"), "market_move": -10.0},
                    {"tenor_years": 5.0, "sensitivity": _usd("-40"), "market_move": -20.0},
                ],
                "explained_pnl": _usd("1000"),
                "gamma_pnl": _usd("2.5"),
            },
            {
                "factor": "Vol:SPX",
                "move_unit": "vol_point",
                "sensitivity": _usd("150"),
                "market_move": 2.0,
                "explained_pnl": _usd("300"),
            },
        ],
    )
    assert attr.pv_t0 == 99000.0
    assert attr.pv_t1 == 100000.0
    assert attr.mark_to_market_pnl == 1000.0

    steps = attr.to_waterfall_steps_table().to_pandas()
    assert steps.iloc[0].to_dict() == {
        "step_index": 0,
        "factor": "rates_curves",
        "pv_before": 99000.0,
        "pv_after": 100000.0,
        "step_pnl": 1000.0,
        "currency": "USD",
    }

    frame = sensitivity_report.to_sensitivity_steps_table().to_pandas()
    assert len(frame) == 4  # two factor rows plus two rate buckets
    buckets = frame[frame["tenor_years"].notna()]
    assert buckets["factor"].tolist() == ["Rates:USD-OIS", "Rates:USD-OIS"]
    assert buckets["tenor_years"].tolist() == [2.0, 5.0]
    assert buckets["sensitivity"].tolist() == [-20.0, -40.0]
    assert buckets["market_move"].tolist() == [-10.0, -20.0]
    assert buckets["explained_pnl"].isna().all()
    factors = frame[frame["tenor_years"].isna()].set_index("factor")
    assert factors["explained_pnl"].to_dict() == {"Rates:USD-OIS": 1000.0, "Vol:SPX": 300.0}
    assert factors.loc["Rates:USD-OIS", "gamma_pnl"] == 2.5
    vol = factors.loc["Vol:SPX"]
    assert vol["sensitivity"] == 150.0
    assert vol["market_move"] == 2.0
    assert vol["move_unit"] == "vol_point"

    # Step amounts are covered by the single-currency guard.
    mixed = _table_input(
        "1",
        method={"waterfall": ["rates_curves"]},
        rates="1",
        waterfall_steps=[
            {
                "step_index": 0,
                "factor": "rates_curves",
                "pv_before": {"amount": "1", "currency": "EUR"},
                "pv_after": _usd("2"),
                "step_pnl": _usd("1"),
            }
        ],
    )
    with pytest.raises(ValueError, match="Currency mismatch"):
        mixed.validate_currencies()


def test_compare_matches_wide_rows_and_preserves_the_empty_schema() -> None:
    first = _table_input("10", instrument_id="BOND-1", rates="10")
    second = _table_input("-20", instrument_id="BOND-2", credit="-20")
    combined_tbl = PnlAttribution.compare([second, first])
    combined = combined_tbl.to_pandas()
    assert combined["instrument_id"].tolist() == ["BOND-2", "BOND-1"]
    assert combined["total_pnl"].tolist() == [-20.0, 10.0]
    expected = pd.concat([second.to_pandas(), first.to_pandas()], ignore_index=True)
    pd.testing.assert_frame_equal(combined, expected)
    assert combined_tbl.to_polars().height == 2
    empty = PnlAttribution.compare([])
    assert empty.num_rows == 0
    assert empty.column_names() == list(expected.columns)
