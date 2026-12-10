"""Behavioral tests for the attribution execution entry points.

The execute path (JSON in → spec → execute → JSON out) previously had no
behavioral coverage, which is how the bare-string method regression shipped
despite a notebook exercising it.
"""

from __future__ import annotations

from datetime import date, datetime
import json
import pickle

import pandas as pd
import pytest

from finstack_quant.attribution import (
    AttributionEnvelope,
    AttributionInputs,
    PnlAttribution,
    ReturnContributionResult,
    attribute_pnl,
    attribute_pnl_many,
    attribute_return_contribution,
    default_waterfall_order,
    pnl_bridge,
)
from finstack_quant.core.market_data import DiscountCurve, MarketContext

AS_OF_T0 = "2025-01-15"
AS_OF_T1 = "2025-01-16"


def _bond_json() -> dict:
    return {
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "bond",
            "spec": {
                "id": "ENTRY-TEST-BOND",
                "notional": {"amount": "1000000", "currency": "USD"},
                "issue_date": "2024-01-15",
                "maturity": "2029-01-15",
                "cashflow_spec": {
                    "fixed": {
                        "coupon_type": "cash",
                        "rate": "0.05",
                        "frequency": {"count": 6, "unit": "months"},
                        "day_count": "30_360",
                        "business_day_convention": "following",
                        "calendar_id": "weekends_only",
                        "stub": "none",
                        "end_of_month": False,
                        "payment_lag_days": 0,
                    }
                },
                "quote_compounding": {"periodic": 2},
                "discount_curve_id": "USD-OIS",
                "call_put": None,
                "attributes": {"tags": [], "meta": {}},
            },
        },
    }


def _market_json(as_of: str, shift: float = 0.0) -> str:
    base = date.fromisoformat(as_of)
    mc = MarketContext()
    knots = [
        (0.0, 1.0),
        (0.5, 0.980 - shift),
        (1.0, 0.960 - shift),
        (2.0, 0.920 - shift),
        (3.0, 0.880 - shift),
        (5.0, 0.800 - shift),
        (10.0, 0.650 - shift),
    ]
    mc.insert(
        DiscountCurve("USD-OIS", base, knots, day_count="act_365f", interp="monotone_convex", extrapolation="extend")
    )
    return mc.to_json()


def _market(as_of: str, shift: float = 0.0) -> MarketContext:
    return MarketContext.from_json(_market_json(as_of, shift))


def test_attribute_pnl_accepts_bare_method_strings() -> None:
    """The documented canonical ``method="parallel"`` form must work.

    ``py_to_json_value`` previously required the Python str to already be
    valid JSON, so the bare unit-variant names raised
    ``ValueError: invalid method JSON``.
    """
    attr = attribute_pnl(
        _bond_json(),
        AttributionInputs(
            market_t0=_market(AS_OF_T0),
            market_t1=_market(AS_OF_T1, shift=0.002),
            as_of_t0=AS_OF_T0,
            as_of_t1=AS_OF_T1,
            method="parallel",
        ),
    )
    assert isinstance(attr, PnlAttribution)
    assert attr.method == "parallel"
    assert attr.total_pnl != 0.0
    # Rates moved between T0 and T1; the parallel method must attribute it.
    assert attr.rates_curves_pnl != 0.0


def test_attribution_inputs_use_local_calendar_dates_without_mutation() -> None:
    opening = pd.Timestamp("2025-01-15T23:30:00", tz="America/Toronto")
    closing = datetime(2025, 1, 16, 17, 30)
    inputs = {
        "market_t0": _market(AS_OF_T0),
        "market_t1": _market(AS_OF_T1, shift=0.002),
        "as_of_t0": opening,
        "as_of_t1": closing,
        "method": "parallel",
    }
    instrument = _bond_json()
    expected = attribute_pnl(instrument, AttributionInputs(**{**inputs, "as_of_t0": AS_OF_T0, "as_of_t1": AS_OF_T1}))
    authored = AttributionInputs(**inputs)
    actual = attribute_pnl(instrument, authored)
    assert (str(actual.t0), str(actual.t1)) == (AS_OF_T0, AS_OF_T1)
    assert actual.total_pnl == expected.total_pnl
    assert len(attribute_pnl_many(authored, [instrument])) == 1
    assert inputs["as_of_t0"] is opening
    assert inputs["as_of_t1"] is closing


def test_attribution_rejects_legacy_pascal_case_method() -> None:
    with pytest.raises(ValueError, match="unknown variant"):
        attribute_pnl(
            _bond_json(),
            AttributionInputs(
                market_t0=_market(AS_OF_T0),
                market_t1=_market(AS_OF_T1),
                as_of_t0=AS_OF_T0,
                as_of_t1=AS_OF_T1,
                method="Parallel",
            ),
        )


def test_default_waterfall_order_uses_canonical_factor_names() -> None:
    assert default_waterfall_order() == [
        "carry",
        "rates_curves",
        "credit_curves",
        "inflation_curves",
        "correlations",
        "fx",
        "volatility",
        "model_parameters",
        "market_scalars",
    ]


def test_attribute_pnl_accepts_dict_method_forms() -> None:
    attr = attribute_pnl(
        _bond_json(),
        AttributionInputs(
            market_t0=_market(AS_OF_T0),
            market_t1=_market(AS_OF_T1, shift=0.002),
            as_of_t0=AS_OF_T0,
            as_of_t1=AS_OF_T1,
            method={"waterfall": ["carry", "rates_curves"]},
        ),
    )
    assert attr.rates_curves_pnl != 0.0


def test_attribute_pnl_missing_market_data_raises_key_error() -> None:
    """Regression (M12): operational failures must not surface as ValueError.

    A spec whose markets lack the instrument's discount curve is a routine
    production failure (bad/incomplete market snapshot) and must raise
    ``KeyError`` per the binding error taxonomy, so pipelines catching
    ``ValueError`` for malformed user input do not silently swallow it.
    """
    empty_market = MarketContext()
    with pytest.raises(KeyError):
        attribute_pnl(
            _bond_json(),
            AttributionInputs(
                market_t0=empty_market,
                market_t1=empty_market,
                as_of_t0=AS_OF_T0,
                as_of_t1=AS_OF_T1,
                method="parallel",
            ),
        )


def test_attribution_envelope_from_json_rejects_wrong_schema() -> None:
    """Regression: envelope deserialization applies the schema-version gate.

    The same gate execution applies — deserialization must not green-light
    payloads that execute would reject.
    """
    envelope = {
        "schema": "finstack_quant.attribution/99",
        "spec": {
            "instrument": _bond_json(),
            "market_t0": json.loads(_market_json(AS_OF_T0)),
            "market_t1": json.loads(_market_json(AS_OF_T1)),
            "as_of_t0": AS_OF_T0,
            "as_of_t1": AS_OF_T1,
            "method": "parallel",
        },
    }
    with pytest.raises(ValueError, match=r"finstack_quant\.attribution/99"):
        AttributionEnvelope.from_json(json.dumps(envelope))


def test_empty_detail_dataframes_keep_schema_columns() -> None:
    """Regression: zero-row detail frames keep the column schema.

    Cross-instrument pipelines filter/aggregate the documented columns, so
    instruments without detail blocks must not produce column-less frames.
    """
    attr = attribute_pnl(
        _bond_json(),
        AttributionInputs(
            market_t0=_market(AS_OF_T0),
            market_t1=_market(AS_OF_T1),
            as_of_t0=AS_OF_T0,
            as_of_t1=AS_OF_T1,
            method="parallel",
        ),
    )
    expected_columns = ["kind", "factor", "sub", "key_a", "key_b", "level", "amount", "currency"]
    for table in (
        attr.to_credit_factor_table(),
        attr.to_carry_detail_table(),
        attr.to_long_table(),
    ):
        assert table.column_names() == expected_columns or table.num_rows > 0, (
            f"empty detail frame must carry schema columns, got {table.column_names()}"
        )


def test_attribute_pnl_typed_inputs_many_and_bridge() -> None:
    """Typed MarketContext / date inputs, the batch table and the scalar bridge."""
    market_t0 = MarketContext.from_json(_market_json(AS_OF_T0))
    market_t1 = MarketContext.from_json(_market_json(AS_OF_T1, shift=0.002))
    attr = attribute_pnl(
        _bond_json(),
        AttributionInputs(
            market_t0=market_t0,
            market_t1=market_t1,
            as_of_t0=date.fromisoformat(AS_OF_T0),
            as_of_t1=date.fromisoformat(AS_OF_T1),
            method="parallel",
        ),
    )
    assert attr.t0 == date.fromisoformat(AS_OF_T0)
    assert attr.required_metrics() == []
    assert "sub" in attr.to_long_table().column_names()

    batch = attribute_pnl_many(
        AttributionInputs(
            market_t0=market_t0,
            market_t1=market_t1,
            as_of_t0=AS_OF_T0,
            as_of_t1=AS_OF_T1,
            method="parallel",
        ),
        [_bond_json(), _bond_json()],
    )
    assert len(batch) == 2
    assert batch[0].total_pnl == pytest.approx(attr.total_pnl)
    # Full results keep notes and tolerances; the wide table is `compare`.
    assert batch[0].notes == attr.notes
    table_arrow = PnlAttribution.compare(batch)
    assert table_arrow.num_rows == 2
    assert table_arrow.to_pandas()["total_pnl"].iloc[0] == pytest.approx(attr.total_pnl)

    bridge = pnl_bridge(_bond_json(), market_t0, market_t1, AS_OF_T0, AS_OF_T1, "USD")
    assert str(bridge.currency) == "USD"
    assert attr.mark_to_market_pnl == pytest.approx(bridge.amount, rel=1e-9)


def test_attribute_return_contribution_dict_entrypoint() -> None:
    from finstack_quant.core.table import LabeledSeries

    spec = {
        "weighting": "gross",
        "positions": [
            {
                "id": "AAPL.XNAS",
                "market_value": 9000.0,
                "return": 0.012,
                "groups": {"sector": "tech", "strategy": "value:1"},
                "benchmark_weight": 0.85,
                "benchmark_return": 0.010,
            },
            {
                "id": "XOM.XNYS",
                "market_value": 1000.0,
                "return": -0.004,
                "groups": {"sector": "energy"},
                "benchmark_weight": 0.15,
                "benchmark_return": -0.002,
            },
        ],
        "factors": [{"factor": "value", "exposure": 0.10, "factor_return": 0.02}],
    }

    result = attribute_return_contribution(json.loads(json.dumps(spec)))
    # A JSON string spec is accepted like WASM's JsonInput.
    assert attribute_return_contribution(json.dumps(spec)).to_json() == result.to_json()
    assert attribute_return_contribution(spec).portfolio_return == pytest.approx(result.portfolio_return)
    assert list(result.to_pandas().columns) == ["id", "weight", "return", "contribution", "active_contribution"]
    assert result.to_polars().columns == ["id", "weight", "return", "contribution", "active_contribution"]
    assert result.to_arrow().column_names() == ["id", "weight", "return", "contribution", "active_contribution"]
    assert set(result.to_group_table().to_dict()["dimension"]) == {"sector", "strategy"}
    assert result.to_factor_table().to_dict()["factor"] == ["value"]
    series = result.to_series()
    assert isinstance(series, LabeledSeries)
    assert list(series.to_pandas().index) == ["AAPL.XNAS", "XOM.XNYS"]
    assert series.to_polars().height == 2

    assert isinstance(result, ReturnContributionResult)
    assert result.portfolio_return == pytest.approx(0.0104)
    assert result.instrument_contribution[0]["id"] == "AAPL.XNAS"
    assert any(row["key"] == "unknown" for row in result.group_contribution["strategy"])
    relative = result.benchmark_relative
    assert relative is not None
    assert relative["residual"] == pytest.approx(0.0, abs=1e-12)


@pytest.mark.parametrize(
    ("positions", "factors"),
    [
        ([{"id": "A", "weight": 1e308, "return": 2.0}], []),
        (
            [{"id": "A", "weight": 1.0, "return": 0.02}],
            [{"factor": "F", "exposure": 1e308, "factor_return": 2.0}],
        ),
        (
            [
                {"id": "A", "market_value": 1e308, "return": 0.02},
                {"id": "B", "market_value": 1e308, "return": 0.02},
            ],
            [],
        ),
    ],
)
def test_return_contribution_rejects_derived_overflow(positions: list[dict], factors: list[dict]) -> None:
    spec = {"positions": positions, "factors": factors}
    for supplied in (spec, json.loads(json.dumps(spec))):
        with pytest.raises(ValueError, match="finite"):
            attribute_return_contribution(supplied)


@pytest.mark.parametrize("method", ["parallel", {"waterfall": default_waterfall_order()}, {"taylor": {}}])
def test_principal_redemption_is_total_return_without_coupon_income(method: object) -> None:
    instrument = _bond_json()
    instrument["instrument"]["spec"]["maturity"] = "2025-01-15"
    instrument["instrument"]["spec"]["cashflow_spec"]["fixed"]["rate"] = "0.0"
    market = _market("2025-01-14")
    result = attribute_pnl(
        instrument,
        AttributionInputs(
            market_t0=market,
            market_t1=market,
            as_of_t0="2025-01-14",
            as_of_t1="2025-01-16",
            method=method,
        ),
    )
    payload = json.loads(result.to_json())
    detail = payload["carry_detail"]
    assert float(detail["coupon_income"]["total"]["amount"]) == 0.0
    assert result.mark_to_market_pnl + 1_000_000.0 == pytest.approx(result.total_pnl, abs=1e-8)
    assert 0.0 < result.total_pnl < 1_000.0
    assert abs(result.residual) < 0.01


def test_deposit_principal_redemption_is_not_coupon_income() -> None:
    instrument = {
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "deposit",
            "spec": {
                "id": "ENTRY-ZERO-RATE-DEPOSIT",
                "notional": {"amount": "1000000", "currency": "USD"},
                "start_date": "2024-01-15",
                "maturity": "2025-01-15",
                "day_count": "act_360",
                "fixed_rate": "0.0",
                "discount_curve_id": "USD-OIS",
                "attributes": {},
            },
        },
    }
    market = _market("2025-01-14")
    result = attribute_pnl(
        instrument,
        AttributionInputs(
            market_t0=market,
            market_t1=market,
            as_of_t0="2025-01-14",
            as_of_t1="2025-01-16",
            method="parallel",
        ),
    )
    payload = json.loads(result.to_json())
    assert float(payload["carry_detail"]["coupon_income"]["total"]["amount"]) == 0.0
    assert result.mark_to_market_pnl + 1_000_000.0 == pytest.approx(result.total_pnl, abs=1e-8)
    assert 0.0 < result.total_pnl < 1_000.0
    assert abs(result.residual) < 0.01


def test_requested_reporting_currency_requires_fx() -> None:
    with pytest.raises(KeyError, match="fx"):
        attribute_pnl(
            _bond_json(),
            AttributionInputs(
                market_t0=_market(AS_OF_T0),
                market_t1=_market(AS_OF_T1),
                as_of_t0=AS_OF_T0,
                as_of_t1=AS_OF_T1,
                method="parallel",
                target_currency="EUR",
            ),
        )


@pytest.mark.parametrize("method", ["metrics_based", {"taylor": {}}])
def test_spec_methods_preserve_configured_rounding(method: object) -> None:
    attr = attribute_pnl(
        _bond_json(),
        AttributionInputs(
            market_t0=_market(AS_OF_T0),
            market_t1=_market(AS_OF_T1),
            as_of_t0=AS_OF_T0,
            as_of_t1=AS_OF_T1,
            method=method,
            rounding_scale=4,
            metrics=["dv01"],
        ),
    )
    assert json.loads(attr.to_json())["meta"]["rounding"]["output_scale_by_currency"]["USD"] == 4


def test_brinson_rejects_offsetting_group() -> None:
    spec = {
        "positions": [
            {
                "id": "L",
                "weight": 0.5,
                "return": 0.1,
                "groups": {"sector": "tech"},
                "benchmark_weight": 0.5,
                "benchmark_return": 0.0,
            },
            {
                "id": "S",
                "weight": -0.5,
                "return": 0.0,
                "groups": {"sector": "tech"},
                "benchmark_weight": 0.5,
                "benchmark_return": 0.0,
            },
            {
                "id": "C",
                "weight": 1.0,
                "return": 0.0,
                "groups": {"sector": "cash"},
                "benchmark_weight": 0.0,
                "benchmark_return": 0.0,
            },
        ],
    }
    with pytest.raises(ValueError, match="zero net portfolio weight"):
        attribute_return_contribution(spec)


def test_return_contribution_keywords_apply_to_every_spec_form() -> None:
    """MSAF-006: ``weighting``/``factors`` keywords are never silently ignored."""
    positions = [
        {"id": "A", "market_value": 100.0, "return": 0.02},
        {"id": "B", "market_value": -60.0, "return": 0.01},
    ]
    factors = [{"factor": "mkt", "exposure": 1.0, "factor_return": 0.01}]
    spec = {"positions": positions}
    gross = attribute_return_contribution(spec).portfolio_return
    assert gross == pytest.approx(0.00875)

    net_dict = attribute_return_contribution(spec, weighting="net_market_value", factors=factors)
    net_json = attribute_return_contribution(
        json.loads(json.dumps({"positions": positions})),
        weighting="net_market_value",
        factors=factors,
    )
    # A JSON string spec carries its own fields, so keywords are refused.
    with pytest.raises(ValueError, match="pass no keywords"):
        attribute_return_contribution(json.dumps({"positions": positions}), weighting="gross")
    net_frame = attribute_return_contribution(pd.DataFrame(positions), weighting="net_market_value", factors=factors)
    for result in (net_dict, net_json, net_frame):
        assert result.portfolio_return == pytest.approx(0.035)
        assert result.factor_contribution[0]["contribution"] == pytest.approx(0.01)
    assert net_dict.to_json() == net_json.to_json() == net_frame.to_json()

    with pytest.raises(TypeError):
        attribute_return_contribution(spec, as_of="2030-01-01")  # type: ignore[call-arg]
    with pytest.raises(ValueError, match="explicit weights"):
        attribute_return_contribution({"positions": [{"id": "A", "weight": 1.0, "return": 0.02}]}, weighting="gross")
    with pytest.raises(ValueError, match="reserved"):
        attribute_return_contribution({
            "positions": [{"id": "A", "weight": 1.0, "return": 0.02, "groups": {"sector": "unknown"}}]
        })
    with pytest.raises(ValueError, match="weighting is given both"):
        attribute_return_contribution(dict(spec, weighting="gross"), weighting="net_market_value")
    with pytest.raises(ValueError, match="unknown variant"):
        attribute_return_contribution(spec, weighting="nonsense")
    with pytest.raises(ValueError, match="unknown field"):
        attribute_return_contribution(spec, factors=[{"bogus": 1}])


@pytest.mark.parametrize("benchmark_value", [float("inf"), float("-inf")])
def test_return_contribution_dataframe_rejects_infinite_benchmarks(benchmark_value: float) -> None:
    frame = pd.DataFrame([
        {
            "id": "A",
            "weight": 1.0,
            "return": 0.02,
            "benchmark_weight": benchmark_value,
            "benchmark_return": benchmark_value,
        },
    ])
    with pytest.raises(ValueError, match=r"benchmark fields.*must be finite"):
        attribute_return_contribution(frame)


def test_return_contribution_dataframe_keeps_missing_benchmarks_absent() -> None:
    frame = pd.DataFrame([
        {"id": "A", "weight": 1.0, "return": 0.02, "benchmark_weight": float("nan"), "benchmark_return": float("nan")},
    ])
    result = attribute_return_contribution(frame)
    assert result.portfolio_return == pytest.approx(0.02)
    assert result.benchmark_relative is None


def test_return_contribution_dataframe_rejects_boolean_weight() -> None:
    frame = pd.DataFrame([{"id": "A", "weight": True, "return": 0.02}])
    with pytest.raises(ValueError, match=r"weight.*bool"):
        attribute_return_contribution(frame)


def test_waterfall_steps_chain_from_pv_t0_and_rebuild_buckets() -> None:
    """The exported step chain reproduces every waterfall bucket."""
    attr = attribute_pnl(
        _bond_json(),
        AttributionInputs(
            market_t0=_market(AS_OF_T0),
            market_t1=_market(AS_OF_T1, shift=0.002),
            as_of_t0=AS_OF_T0,
            as_of_t1=AS_OF_T1,
            method={"waterfall": ["carry", "rates_curves"]},
        ),
    )
    assert attr.pv_t0 is not None
    assert attr.pv_t1 is not None
    assert attr.pv_t1 - attr.pv_t0 == pytest.approx(attr.mark_to_market_pnl, abs=1e-8)
    cash = attr.total_pnl - attr.mark_to_market_pnl

    steps = attr.to_waterfall_steps_table().to_pandas()
    assert list(steps.columns) == ["step_index", "factor", "pv_before", "pv_after", "step_pnl", "currency"]
    assert list(steps["factor"]) == ["carry", "rates_curves"]
    assert list(steps["step_index"]) == [0, 1]
    assert steps["pv_before"].iloc[0] == pytest.approx(attr.pv_t0, abs=1e-8)
    assert steps["pv_after"].iloc[0] == pytest.approx(steps["pv_before"].iloc[1], abs=1e-8)
    assert (steps["pv_after"] - steps["pv_before"]).to_numpy() == pytest.approx(steps["step_pnl"].to_numpy(), abs=1e-8)
    assert steps["step_pnl"].iloc[0] + cash == pytest.approx(attr.carry, abs=1e-8)
    assert steps["step_pnl"].iloc[1] == pytest.approx(attr.rates_curves_pnl, abs=1e-8)
    assert steps["pv_after"].iloc[1] + attr.residual == pytest.approx(attr.pv_t1, abs=1e-6)

    raw = attr.waterfall_steps
    assert [step["factor"] for step in raw] == ["carry", "rates_curves"]
    assert float(raw[1]["step_pnl"]["amount"]) == pytest.approx(attr.rates_curves_pnl, abs=1e-8)
    assert attr.sensitivity_steps == []
    assert attr.to_sensitivity_steps_table().num_rows == 0

    wide = attr.to_pandas()
    assert wide["pv_t0"].iloc[0] == pytest.approx(attr.pv_t0)
    assert wide["pv_t1"].iloc[0] == pytest.approx(attr.pv_t1)

    restored = PnlAttribution.from_json(attr.to_json())
    assert restored.waterfall_steps == raw
    assert restored.pv_t0 == attr.pv_t0


def test_taylor_sensitivity_steps_rebuild_rates_bucket() -> None:
    """Per-tenor sensitivity × observed move reproduces the Taylor rates P&L."""
    attr = attribute_pnl(
        _bond_json(),
        AttributionInputs(
            market_t0=_market(AS_OF_T0),
            market_t1=_market(AS_OF_T1, shift=0.002),
            as_of_t0=AS_OF_T0,
            as_of_t1=AS_OF_T1,
            method={"taylor": {"include_gamma": True}},
        ),
    )
    assert attr.waterfall_steps == []
    assert attr.to_waterfall_steps_table().num_rows == 0

    frame = attr.to_sensitivity_steps_table().to_pandas()
    assert list(frame.columns) == [
        "step_index",
        "factor",
        "tenor_years",
        "move_unit",
        "sensitivity",
        "market_move",
        "explained_pnl",
        "gamma_pnl",
        "repriced_pv",
        "currency",
    ]
    rates = frame[frame["factor"].str.startswith("Rates:")]
    factor_rows = rates[rates["tenor_years"].isna()]
    bucket_rows = rates[rates["tenor_years"].notna()]
    assert len(factor_rows) == 1
    assert len(bucket_rows) == 11
    assert set(bucket_rows["move_unit"]) == {"basis_point"}
    explained = factor_rows["explained_pnl"].iloc[0]
    gamma = factor_rows["gamma_pnl"].iloc[0]
    assert (bucket_rows["sensitivity"] * bucket_rows["market_move"]).sum() == pytest.approx(explained, rel=1e-9)
    assert bucket_rows["explained_pnl"].isna().all()
    assert explained + gamma == pytest.approx(attr.rates_curves_pnl, rel=1e-9, abs=1e-8)

    # Theta is isolated by a reprice at the T1 date on the T0 market.
    theta = frame[frame["factor"] == "Theta"].iloc[0]
    cash = attr.total_pnl - attr.mark_to_market_pnl
    assert theta["repriced_pv"] - attr.pv_t0 + cash == pytest.approx(theta["explained_pnl"], abs=1e-6)
    assert theta["explained_pnl"] == pytest.approx(attr.carry, abs=1e-8)

    raw = attr.sensitivity_steps
    rates_raw = next(step for step in raw if step["factor"].startswith("Rates:"))
    assert rates_raw["move_unit"] == "basis_point"
    assert len(rates_raw["buckets"]) == 11
    assert PnlAttribution.from_json(attr.to_json()).sensitivity_steps == raw


def test_typed_attribution_reuses_snapshots_in_single_and_batch_calls() -> None:
    opening = MarketContext.from_json(_market_json(AS_OF_T0))
    closing = MarketContext.from_json(_market_json(AS_OF_T1, shift=0.002))
    instrument = _bond_json()
    wire = {
        "market_t0": opening,
        "market_t1": closing,
        "as_of_t0": AS_OF_T0,
        "as_of_t1": AS_OF_T1,
        "method": {"waterfall": default_waterfall_order()},
    }
    inputs = AttributionInputs(opening, closing, date.fromisoformat(AS_OF_T0), AS_OF_T1, wire["method"])
    restored = AttributionInputs.from_json(inputs.to_json())
    assert restored.as_of_t0 == date.fromisoformat(AS_OF_T0)
    assert restored.method == wire["method"]
    with pytest.raises(TypeError):
        attribute_pnl(instrument, wire)
    expected = attribute_pnl(instrument, restored)
    assert attribute_pnl(instrument, inputs).to_json() == expected.to_json()
    assert [a.to_json() for a in attribute_pnl_many(inputs, [instrument])] == [
        a.to_json() for a in attribute_pnl_many(restored, [instrument])
    ]
    closing.insert(DiscountCurve.flat("USD-OIS", AS_OF_T1, 0.08, "act_365f"))
    assert attribute_pnl(instrument, inputs).to_json() == expected.to_json()


def test_attribution_inputs_json_and_pickle_preserve_snapshots() -> None:
    opening = MarketContext.from_json(_market_json(AS_OF_T0))
    closing = MarketContext.from_json(_market_json(AS_OF_T1, shift=0.002))
    inputs = AttributionInputs(opening, closing, AS_OF_T0, AS_OF_T1, "parallel")
    wire = inputs.to_json()
    restored = AttributionInputs.from_json(wire)
    assert restored.to_json() == wire
    unpickled = pickle.loads(pickle.dumps(inputs))  # noqa: S301
    assert unpickled.to_json() == wire
    assert attribute_pnl(_bond_json(), restored).total_pnl == pytest.approx(
        attribute_pnl(_bond_json(), inputs).total_pnl
    )
    with pytest.raises(ValueError, match="unknown field"):
        AttributionInputs.from_json(json.dumps(dict(json.loads(wire), unexpected=True)))


def test_attribution_inputs_capture_native_markets_without_json(monkeypatch: pytest.MonkeyPatch) -> None:
    opening = _market(AS_OF_T0)
    closing = _market(AS_OF_T1, shift=0.002)

    def unexpected_json(*_args: object, **_kwargs: object) -> None:
        pytest.fail("Capturing native market snapshots should not use Python JSON")

    with monkeypatch.context() as patch:
        patch.setattr(json, "loads", unexpected_json)
        patch.setattr(json, "dumps", unexpected_json)
        inputs = AttributionInputs(
            opening,
            closing,
            AS_OF_T0,
            AS_OF_T1,
            "parallel",
            credit_factor_detail_options=None,
            full_cross_attribution=True,
        )
        with pytest.raises(ValueError, match=r"unknown field.*unexpected"):
            AttributionInputs(opening, closing, AS_OF_T0, AS_OF_T1, "parallel", unexpected=True)

    assert inputs.market_t0.to_json() == opening.to_json()
    assert inputs.market_t1.to_json() == closing.to_json()
    assert inputs.full_cross_attribution


def test_return_contribution_accepts_index_keyed_frame_and_json_string() -> None:
    # Audit 2026-12-06 PB1: positions keyed by the pandas index (no ``id``
    # column) were rejected by a pandas ``rename_axis(names=...)`` TypeError.
    frame = pd.DataFrame({"weight": [0.5, 0.5], "return": [0.01, 0.0]}, index=["A", "B"])
    by_index = attribute_return_contribution(frame)
    assert by_index.portfolio_return == pytest.approx(0.005)

    # A JSON document is accepted like WASM's JsonInput.
    spec = {
        "positions": [
            {"id": "A", "weight": 0.5, "return": 0.01},
            {"id": "B", "weight": 0.5, "return": 0.0},
        ],
    }
    assert attribute_return_contribution(json.dumps(spec)).portfolio_return == pytest.approx(0.005)
    with pytest.raises(ValueError, match="no keywords"):
        attribute_return_contribution(json.dumps(spec), weighting="gross")
    with pytest.raises(ValueError, match="invalid return contribution spec JSON"):
        attribute_return_contribution("{not json")
