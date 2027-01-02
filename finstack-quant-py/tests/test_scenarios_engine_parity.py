"""Behavioural parity for the scenarios engine entry points.

Pins the typed-input acceptance (``ScenarioSpec | str``, ``Instrument | str``,
``FinstackConfig | str | None``, date-like ``as_of``), the exception types the
binding maps scenario errors to, and the report / horizon result surfaces.
"""

from __future__ import annotations

from cProfile import Profile
from datetime import date, datetime
import json
import math
import pickle

import pandas as pd
import pytest

from finstack_quant.attribution import default_waterfall_order
from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.dates import DayCount
from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext, ScalarTimeSeries
from finstack_quant.core.math import Compounding
from finstack_quant.core.money import Money
from finstack_quant.portfolio import ContractValidationError
from finstack_quant.scenarios import (
    ApplicationReport,
    ApplicationResult,
    CurveKind,
    HierarchyTarget,
    HorizonResult,
    OperationSpec,
    RateBindingSpec,
    ScenarioSpec,
    TenorMatchMode,
    TimeRollMode,
    apply_scenario,
    compute_horizon_return,
    parallel_bp_many,
    validate_scenario_spec_json,
)
from finstack_quant.statements import FinancialModelSpec, ModelBuilder
from finstack_quant.valuations.instruments import Bond, price_instrument
from tests._bond_factory import make_fixed_bond
from tests.tests_typed_helpers import projection_curve

_PARALLEL_HORIZON = {
    "method": "parallel",
    "execution_policy": "parallel",
    "full_cross_attribution": False,
    "residual_abs": 1,
    "residual_fraction": 0.001,
}

AS_OF = "2025-01-15"


def _market(as_of: str = AS_OF) -> MarketContext:
    market = MarketContext()
    market.insert(
        DiscountCurve(
            "USD-OIS",
            date.fromisoformat(as_of),
            [(0.0, 1.0), (0.5, 0.98), (1.0, 0.96), (2.0, 0.92)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    return market


def _deposit_json() -> dict:
    return {
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "deposit",
            "spec": {
                "id": "DEP-0",
                "notional": {"amount": "1000000", "currency": "USD"},
                "start_date": AS_OF,
                "maturity": "2025-07-15",
                "day_count": "act_360",
                "business_day_convention": "modified_following",
                "fixed_rate": "0.04",
                "discount_curve_id": "USD-OIS",
                "attributes": {},
            },
        },
    }


def _up_25() -> ScenarioSpec:
    return ScenarioSpec("up25", [OperationSpec.curve_parallel_bp("discount", "USD-OIS", 25.0)])


# ---------------------------------------------------------------------------
# Typed-input acceptance
# ---------------------------------------------------------------------------


def test_apply_scenario_accepts_a_loaded_spec_and_date_like_as_of() -> None:
    spec = _up_25()
    typed = apply_scenario(spec, _market(), AS_OF)
    from_json = apply_scenario(ScenarioSpec.from_json(spec.to_json()), _market(), date(2025, 1, 15))
    from_datetime = apply_scenario(spec, _market(), datetime(2025, 1, 15, 9, 30))
    from_timestamp = apply_scenario(spec, _market(), pd.Timestamp("2025-01-15"))

    for result in (typed, from_json, from_datetime, from_timestamp):
        assert isinstance(result, ApplicationResult)
        assert result.model is None
        assert result.report.user_operations == 1
        assert result.report.operations_applied >= 1
    assert typed.market.to_json() == from_json.market.to_json()


def test_apply_scenario_accepts_config_object_or_none() -> None:
    spec = _up_25()
    default = apply_scenario(spec, _market(), AS_OF)
    typed = apply_scenario(spec, _market(), AS_OF, config=FinstackConfig())
    from_json = apply_scenario(spec, _market(), AS_OF, config=FinstackConfig.from_json(FinstackConfig().to_json()))
    assert default.report.meta is not None
    assert typed.report.meta == default.report.meta
    assert from_json.report.meta == default.report.meta
    with pytest.raises(TypeError, match="FinstackConfig"):
        apply_scenario(spec, _market(), AS_OF, config=42)
    with pytest.raises(TypeError, match="FinstackConfig"):
        apply_scenario(spec, _market(), AS_OF, config=FinstackConfig().to_json())


def test_apply_scenario_rejects_non_spec_scenario_argument() -> None:
    with pytest.raises(TypeError, match="ScenarioSpec"):
        apply_scenario(123, _market(), AS_OF)
    # JSON text is not a scenario: it goes through the loader, which reports malformed text.
    with pytest.raises(TypeError, match="ScenarioSpec"):
        apply_scenario(_up_25().to_json(), _market(), AS_OF)
    with pytest.raises(ValueError, match="Failed to parse ScenarioSpec JSON"):
        ScenarioSpec.from_json("{not json")


def test_validation_report_round_trips_through_its_wire_format() -> None:
    report = validate_scenario_spec_json('{"id":"","operations":[]}')
    restored = type(report).from_json(report.to_json())
    unpickled = pickle.loads(pickle.dumps(report))  # noqa: S301
    assert restored == unpickled == report
    invalid = json.loads(report.to_json()) | {"unexpected": True}
    with pytest.raises(ValueError, match="unknown field"):
        type(report).from_json(json.dumps(invalid))


# ---------------------------------------------------------------------------
# Error mapping
# ---------------------------------------------------------------------------


def test_missing_curve_raises_key_error() -> None:
    spec = ScenarioSpec("missing", [OperationSpec.curve_parallel_bp("discount", "NOPE", 1.0)])
    with pytest.raises(KeyError):
        apply_scenario(spec, _market(), AS_OF)


def test_validation_report_lists_semantic_errors_without_running_market_effects() -> None:
    bad_json = json.dumps({"id": "", "operations": []})
    report = validate_scenario_spec_json(bad_json)
    assert report.valid is False
    assert report.operation_count == 0
    assert not hasattr(report, "warnings")
    assert "Scenario ID cannot be empty" in report.errors[0]
    assert not report.requires_instruments
    assert not report.mutates_instruments
    with pytest.raises(ValueError, match=r"Scenario ID cannot be empty"):
        ScenarioSpec.from_json(bad_json)
    with pytest.raises(ValueError, match="Failed to parse"):
        validate_scenario_spec_json("{")
    typed = ScenarioSpec("base", [])
    with pytest.raises(TypeError):
        validate_scenario_spec_json(typed)
    assert validate_scenario_spec_json(typed.to_json()).valid
    multiple = validate_scenario_spec_json(
        json.dumps({
            "id": "",
            "operations": [
                {"kind": "equity_price_pct", "ids": [], "pct": 1.0},
                {"kind": "equity_price_pct", "ids": ["XYZ"], "pct": -101.0},
            ],
        })
    )
    assert multiple.operation_count == 2
    assert len(multiple.errors) == 3
    assert "Operation 0:" in multiple.errors[1]
    assert "Operation 1:" in multiple.errors[2]


def test_instrument_mutating_scenario_without_instruments_raises_value_error() -> None:
    spec = ScenarioSpec("px", [OperationSpec.instrument_price_pct_by_type(["bond"], -5.0)])
    assert spec.mutates_instruments()
    assert spec.requires_instruments()
    # Same Rust engine message as WASM applyScenario.
    with pytest.raises(ValueError, match="no instruments were supplied"):
        apply_scenario(spec, _market(), AS_OF)
    blank = json.dumps({"id": "", "operations": [json.loads(spec.to_json())["operations"][0]]})
    with pytest.raises(ValueError, match="Scenario ID cannot be empty"):
        ScenarioSpec.from_json(blank)


def test_bare_instrument_payloads_use_the_shared_envelope_loader() -> None:
    bare = _deposit_json()["instrument"]
    with pytest.raises(ValueError, match="invalid instrument envelope JSON"):
        apply_scenario(_up_25(), _market(), AS_OF, instruments=[bare])
    with pytest.raises(ValueError, match="invalid instrument envelope JSON"):
        compute_horizon_return(
            bare,
            _market(),
            AS_OF,
            _up_25(),
            controls=_PARALLEL_HORIZON,
        )


def test_time_roll_without_instruments_still_rolls_market() -> None:
    operation = OperationSpec.time_roll_forward(
        "1M",
        True,
        "calendar_days",
        {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
    )
    assert json.loads(operation.to_json())["apply_shocks"] is True
    assert (
        operation.to_json()
        == OperationSpec.time_roll_forward(
            "1M",
            True,
            TimeRollMode.CALENDAR_DAYS,
            {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
        ).to_json()
    )
    assert (
        json.loads(
            OperationSpec.time_roll_forward(
                "1M",
                False,
                "weekends_only_modified_following",
                {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
            ).to_json()
        )["apply_shocks"]
        is False
    )
    spec = ScenarioSpec("roll", [operation])
    assert spec.requires_instruments()
    assert not spec.mutates_instruments()
    result = apply_scenario(spec, _market(), AS_OF)
    assert result.report.time_roll is not None
    assert result.report.time_roll["days"] == 31
    assert result.report.changes["as_of_changed"] is True
    assert result.report.to_carry_table().num_rows == 0


def test_instruments_are_accepted_as_json_envelopes_for_carry() -> None:
    spec = ScenarioSpec(
        "roll",
        [
            OperationSpec.time_roll_forward(
                "1M",
                True,
                "calendar_days",
                {"fixings": "project", "volatility": "preserve", "carry": True, "hazard_rolls": []},
            )
        ],
    )
    result = apply_scenario(spec, _market(), AS_OF, instruments=[_deposit_json()])
    carry_tbl = result.report.to_carry_table()
    carry = carry_tbl.to_pandas()
    assert list(carry.columns) == ["instrument_id", "amount", "currency"]
    assert list(carry["instrument_id"]) == ["DEP-0"]
    assert list(carry["currency"]) == ["USD"]
    assert carry_tbl.to_polars().height == 1
    with pytest.raises(TypeError, match="typed instrument instance or a canonical instrument envelope dict"):
        apply_scenario(spec, _market(), AS_OF, instruments=[json.dumps(_deposit_json())])


# ---------------------------------------------------------------------------
# Report surface
# ---------------------------------------------------------------------------


def test_report_exposes_structured_warnings_and_counters() -> None:
    spec = ScenarioSpec("eq", [OperationSpec.equity_price_pct(["MISSING"], -10.0)])
    with pytest.raises(KeyError, match="MISSING"):
        apply_scenario(spec, _market(), AS_OF)

    # Missing equity is a required failure under SCENARIOS-004. An explicit
    # empty selection under 009 remains a successful warning with a named target.
    from finstack_quant.core.market_data import VolSurface

    market = _market().insert(
        VolSurface(
            "RTY",
            [0.5, 1.0],
            [100.0],
            [[0.2], [0.2]],
            secondary_axis="strike",
            quote_type="black_lognormal",
            interpolation_mode="vol",
        )
    )
    empty = ScenarioSpec("empty", [OperationSpec.vol_surface_bucket_pct("RTY", -10.0, [])])
    result = apply_scenario(empty, market, AS_OF)
    report = result.report
    assert isinstance(report, ApplicationReport)
    assert report.warning_count == len(report.warnings) == 1
    assert report.warnings[0] == {"kind": "vol_surface_bucket_empty_selection", "vol_surface_id": "RTY"}
    assert "warnings=1" in repr(result)
    assert "operations_applied=" in repr(report)

    frame = report.to_pandas()
    assert list(frame.columns) == [
        "operations_applied",
        "user_operations",
        "expanded_operations",
        "warning_count",
        "as_of_changed",
        "all_dirty",
        "shock_count",
        "changed_actions",
        "unchanged_actions",
        "changed_effects",
    ]
    assert int(frame.loc[0, "changed_actions"]) == 0
    assert int(frame.loc[0, "unchanged_actions"]) == 1
    assert int(frame.loc[0, "changed_effects"]) == 0
    assert int(frame.loc[0, "warning_count"]) == 1
    assert int(frame.loc[0, "shock_count"]) == len(report.applied_shocks) == 1
    assert report.applied_shocks[0]["shock"]["cells"] == []
    assert list(result.to_pandas().columns) == list(frame.columns)
    assert report.to_polars().columns == list(frame.columns)
    assert result.to_arrow().column_names() == list(frame.columns)


def test_changes_to_dataframe_lists_resolved_targets() -> None:
    result = apply_scenario(_up_25(), _market(), AS_OF)
    changes_tbl = result.report.to_changes_table()
    assert changes_tbl.column_names() == ["kind", "id", "curve_kind"]
    assert changes_tbl.to_records() == [{"kind": "curve", "id": "USD-OIS", "curve_kind": "discount"}]


def test_applied_shocks_report_the_size_of_each_change() -> None:
    """The manifest names the target; ``applied_shocks`` says by how much."""
    report = apply_scenario(_up_25(), _market(), AS_OF).report
    target = {"kind": "curve", "curve_kind": "discount", "curve_id": "USD-OIS"}
    assert report.changes["market_targets"] == [target]
    assert len(report.applied_shocks) == 1
    shock = report.applied_shocks[0]
    assert shock["applies_to"] == {"scope": "market", "target": target}
    assert shock["shock"]["kind"] == "uniform"
    assert shock["shock"]["unit"] == "bp"
    assert "level_change" not in shock
    # The recorded size is the operation's own request.
    assert shock["shock"]["value"] == 25.0

    # Nothing applied -> nothing listed.
    missing = ScenarioSpec("eq", [OperationSpec.equity_price_pct(["MISSING"], -10.0)])
    with pytest.raises(KeyError, match="MISSING"):
        apply_scenario(missing, _market(), AS_OF)
    noop = apply_scenario(ScenarioSpec("noop", []), _market(), AS_OF)
    assert noop.report.applied_shocks == []
    assert int(noop.report.to_pandas().loc[0, "shock_count"]) == 0


def test_application_result_json_roundtrip_and_pickle() -> None:
    result = apply_scenario(_up_25(), _market(), AS_OF)
    restored = ApplicationResult.from_json(result.to_json())
    assert restored.report.to_json() == result.report.to_json()
    assert restored.market.to_json() == result.market.to_json()
    unpickled = pickle.loads(pickle.dumps(result))  # noqa: S301
    assert unpickled.report.operations_applied == result.report.operations_applied


def test_application_result_preserves_statement_node_order_and_contract() -> None:
    builder = ModelBuilder("statement")
    builder.periods("2025Q1..Q1", None)
    builder.value("z", [("2025Q1", 2.0)])
    builder.value("a", [("2025Q1", 1.0)])
    result = apply_scenario(ScenarioSpec("noop", []), _market(), AS_OF, builder.build())
    encoded = result.to_json()
    assert list(json.loads(encoded)["model"]["nodes"]) == ["z", "a"]
    restored = ApplicationResult.from_json(encoded)
    assert restored.model is not None
    assert restored.model.node_ids() == ["z", "a"]

    duplicate = encoded.replace('"id":"statement"', '"id":"statement","id":"other"', 1)
    assert duplicate != encoded
    with pytest.raises(ContractValidationError) as raised:
        ApplicationResult.from_json(duplicate)
    assert raised.value.report["diagnostics"][0]["pointer"] == "/id"


# ---------------------------------------------------------------------------
# Horizon analysis
# ---------------------------------------------------------------------------


def _assert_wasm_horizon_summary(result: HorizonResult) -> None:
    # Offline 50-digit decimal discounting of USD 1M at ACT/360 for 181 days.
    # Hagan–West factors, a 31-day roll and +25 bp on the remaining 150 days.
    assert result.initial_value == pytest.approx(999_876.5946955216, abs=1e-8)
    assert result.terminal_value == pytest.approx(1_002_266.2667288688, abs=1e-8)
    assert result.attribution.total_pnl == pytest.approx(2_389.6720333472, abs=1e-8)
    assert result.total_return == pytest.approx(0.0023899669679482228, abs=1e-12)
    assert result.annualized_return == pytest.approx(0.028505070795274978, abs=1e-12)
    assert result.factor_contribution("carry") == pytest.approx(0.0034203488888837974, abs=1e-12)


def test_compute_horizon_return_typed_inputs_and_result_surface() -> None:
    spec = ScenarioSpec(
        "hold_1m_up25",
        [
            OperationSpec.time_roll_forward(
                "1M",
                True,
                "calendar_days",
                {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
            ),
            OperationSpec.curve_parallel_bp(CurveKind.DISCOUNT, "USD-OIS", 25.0),
        ],
    )
    result = compute_horizon_return(
        _deposit_json(),
        _market(),
        AS_OF,
        spec,
        controls=_PARALLEL_HORIZON,
    )
    from_json = compute_horizon_return(
        _deposit_json(),
        _market(),
        date(2025, 1, 15),
        ScenarioSpec.from_json(spec.to_json()),
        controls=_PARALLEL_HORIZON,
    )
    assert isinstance(result, HorizonResult)
    assert result.to_json() == from_json.to_json()
    payload = json.loads(result.to_json())
    assert payload["summary"]["total_return"] == result.total_return
    assert payload["summary"]["annualized_return"] == result.annualized_return
    assert set(payload["summary"]["factor_contributions"]) == {
        "carry",
        "rates_curves",
        "credit_curves",
        "inflation_curves",
        "correlations",
        "fx",
        "volatility",
        "market_scalars",
        "model_parameters",
    }
    for factor, contribution in payload["summary"]["factor_contributions"].items():
        assert contribution == result.factor_contribution(factor)
    assert result.currency == "USD"
    assert result.horizon_days == 31
    assert result.annualized_return is not None
    _assert_wasm_horizon_summary(result)
    assert isinstance(result.scenario_report, ApplicationReport)
    assert result.scenario_report.user_operations == 2
    assert result.warnings == result.scenario_report.warnings
    assert "total_return" in result.to_pandas().columns
    assert "total_return_pct" not in result.to_pandas().columns
    assert "total_return" in result.to_polars().columns
    assert "total_return" in result.to_arrow().column_names()
    assert result.explain().startswith("Horizon Total Return:")
    assert repr(result).startswith("HorizonResult(total_return=")
    assert result._repr_html_() is not None
    assert HorizonResult.from_json(result.to_json()).to_json() == result.to_json()
    assert pickle.loads(pickle.dumps(result)).to_json() == result.to_json()  # noqa: S301 - own result


def test_horizon_json_uses_null_for_undefined_derived_returns() -> None:
    result = compute_horizon_return(
        _deposit_json(),
        _market(),
        "2025-08-15",
        ScenarioSpec("matured", []),
        controls=_PARALLEL_HORIZON,
    )
    payload = json.loads(result.to_json())
    assert result.initial_value == 0
    assert result.total_return is None
    assert result.annualized_return is None
    assert result.factor_contribution("carry") is None
    assert result.explain().startswith("Horizon Total Return: unavailable")
    assert repr(result).startswith("HorizonResult(total_return=None,")
    for table in (result.to_pyarrow(), HorizonResult.compare([result]).to_pyarrow()):
        assert table["total_pnl"].to_pylist() == [0.0]
        assert table["total_return"].to_pylist() == [None]
        assert table["annualized_return"].to_pylist() == [None]
        assert table["carry_contribution"].to_pylist() == [None]
        assert table["cross_factor_contribution"].to_pylist() == [None]
        assert table["residual_contribution"].to_pylist() == [None]
        assert table["fx_translation_contribution"].to_pylist() == [None]
        assert table["fx_translation_active"].to_pylist() == [False]
    assert payload["summary"]["total_return"] is None
    assert payload["summary"]["annualized_return"] is None
    assert all(value is None for value in payload["summary"]["factor_contributions"].values())
    assert HorizonResult.from_json(result.to_json()).to_json() == result.to_json()


# Every attribution method in its AttributionMethod wire form.
HORIZON_METHODS = [
    ("parallel", 1.0, 0.001),
    ({"waterfall": default_waterfall_order()}, 0.01, 0.00001),
    ("metrics_based", 10.0, 0.01),
    ({"taylor": {}}, 10.0, 0.05),
]


@pytest.mark.parametrize(
    ("method", "residual_abs", "residual_fraction"),
    HORIZON_METHODS,
    ids=["parallel", "waterfall", "metrics_based", "taylor"],
)
@pytest.mark.parametrize("instrument_kind", ["deposit", "bond"])
def test_horizon_methods_support_standard_fixed_income_instruments(
    method: str, residual_abs: float, residual_fraction: float, instrument_kind: str
) -> None:
    instrument = (
        make_fixed_bond("HORIZON-BOND", Money(100.0, "USD"), 0.05, "2024-01-01", "2034-01-01", "none", "USD-OIS")
        if instrument_kind == "bond"
        else _deposit_json()
    )
    result = compute_horizon_return(
        instrument,
        _market(),
        AS_OF,
        _up_25(),
        controls={
            "method": method,
            "execution_policy": "parallel",
            "full_cross_attribution": False,
            "residual_abs": residual_abs,
            "residual_fraction": residual_fraction,
        },
    )
    # Independent USD Hagan-West worksheet, ACT/365F, parallel +25 bp.
    # Deposit redemption is 1,020,111.111111. The bond has 18 remaining
    # coupons of 2.50 with USNY-adjusted payment dates and par on January 3, 2034 (observed holiday).
    # Compare money to 1e-8 and decimal returns to 1e-12 for binary roundoff.
    initial, terminal, total_return = {
        "deposit": (999876.5946955216, 998637.7897049492, -0.0012389578845474428),
        "bond": (105.23142518056902, 103.31226140932581, -0.018237553734068213),
    }[instrument_kind]
    assert result.initial_value == pytest.approx(initial, abs=1e-8)
    assert result.terminal_value == pytest.approx(terminal, abs=1e-8)
    assert result.currency == "USD"
    assert result.total_return == pytest.approx(total_return, abs=1e-12)
    payload = json.loads(result.to_json())
    assert payload["summary"]["total_return"] == result.total_return
    assert payload["summary"]["annualized_return"] is None
    assert all(
        value is not None and math.isfinite(value) for value in payload["summary"]["factor_contributions"].values()
    )


@pytest.mark.parametrize(
    ("method", "residual_abs", "residual_fraction"),
    HORIZON_METHODS,
    ids=["parallel", "waterfall", "metrics_based", "taylor"],
)
@pytest.mark.parametrize(
    ("issue_date", "after_release"),
    [("2025-01-02", False), ("2025-01-03", False), ("2025-01-02", True), ("2025-01-06", False), ("2025-01-06", True)],
)
def test_floating_horizons_preserve_opening_and_crossed_fixings(
    method: str, residual_abs: float, residual_fraction: float, issue_date: str, after_release: bool
) -> None:
    origin = "2025-01-02"
    market = MarketContext()
    market.insert(
        DiscountCurve(
            "USD-OIS",
            origin,
            [(0.0, 1.0), (1.0, 0.95), (2.0, 0.9)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    market.insert(projection_curve("USD-SOFR-3M", origin, [(2.0, 0.03)]))
    if after_release:
        market = market.with_published_fixings(origin, ["USD-SOFR-3M"])
    history = [(origin, 0.075)] if after_release else []
    market.insert_fixing("USD-SOFR-3M", ScalarTimeSeries("FIXING:USD-SOFR-3M", history, "step", "error", "USD"))
    # This contract resets on the accrual start. Supply its terms directly
    # to the validating instrument loader because the standard USD preset
    # would fix two business days earlier, outside the roll window.
    instrument = Bond.from_json(
        json.dumps({
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "bond",
                "spec": {
                    "id": "HORIZON-FRN",
                    "notional": {"amount": "1000000", "currency": "USD"},
                    "issue_date": issue_date,
                    "maturity": "2026-01-03",
                    "discount_curve_id": "USD-OIS",
                    "quote_compounding": {"periodic": 4},
                    "settlement_days": 2 if issue_date == "2025-01-06" else 1,
                    "settlement_calendar_id": "usny",
                    "attributes": {},
                    "cashflow_spec": {
                        "floating": {
                            "coupon_type": "cash",
                            "schedule": {
                                "frequency": {"count": 3, "unit": "months"},
                                "day_count": "act_360",
                                "calendar_id": "usny",
                                "stub": "short_front",
                                "business_day_convention": "modified_following",
                                "grid": "natural",
                                "payment_lag_days": 0,
                                "adjust_accrual_dates": False,
                            },
                            "rate_spec": {
                                "index_id": "USD-SOFR-3M",
                                "forward_curve_id": "USD-SOFR-3M",
                                "spread_bp": "150",
                                "gearing": "1",
                                "gearing_includes_spread": True,
                                "compounding": "simple",
                                "reset_lag_days": 0,
                            },
                        }
                    },
                },
            },
        })
    )
    instrument_before = instrument.to_json()
    market_before = market.to_json()
    scenario = ScenarioSpec(
        "crossed-reset",
        [
            OperationSpec.time_roll_forward(
                "4D",
                False,
                "calendar_days",
                {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
            )
        ],
    )
    opening = price_instrument(instrument, market, origin).value
    rolled = apply_scenario(scenario, market, origin, instruments=[instrument])
    assert rolled.instruments is not None
    series = next(
        series for series in json.loads(rolled.market.to_json())["series"] if series["id"] == "FIXING:USD-SOFR-3M"
    )
    assert dict(series["observations"]) == dict(history)
    observations = dict(series["observations"])
    for row in series.get("model_fixings", []):
        assert row["index_id"] == "USD-SOFR-3M"
        assert row["source"] == "USD-SOFR-3M"
        assert row["as_of"] == origin
        assert row["date"] not in observations
        observations[row["date"]] = row["value"]
    # Independent SOFR calendar and ACT/360 reset projections. The Jan 2
    # fixing spans 91 days and the Jan 3 and Jan 6 fixings span 90 days.
    # Total returns include the one-day Jan 3 short first coupon on the
    # Jan 2 issue. It pays 125.3167724463 USD projected or 250 USD fixed.
    expected_fixings, initial, terminal, total_return = {
        ("2025-01-02", False): (
            {"2025-01-02": 0.03011403808066794, "2025-01-03": 0.03011278177813576},
            994_014.0807485277,
            994_440.0648004062,
            0.0005546207392854718,
        ),
        ("2025-01-02", True): (
            {"2025-01-02": 0.075, "2025-01-03": 0.03011278177813576},
            994_138.7466924888,
            994_440.0648004062,
            0.0005545685748107321,
        ),
        ("2025-01-03", False): (
            {"2025-01-03": 0.03011278177813576},
            993_888.7813474961,
            994_440.0648004062,
            0.0005546731820060824,
        ),
        ("2025-01-06", False): ({}, 993_517.5582920076, 994_068.6358374443, 0.0005546731820060824),
        ("2025-01-06", True): (
            {"2025-01-02": 0.075, "2025-01-06": 0.03011278177813576},
            993_517.5582920076,
            994_068.6358374443,
            0.0005546731820060824,
        ),
    }[issue_date, after_release]
    assert observations == pytest.approx(expected_fixings, abs=1e-14)
    closing = price_instrument(rolled.instruments[0], rolled.market, rolled.report.time_roll["new_date"]).value

    result = compute_horizon_return(
        instrument,
        market,
        origin,
        scenario,
        controls={
            "method": method,
            "execution_policy": "parallel",
            "full_cross_attribution": False,
            "residual_abs": residual_abs,
            "residual_fraction": residual_fraction,
        },
    )
    payload = json.loads(result.to_json())
    assert payload["initial_value"] == json.loads(opening.to_json())
    assert payload["terminal_value"] == json.loads(closing.to_json())
    # Independently discounted USD coupons and principal on Federal Reserve
    # dates, Hagan–West interpolation and a four-day conditional roll.
    assert result.initial_value == pytest.approx(initial, abs=1e-8)
    assert result.terminal_value == pytest.approx(terminal, abs=1e-8)
    assert result.total_return == pytest.approx(total_return, abs=1e-12)
    assert result.horizon_days == 4
    assert result.warnings == []
    assert not any("theta factor failed" in note for note in payload["attribution"]["meta"]["notes"])
    assert instrument.to_json() == instrument_before
    assert market.to_json() == market_before

    # A realized closing quote can differ from the opening projection used under carry.
    if method == "parallel" and issue_date == "2025-01-03":
        from finstack_quant.attribution import AttributionInputs, attribute_pnl

        realized = MarketContext.from_json(rolled.market.to_json())
        realized.insert_fixing(
            "USD-SOFR-3M", ScalarTimeSeries("FIXING:USD-SOFR-3M", [(issue_date, 0.075)], "step", "error", "USD")
        )
        horizon = rolled.report.time_roll["new_date"]
        realized_close = price_instrument(instrument, realized, horizon).value.amount
        observed = attribute_pnl(
            instrument,
            AttributionInputs(market_t0=market, market_t1=realized, as_of_t0=origin, as_of_t1=horizon, method=method),
        )
        scenario_pnl = payload["attribution"]
        # Independent QuantLib SOFR dates and Decimal cashflows. The four
        # ACT/360 coupons span 90, 91, 92 and 92 days with 150 bp spread.
        # The realized 7.5% replaces the 3.0112781778% first projection.
        assert realized_close == pytest.approx(1_005_527.2194319164, abs=1e-8)
        assert float(scenario_pnl["carry"]["amount"]) == pytest.approx(551.2834529101, abs=1e-8)
        assert observed.carry == pytest.approx(551.2834529101, abs=1e-8)
        assert float(scenario_pnl["rates_curves_pnl"]["amount"]) == 0.0
        assert observed.rates_curves_pnl == pytest.approx(11_087.15463151026, abs=1e-8)


def test_compute_horizon_return_config_and_method_handling() -> None:
    spec = _up_25()
    default = compute_horizon_return(
        _deposit_json(),
        _market(),
        AS_OF,
        spec,
        controls=_PARALLEL_HORIZON,
    )
    with_config = compute_horizon_return(
        _deposit_json(),
        _market(),
        AS_OF,
        spec,
        controls=_PARALLEL_HORIZON,
        config=FinstackConfig(),
    )
    with_json_config = compute_horizon_return(
        _deposit_json(),
        _market(),
        AS_OF,
        spec,
        controls=_PARALLEL_HORIZON,
        config=FinstackConfig.from_json(FinstackConfig().to_json()),
    )
    # A 25 bp continuous rate move on the 181-day ACT/365F claim.
    for result in (default, with_config, with_json_config):
        assert result.total_return == pytest.approx(-0.001238957884547443, abs=1e-12)
    explicit = compute_horizon_return(
        _deposit_json(),
        _market(),
        AS_OF,
        spec,
        controls=_PARALLEL_HORIZON,
    )
    optional_nulls = compute_horizon_return(
        _deposit_json(),
        _market(),
        AS_OF,
        spec,
        controls={**_PARALLEL_HORIZON, "model": None, "calendar_id": None},
    )
    assert explicit.to_json() == default.to_json() == optional_nulls.to_json()
    for elected in (explicit, optional_nulls):
        assert elected.total_return == pytest.approx(-0.001238957884547443, abs=1e-12)
        assert elected.controls["method"] == "parallel"
        assert elected.controls["execution_policy"] == "parallel"
        assert elected.controls["full_cross_attribution"] is False
        assert elected.controls["residual_abs"] == 1.0
        assert elected.controls["residual_fraction"] == 0.001
    # SCENARIOS-015 §3 requires the caller to elect the method and limits.
    # Only the model and calendar overrides above are optional.
    with pytest.raises(TypeError, match="controls"):
        compute_horizon_return(_deposit_json(), _market(), AS_OF, spec)
    with pytest.raises(TypeError):
        compute_horizon_return(_deposit_json(), _market(), AS_OF, spec, controls=None)
    for field in ("method", "execution_policy", "full_cross_attribution", "residual_abs", "residual_fraction"):
        absent = _PARALLEL_HORIZON.copy()
        del absent[field]
        with pytest.raises(ValueError, match=field):
            compute_horizon_return(_deposit_json(), _market(), AS_OF, spec, controls=absent)
        with pytest.raises(ValueError, match="invalid HorizonControls"):
            compute_horizon_return(_deposit_json(), _market(), AS_OF, spec, controls={**absent, field: None})
    with pytest.raises(ValueError, match="bogus"):
        compute_horizon_return(
            _deposit_json(),
            _market(),
            AS_OF,
            spec,
            controls={
                "method": "bogus",
                "execution_policy": "parallel",
                "full_cross_attribution": False,
                "residual_abs": 1,
                "residual_fraction": 0.001,
            },
        )
    with pytest.raises(KeyError, match="not-a-calendar"):
        compute_horizon_return(
            _deposit_json(),
            _market(),
            AS_OF,
            spec,
            controls={
                "method": "parallel",
                "execution_policy": "parallel",
                "full_cross_attribution": False,
                "residual_abs": 1,
                "residual_fraction": 0.001,
                "calendar_id": "not-a-calendar",
            },
        )


def test_equity_quote_shock_reaches_the_share_position() -> None:
    from finstack_quant.valuations.instruments import Equity

    instrument = Equity.example()
    market = MarketContext().insert_equity_quote("AAPL-SPOT", 100.0, "USD")
    scenario = ScenarioSpec("selloff", [OperationSpec.equity_price_pct(["AAPL-SPOT"], -20.0)])
    result = apply_scenario(scenario, market, AS_OF)

    # The example holds 100 AAPL shares at USD 100 before the selloff and USD 80 after.
    assert result.market.get_price("AAPL-SPOT") == 80.0
    assert price_instrument(instrument, market, AS_OF).value == Money(10_000, "USD")
    assert price_instrument(instrument, result.market, AS_OF).value == Money(8_000, "USD")


def test_scenario_attribution_accepts_method_labels_without_json() -> None:
    from finstack_quant.portfolio import Portfolio, attribute_scenario_pnl
    from finstack_quant.valuations.instruments import Equity

    instrument = Equity.example()
    market = MarketContext()
    market.insert_price(instrument.spot_id, 100.0, "USD")
    scenario = ScenarioSpec("base", [])
    portfolio = Portfolio.builder("base", "USD", AS_OF).build()

    with Profile() as calls:
        horizon = compute_horizon_return(
            instrument,
            market,
            AS_OF,
            scenario,
            controls=_PARALLEL_HORIZON,
        )
        pnl = attribute_scenario_pnl(portfolio, scenario, market, method="parallel")

    assert json.dumps.__code__ not in {entry.code for entry in calls.getstats()}
    assert horizon.total_return == 0.0
    assert pnl.total_pnl.amount == 0.0


@pytest.mark.parametrize(
    ("fx_change", "close", "pnl", "total", "annualized"),
    [(-22.0, -120.0, -220.0, -2.2, None), (-10.0, 0.0, -100.0, -1.0, -1.0)],
)
def test_horizon_annualization_preserves_losses_beyond_initial_capital(
    fx_change: float, close: float, pnl: float, total: float, annualized: float | None
) -> None:
    from finstack_quant.core.currency import Currency
    from finstack_quant.core.market_data import FxMatrix
    from finstack_quant.valuations.instruments import FxForward

    # Buy EUR 800 for USD 900. With both rates zero, the received leg
    # starts at USD 1,000 and ends at USD 780 or USD 900 after a year.
    fx = FxMatrix(None)
    fx.set_quotes([(Currency("EUR"), Currency("USD"), 1.25)])
    market = MarketContext()
    market.insert_fx(fx)
    market.insert(DiscountCurve.flat("USD-OIS", date.fromisoformat(AS_OF), 0.0, "act_365f"))
    market.insert(DiscountCurve.flat("EUR-OIS", date.fromisoformat(AS_OF), 0.0, "act_365f"))
    forward = (
        FxForward
        .builder()
        .id("EURUSD")
        .spot_basis({"type": "cash"})
        .base_currency("EUR")
        .quote_currency("USD")
        .maturity("2027-01-15")
        .notional(Money(800, "EUR"))
        .contract_rate(1.125)
        .domestic_discount_curve_id("USD-OIS")
        .foreign_discount_curve_id("EUR-OIS")
        .build()
    )
    scenario = ScenarioSpec(
        "fall",
        [
            OperationSpec.time_roll_forward(
                "1Y",
                True,
                "calendar_days",
                {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
            ),
            OperationSpec.market_fx_pct("EUR", "USD", fx_change, "cashflow_date"),
        ],
    )
    loss = compute_horizon_return(
        forward,
        market,
        AS_OF,
        scenario,
        controls=_PARALLEL_HORIZON,
    )
    assert loss.horizon_days == 365
    assert loss.initial_value == 100.0
    assert loss.terminal_value == pytest.approx(close, abs=1e-12)
    assert loss.attribution.total_pnl == pytest.approx(pnl, abs=1e-12)
    assert loss.total_return == pytest.approx(total, abs=1e-12)
    assert loss.annualized_return == annualized

    # The displayed USD -120 is the independent price control above. Replacing
    # the exact FX mark with that rounded amount breaks ledger reconciliation.
    incoming = json.loads(loss.to_json())
    if fx_change == -22.0:
        rounded = {"amount": "-120.0", "currency": "USD"}
        forged = {**incoming, "terminal_value": rounded}
        with pytest.raises(ValueError, match="horizon holder marks and cash do not reconcile"):
            HorizonResult.from_json(json.dumps(forged))
    forged = {**incoming, "initial_value": {"amount": "0", "currency": "USD"}}
    with pytest.raises(ValueError, match="horizon holder marks and cash do not reconcile"):
        HorizonResult.from_json(json.dumps(forged))

    # A stale display projection cannot override a fully reconciled report.
    incoming["summary"] = {"total_return": 0.0, "annualized_return": 0.0}
    restored = HorizonResult.from_json(json.dumps(incoming))
    assert restored.total_return == pytest.approx(total, abs=1e-12)
    assert restored.annualized_return == annualized
    summary = json.loads(restored.to_json())["summary"]
    assert summary["total_return"] == pytest.approx(total, abs=1e-12)
    assert summary["annualized_return"] == annualized
    assert restored.terminal_value == pytest.approx(close, abs=1e-12)
    assert restored.attribution.total_pnl == pytest.approx(pnl, abs=1e-12)
    assert restored.factor_contribution("fx") == pytest.approx(total, abs=1e-12)
    assert summary["factor_contributions"]["fx"] == pytest.approx(total, abs=1e-12)
    table = restored.to_pyarrow()
    assert table["total_pnl"][0].as_py() == pytest.approx(pnl, abs=1e-12)
    assert table["total_return"][0].as_py() == pytest.approx(total, abs=1e-12)
    assert table["annualized_return"][0].as_py() == annualized
    assert table["fx_contribution"][0].as_py() == pytest.approx(total, abs=1e-12)


def test_compute_horizon_return_rejects_instrument_scoped_operations() -> None:
    spec = ScenarioSpec("px", [OperationSpec.instrument_price_pct_by_type(["bond"], -5.0)])
    with pytest.raises(ValueError, match="HorizonAnalysis"):
        compute_horizon_return(
            _deposit_json(),
            _market(),
            AS_OF,
            spec,
            controls=_PARALLEL_HORIZON,
        )


def test_compute_horizon_return_missing_curve_is_key_error() -> None:
    spec = ScenarioSpec("missing", [OperationSpec.curve_parallel_bp("discount", "NOPE", 1.0)])
    with pytest.raises(KeyError):
        compute_horizon_return(
            _deposit_json(),
            _market(),
            AS_OF,
            spec,
            controls=_PARALLEL_HORIZON,
        )


# ---------------------------------------------------------------------------
# Spec ergonomics
# ---------------------------------------------------------------------------


def test_enum_wrappers_construct_from_labels_and_hash() -> None:
    assert CurveKind.from_name("par_cds") == CurveKind.PAR_CDS
    assert TenorMatchMode.from_name("interpolate") == TenorMatchMode.INTERPOLATE
    assert TimeRollMode.from_name("calendar_days") == TimeRollMode.CALENDAR_DAYS
    assert Compounding("semi_annual") == Compounding.semi_annual()
    assert {CurveKind.from_name("discount"): 1}[CurveKind.DISCOUNT] == 1
    with pytest.raises(ValueError, match="zero"):
        CurveKind.from_name("zero")
    with pytest.raises(ValueError, match="whenever"):
        OperationSpec.time_roll_forward(
            "1M", True, "whenever", {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []}
        )


def test_operation_spec_equality_repr_and_validation() -> None:
    op = OperationSpec.curve_parallel_bp("discount", "USD-OIS", 25.0)
    assert op == OperationSpec.curve_parallel_bp(CurveKind.DISCOUNT, "USD-OIS", 25.0)
    assert op != OperationSpec.curve_parallel_bp("discount", "USD-OIS", 10.0)
    assert op == OperationSpec.from_json(op.to_json())
    text = repr(op)
    assert text.startswith("OperationSpec(")
    assert 'kind="curve_parallel_bp"' in text
    assert 'curve_id="USD-OIS"' in text
    assert "bp=25.0" in text
    op.validate()
    with pytest.raises(ValueError, match="curve_id"):
        OperationSpec.curve_parallel_bp("discount", "", 25.0).validate()
    assert not op.requires_instruments()
    assert OperationSpec.time_roll_forward(
        "1M",
        True,
        "weekends_only_modified_following",
        {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
    ).requires_instruments()
    assert not OperationSpec.time_roll_forward(
        "1M",
        True,
        "weekends_only_modified_following",
        {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
    ).mutates_instruments()


def test_parallel_bp_many_expands_curve_ids() -> None:
    ops = parallel_bp_many("discount", ["USD-OIS", "EUR-OIS"], 25.0)
    assert isinstance(ops, list)
    assert len(ops) == 2
    assert all(isinstance(op, OperationSpec) for op in ops)
    assert [json.loads(o.to_json())["curve_id"] for o in ops] == ["USD-OIS", "EUR-OIS"]
    with pytest.raises(TypeError, match="curve_id"):
        OperationSpec.curve_parallel_bp("discount", 5, 25.0)
    with pytest.raises(TypeError, match="curve_id"):
        OperationSpec.curve_parallel_bp("discount", ["USD-OIS"], 25.0)
    assert parallel_bp_many(CurveKind.DISCOUNT, [], 25.0) == []


def test_attr_operations_accept_mapping_or_pairs() -> None:
    from_mapping = OperationSpec.instrument_price_pct_by_attr({"sector": "tech", "rating": "BBB"}, -5.0)
    from_pairs = OperationSpec.instrument_price_pct_by_attr([("sector", "tech"), ("rating", "BBB")], -5.0)
    assert from_mapping == from_pairs
    assert OperationSpec.instrument_spread_bp_by_attr({"sector": "tech"}, 20.0).kind == ("instrument_spread_bp_by_attr")


def test_hierarchy_target_pyclass_roundtrip() -> None:
    tag_filter = {
        "predicates": [
            {"equals": {"key": "sector", "value": "financials"}},
            {"in": {"key": "rating", "values": ["A", "BBB"]}},
            {"exists": {"key": "region"}},
        ]
    }
    target = HierarchyTarget(["Credit", "US"], tag_filter)
    assert target.path == ["Credit", "US"]
    assert target.tag_filter == tag_filter
    assert HierarchyTarget(target.path, target.tag_filter) == target
    assert HierarchyTarget.from_json(target.to_json()) == target
    typed = OperationSpec.hierarchy_curve_parallel_bp("par_cds", target, 50.0, "USD-OIS")
    from_json = OperationSpec.hierarchy_curve_parallel_bp(
        CurveKind.PAR_CDS, HierarchyTarget.from_json(target.to_json()), 50.0, "USD-OIS"
    )
    assert typed == from_json
    assert OperationSpec.hierarchy_equity_price_pct(HierarchyTarget(["Equity"]), -5.0).kind == (
        "hierarchy_equity_price_pct"
    )
    with pytest.raises(ValueError, match="validation failed"):
        HierarchyTarget.from_json("{bad")
    with pytest.raises(TypeError, match="HierarchyTarget"):
        OperationSpec.hierarchy_equity_price_pct(target.to_json(), -5.0)


def test_one_tag_filter_shocks_every_matching_curve_of_an_existing_market() -> None:
    families = {"USD-OIS": "discount_curve", "USD-SOFR": "forward_curve", "EUR-OIS": "discount_curve"}
    curves = [
        DiscountCurve.flat("USD-OIS", AS_OF, 0.04, "act_365f"),
        ForwardCurve.from_zero_rates(
            "USD-SOFR",
            AS_OF,
            [(1.0, 0.04), (5.0, 0.04)],
            "continuous",
            day_count="act_365f",
            interp="log_linear",
            extrapolation="extend",
        ),
        DiscountCurve.flat("EUR-OIS", AS_OF, 0.04, "act_365f"),
    ]
    market = MarketContext()
    for curve in curves:
        market.insert(curve)
    usd = HierarchyTarget(["Rates"], {"predicates": [{"equals": {"key": "currency", "value": "USD"}}]})
    spec = ScenarioSpec(
        "usd-up-50",
        [
            OperationSpec.hierarchy_curve_parallel_bp("discount", usd, 50.0),
            OperationSpec.hierarchy_curve_parallel_bp("forward", usd, 50.0),
        ],
    )
    with pytest.raises(ValueError, match="no hierarchy attached"):
        apply_scenario(spec, market, AS_OF)

    tagged_curves = [
        {
            "name": curve_id,
            "node": {
                "tags": {"currency": curve_id[:3]},
                "targets": [{"kind": family, "id": curve_id}],
            },
        }
        for curve_id, family in families.items()
    ]
    market.set_hierarchy({"roots": [{"name": "Rates", "node": {"children": tagged_curves}}]})
    result = apply_scenario(spec, market, AS_OF)
    shocks = result.report.to_shocks_table().to_records()
    assert [(row["target_id"], row["value"], row["unit"]) for row in shocks] == [
        ("USD-OIS", 50.0, "bp"),
        ("USD-SOFR", 50.0, "bp"),
    ]
    # One-year factors at 4.5% and 4% continuously compounded: exp(-0.045) and exp(-0.04).
    assert result.market.get_discount("USD-OIS").df(1.0) == pytest.approx(0.9559974818331, abs=1e-12)
    assert result.market.get_forward("USD-SOFR").df(1.0) == pytest.approx(0.9559974818331, abs=1e-12)
    assert result.market.get_discount("EUR-OIS").df(1.0) == pytest.approx(0.9607894391523232, abs=1e-12)
    assert result.market.hierarchy == market.hierarchy


def test_rate_binding_spec_equality_and_validation() -> None:
    binding = RateBindingSpec(
        "rate",
        {"kind": "discount", "curve_id": "USD-OIS"},
        "2025-01-01",
        "2026-01-01",
        day_count=DayCount.ACT_365F,
        compounding="periodic(1)",
    )
    assert binding == RateBindingSpec(
        "rate",
        {"kind": "discount", "curve_id": "USD-OIS"},
        "2025-01-01",
        "2026-01-01",
        day_count=DayCount.ACT_365F,
        compounding=Compounding("periodic(1)"),
    )
    assert binding == RateBindingSpec.from_json(binding.to_json())
    binding.validate()
    with pytest.raises(ValueError, match="unknown field"):
        RateBindingSpec.from_json('{"node_id":"rate","tenor":"soon"}')
    with pytest.raises(ValueError, match="start must precede end"):
        RateBindingSpec(
            "rate", {"kind": "discount", "curve_id": "USD-OIS"}, "2026-01-01", "2025-01-01", "simple", DayCount.ACT_365F
        ).validate()
    with pytest.raises(ValueError, match="unknown compounding"):
        RateBindingSpec(
            "rate",
            {"kind": "discount", "curve_id": "USD-OIS"},
            "2025-01-01",
            "2026-01-01",
            day_count=DayCount.ACT_365F,
            compounding="hourly",
        )


@pytest.mark.parametrize("with_model", [False, True])
def test_shocked_instrument_copies_survive_result_round_trips(with_model: bool) -> None:
    original = Bond.example()
    before = original.to_json()
    scenario = ScenarioSpec("losses", [OperationSpec.instrument_price_pct_by_type(["bond"], -60.0)] * 2)
    if with_model:
        result = apply_scenario(
            scenario,
            _market(),
            AS_OF,
            FinancialModelSpec.from_json(
                json.dumps({
                    "schema_version": 1,
                    "id": "m",
                    "periods": {
                        "calendar": "gregorian",
                        "periods": [{"id": "2025Q1", "start": "2025-01-01", "end": "2025-04-01", "is_actual": False}],
                    },
                    "nodes": {"x": {"node_id": "x", "node_type": "value", "value_type": {"type": "scalar"}}},
                })
            ),
            instruments=[original],
        )
    else:
        result = apply_scenario(scenario, _market(), AS_OF, instruments=[original])
    assert original.to_json() == before
    for restored in [result, ApplicationResult.from_json(result.to_json()), pickle.loads(pickle.dumps(result))]:  # noqa: S301 - own serialized result
        assert restored.instruments is not None
        assert len(restored.instruments) == 1
        payload = restored.instruments[0]
        assert isinstance(payload, dict)
        shock = payload["instrument"]["spec"]["scenario_pricing_overrides"]["scenario_price_shock_decimal"]
        assert shock == pytest.approx(-0.84, abs=1e-14)
        # Two -60% actions leave 40% and then 16% of the original mark.
        # Compare decimal overrides within the existing binary64 budget.
        first, second = restored.report.applied_shocks
        (first_row,) = first["applies_to"]["overrides"]
        (second_row,) = second["applies_to"]["overrides"]
        assert first_row["parameter"] == "price_decimal"
        assert first_row["root_index"] == 0
        assert first_row["leg_path"] == []
        assert first_row["before"] is None
        assert first_row["after"] == pytest.approx(-0.60, abs=1e-14)
        assert second_row["before"] == pytest.approx(-0.60, abs=1e-14)
        assert second_row["after"] == pytest.approx(-0.84, abs=1e-14)
        next_result = apply_scenario(
            ScenarioSpec("half", [OperationSpec.instrument_price_pct_by_type(["bond"], -50.0)]),
            _market(),
            AS_OF,
            instruments=restored.instruments,
        )
        assert next_result.instruments is not None
        next_shock = next_result.instruments[0]["instrument"]["spec"]["scenario_pricing_overrides"][
            "scenario_price_shock_decimal"
        ]
        assert next_shock == pytest.approx(-0.92, abs=1e-14)
    # Merging two losses into one action forges a second replacement of the same root.
    merged = json.loads(result.report.to_json())
    merged["actions"].pop()
    merged["actions"][0].update(shock_count=2, changed_effects=2)
    merged.update(user_operations=1, expanded_operations=1, changed_actions=1)
    with pytest.raises(ValueError, match="action or effect evidence"):
        ApplicationReport.from_json(json.dumps(merged))
    # The getter returns what `to_json()` writes for the field.
    assert json.loads(result.to_json())["instruments"] == result.instruments


def test_empty_inventory_is_distinct_from_absent_inventory() -> None:
    spec = ScenarioSpec("empty", [])
    assert apply_scenario(spec, _market(), AS_OF).instruments is None
    result = apply_scenario(spec, _market(), AS_OF, instruments=[])
    assert result.instruments == []
    assert ApplicationResult.from_json(result.to_json()).instruments == []


def test_annual_compounding_requires_periodic_one() -> None:
    assert Compounding.annual() == Compounding.periodic(1) == Compounding("periodic(1)")
    with pytest.raises(ValueError, match="unknown compounding"):
        Compounding("annual")
    with pytest.raises(ValueError, match="unknown variant"):
        RateBindingSpec.from_json(
            '{"node_id":"rate","source":{"kind":"discount","curve_id":"USD-OIS"},"start":"2025-01-01","end":"2026-01-01","day_count":"act_365f","compounding":"annual"}'
        )
    binding = RateBindingSpec(
        "rate",
        {"kind": "discount", "curve_id": "USD-OIS"},
        "2025-01-01",
        "2026-01-01",
        day_count=DayCount.ACT_365F,
        compounding=Compounding("periodic(1)"),
    )
    assert json.loads(binding.to_json())["compounding"] == {"periodic": 1}


def test_base_correlation_bucket_uses_percent_coordinates_and_preserves_failed_market() -> None:
    from finstack_quant.core.market_data import BaseCorrelationCurve, CreditIndexData, HazardCurve

    market = MarketContext()
    curve = BaseCorrelationCurve("CDX", [(0.07, 0.20), (3, 0.25), (7, 0.45), (10, 0.98)])
    market.insert(curve)

    def shock(buckets: list[int], points: float) -> ApplicationResult:
        return apply_scenario(
            ScenarioSpec("shock", [OperationSpec.base_corr_bucket_pts("CDX", points, buckets)]), market, AS_OF
        )

    with pytest.raises(ValueError, match="no qualified tranche binding"):
        shock([700], 0.05)
    hazard = HazardCurve.flat("CDX-HZ", AS_OF, 0.01, 0.4, "act_365f")
    binding = {
        "series": 42,
        "index_version": 1,
        "maturity": "2029-12-20",
        "market_origin": AS_OF,
        "curve_id": "CDX",
        "quote_ids": [],
        "copula_fingerprint": "sha256:6f738c110539bf59e97053345fcb0c241ab4a8213c4144ea52bd9477c065014f",
    }
    market.insert(hazard).insert_credit_index("CDX-42", CreditIndexData(125, 0.4, hazard, curve, [binding]))
    delivered = shock([700], 0.05).report.applied_shocks[0]["shock"]
    assert delivered["levels"] == [{"detachment_pct": 7.0, "before": 0.45, "after": 0.50}]
    assert delivered["bindings"] == [binding]
    assert shock([], 0.05).report.operations_applied == 0
    assert shock([700], 0.05).market.get_base_correlation("CDX").correlations == [0.20, 0.25, 0.50, 0.98]
    assert shock([], 0.05).market.get_base_correlation("CDX").correlations == [0.20, 0.25, 0.45, 0.98]
    for buckets, change in [([700, 800], 0.01), ([1000], 0.10), ([700, 700], 0.0), ([10_001], 0.0)]:
        with pytest.raises(ValueError, match=r"detachment|correlation|strike"):
            shock(buckets, change)
    assert market.get_base_correlation("CDX").correlations == [0.20, 0.25, 0.45, 0.98]


def test_explicit_composition_uses_existing_priority_and_leaves_specs_unchanged() -> None:
    from finstack_quant.scenarios import CurveKind, OperationSpec, ScenarioSpec, compose_scenarios

    later = ScenarioSpec("rates", [OperationSpec.curve_parallel_bp(CurveKind.DISCOUNT, "USD-OIS", 11.0)])
    earlier = ScenarioSpec("vol", [OperationSpec.curve_parallel_bp(CurveKind.DISCOUNT, "USD-OIS", -7.0)], priority=-1)
    snapshot = (later.to_json(), earlier.to_json())
    composed = compose_scenarios("vol+rates", [later, earlier])
    assert isinstance(composed, ScenarioSpec)
    assert composed.id == "vol+rates"
    assert composed.priority == -1
    assert [json.loads(op.to_json())["bp"] for op in composed.operations] == [-7.0, 11.0]
    with pytest.raises(TypeError):
        _ = later + earlier
    with pytest.raises(TypeError, match="result_id"):
        compose_scenarios(specs=[later, earlier])
    assert (later.to_json(), earlier.to_json()) == snapshot


def test_rate_shocks_reject_the_commodity_curve_kind() -> None:
    commodity = CurveKind.COMMODITY
    with pytest.raises(ValueError, match="commodity_curve_parallel_pct"):
        OperationSpec.curve_parallel_bp(commodity, "WTI", 15).validate()
    with pytest.raises(ValueError, match="commodity_curve_node_pct"):
        OperationSpec.curve_node_bp(commodity, "WTI", [("2Y", 15)], "interpolate").validate()
    with pytest.raises(ValueError, match="commodity_curve_parallel_pct"):
        parallel_bp_many(commodity, [], 15)


def test_scenario_attribution_keeps_contract_effects_separate_from_market_moves() -> None:
    from finstack_quant.portfolio import Portfolio, Position, attribute_scenario_pnl, scenario_pnl

    market = _market()
    original_market = market.to_json()
    book = Portfolio.builder("deposit", "USD", AS_OF).position(Position("DEP", _deposit_json(), -3)).build()
    contract = OperationSpec.instrument_price_pct_by_type(["deposit"], -5.0)
    mixed = ScenarioSpec("mixed", [*_up_25().operations, contract])
    market_only = attribute_scenario_pnl(book, _up_25(), market, method="parallel")
    both = attribute_scenario_pnl(book, mixed, market)
    assert both.revaluation.report.operations_applied == 2
    assert market_only.contract_pnl.total == 0.0
    # Independent deposit values at inception and +25 bp are
    # USD 999,876.59469552 and 998,637.78970495. Short three contracts,
    # followed by a 5% price reduction on the shifted market.
    assert both.market_attribution.total_pnl.amount == pytest.approx(3_716.41497171739, abs=1e-8)
    assert both.contract_pnl.total == pytest.approx(149_795.6684557424, abs=1e-8)
    assert both.market_attribution.total_pnl == market_only.market_attribution.total_pnl
    assert both.mark_pnl.total == pytest.approx(scenario_pnl(book, [mixed], market)[0].pnl.total)
    assert both.total_pnl.amount == pytest.approx(153_512.08342745976, abs=1e-8)
    assert market.to_json() == original_market


# ---------------------------------------------------------------------------
# Binding contract pins (scenarios audit S13: b5 and the ScenarioSpec nit)
# ---------------------------------------------------------------------------


def test_commodity_curve_node_pct_requires_explicit_match_mode() -> None:
    with pytest.raises(TypeError, match="match_mode"):
        OperationSpec.commodity_curve_node_pct("WTI", [("1Y", 5.0)])
    op = OperationSpec.commodity_curve_node_pct("WTI", [("1Y", 5.0)], "interpolate")
    assert json.loads(op.to_json())["match_mode"] == "interpolate"


def test_compute_horizon_return_unknown_calendar_raises_key_error() -> None:
    with pytest.raises(KeyError):
        compute_horizon_return(
            _deposit_json(),
            _market(),
            AS_OF,
            _up_25(),
            controls={
                "method": "parallel",
                "execution_policy": "parallel",
                "full_cross_attribution": False,
                "residual_abs": 1,
                "residual_fraction": 0.001,
                "calendar_id": "NOT-A-CALENDAR",
            },
        )


def test_scenario_spec_omitted_options_take_the_rust_defaults() -> None:
    spec = ScenarioSpec("defaults", [])
    assert (spec.priority, spec.resolution_mode) == (0, "most_specific_wins")
    explicit = ScenarioSpec("explicit", [], priority=None, resolution_mode=None)
    assert (explicit.priority, explicit.resolution_mode) == (0, "most_specific_wins")


def test_vol_surface_bucket_selects_native_tenor_and_publishes_sigma_evidence() -> None:
    from finstack_quant.core.market_data import VolSurface

    surface = VolSurface(
        "SWPN",
        [0.25, 0.5],
        [2.0, 5.0],
        [0.2, 0.3, 0.0, 0.4],
        secondary_axis="tenor",
        quote_type="normal",
        interpolation_mode="total_variance",
    )
    market = MarketContext().insert(surface)
    op = OperationSpec.vol_surface_bucket_pct("SWPN", -100.0, ["time:0.25"], {"axis": "tenor", "values": [5.0]})
    result = apply_scenario(ScenarioSpec("wipe", [op]), market, AS_OF)
    # SCENARIOS-009 selects only row 1, column 2 and leaves the existing zero intact.
    assert result.report.warnings == []
    assert result.market.get_surface("SWPN").vols == [[0.2, 0.0], [0.0, 0.4]]
    assert result.report.applied_shocks[0]["shock"]["cells"] == [
        {"expiry_years": 0.25, "secondary_value": 5.0, "before": 0.3, "after": 0.0}
    ]
    restored = ApplicationResult.from_json(result.to_json())
    assert restored.market.get_surface("SWPN").vols == [[0.2, 0.0], [0.0, 0.4]]

    wrong_axis = OperationSpec.vol_surface_bucket_pct("SWPN", 0.0, [], {"axis": "strike", "values": []})
    with pytest.raises(ValueError, match="secondary axis"):
        apply_scenario(ScenarioSpec("reject", [op, wrong_axis]), market, AS_OF)
    assert market.get_surface("SWPN").vols == [[0.2, 0.3], [0.0, 0.4]]


def test_application_result_replays_verified_market_and_build() -> None:
    """Use the fixed c2 preimage and exact USD 110 mark in report/envelope/snapshot.rs."""
    market = MarketContext()
    market.insert_price("SPX", 100.0, "USD")
    spec = ScenarioSpec("replay", [OperationSpec.equity_price_pct(["SPX"], 10.0)])
    assert spec.specification_id() == "sha256:5893189ed7a449a2ba2fa319fc5233816bb1e77ed94c0959165e47485be3df41"
    result = apply_scenario(spec, market, AS_OF, options={"replay_build_id": "release-a"})
    saved = ApplicationResult.from_json(result.to_json())
    assert saved.replay("release-a").market.get_price("SPX") == Money(110, "USD")
    with pytest.raises(ValueError, match="build"):
        saved.replay("release-b")
    with pytest.raises(ValueError, match="opening inputs"):
        apply_scenario(spec, market, AS_OF).replay("release-a")
    changed = json.loads(result.to_json())
    changed["replay"]["market"]["prices"]["SPX"]["price"]["amount"] = "101"
    with pytest.raises(ValueError, match="opening inputs"):
        ApplicationResult.from_json(json.dumps(changed))


def test_time_roll_preserves_exact_date_and_requires_explicit_calendar() -> None:
    policy = {"fixings": "preserve", "volatility": "preserve", "carry": False, "hazard_rolls": []}
    exact = ScenarioSpec("absolute", [OperationSpec.time_roll_forward("2025-07-05", False, "exact_date", policy)])
    following = ScenarioSpec("holiday", [OperationSpec.time_roll_forward("1D", False, "following", policy)])
    # 4 July 2025 was a Friday NYSE holiday. An exact Saturday is never adjusted.
    market = _market("2025-07-03")
    with pytest.raises(ValueError, match="calendar"):
        apply_scenario(following, market, "2025-07-03")
    adjusted = apply_scenario(following, market, "2025-07-03", options={"calendar_id": "nyse"})
    assert adjusted.report.time_roll is not None
    assert adjusted.report.time_roll["calendar_id"] == "nyse"
    assert adjusted.report.time_roll["new_date"] == "2025-07-07"
    assert adjusted.report.time_roll["days"] == 4
    assert adjusted.report.time_roll["coverage"]["status"] == "skipped"
    assert adjusted.report.time_roll["hazard_replays"] == []
    absolute = apply_scenario(exact, market, "2025-07-03", options={"calendar_id": "nyse"})
    assert absolute.report.time_roll is not None
    assert "calendar_id" not in absolute.report.time_roll
    assert absolute.report.time_roll["new_date"] == "2025-07-05"
    assert absolute.report.time_roll["days"] == 2
    with pytest.raises(ValueError, match="backward"):
        apply_scenario(exact, market, "2025-07-07")


def test_asset_correlation_reaches_only_the_selected_default_copula() -> None:
    from finstack_quant.valuations.instruments import StructuredCredit

    passive = StructuredCredit.example()
    active = (
        passive
        .to_builder()
        .instrument_pricing_overrides({"model_config": {"structured_credit_pool_granularity": "per_name"}})
        .stochastic_default_spec({
            "model": "copula",
            "copula_spec": {"type": "gaussian"},
            "base_cdr": 0.02,
            "correlation": 0.20,
        })
        .build()
    )
    op = OperationSpec.asset_correlation_pts(["CLO-EXAMPLE"], 0.05)
    scenario = ScenarioSpec("copula", [op])
    result = apply_scenario(scenario, _market(), AS_OF, instruments=[active])
    assert result.instruments is not None
    assert result.instruments[0]["instrument"]["spec"]["stochastic_default_spec"]["correlation"] == 0.25
    assert result.report.applied_shocks[0]["applies_to"]["overrides"] == [
        {
            "root_index": 0,
            "root_id": "CLO-EXAMPLE",
            "leg_path": [],
            "parameter": "default_copula",
            "before": 0.20,
            "after": 0.25,
        }
    ]
    with pytest.raises(ValueError, match="asset correlation shock"):
        apply_scenario(scenario, _market(), AS_OF, instruments=[passive])
    with pytest.raises(ValueError, match="duplicate asset correlation"):
        ScenarioSpec("twice", [OperationSpec.asset_correlation_pts(["CLO-EXAMPLE", "CLO-EXAMPLE"], 0.0)])


def test_point_date_fx_and_equity_delivery() -> None:
    """SCENARIOS-004 reference examples. The period-end pin overrides the 1.0 global."""
    from finstack_quant.core.market_data import FxConversionPolicy, FxMatrix

    fx = FxMatrix("USD")
    fx.set_quotes([("EUR", "USD", 1.0), ("USD", "JPY", 150.0), ("EUR", "JPY", 180.0)])
    fx.set_quote_on("EUR", "USD", AS_OF, "period_end", 1.2)
    market = MarketContext().insert_fx(fx).insert_equity_quote("A", 100.0, "USD").insert_price("B", "123.4567", "CAD")
    spec = ScenarioSpec(
        "prices",
        [
            OperationSpec.market_fx_pct("EUR", "USD", 10.0, FxConversionPolicy.PERIOD_END),
            OperationSpec.equity_price_pct(["A"], -60.0),
            OperationSpec.equity_price_pct(["A"], -60.0),
            OperationSpec.equity_price_pct(["B"], 10.0),
        ],
    )
    result = apply_scenario(spec, market, AS_OF)
    wire = json.loads(result.report.to_json())
    spot, first, second, money = [row["shock"] for row in wire["applied_shocks"]]
    assert (spot["kind"], spot["on"], spot["policy"], spot["before"], spot["after"]) == (
        "fx",
        AS_OF,
        "period_end",
        1.2,
        1.32,
    )
    (cross,) = spot["comparisons"]
    assert (cross["from"], cross["to"], cross["direct"]) == ("EUR", "JPY", 180.0)
    assert cross["outcome"]["status"] == "compared"
    assert cross["outcome"]["implied"] == 198.0
    assert cross["outcome"]["relative_difference"] == pytest.approx(0.09090909090909091, abs=1e-15)
    assert [row["kind"] for row in wire["warnings"]] == ["fx_triangulation_inconsistent"]
    assert first["after"] == {"equity_quote": {"value": 40.0, "currency": "USD"}}
    assert second["after"] == {"equity_quote": {"value": 16.0, "currency": "USD"}}
    assert money["after"] == {"price": {"amount": "135.80237", "currency": "CAD"}}
    assert result.market.get_price("A") == 16.0
    assert market.get_price("A") == 100.0
    assert ApplicationResult.from_json(result.to_json()).market.get_price("A") == 16.0


def test_price_admission_rejects_boolean_percent_missing_policy_and_unqualified_spot() -> None:
    with pytest.raises(TypeError, match="bool"):
        OperationSpec.market_fx_pct("EUR", "USD", True, "period_end")
    with pytest.raises(TypeError, match="bool"):
        OperationSpec.equity_price_pct(["A"], False)
    invalid = {"kind": "market_fx_pct", "base": "EUR", "quote": "USD", "pct": 10.0}
    with pytest.raises(ValueError, match="policy"):
        validate_scenario_spec_json(json.dumps({"id": "prices", "operations": [invalid]}))
    market = MarketContext().insert_price("BETA", 1.2)
    spec = ScenarioSpec("prices", [OperationSpec.equity_price_pct(["BETA"], 0.0)])
    with pytest.raises(ValueError, match="qualified per-share"):
        apply_scenario(spec, market, AS_OF)


def test_collateral_assumption_evidence_distinguishes_repeated_models() -> None:
    from finstack_quant.cashflows.builder import DefaultModelSpec
    from finstack_quant.valuations.instruments import StructuredCredit

    deal = StructuredCredit.example().to_builder().default_spec(DefaultModelSpec.constant_cdr(0.025)).build()
    op = OperationSpec.structured_credit_assumptions(default_spec=DefaultModelSpec.constant_cdr(0.05))
    spec = ScenarioSpec("credit", [op, op])
    applied = apply_scenario(spec, _market(), AS_OF, instruments=[deal])
    assert applied.report.operations_applied == 1
    first, repeated = applied.report.applied_shocks
    change = first["shock"]["changes"][0]
    assert change["root_id"] == "CLO-EXAMPLE"
    assert change["before"]["default"] == {"curve": "constant", "cdr": 0.025}
    assert change["after"]["default"] == {"curve": "constant", "cdr": 0.05}
    assert repeated["applies_to"]["indices"] == []
    assert repeated["shock"]["changes"][0]["before"]["default"] == {"curve": "constant", "cdr": 0.05}
    with pytest.raises(ValueError, match="structured-credit deal or note"):
        apply_scenario(spec, _market(), AS_OF, instruments=[])
