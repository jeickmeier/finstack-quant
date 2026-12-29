"""Host contracts for forecast metrics and comparable-company construction."""

from __future__ import annotations

from decimal import Decimal
import json
import pickle

import pandas as pd
import polars as pl
import pyarrow as pa
import pytest

from finstack_quant.core.table import LabeledSeries
from finstack_quant.statements import FinancialModelSpec, ModelBuilder
from finstack_quant.statements_analytics import (
    CorporateDcfRequest,
    DcfInputs,
    DcfOptions,
    DcfProjection,
    EquityBridge,
    Exposure,
    ForecastMetrics,
    ParameterSpec,
    PeerSet,
    SensitivityConfig,
    SensitivityResult,
    Stage,
    StagingConfig,
    StatementValuationCut,
    TerminalFcffBasis,
    TerminalValueSpec,
    WaccInputs,
    backtest_forecast,
    classify_stage,
    evaluate_dcf,
    generate_tornado_entries,
    run_sensitivity,
    wacc,
)


def test_zero_forecast_metrics_round_trip_through_json_and_pickle() -> None:
    result = backtest_forecast([0.0, 0.0], [0.0, 0.0])
    assert result.mape is None
    assert result.smape is None
    assert result.mape_effective_n == 0
    assert result.mae == result.rmse == 0.0
    document = json.loads(result.to_json())
    assert document["mape"] is None
    assert document["smape"] is None
    assert ForecastMetrics.from_json(result.to_json()) == result
    assert pickle.loads(pickle.dumps(result)) == result  # noqa: S301 - trusted in-process round trip
    series = result.to_series()
    assert isinstance(series, LabeledSeries)
    assert series["mape"] is None
    assert series["smape"] is None
    pd_series = series.to_pandas()
    assert isinstance(pd_series, pd.Series)
    assert pd.isna(pd_series["mape"])
    assert pd.isna(pd_series["smape"])


def test_zero_actual_preserves_available_symmetric_percentage() -> None:
    result = backtest_forecast([0.0], [1.0])
    assert result.mape is None
    assert result.smape == pytest.approx(200.0)


@pytest.mark.parametrize("value", [float("nan"), float("inf"), -float("inf")])
def test_backtest_rejects_nonfinite_values(value: float) -> None:
    with pytest.raises(ValueError, match="finite"):
        backtest_forecast([value], [0.0])
    with pytest.raises(ValueError, match="finite"):
        backtest_forecast([0.0], [value])


def test_backtest_rejects_arithmetic_overflow() -> None:
    import sys

    with pytest.raises(ValueError, match="overflow"):
        backtest_forecast([sys.float_info.max], [-sys.float_info.max])
    huge = backtest_forecast([1e200], [0.0])
    assert huge.mae == 1e200
    assert huge.rmse == 1e200


def test_dataframe_constructor_returns_peer_set() -> None:
    values = {
        "company": ["SUBJ", "PEER"],
        "leverage": [3.0, None],
        "custom_value": [4.0, 5.0],
        "rating": ["BB", "B"],
    }
    results = [
        PeerSet.from_dataframe(frame, "SUBJ", "ltm", id_column="company")
        for frame in (pd.DataFrame(values), pl.DataFrame(values), pa.table(values))
    ]
    assert all(result.to_json() == results[0].to_json() for result in results)
    result = results[0]
    assert result.subject.id == "SUBJ"
    assert result.subject.get("leverage") == 3.0
    assert result.subject.meta == {"rating": "BB"}
    assert [peer.id for peer in result.peers] == ["PEER"]
    assert result.peers[0].get("leverage") is None
    assert result.peers[0].get("custom_value") == 5.0


_EMBEDDED_STAGING_FIELDS: dict[str, object] = {
    "pd_delta_absolute": 0.01,
    "pd_delta_relative": 2.0,
    "rating_downgrade_notches": 3,
    "rating_scale_labels": None,
    "dpd_stage2_threshold": 30,
    "dpd_stage3_threshold": 90,
    "qualitative_triggers_enabled": True,
    "stage3_qualitative_triggers_enabled": True,
    "cure_periods_stage2_to_1": 3,
    "cure_periods_stage3_to_2": 12,
}


def _staging(**changes: object) -> StagingConfig:
    """Complete explicit staging policy with the embedded values and ``changes``."""
    return StagingConfig(**{**_EMBEDDED_STAGING_FIELDS, **changes})  # type: ignore[arg-type]


def test_disabled_relative_staging_threshold_round_trips() -> None:
    config = _staging(pd_delta_relative=None)
    assert config.pd_delta_relative is None
    assert json.loads(config.to_json())["pd_delta_relative"] is None
    assert StagingConfig.from_json(config.to_json()).pd_delta_relative is None
    restored = pickle.loads(pickle.dumps(config))  # noqa: S301 - trusted in-process round trip
    assert restored.pd_delta_relative is None
    assert restored.to_json() == config.to_json()


@pytest.mark.parametrize("threshold", [float("nan"), float("inf"), -float("inf"), -1.0])
def test_staging_rejects_invalid_enabled_relative_threshold(threshold: float) -> None:
    with pytest.raises(ValueError, match=r"finite|non-negative"):
        _staging(pd_delta_relative=threshold)


def test_staging_json_rejects_invalid_enabled_relative_threshold() -> None:
    document = json.loads(_staging().to_json())
    document["pd_delta_relative"] = -1.0
    with pytest.raises(ValueError, match="non-negative"):
        StagingConfig.from_json(json.dumps(document))


def test_zero_origination_pd_keeps_absolute_staging_test() -> None:
    exposure = Exposure(
        id="zero-origin",
        currency="USD",
        ead=1_000.0,
        lgd=0.45,
        eir=0.06,
        remaining_maturity_years=3.0,
    )
    assert classify_stage(exposure, 0.005, 0.0).stage == Stage.STAGE_1
    assert classify_stage(exposure, 0.02, 0.0).stage == Stage.STAGE_2


def test_relative_staging_keeps_both_zero_pds_in_stage_one() -> None:
    exposure = Exposure(
        id="both-zero",
        currency="USD",
        ead=1_000.0,
        lgd=0.45,
        eir=0.06,
        remaining_maturity_years=3.0,
    )
    assert classify_stage(exposure, 0.0, 0.0).stage == Stage.STAGE_1


def test_disabled_relative_staging_uses_absolute_trigger_from_zero_origination() -> None:
    exposure = Exposure(
        id="absolute-only",
        currency="USD",
        ead=1_000.0,
        lgd=0.45,
        eir=0.06,
        remaining_maturity_years=3.0,
    )
    config = _staging(pd_delta_relative=None)
    assert classify_stage(exposure, 0.005, 0.0, config).stage == Stage.STAGE_1
    config = _staging(pd_delta_absolute=0.001, pd_delta_relative=None)
    assert classify_stage(exposure, 0.005, 0.0, config).stage == Stage.STAGE_2


def test_growth_terminal_rejects_annual_identifier_with_stub_dates() -> None:
    model = {
        "id": "annual-stub-review",
        "source_snapshot": "published-2025-01-01",
        "periods": {
            "calendar": "gregorian",
            "periods": [{"id": "2025", "start": "2025-07-01", "end": "2026-01-01", "is_actual": False}],
        },
        "nodes": {
            "ufcf": {
                "node_id": "ufcf",
                "node_type": "value",
                "values": {"2025": {"amount": "100", "currency": "USD"}},
            }
        },
        "meta": {"currency": "USD"},
        "schema_version": 1,
    }
    with pytest.raises(ValueError, match="calendar bounds"):
        evaluate_dcf(
            FinancialModelSpec.from_json(json.dumps(model)),
            CorporateDcfRequest(
                cut=StatementValuationCut("2025-01-01", "2025-01-01", "USD"),
                inputs=DcfInputs(wacc=0.1, terminal_value=TerminalValueSpec.gordon_growth(0.02)),
                options=DcfOptions(equity_bridge=EquityBridge(total_debt=0.0, cash=0.0)),
                projection=DcfProjection(
                    terminal_date="2025-12-31", normalized_annual_fcff=TerminalFcffBasis.trailing_additive()
                ),
            ),
        )


def test_growth_terminal_uses_full_year_across_half_year_periods() -> None:
    def terminal_pv(actual_id: str, forecast_id: str) -> float:
        model = {
            "id": "complete-year-review",
            "source_snapshot": "published-2025-01-01",
            "periods": {
                "calendar": "gregorian",
                "periods": [
                    {"id": actual_id, "start": "2024-07-01", "end": "2025-01-01", "is_actual": True},
                    {"id": forecast_id, "start": "2025-01-01", "end": "2025-07-01", "is_actual": False},
                ],
            },
            "nodes": {
                "ufcf": {
                    "node_id": "ufcf",
                    "node_type": "value",
                    "availability_dates": {actual_id: "2025-01-01"},
                    "values": {
                        actual_id: {"amount": "100", "currency": "USD"},
                        forecast_id: {"amount": "100", "currency": "USD"},
                    },
                }
            },
            "meta": {"currency": "USD"},
            "schema_version": 1,
        }
        result = evaluate_dcf(
            FinancialModelSpec.from_json(json.dumps(model)),
            CorporateDcfRequest(
                cut=StatementValuationCut("2025-01-01", "2025-01-01", "USD"),
                inputs=DcfInputs(wacc=0.1, terminal_value=TerminalValueSpec.gordon_growth(0.02)),
                options=DcfOptions(equity_bridge=EquityBridge(total_debt=0.0, cash=0.0)),
                projection=DcfProjection(
                    terminal_date="2025-06-30", normalized_annual_fcff=TerminalFcffBasis.trailing_additive()
                ),
            ),
        )
        return result.terminal_value_pv.amount

    # Annual identifiers on half-year intervals are not a canonical plan.
    with pytest.raises(ValueError, match="calendar bounds"):
        terminal_pv("2024", "2025")
    # Terminal flow 200 = both half-years; TV = 200 * 1.02 / (0.10 - 0.02),
    # discounted from the end of 2025H1 at the valuation's own convention.
    assert terminal_pv("2024H2", "2025H1") == pytest.approx(2432.99558709, abs=1e-8)  # 180 ACT/365.25 days


def test_tornado_rejects_joint_scenarios_mislabeled_as_diagonal_json() -> None:
    builder = ModelBuilder("joint-shocks")
    builder.periods("2025Q1..Q1", None)
    builder.value("revenue", [("2025Q1", 100.0)])
    builder.value("cost", [("2025Q1", 20.0)])
    builder.compute("profit", "revenue - cost")
    result = run_sensitivity(
        builder.build(),
        SensitivityConfig(
            "full_grid",
            [
                ParameterSpec("revenue", "2025Q1", 100.0, [90.0, 110.0]),
                ParameterSpec("cost", "2025Q1", 20.0, [10.0, 30.0]),
            ],
            ["profit"],
        ),
    )
    document = json.loads(result.to_json())
    document["config"]["mode"] = "diagonal"
    with pytest.raises(ValueError, match="exactly one"):
        generate_tornado_entries(SensitivityResult.from_json(json.dumps(document)), "profit", "2025Q1")


def test_binding_requires_values_without_a_rust_default() -> None:
    """STMT-006: period basis, seasonal mode and RE node lists are required."""
    from finstack_quant.statements import ForecastSpec
    from finstack_quant.statements_analytics import LeaseSpec, PeerFilter, add_property_operating_statement

    with pytest.raises(TypeError):
        PeerSet("{}", [])  # type: ignore[call-arg]
    with pytest.raises(TypeError):
        PeerSet.from_universe("{}", [], PeerFilter())  # type: ignore[call-arg]
    with pytest.raises(TypeError):
        ForecastSpec.seasonal([1.0] * 8, 4)  # type: ignore[call-arg]
    assert '"mode":"multiplicative"' in ForecastSpec.seasonal([1.0] * 8, 4, "multiplicative").to_json()

    builder = ModelBuilder("re")
    builder.periods("2025Q1..Q2", None)
    builder.value_scalar("placeholder", [])
    lease = LeaseSpec(node_id="lease_a", start="2025Q1", base_rent=100.0)
    with pytest.raises(TypeError):
        add_property_operating_statement(builder, [lease])  # type: ignore[call-arg]
    add_property_operating_statement(builder, [lease], [], [], [])
    assert builder.build().has_node("ncf")


def test_failed_rent_roll_does_not_publish_partial_lease_nodes() -> None:
    from finstack_quant.statements_analytics import LeaseSpec, add_rent_roll

    builder = ModelBuilder("rent-roll").periods("2025Q1..Q2", None)
    builder.value_scalar("existing", [("2025Q1", 1.0)])
    first = LeaseSpec(node_id="first", start="2025Q1", base_rent=100.0)
    missing = LeaseSpec(node_id="missing", start="2025Q3", base_rent=50.0)
    with pytest.raises(ValueError, match="2025Q3"):
        add_rent_roll(builder, [first, missing])
    add_rent_roll(builder, [first])
    model = builder.build()
    assert model.has_node("existing")
    assert model.has_node("first.effective_rent")
    assert not model.has_node("missing.effective_rent")


def test_wacc_requires_exact_complementary_weights() -> None:
    equity = Decimal("0.6000000000000000000000000001")
    debt = "0.3999999999999999999999999999"
    inputs = WaccInputs(equity_weight=equity, cost_of_equity=0.115, debt_weight=debt, cost_of_debt=0.06, tax_rate=0.25)
    assert inputs.equity_weight == equity
    assert inputs.debt_weight == Decimal(debt)
    assert WaccInputs.from_json(inputs.to_json()) == inputs
    assert wacc(inputs) == pytest.approx(0.087)

    with pytest.raises(TypeError, match="exact decimal"):
        WaccInputs(equity_weight=0.6, cost_of_equity=0.115, debt_weight=debt, cost_of_debt=0.06, tax_rate=0.25)
    with pytest.raises(ValueError, match="summing exactly"):
        wacc(
            WaccInputs(equity_weight=equity, cost_of_equity=0.115, debt_weight="0.4", cost_of_debt=0.06, tax_rate=0.25)
        )
