"""Tests for Phase 4 envelope diagnostics surface."""

from __future__ import annotations

from collections.abc import Callable
import json
from pathlib import Path
import pickle

import pytest

from finstack_quant.calibration import (
    CalibrationEnvelope,
    CalibrationEnvelopeError,
    CalibrationPlan,
    CalibrationStep,
    CalibrationValidationReport,
    DiscountCurveParams,
    ParametricCurveParams,
    RateQuote,
    calibrate,
    dry_run,
    validate_calibration,
)
from finstack_quant.core import FinstackError


def test_shared_quotes_are_explicit_envelope_inputs() -> None:
    quote = RateQuote.deposit("D", "USD-Deposit", "1Y", 0.03)
    steps = [
        CalibrationStep(curve, DiscountCurveParams(currency="USD", base_date="2026-05-08"), quote_set="shared")
        for curve in ["A", "B"]
    ]
    plan = CalibrationPlan(steps, quote_sets={"shared": ["D"]})
    envelope = CalibrationEnvelope(plan, market_data=[quote])
    assert calibrate(envelope).success
    assert not hasattr(plan, "market_data")
    assert not hasattr(steps[0], "quotes")


def test_removed_inline_quotes_and_plan_execution_are_rejected() -> None:
    with pytest.raises(ValueError, match="quotes"):
        CalibrationStep("A", DiscountCurveParams(currency="USD", base_date="2026-05-08", quotes=[]))
    for operation in (calibrate, dry_run, validate_calibration):
        with pytest.raises((TypeError, CalibrationEnvelopeError)):
            operation(CalibrationPlan([]))


def _empty_envelope() -> dict:
    return {
        "schema": "finstack_quant.calibration/1",
        "plan": {
            "id": "smoke",
            "description": None,
            "quote_sets": {},
            "steps": [],
            "settings": {},
        },
    }


def test_parametric_step_rejects_removed_separate_discount_option() -> None:
    with pytest.raises(ValueError, match="discount_curve_id"):
        CalibrationStep(
            "NS",
            ParametricCurveParams(
                currency="USD",
                base_date="2026-05-08",
                model="ns",
                initial_params={
                    "variant": "ns",
                    "beta0": 0.03,
                    "beta1": -0.02,
                    "beta2": 0.01,
                    "tau": 1.5,
                },
                tau_bounds={"variant": "ns", "tau": {"lower": 0.01, "upper": 30.0}},
                discount_curve_id="USD-OIS",
            ),
            quote_set="rates",
        )


def test_dry_run_returns_typed_report() -> None:
    report = dry_run(_empty_envelope())
    assert isinstance(report, CalibrationValidationReport)
    assert report.errors == []
    assert report.is_valid
    assert "dependency_graph" in json.loads(report.to_json())
    assert CalibrationValidationReport.from_json(report.to_json()).dependency_graph == report.dependency_graph


def test_calibration_result_pickles_through_top_level_module() -> None:
    result = calibrate(_empty_envelope())
    restored = pickle.loads(pickle.dumps(result))  # noqa: S301 - trusted in-process round trip
    assert restored.success is True
    assert type(restored).__module__ == "finstack_quant.calibration"


def test_dry_run_surfaces_undefined_quote_set_with_suggestion() -> None:
    envelope = _empty_envelope()
    envelope["plan"]["quote_sets"] = {"usd_quotes": []}
    envelope["plan"]["steps"] = [
        {
            "id": "discount_step",
            "quote_set": "usd_quotess",
            "kind": "discount",
            "curve_id": "USD-OIS",
            "currency": "USD",
            "base_date": "2026-05-08",
        }
    ]
    report = json.loads(dry_run(envelope).to_json())
    undef = next(
        (e for e in report["errors"] if e["kind"] == "undefined_quote_set"),
        None,
    )
    assert undef is not None, report["errors"]
    assert undef["ref_name"] == "usd_quotess"
    assert undef["suggestion"] == "usd_quotes"


@pytest.mark.parametrize("operation", [validate_calibration, calibrate])
def test_calibration_entry_points_enforce_semantic_validation(
    operation: Callable[[str], str],
) -> None:
    envelope = _empty_envelope()
    envelope["plan"]["steps"] = [
        {
            "id": "discount_step",
            "quote_set": "missing_quotes",
            "kind": "discount",
            "curve_id": "USD-OIS",
            "currency": "USD",
            "base_date": "2026-05-08",
        }
    ]

    with pytest.raises(CalibrationEnvelopeError) as excinfo:
        operation(envelope)

    assert excinfo.value.kind == "undefined_quote_set"
    details = json.loads(excinfo.value.details)
    assert details["category"] == "undefined_quote_set"
    assert details["stage"] == "ingestion"
    assert details["step_id"] == "discount_step"
    assert details["solver_diagnostics"] is None
    envelope_details = details["envelope_error"]
    assert envelope_details["ref_name"] == "missing_quotes"
    assert excinfo.value.stage == "ingestion"
    assert excinfo.value.solver_diagnostics is None


@pytest.mark.parametrize(
    "operation",
    [validate_calibration, calibrate, dry_run],
)
def test_all_calibration_entry_points_expose_execution_error_details(
    operation: Callable[[str], object],
) -> None:
    # JSON text is refused; a document that fails the strict load reaches each entry point as a dict.
    with pytest.raises(TypeError, match="load JSON text with CalibrationEnvelope"):
        operation("{ malformed")
    with pytest.raises(CalibrationEnvelopeError) as excinfo:
        operation({})

    exc = excinfo.value
    assert exc.kind == "strict_load"
    assert exc.stage == "ingestion"
    assert exc.step_id is None
    assert exc.solver_diagnostics is None
    payload = json.loads(exc.details)
    assert set(payload) == {
        "stage",
        "step_id",
        "category",
        "solver_diagnostics",
        "cause",
        "envelope_error",
        "diagnostics",
    }
    assert payload["category"] == exc.kind
    assert payload["stage"] == exc.stage
    assert payload["step_id"] == exc.step_id
    assert payload["solver_diagnostics"] == exc.solver_diagnostics
    assert payload["envelope_error"]["kind"] == exc.kind


def test_finstack_error_handler_catches_calibration_envelope_error() -> None:
    with pytest.raises(FinstackError) as excinfo:
        dry_run({})
    error = excinfo.value
    assert isinstance(error, CalibrationEnvelopeError)
    assert error.kind == "strict_load"
    assert error.stage == "ingestion"
    assert error.diagnostics


@pytest.mark.parametrize("entry", [calibrate, dry_run, validate_calibration])
def test_malformed_json_reports_the_rust_parse_diagnostic(entry: Callable[[str], object]) -> None:
    # JSON text goes through `CalibrationEnvelope.from_json`, the Rust strict loader (same diagnostic as WASM).
    with pytest.raises(TypeError, match="load JSON text with CalibrationEnvelope"):
        entry("not json")
    with pytest.raises(CalibrationEnvelopeError) as info:
        entry(CalibrationEnvelope.from_json("not json"))
    assert info.value.kind == "strict_load"
    assert info.value.diagnostics[0]["code"] == "contract/parse-error"
    assert info.value.diagnostics[0]["pointer"] is None


@pytest.mark.parametrize("solver", [{"tolerance": 0.0}, {"tolerance": -1.0}, {"max_iterations": 0}])
def test_unusable_solver_settings_are_rejected_everywhere(solver: dict) -> None:
    from finstack_quant.calibration import CalibrationConfig, SolverConfig

    envelope = _empty_envelope()
    envelope["plan"]["settings"] = {"solver": solver}
    for entry in (calibrate, dry_run, validate_calibration):
        with pytest.raises(CalibrationEnvelopeError, match=r"solver (tolerance|max_iterations)"):
            entry(envelope)
    with pytest.raises(ValueError, match=r"solver (tolerance|max_iterations)"):
        SolverConfig.from_json(json.dumps(solver))
    with pytest.raises(ValueError, match=r"solver (tolerance|max_iterations)"):
        SolverConfig(**solver)
    with pytest.raises(ValueError, match=r"solver (tolerance|max_iterations)"):
        CalibrationConfig(solver=solver)


def test_dry_run_report_serializes() -> None:
    report = dry_run(_empty_envelope())
    assert json.loads(report.to_json())["errors"] == report.errors


@pytest.mark.parametrize("key", ["interp_style", "extrapolation_policy"])
def test_discount_solve_settings_reject_removed_curve_shape_keys(key: str) -> None:
    envelope = {
        "schema": "finstack_quant.calibration/1",
        "plan": {"id": "p", "steps": [], "settings": {"discount_curve": {key: "linear"}}},
    }
    with pytest.raises(CalibrationEnvelopeError, match=f"unknown field `{key}`") as info:
        validate_calibration(envelope)
    assert info.value.kind == "strict_load"


@pytest.mark.parametrize("age", [3600, 9007199254740993])
def test_market_freshness_age_is_a_plain_integer(age: int) -> None:
    envelope = {
        "schema": "finstack_quant.calibration/1",
        "plan": {"id": "p", "steps": [], "settings": {"market_freshness": {"max_age_seconds": age}}},
    }
    assert dry_run(envelope).errors == []
    canonical = json.loads(validate_calibration(envelope).to_json())
    assert canonical["plan"]["settings"]["market_freshness"]["max_age_seconds"] == age


def _request() -> CalibrationEnvelope:
    quotes = [
        RateQuote.deposit("USD-DEP-3M", "USD-SOFR-OIS", "3M", 0.052),
        RateQuote.swap("USD-SWAP-2Y", "USD-SOFR-OIS", "2Y", 0.049),
    ]
    step = CalibrationStep(
        "USD-OIS",
        DiscountCurveParams(
            currency="USD",
            base_date="2026-05-08",
            overnight_projection={"index_id": "USD-SOFR-OIS", "projection_curve_id": "USD-OIS"},
        ),
    )
    plan = CalibrationPlan([step], quote_sets={"USD-OIS": [quote.id for quote in quotes]})
    return CalibrationEnvelope(plan, market_data=quotes)


def test_steps_and_plans_round_trip_as_plain_values() -> None:
    envelope = _request()
    plan = envelope.plan
    step = plan.steps[0]
    for value in (step, plan):
        restored = type(value).from_json(value.to_json())
        assert restored.to_json() == value.to_json()
        assert pickle.loads(pickle.dumps(value)).to_json() == value.to_json()  # noqa: S301
    assert "quotes" not in json.loads(step.to_json())
    assert "market_data" not in json.loads(plan.to_json())
    assert "schema" not in json.loads(plan.to_json())


def test_envelope_round_trip_retains_market_data_and_quote_sets() -> None:
    envelope = _request()
    restored = CalibrationEnvelope.from_json(envelope.to_json())
    pickled = pickle.loads(pickle.dumps(envelope))  # noqa: S301
    assert restored.market_data == envelope.market_data
    assert pickled.to_json() == envelope.to_json()
    assert restored.plan.quote_sets == envelope.plan.quote_sets
    assert calibrate(restored).to_json() == calibrate(envelope).to_json()
    rebuilt = CalibrationEnvelope(envelope.plan, market_data=envelope.market_data)
    assert rebuilt.to_json() == envelope.to_json()


def test_envelope_rejects_duplicate_market_data_during_validation() -> None:
    envelope = _request()
    repeated = CalibrationEnvelope(envelope.plan, market_data=envelope.market_data * 2)
    assert any(error["kind"] == "duplicate_market_datum_id" for error in dry_run(repeated).errors)
    with pytest.raises(CalibrationEnvelopeError, match="duplicate"):
        calibrate(repeated)


def test_base_correlation_requires_credit_index() -> None:
    path = (
        Path(__file__).resolve().parents[2]
        / "finstack-quant/calibration/examples/market_bootstrap/05_cdx_base_correlation.json"
    )
    envelope = json.loads(path.read_text())
    envelope["market_data"] = [datum for datum in envelope["market_data"] if datum["kind"] != "credit_index"]
    with pytest.raises(CalibrationEnvelopeError) as caught:
        calibrate(envelope)
    assert caught.value.kind == "input"
    assert caught.value.stage == "preflight"
    assert caught.value.step_id == "CDX-NA-IG-46-BASE-CORR-STEP"
    assert "CDX-NA-IG-46" in str(caught.value)
