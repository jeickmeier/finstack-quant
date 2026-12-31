"""Cross-host fixtures for the calibration members that WASM binds as free functions.

``tests/data/calibration_wasm_parity.json`` holds the Python outputs for fixed
inputs. This module pins Python to that file and
``finstack-quant-wasm/tests/facade/calibration_parity.test.mjs`` pins the WASM
twins (``rateQuoteDeposit`` ..., ``calibrationStep``,
``rateBoundsForCurrency``, ``calibrationResultStepReport``,
``calibrateHullWhiteToSwaptions`` ...) to the same file: both hosts call the
same Rust constructors and calibrators.
"""

from __future__ import annotations

import copy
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
from finstack_quant.core.market_data import CreditIndexData, DiscountCurve, MarketContext
from finstack_quant.models.rates.hull_white import HullWhiteParams
from finstack_quant.valuations.instruments import CapFloor, CdsTranche, Deposit, price_instrument

PARITY: dict[str, Any] = json.loads((Path(__file__).parent / "data" / "calibration_wasm_parity.json").read_text())
HW: dict[str, Any] = PARITY["hull_white"]
BASE = "2026-05-08"

QUOTES = {
    "xccy": lambda: XccyQuote("X5Y", "EUR-USD", "5Y", -12.0, 1.1),
    "cds_tranche": lambda: CdsTrancheQuote({
        "id": "T",
        "index": "CDX.NA.IG",
        "series": 42,
        "index_version": 1,
        "upfront_basis": "clean",
        "settlement_date": "2026-05-13",
        "schedule": {"type": "quarterly", "first_accrual_day": "2026-03-20", "calendar_id": "nyse"},
        "terms": {
            "first_covered_day": "2026-03-20",
            "settlement": {
                "protection": {"type": "civil_day"},
                "include_today": True,
                "quote": {"type": "dirty"},
                "claims": {"type": "scheduled"},
                "limits": {
                    "normalized_tolerance": 1e-8,
                    "max_depth": 20,
                    "grid_step": 0.001,
                    "max_factor_evaluations": 100000000,
                    "max_state_visits": 20000000000,
                },
            },
        },
        "credit_events": [],
        "fit_tolerance": 0.001,
        "attachment": 0.03,
        "detachment": 0.07,
        "maturity": "2031-05-08",
        "upfront_fraction": 0.0425,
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
        "upfront_fraction": 0.01,
        "upfront_basis": "clean",
        "recovery_rate": 0.4,
    }),
    "option_vol": lambda: VolQuote.option_vol("O", "AAPL", "2027-05-08", 155.0, 0.28),
    "swaption_vol": lambda: VolQuote.swaption_vol("SV", "2027-05-08", "2032-05-08", 0.04, 0.0072, "normal"),
    "cap_floor_vol": lambda: VolQuote.cap_floor_vol("CF", "2027-05-08", 0.04, 0.0072, "normal", False, False),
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
    "vol_surface": lambda: CalibrationStep(
        "AAPL-VOL",
        VolSurfaceParams(
            sabr_controls={
                "residual_tolerance": 1e-12,
                "step_tolerance": 1e-12,
                "max_iterations": 2000,
                "nu_bounds": [0.001, 2.0],
                "rho_bounds": [-0.99, 0.99],
            },
            sabr_mode="free",
            beta=0.5,
            base_date=BASE,
            underlying_ticker="AAPL",
            expiry_extrapolation="error",
        ),
    ),
    "swaption_vol": lambda: CalibrationStep(
        "USD-SWPT",
        SwaptionVolParams(
            sabr_controls={
                "residual_tolerance": 1e-12,
                "step_tolerance": 1e-12,
                "max_iterations": 2000,
                "nu_bounds": [0.001, 2.0],
                "rho_bounds": [-0.99, 0.99],
            },
            sabr_mode="free",
            sabr_beta=0.5,
            vol_convention="lognormal",
            **RATES,
            discount_curve_id="USD-OIS",
        ),
    ),
    "base_correlation": lambda: CalibrationStep(
        "CDX-CORR",
        BaseCorrelationParams(
            copula={"type": "gaussian"},
            **RATES,
            index_id="CDX.NA.IG",
            series=42,
            curve_id="CDX-42-V1-2031",
            index_version=1,
            maturity="2031-05-08",
            discount_curve_id="USD-OIS",
        ),
    ),
    "student_t": lambda: CalibrationStep(
        "T",
        StudentTParams(
            base_date=BASE,
            notional=1.0,
            fit_id="TRANCHE-1-DF",
            tranche_instrument_id="TRANCHE-1",
            correlation=0.3,
            discount_curve_id="USD-OIS",
        ),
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
    "svi_surface": lambda: CalibrationStep(
        "AAPL-SVI",
        SviSurfaceParams(
            base_date=BASE,
            underlying_ticker="AAPL",
            expiry_extrapolation="error",
            fit_controls={
                "seed": {"a": 0.04, "b": 0.1, "rho": 0.0, "m": 0.0, "sigma": 0.1},
                "residual_tolerance": 1e-12,
                "step_tolerance": 1e-12,
                "max_iterations": 300,
                "density_points": [-2.0, -1.0, -0.5, -0.3, -0.1, 0.0, 0.1, 0.3, 0.5, 1.0, 2.0],
                "density_tolerance": 1e-10,
            },
            slice_vol_tolerance=0.001,
        ),
    ),
    "xccy_basis": lambda: CalibrationStep(
        "EUR-XCCY", XccyBasisParams(currency="EUR", base_date=BASE, fx_spot=1.1, domestic_discount_id="USD-OIS")
    ),
    "parametric": lambda: CalibrationStep(
        "USD-NS",
        ParametricCurveParams(
            currency="USD",
            base_date=BASE,
            curve_id="USD-NS",
            model="ns",
            initial_params={
                "variant": "ns",
                "beta0": 0.03,
                "beta1": -0.02,
                "beta2": 0.01,
                "tau": 1.5,
            },
            tau_bounds={"variant": "ns", "tau": {"lower": 0.01, "upper": 30.0}},
        ),
    ),
}


def discount_curve() -> DiscountCurve:
    """Flat 3% curve of the shared fixture."""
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
    """Cap quotes of the shared fixture."""
    return [CapFloorQuote.from_json(json.dumps(quote)) for quote in HW["cap_floor_quotes"]]


@pytest.mark.parametrize("name", sorted(QUOTES))
def test_quote_constructors_match_the_shared_fixture(name: str) -> None:
    assert json.loads(QUOTES[name]().to_json()) == PARITY["quotes"][name]


def test_upfront_quotes_reject_retired_percentage_key() -> None:
    for name, quote_type in (("upfront", CdsQuote), ("cds_tranche", CdsTrancheQuote)):
        payload = dict(PARITY["quotes"][name])
        payload["upfront_pct"] = payload.pop("upfront_fraction")
        with pytest.raises(ValueError, match="upfront_pct"):
            quote_type.from_json(json.dumps(payload))


def test_quote_constructors_reject_invalid_inputs() -> None:
    with pytest.raises(ValueError, match="invalid pillar"):
        RateQuote.deposit("D", "USD-SOFR-OIS", "soon", 0.05)
    with pytest.raises(ValueError, match="Unknown CDS doc clause"):
        CdsQuote.par_spread("C", "ACME", "USD", "not_a_clause", "5Y", 80.0, 0.4)


@pytest.mark.parametrize("name", sorted(STEPS))
def test_step_constructors_match_the_shared_fixture(name: str) -> None:
    assert json.loads(STEPS[name]().to_json()) == PARITY["steps"][name]


def test_step_constructors_reject_unknown_fields() -> None:
    with pytest.raises(ValueError, match="invalid DiscountCurveParams"):
        CalibrationStep("USD-OIS", DiscountCurveParams(**RATES, bogus=1))


def test_validation_config_matches_the_shared_fixture() -> None:
    """The WASM surface-validator tests pass this default config object."""
    assert json.loads(ValidationConfig().to_json()) == PARITY["validation_config"]


def test_rate_bounds_match_the_shared_fixture() -> None:
    bounds = PARITY["rate_bounds"]
    assert json.loads(RateBounds.for_currency("USD").to_json()) == bounds["USD"]
    assert json.loads(RateBounds.for_currency("JPY").to_json()) == bounds["JPY"]
    assert json.loads(RateBounds.emerging_markets().to_json()) == bounds["emerging_markets"]
    with pytest.raises(ValueError, match="not-a-currency"):
        RateBounds.for_currency("not-a-currency")


def test_validate_calibration_and_dry_run_accept_the_shared_envelope() -> None:
    envelope = PARITY["envelope"]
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


def test_result_step_report_and_residuals_match_the_shared_fixture() -> None:
    result = calibrate(PARITY["envelope"])
    expected = PARITY["step_report"]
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


def test_hull_white_piecewise_bootstrap_matches_the_shared_fixture() -> None:
    config = HW["piecewise_config"]
    params, report = bootstrap_hull_white_sigma_schedule_to_cap_floors(
        discount_curve(),
        cap_floor_quotes(),
        PiecewiseSigmaCalibrationConfig(
            config["fixed_kappa"], config["sigma_min"], config["sigma_max"], config["fit_tolerance"]
        ),
    )
    # Independent cap strip. Price each semiannual optionlet with Bachelier,
    # then bisect the next Hull-White bucket using lognormal bond ratios
    # at fixed 3% mean reversion. Match the host solver precision.
    assert report.success
    assert params.kappa == 0.03
    assert params.get_times() == [0.0, 0.5, 1.5]
    assert params.get_values() == pytest.approx(
        [0.007000194715323116, 0.008215619739868077, 0.009015288576903608], rel=1e-8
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


def test_hull_white_cap_floor_fit_matches_the_shared_fixture() -> None:
    config = CapFloorCalibrationConfig(HW["scalar_config"]["fit_tolerance"], fixed_kappa=0.03)
    curve = discount_curve()
    quotes = cap_floor_quotes()[1:2]
    params, report = calibrate_hull_white_to_cap_floors(curve, quotes, config)
    # The two-year cap alone gives this constant volatility.
    assert report.success
    assert params.kappa == 0.03
    assert params.sigma == pytest.approx(0.007565416987476882, rel=1e-8)
    expected = HW["scalar"]
    assert report.success is expected["success"]
    assert params.kappa == expected["params"]["kappa"]
    assert params.sigma == pytest.approx(expected["params"]["sigma"], rel=1e-8)
    explicit, _ = calibrate_hull_white_to_cap_floors(curve, quotes, config, forward=curve)
    assert explicit == params
    with pytest.raises(ValueError, match="invalid swap frequency 'monthly'"):
        CapFloorCalibrationConfig(1e-6, frequency="monthly")


def test_hull_white_swaption_fit_matches_the_shared_fixture() -> None:
    quotes = [SwaptionQuote.from_json(json.dumps(quote)) for quote in HW["swaption_quotes"]]
    params, report = calibrate_hull_white_to_swaptions(discount_curve(), quotes, HW["swaption_fit_tolerance"])
    # Independent expiry-measure Gaussian coupon-bond integration,
    # least squares on the six ATM normal volatilities. Relative precision
    # matches the solver comparison below.
    assert report.success
    assert params.kappa == pytest.approx(0.06338794231178829, rel=1e-6)
    assert params.sigma == pytest.approx(0.00846802544993166, rel=1e-6)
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
        "index_version": 1,
        "upfront_basis": "clean",
        "settlement_date": "2026-05-13",
        "schedule": {"type": "quarterly", "first_accrual_day": "2026-03-20", "calendar_id": "nyse"},
        "terms": {
            "first_covered_day": "2026-03-20",
            "settlement": {
                "protection": {"type": "civil_day"},
                "include_today": True,
                "quote": {"type": "dirty"},
                "claims": {"type": "scheduled"},
                "limits": {
                    "normalized_tolerance": 1e-8,
                    "max_depth": 20,
                    "grid_step": 0.001,
                    "max_factor_evaluations": 100000000,
                    "max_state_visits": 20000000000,
                },
            },
        },
        "credit_events": [],
        "fit_tolerance": 0.001,
        "attachment": 0.03,
        "detachment": 0.07,
        "maturity": "2031-05-08",
        "upfront_fraction": 0.0425,
        "coupon_bp": 100.0,
        "convention": {"currency": "USD", "doc_clause": "cr14"},
    }
    # A signed running coupon is independent of the signed upfront.
    for coupon in (0.0, -50.0):
        signed = CdsTrancheQuote(fields | {"coupon_bp": coupon})
        assert signed.coupon_bp == coupon
        assert signed.schedule == fields["schedule"]
        assert signed.terms == fields["terms"]
    half_percent = CdsTrancheQuote(fields | {"attachment": 0.0, "detachment": 0.005})
    assert (half_percent.attachment, half_percent.detachment) == (0.0, 0.005)
    assert CdsTrancheQuote(fields | {"attachment": 0.01, "detachment": 1.0}).detachment == 1.0
    invalid: list[dict[str, Any]] = [
        {"attachment": -0.01},
        {"detachment": math.nextafter(0.03, 1.0)},
        {"detachment": 1.01},
        {"attachment": 0.07},
        {"upfront_fraction": 4.25},
        {"schedule": {"type": "bespoke", "slices": []}},
        {"convention": {"currency": "USD", "doc_clause": "bad_clause"}},
        {"convention": {"currency": "NOT_CURRENCY", "doc_clause": "cr14"}},
        {"maturity": "not-a-date"},
    ]
    invalid.extend(
        {field: value}
        for field in ("attachment", "detachment", "upfront_fraction", "coupon_bp")
        for value in (math.nan, math.inf, -math.inf)
    )
    for patch in invalid:
        # A non-finite float is not JSON, so the params object itself is rejected.
        with pytest.raises(
            ValueError,
            match=r"attachment|detachment|upfront_fraction|coupon_bp|schedule|NOT_CURRENCY|bad_clause|date|CdsTrancheQuote params",
        ):
            CdsTrancheQuote(fields | patch)


@pytest.mark.parametrize(("enabled", "limit"), [(False, 1), (True, 0), (True, 1), (True, 1000)])
def test_explanation_options_reach_step_report(enabled: bool, limit: int) -> None:
    envelope = json.loads(json.dumps(PARITY["envelope"]))
    envelope["plan"]["settings"] = json.loads(
        CalibrationConfig(explain={"enabled": enabled, "max_entries": limit}).to_json()
    )
    result = calibrate(CalibrationEnvelope.from_json(json.dumps(envelope)))
    report = json.loads(result.step_report("USD-OIS").to_json())
    if enabled:
        trace = report["explanation"]
        count = len(PARITY["step_report"]["residual_ids"])
        assert len(trace["entries"]) == min(count, limit)
        assert trace["truncated"] == (count > limit)
        assert trace["max_entries"] == limit
    else:
        assert report.get("explanation") is None


def test_restored_parametric_market_prices_the_quoted_deposit() -> None:
    case = PARITY["restored_parametric"]
    result = calibrate(case["envelope"])
    assert result.success
    market = MarketContext.from_json(result.market.to_json())
    source = market.get_discounting("USD-NS")
    spec = case["deposit"]["instrument"]["spec"]
    assert source.df_on_date(spec["start_date"]) == pytest.approx(case["expected_spot_df"], abs=1e-10, rel=0)
    assert source.df_on_date(spec["maturity"]) == pytest.approx(case["expected_maturity_df"], abs=1e-10, rel=0)
    trade = Deposit.from_json(json.dumps(case["deposit"]))
    assert price_instrument(trade, market, "2025-01-02").value.amount == pytest.approx(0.0, abs=1e-4)


def test_scalar_cap_refit_replaces_piecewise_model_in_restored_market() -> None:
    case = PARITY["restored_cap_fit"]
    cap = CapFloor.from_json(json.dumps(case["cap"]))

    def restored_price(warm_start: bool) -> float:
        envelope = copy.deepcopy(case["envelope"])
        if warm_start:
            scalar = envelope["plan"]["steps"][0]
            envelope["plan"]["steps"].insert(
                0, scalar | {"id": "old-strip", "quote_set": "old-caps", "volatility_mode": "piecewise"}
            )
            quote = envelope["market_data"][0]["cap_floor_vol"]
            envelope["market_data"].append({
                "kind": "vol_quote",
                "cap_floor_vol": quote | {"id": "old-cap", "vol": 0.02},
            })
            envelope["plan"]["quote_sets"]["old-caps"] = ["old-cap"]
        result = calibrate(envelope)
        assert result.success
        market = MarketContext.from_json(result.market.to_json())
        models = json.loads(market.to_json())["cap_floor_hw1f_models"]
        assert len(models) == 1
        # T+2 USNY spot (Jan 6), quarterly ACT/360 SOFR forwards.
        # Invert the quoted cap premium under the payment measure at
        # kappa 0.0342. Reprice the Apr 2 trade with the fitted volatility.
        assert models[0]["volatility"]["scalar"] == pytest.approx(0.01061628919006621, rel=1e-8)
        return price_instrument(cap, market, "2025-01-02", "hull_white_1f").value.amount

    cold = restored_price(False)
    assert cold == pytest.approx(case["expected_pv"], abs=1e-6, rel=1e-10)
    assert cold == pytest.approx(142795.33678656412, rel=1e-10)
    warm = restored_price(True)
    assert warm == pytest.approx(142795.33678656412, rel=1e-10)
    assert warm == pytest.approx(cold, abs=1e-7, rel=0)


def _cdx_calibration_envelope() -> dict[str, Any]:
    fixture = (
        Path(__file__).parents[2] / "finstack-quant/calibration/examples/market_bootstrap/05_cdx_base_correlation.json"
    )
    envelope = json.loads(fixture.read_text())
    envelope.pop("$schema", None)
    return envelope


def test_fitted_curve_keeps_its_pool_after_unbinding_and_restoration() -> None:
    result = calibrate(_cdx_calibration_envelope())
    assert result.success
    market = MarketContext.from_json(result.market.to_json())
    key = "CDX-NA-IG-46"
    original = market.get_credit_index(key)
    assert original.num_constituents == 125
    assert original.correlation_bindings[0]["quote_ids"]
    hazard = original.index_credit_curve
    curve = original.base_correlation_curve
    market.insert_credit_index(key, CreditIndexData(125, 0.4, hazard, curve, []))
    restored = MarketContext.from_json(market.to_json())
    before = restored.to_json()
    with pytest.raises(ValueError, match="original tranche fit"):
        restored.insert_credit_index(key, CreditIndexData(100, 0.4, hazard, curve, original.correlation_bindings))
    assert restored.to_json() == before
    restored.insert_credit_index(key, original)
    assert restored.get_credit_index(key).correlation_bindings == original.correlation_bindings


def test_restored_tranche_selects_the_quoted_index_version_and_maturity() -> None:
    envelope = _cdx_calibration_envelope()
    result = calibrate(envelope)
    assert result.success
    market = MarketContext.from_json(result.market.to_json())
    wire = copy.deepcopy(PARITY["restored_tranche"])
    spec = wire["instrument"]["spec"]
    bindings = market.get_credit_index(spec["credit_index_id"]).correlation_bindings
    assert len(bindings) == 1
    binding = bindings[0]
    assert (binding["series"], binding["index_version"], binding["maturity"]) == (46, 1, "2031-06-20")
    assert binding["copula_fingerprint"]
    trade = CdsTranche.from_json(json.dumps(wire))
    quote = next(q for q in envelope["market_data"] if q["kind"] == "cds_tranche_quote")
    pv = price_instrument(trade, market, "2026-05-08").value.amount
    # USD 10m tranche, 0.1% native fit allowance.
    assert spec["notional"]["amount"] == "10000000"
    assert quote["fit_tolerance"] == 0.001
    assert abs(pv) <= 10_000
    spec["index_version"] = 2
    with pytest.raises((ValueError, KeyError), match=r"correlation|Correlation"):
        price_instrument(CdsTranche.from_json(json.dumps(wire)), market, "2026-05-08")


def test_student_t_fit_reprices_the_settled_quote_after_market_restoration() -> None:
    fixture = (
        Path(__file__).parents[2]
        / "finstack-quant/valuations/credit/tests/fixtures/student_t_two_name_calibration.json"
    )
    envelope = json.loads(fixture.read_text())
    (step,) = envelope["plan"]["steps"]
    quote = next(row for row in envelope["market_data"] if row["kind"] == "cds_tranche_quote")
    result = calibrate(envelope)
    assert result.success
    market = MarketContext.from_json(result.market.to_json())
    stale = json.loads(market.to_json())
    (fit,) = stale["student_t_fits"]
    (pool,) = stale["credit_indices"]
    assert pool["composition"]["num_constituents"] == 2
    pool["composition"]["num_constituents"] = 3
    with pytest.raises(ValueError, match=r"Student-t fit .*original credit pool"):
        MarketContext.from_json(json.dumps(stale))
    assert fit["id"] == step["fit_id"]
    assert fit["quote_id"] == quote["id"]
    assert fit["degrees_of_freedom"] == pytest.approx(32.0, abs=1e-6, rel=0)
    assert fit["correlation"] == step["correlation"]

    wire = copy.deepcopy(PARITY["restored_student_t"])
    spec = wire["instrument"]["spec"]
    settlement, cash = spec["upfront"]
    assert settlement == quote["settlement_date"]
    assert float(cash["amount"]) == quote["upfront_fraction"]

    def price() -> float:
        return price_instrument(CdsTranche.from_json(json.dumps(wire)), market, step["base_date"]).value.amount

    assert price() == pytest.approx(0.0, abs=1e-10, rel=0)
    spec["index_version"] = 2
    with pytest.raises(ValueError, match=r"Student-t fit.*different index"):
        price()


def test_fra_quote_must_match_the_registered_index_tenor() -> None:
    fixture = (
        Path(__file__).parents[2] / "finstack-quant/calibration/examples/market_bootstrap/02_usd_3m_forward_curve.json"
    )
    envelope = json.loads(fixture.read_text())
    envelope.pop("$schema", None)
    quote = next(q for q in envelope["market_data"] if q["id"] == "FRA-SOFR-3M-12X15")
    quote["end"] = {"date": "2027-11-12"}
    with pytest.raises(CalibrationEnvelopeError, match=r"FRA.*tenor of USD-SOFR-3M"):
        calibrate(envelope)
