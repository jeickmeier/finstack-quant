"""Calibration steps use typed native parameters across all supported kinds."""

from __future__ import annotations

import json
import pickle
from typing import Any

import pytest

from finstack_quant import calibration
from finstack_quant.calibration import CalibrationStep, DiscountCurveParams

BASE_DATE = "2026-05-08"

# Step kind, its params class, and one valid field set.
KINDS: list[tuple[str, str, dict[str, Any]]] = [
    ("discount", "DiscountCurveParams", {"curve_id": "USD-OIS", "currency": "USD", "base_date": BASE_DATE}),
    (
        "forward",
        "ForwardCurveParams",
        {"curve_id": "USD-SOFR-3M", "base_date": BASE_DATE, "currency": "USD", "discount_curve_id": "USD-OIS"},
    ),
    (
        "hazard",
        "HazardCurveParams",
        {
            "curve_id": "ACME",
            "base_date": BASE_DATE,
            "currency": "USD",
            "discount_curve_id": "USD-OIS",
            "entity": "ACME",
            "seniority": "senior",
            "recovery_rate": 0.4,
        },
    ),
    (
        "inflation",
        "InflationCurveParams",
        {
            "curve_id": "USA-CPI",
            "base_date": BASE_DATE,
            "currency": "USD",
            "discount_curve_id": "USD-OIS",
            "index": "USA-CPI-U",
            "observation_lag": "3M",
            "base_cpi": 310.0,
            "source_base_date": "2026-02-01",
            "source_base_cpi": 310.0,
            "day_count": "act_365f",
            "interpolation": "linear",
            "extrapolation": "extend",
        },
    ),
    (
        "vol_surface",
        "VolSurfaceParams",
        {
            "sabr_controls": {
                "residual_tolerance": 1e-12,
                "step_tolerance": 1e-12,
                "max_iterations": 2000,
                "nu_bounds": [0.001, 2.0],
                "rho_bounds": [-0.99, 0.99],
            },
            "sabr_mode": "free",
            "beta": 0.5,
            "vol_surface_id": "AAPL-VOL",
            "base_date": BASE_DATE,
            "underlying_ticker": "AAPL",
            "expiry_extrapolation": "error",
        },
    ),
    (
        "swaption_vol",
        "SwaptionVolParams",
        {
            "sabr_controls": {
                "residual_tolerance": 1e-12,
                "step_tolerance": 1e-12,
                "max_iterations": 2000,
                "nu_bounds": [0.001, 2.0],
                "rho_bounds": [-0.99, 0.99],
            },
            "sabr_mode": "free",
            "sabr_beta": 0.5,
            "vol_convention": "lognormal",
            "vol_surface_id": "SWPT",
            "base_date": BASE_DATE,
            "currency": "USD",
            "discount_curve_id": "USD-OIS",
        },
    ),
    (
        "base_correlation",
        "BaseCorrelationParams",
        {
            "index_id": "CDX.NA.IG",
            "series": 42,
            "copula": {"type": "gaussian"},
            "index_version": 1,
            "curve_id": "CDX-42-V1-2031",
            "maturity": "2031-05-08",
            "base_date": BASE_DATE,
            "currency": "USD",
            "discount_curve_id": "USD-OIS",
        },
    ),
    (
        "student_t",
        "StudentTParams",
        {
            "notional": 1.0,
            "base_date": BASE_DATE,
            "fit_id": "TRANCHE-1-DF",
            "tranche_instrument_id": "TRANCHE-1",
            "discount_curve_id": "USD-OIS",
            "correlation": 0.3,
        },
    ),
    (
        "hull_white",
        "HullWhiteStepParams",
        {"curve_id": "USD-OIS", "currency": "USD", "base_date": BASE_DATE, "fit_tolerance": 0.0001},
    ),
    (
        "cap_floor_hull_white",
        "CapFloorHullWhiteStepParams",
        {
            "discount_curve_id": "USD-OIS",
            "forward_curve_id": "USD-SOFR-3M",
            "currency": "USD",
            "base_date": BASE_DATE,
            "index_id": "USD-SOFR-3M",
            "fit_tolerance": 0.0001,
        },
    ),
    (
        "svi_surface",
        "SviSurfaceParams",
        {
            "vol_surface_id": "AAPL-SVI",
            "base_date": BASE_DATE,
            "underlying_ticker": "AAPL",
            "expiry_extrapolation": "error",
            "fit_controls": {
                "seed": {"a": 0.04, "b": 0.1, "rho": 0.0, "m": 0.0, "sigma": 0.1},
                "residual_tolerance": 1e-12,
                "step_tolerance": 1e-12,
                "max_iterations": 300,
                "density_points": [-2.0, -1.0, -0.5, -0.3, -0.1, 0.0, 0.1, 0.3, 0.5, 1.0, 2.0],
                "density_tolerance": 1e-10,
            },
            "slice_vol_tolerance": 0.001,
        },
    ),
    (
        "xccy_basis",
        "XccyBasisParams",
        {
            "curve_id": "EUR-XCCY",
            "currency": "EUR",
            "base_date": BASE_DATE,
            "fx_spot": 1.1,
            "domestic_discount_id": "USD-OIS",
        },
    ),
    (
        "parametric",
        "ParametricCurveParams",
        {
            "curve_id": "USD-NS",
            "currency": "USD",
            "base_date": BASE_DATE,
            "model": "ns",
            "initial_params": {
                "variant": "ns",
                "beta0": 0.03,
                "beta1": -0.02,
                "beta2": 0.01,
                "tau": 1.5,
            },
            "tau_bounds": {"variant": "ns", "tau": {"lower": 0.01, "upper": 30.0}},
        },
    ),
]
KIND_IDS = [kind for kind, _, _ in KINDS]


def _wire(step: CalibrationStep) -> dict[str, Any]:
    return json.loads(step.to_json())


def test_the_cases_cover_every_params_class() -> None:
    exported = {name for name in dir(calibration) if name.endswith("Params")}
    assert {class_name for _, class_name, _ in KINDS} == exported
    assert all(not hasattr(CalibrationStep, kind) for kind in KIND_IDS)


@pytest.mark.parametrize(("kind", "class_name", "fields"), KINDS, ids=KIND_IDS)
def test_typed_step_parameters_roundtrip(kind: str, class_name: str, fields: dict[str, Any]) -> None:
    cls = getattr(calibration, class_name)
    params = cls(**fields)
    step = CalibrationStep("step", params)
    params_wire = json.loads(params.to_json())
    assert _wire(step) == {"id": "step", "quote_set": "step", "kind": kind, **params_wire}
    assert _wire(CalibrationStep("step", step.params)) == _wire(step)
    assert _wire(CalibrationStep("step", params, "other-quotes"))["quote_set"] == "other-quotes"
    assert json.loads(cls.from_json(params.to_json()).to_json()) == params_wire
    assert json.loads(pickle.loads(pickle.dumps(params)).to_json()) == params_wire  # noqa: S301


def test_omitted_output_identifier_uses_step_id_but_remains_required_on_wire() -> None:
    params = DiscountCurveParams(currency="USD", base_date=BASE_DATE)

    wire = _wire(CalibrationStep("USD-OIS", params))
    assert wire.pop("curve_id") == "USD-OIS"
    assert json.loads(params.to_json())["curve_id"] == ""
    with pytest.raises(ValueError, match="missing field `curve_id`"):
        CalibrationStep.from_json(json.dumps(wire))
    with pytest.raises(ValueError, match="missing field `kind`"):
        CalibrationStep("USD-OIS", {"currency": "USD", "base_date": BASE_DATE})
    with pytest.raises(TypeError, match="native calibration step"):
        CalibrationStep("USD-OIS", "not-params")
