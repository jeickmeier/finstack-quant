"""Cross-host goldens for the calibration members that WASM binds as free functions.

``tests/data/calibration_wasm_parity.json`` holds the Python outputs for fixed
inputs. This module pins Python to that file and
``finstack-quant-wasm/tests/facade/calibration_parity.test.mjs`` pins the WASM
twins (``rateQuoteDeposit`` ..., ``calibrationStep``,
``rateBoundsForCurrency``, ``calibrationResultStepReport``,
``calibrateHullWhiteToSwaptions`` ...) to the same file: both hosts call the
same Rust constructors and calibrators.
"""

from __future__ import annotations

import datetime
import json
import math
from pathlib import Path
from typing import Any

import pytest

from finstack_quant.calibration import (
    BaseCorrelationParams,
    CalibrationConfig,
    CalibrationEnvelope,
    CalibrationEnvelopeError,
    CalibrationStep,
    CapFloorHullWhiteStepParams,
    CdsQuote,
    CdsTrancheQuote,
    DiscountCurveParams,
    ForwardCurveParams,
    HazardCurveParams,
    HullWhiteStepParams,
    InflationCurveParams,
    InflationQuote,
    ParametricCurveParams,
    RateBounds,
    RateQuote,
    StudentTParams,
    SviSurfaceParams,
    SwaptionVolParams,
    ValidationConfig,
    VolQuote,
    VolSurfaceParams,
    XccyBasisParams,
    XccyQuote,
    calibrate,
    dry_run,
    validate_calibration,
)
from finstack_quant.calibration.hull_white import (
    CapFloorCalibrationConfig,
    CapFloorQuote,
    PiecewiseSigmaCalibrationConfig,
    SwaptionQuote,
    bootstrap_hull_white_sigma_schedule_to_cap_floors,
    calibrate_hull_white_to_cap_floors,
    calibrate_hull_white_to_swaptions,
)
from finstack_quant.core.market_data import DiscountCurve
from finstack_quant.models.rates.hull_white import HullWhiteParams

GOLDEN: dict[str, Any] = json.loads((Path(__file__).parent / "data" / "calibration_wasm_parity.json").read_text())
HW: dict[str, Any] = GOLDEN["hull_white"]
BASE = "2026-05-08"

QUOTES = {
    "xccy": lambda: XccyQuote("X5Y", "EUR-USD", "5Y", -12.0, 1.1),
    "cds_tranche": lambda: CdsTrancheQuote({
        "id": "T",
        "index": "CDX.NA.IG",
        "series": 42,
        "attachment": 0.03,
        "detachment": 0.07,
        "maturity": "2031-05-08",
        "upfront_pct": 0.0425,
        "coupon_bp": 100.0,
        "convention": {"currency": "USD", "doc_clause": "cr14"},
    }),
    "deposit": lambda: RateQuote.deposit("D3M", "USD-SOFR-OIS", "3M", 0.052),
    "fra": lambda: RateQuote.fra("F", "USD-SOFR-OIS", "3M", "6M", 0.05),
    "futures": lambda: RateQuote.futures("FUT", "CME:SR3", "2026-09-15", 96.5),
    "swap": lambda: RateQuote.swap("S5", "USD-SOFR-OIS", "5Y", 0.045),
    "swap_dated": lambda: RateQuote.swap("S5d", "USD-SOFR-OIS", "2031-05-08", 0.045, 0.001),
    "par_spread": lambda: CdsQuote.par_spread("ACME-5Y", "ACME", "USD", "isda_na", "5Y", 80.0, 0.4),
    "upfront": lambda: CdsQuote.upfront({
        "id": "ACME-5Y-U",
        "entity": "ACME",
        "convention": {"currency": "USD", "doc_clause": "isda_na"},
        "pillar": {"tenor": {"count": 5, "unit": "years"}},
        "coupon_bp": 100.0,
        "upfront_pct": 0.01,
        "upfront_basis": "clean",
        "recovery_rate": 0.4,
    }),
    "option_vol": lambda: VolQuote.option_vol("O", "AAPL", "2027-05-08", 155.0, 0.28),
    "swaption_vol": lambda: VolQuote.swaption_vol("SV", "2027-05-08", "2032-05-08", 0.04, 0.0072, "normal"),
    "cap_floor_vol": lambda: VolQuote.cap_floor_vol("CF", "2027-05-08", 0.04, 0.0072, "normal", False),
    "inflation_swap": lambda: InflationQuote.inflation_swap("ZC5Y", "2031-05-08", 0.025, "USA-CPI-U", "USD"),
    "yoy_inflation_swap": lambda: InflationQuote.yoy_inflation_swap(
        "YOY5Y", "2031-05-08", 0.024, "USA-CPI-U", "1Y", "USD"
    ),
}

RATES = {"currency": "USD", "base_date": BASE}
STEPS = {
    "discount": lambda: CalibrationStep("USD-OIS", DiscountCurveParams(**RATES)),
    "discount_named": lambda: CalibrationStep(
        "d2", DiscountCurveParams(**RATES, curve_id="USD-OIS", interpolation="linear"), quote_set="qs"
    ),
    "forward": lambda: CalibrationStep(
        "USD-SOFR-3M",
        ForwardCurveParams(**RATES, index_tenor={"count": 3, "unit": "months"}, discount_curve_id="USD-OIS"),
    ),
    "hazard": lambda: CalibrationStep(
        "ACME", HazardCurveParams(**RATES, entity="ACME", discount_curve_id="USD-OIS", recovery_rate=0.4)
    ),
    "inflation": lambda: CalibrationStep(
        "USA-CPI",
        InflationCurveParams(
            **RATES,
            discount_curve_id="USD-OIS",
            index="USA-CPI-U",
            observation_lag="3M",
            base_cpi=310.0,
            source_base_date="2024-10-01",
            source_base_cpi=310.0,
            day_count="act_365f",
            interpolation="linear",
            extrapolation="extend",
        ),
    ),
    "vol_surface": lambda: CalibrationStep("AAPL-VOL", VolSurfaceParams(base_date=BASE, underlying_ticker="AAPL")),
    "swaption_vol": lambda: CalibrationStep("USD-SWPT", SwaptionVolParams(**RATES, discount_curve_id="USD-OIS")),
    "base_correlation": lambda: CalibrationStep(
        "CDX-CORR",
        BaseCorrelationParams(
            **RATES,
            index_id="CDX.NA.IG",
            series=42,
            maturity_years=5.0,
            discount_curve_id="USD-OIS",
            date_regime="bespoke",
        ),
    ),
    "student_t": lambda: CalibrationStep(
        "T", StudentTParams(tranche_instrument_id="TRANCHE-1", base_correlation_curve_id="CDX.NA.IG_CORR")
    ),
    "hull_white": lambda: CalibrationStep("HW", HullWhiteStepParams(**RATES, curve_id="USD-OIS", fit_tolerance=1e-4)),
    "cap_floor_hull_white": lambda: CalibrationStep(
        "HWCF",
        CapFloorHullWhiteStepParams(
            **RATES,
            discount_curve_id="USD-OIS",
            forward_curve_id="USD-SOFR-3M",
            index_id="USD-SOFR-3M",
            fit_tolerance=1e-4,
        ),
    ),
    "svi_surface": lambda: CalibrationStep("AAPL-SVI", SviSurfaceParams(base_date=BASE, underlying_ticker="AAPL")),
    "xccy_basis": lambda: CalibrationStep(
        "EUR-XCCY", XccyBasisParams(currency="EUR", base_date=BASE, fx_spot=1.1, domestic_discount_id="USD-OIS")
    ),
    "parametric": lambda: CalibrationStep("USD-NS", ParametricCurveParams(base_date=BASE)),
}


def discount_curve() -> DiscountCurve:
    """Flat 3% curve of the shared golden."""
    spec = HW["curve"]
    flat = spec["knots"]
    knots = list(zip(flat[0::2], flat[1::2], strict=True))
    return DiscountCurve(
        spec["id"],
        datetime.date.fromisoformat(spec["base_date"]),
        knots,
        day_count=spec["day_count"],
        interp="monotone_convex",
        extrapolation="extend",
    )


def cap_floor_quotes() -> list[CapFloorQuote]:
    """Cap quotes of the shared golden."""
    return [CapFloorQuote.from_json(json.dumps(quote)) for quote in HW["cap_floor_quotes"]]


@pytest.mark.parametrize("name", sorted(QUOTES))
def test_quote_constructors_match_the_shared_golden(name: str) -> None:
    assert json.loads(QUOTES[name]().to_json()) == GOLDEN["quotes"][name]


def test_quote_constructors_reject_invalid_inputs() -> None:
    with pytest.raises(ValueError, match="invalid pillar"):
        RateQuote.deposit("D", "USD-SOFR-OIS", "soon", 0.05)
    with pytest.raises(ValueError, match="Unknown option type"):
        VolQuote.option_vol("O", "AAPL", "2027-05-08", 155.0, 0.28, "straddle")
    with pytest.raises(ValueError, match="Unknown CDS doc clause"):
        CdsQuote.par_spread("C", "ACME", "USD", "not_a_clause", "5Y", 80.0, 0.4)


@pytest.mark.parametrize("name", sorted(STEPS))
def test_step_constructors_match_the_shared_golden(name: str) -> None:
    assert json.loads(STEPS[name]().to_json()) == GOLDEN["steps"][name]


def test_step_constructors_reject_unknown_fields() -> None:
    with pytest.raises(ValueError, match="invalid DiscountCurveParams"):
        CalibrationStep("USD-OIS", DiscountCurveParams(**RATES, bogus=1))


def test_validation_config_matches_the_shared_golden() -> None:
    """The WASM surface-validator tests pass this default config object."""
    assert json.loads(ValidationConfig().to_json()) == GOLDEN["validation_config"]


def test_rate_bounds_match_the_shared_golden() -> None:
    bounds = GOLDEN["rate_bounds"]
    assert json.loads(RateBounds.for_currency("USD").to_json()) == bounds["USD"]
    assert json.loads(RateBounds.for_currency("JPY").to_json()) == bounds["JPY"]
    assert json.loads(RateBounds.emerging_markets().to_json()) == bounds["emerging_markets"]
    with pytest.raises(ValueError, match="not-a-currency"):
        RateBounds.for_currency("not-a-currency")


def test_validate_calibration_and_dry_run_accept_the_shared_envelope() -> None:
    envelope = GOLDEN["envelope"]
    validated = validate_calibration(envelope)
    assert validated.plan.id == envelope["plan"]["id"]
    assert validated.plan.step_ids == ["USD-OIS"]
    assert dry_run(CalibrationEnvelope.from_json(json.dumps(envelope))).is_valid
    assert dry_run(envelope).is_valid
    broken = json.loads(json.dumps(envelope))
    broken["plan"]["steps"][0]["quote_set"] = "missing"
    with pytest.raises(CalibrationEnvelopeError) as rejected:
        validate_calibration(broken)
    assert rejected.value.kind == "undefined_quote_set"


def test_result_step_report_and_residuals_match_the_shared_golden() -> None:
    result = calibrate(GOLDEN["envelope"])
    expected = GOLDEN["step_report"]
    report = result.step_report("USD-OIS")
    assert report.success is expected["success"]
    assert report.iterations == expected["iterations"]
    assert sorted(report.residuals) == expected["residual_ids"]
    table = report.to_arrow()
    frame = table.to_pandas()
    assert list(frame["quote_id"]) == expected["residual_ids"]
    assert all(abs(value) < 1e-8 for value in frame["residual"])
    assert frame["quote_value"].isna().all()
    assert table.to_dict()["quote_value"] == [None] * len(expected["residual_ids"])
    assert table.to_polars().height == len(frame)
    with pytest.raises(KeyError) as missing:
        result.step_report("nope")
    assert "calibration step 'nope'; available steps: [\"USD-OIS\"]" in missing.value.args[0]


def test_hull_white_piecewise_bootstrap_matches_the_shared_golden() -> None:
    config = HW["piecewise_config"]
    params, report = bootstrap_hull_white_sigma_schedule_to_cap_floors(
        discount_curve(),
        cap_floor_quotes(),
        PiecewiseSigmaCalibrationConfig(
            config["fixed_kappa"], config["sigma_min"], config["sigma_max"], config["fit_tolerance"]
        ),
    )
    expected = HW["piecewise"]
    assert report.success is expected["success"]
    assert params.kappa == expected["params"]["kappa"]
    assert params.get_times() == expected["params"]["volatility"]["times"]
    assert params.get_values() == pytest.approx(expected["params"]["volatility"]["values"], rel=1e-8)
    assert params.get_sigma(1.5) == pytest.approx(expected["sigma_at_1_5"], rel=1e-8)
    assert params.get_sigma(0.5) == pytest.approx(expected["sigma_at_0_5"], rel=1e-8)
    exact = HullWhiteParams.from_json(json.dumps(expected["params"]))
    assert exact.get_sigma(1.5) == expected["sigma_at_1_5"]


def test_hull_white_cap_floor_fit_matches_the_shared_golden() -> None:
    config = CapFloorCalibrationConfig(HW["scalar_config"]["fit_tolerance"], fixed_kappa=0.03)
    curve = discount_curve()
    quotes = cap_floor_quotes()[1:2]
    params, report = calibrate_hull_white_to_cap_floors(curve, quotes, config)
    expected = HW["scalar"]
    assert report.success is expected["success"]
    assert params.kappa == expected["params"]["kappa"]
    assert params.sigma == pytest.approx(expected["params"]["sigma"], rel=1e-8)
    explicit, _ = calibrate_hull_white_to_cap_floors(curve, quotes, config, forward=curve)
    assert explicit == params
    with pytest.raises(ValueError, match="invalid swap frequency 'monthly'"):
        CapFloorCalibrationConfig(1e-6, frequency="monthly")


def test_hull_white_swaption_fit_matches_the_shared_golden() -> None:
    quotes = [SwaptionQuote.from_json(json.dumps(quote)) for quote in HW["swaption_quotes"]]
    params, report = calibrate_hull_white_to_swaptions(discount_curve(), quotes, HW["swaption_fit_tolerance"])
    expected = HW["swaptions"]
    assert report.success is expected["success"]
    assert params.kappa == pytest.approx(expected["params"]["kappa"], rel=1e-6)
    assert params.sigma == pytest.approx(expected["params"]["sigma"], rel=1e-6)


def test_checked_quote_constructors_reject_invalid_values() -> None:
    for value in (math.nan, math.inf, -math.inf):
        with pytest.raises(ValueError, match="basis_spread_bp"):
            XccyQuote("X", "EUR-USD", "5Y", value, 1.1)
        with pytest.raises(ValueError, match="spot_fx"):
            XccyQuote("X", "EUR-USD", "5Y", -12.0, value)
    for spot in (0.0, -1.0):
        with pytest.raises(ValueError, match="spot_fx"):
            XccyQuote("X", "EUR-USD", "5Y", -12.0, spot)
    fields: dict[str, Any] = {
        "id": "T",
        "index": "CDX.NA.IG",
        "series": 42,
        "attachment": 0.03,
        "detachment": 0.07,
        "maturity": "2031-05-08",
        "upfront_pct": 0.0425,
        "coupon_bp": 100.0,
        "convention": {"currency": "USD", "doc_clause": "cr14"},
    }
    invalid: list[dict[str, Any]] = [
        {"attachment": -0.01},
        {"detachment": 1.01},
        {"attachment": 0.07},
        {"upfront_pct": 4.25},
        {"coupon_bp": 0.0},
        {"convention": {"currency": "USD", "doc_clause": "bad_clause"}},
        {"convention": {"currency": "NOT_CURRENCY", "doc_clause": "cr14"}},
        {"maturity": "not-a-date"},
    ]
    invalid.extend(
        {field: value}
        for field in ("attachment", "detachment", "upfront_pct", "coupon_bp")
        for value in (math.nan, math.inf, -math.inf)
    )
    for patch in invalid:
        # A non-finite float is not JSON, so the params object itself is rejected.
        with pytest.raises(
            ValueError,
            match=r"attachment|detachment|upfront_pct|coupon_bp|NOT_CURRENCY|bad_clause|date|CdsTrancheQuote params",
        ):
            CdsTrancheQuote(fields | patch)


@pytest.mark.parametrize(("enabled", "limit"), [(False, 1), (True, 0), (True, 1), (True, None)])
def test_explanation_options_reach_step_report(enabled: bool, limit: int | None) -> None:
    envelope = json.loads(json.dumps(GOLDEN["envelope"]))
    envelope["plan"]["settings"] = json.loads(
        CalibrationConfig(explain={"enabled": enabled, "max_entries": limit}).to_json()
    )
    result = calibrate(CalibrationEnvelope.from_json(json.dumps(envelope)))
    report = json.loads(result.step_report("USD-OIS").to_json())
    if enabled:
        trace = report["explanation"]
        count = len(GOLDEN["step_report"]["residual_ids"])
        assert len(trace["entries"]) == (count if limit is None else min(count, limit))
        assert trace.get("truncated", False) == (limit is not None and count > limit)
    else:
        assert report.get("explanation") is None
