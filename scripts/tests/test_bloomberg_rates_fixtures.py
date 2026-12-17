"""Independent rate risk and price checks using the archived SWPM and OAS terms."""

import csv
from datetime import date, timedelta
from itertools import pairwise
import json
from math import exp, expm1, sqrt
import os
from pathlib import Path
from statistics import NormalDist

import pytest

from finstack_quant.calibration import calibrate
from finstack_quant.core.dates import HolidayCalendar, add_business_days
from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations.instruments import price_instrument

BLOOMBERG = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/golden/data/pricing/bloomberg"


def test_fra_direct_risk_is_independent_of_calibration_metadata() -> None:
    """Reprice the May trade on a calibrated short curve and the identical bare factors."""
    path = BLOOMBERG.parents[5] / "calibration/examples/market_bootstrap/02_usd_3m_forward_curve.json"
    envelope = json.loads(path.read_text())
    envelope.pop("$schema")
    calibrated = calibrate(envelope).market
    snapshot = json.loads(calibrated.to_json())
    for curve in snapshot["curves"]:
        assert curve.pop("rate_calibration") is not None
    bare = MarketContext.from_json(json.dumps(snapshot))
    trade = json.loads((BLOOMBERG / "fra/usd_fra_3x6.json").read_text())["instrument"]
    spec = trade["instrument"]["spec"]
    spec.pop("metric_pricing_overrides")  # Use the ordinary 1 bp direct risk settings.
    spec.update(discount_curve_id="USD-OIS", forward_curve_id="USD-SOFR-3M")
    today = date.fromisoformat(envelope["plan"]["steps"][0]["base_date"])
    metrics = ["dv01", "forward_pv01", "bucketed_dv01"]
    with_recipe, without_recipe = [
        price_instrument(trade, market, today, model="discounting", metrics=metrics) for market in (calibrated, bare)
    ]
    for key in metrics:
        assert with_recipe.metrics[key] == pytest.approx(without_recipe.metrics[key], abs=1e-8, rel=0)
    # The calibrated cubic curve has no positive 30Y factor. A shock that
    # starts at 20Y has no overlap with either endpoint of this five-month trade.
    assert with_recipe.metrics["bucketed_dv01::USD-SOFR-3M::30y"] == 0
    assert with_recipe.metrics["bucketed_dv01"] == pytest.approx(with_recipe.metrics["dv01"], abs=1e-6, rel=0)


def _swpm_caplet(spec, curve, today, start, end, payment):
    """Compute the first-order compound payoff and dPV/dsigma from independent OU increments."""
    config = spec["instrument_pricing_overrides"]["model_config"]
    kappa = config["hw1f_mean_reversion"]
    sigma = config["hw1f_sigma"]
    overnight = spec["overnight_coupon"]
    calendar = HolidayCalendar(overnight["fixing_calendar_id"])
    cutoff = overnight["compounding"]["compounded_with_rate_cutoff"]["cutoff_days"]
    last_fixing = add_business_days(end, -cutoff - 1, calendar)
    assert calendar.is_business_day(start)
    assert calendar.is_business_day(end)

    # Differentiate log growth. Repeated uses of the cutoff rate share one state,
    # with each use weighted by its actual accrual days, including weekends.
    growth = 1.0
    loadings = {}
    day = start
    while day < end:
        following = add_business_days(day, 1, calendar)
        fixing = min(day, last_fixing)
        maturity = add_business_days(fixing, 1, calendar)
        ratio = curve.df(fixing) / curve.df(maturity)
        weight = (following - day).days / (maturity - fixing).days
        factor = 1 + weight * (ratio - 1)
        growth *= factor
        bond_loading = -expm1(-kappa * (maturity - fixing).days / 365) / kappa
        loadings[fixing] = loadings.get(fixing, 0) + weight * ratio * bond_loading / factor
        day = following

    # A unit-sigma OU innovation drives all later fixings. Propagate their
    # combined exposure backward instead of summing pairwise covariances.
    exposure = variance = 0.0
    for left, right in reversed(list(pairwise([today, *loadings]))):
        dt = (right - left).days / 365
        exposure += loadings[right]
        variance += exposure**2 * (-expm1(-2 * kappa * dt)) / (2 * kappa)
        exposure *= exp(-kappa * dt)

    # Price the growth payoff directly. The ACT/360 rate denominator cancels.
    unit_std = growth * sqrt(variance)
    intrinsic = growth - 1 - float(spec["strike"]) * (end - start).days / 360
    discounted_face = float(spec["notional"]["amount"]) * curve.df(payment) / curve.df(today)
    z = intrinsic / (sigma * unit_std)
    normal = NormalDist()
    pv = discounted_face * (intrinsic * normal.cdf(z) + sigma * unit_std * normal.pdf(z))
    vega = discounted_face * 0.01 * unit_std * normal.pdf(z)
    return pv, vega, discounted_face * max(intrinsic, 0.0)


def test_swpm_cap_cashflow_reconciliation() -> None:
    """Check every caplet and independently rebuild the native sigma-vega benchmark."""
    path = BLOOMBERG / "cap_floor/usd_cap_5y_atm_black.json"
    fixture = json.loads(path.read_text())
    with path.with_name(f"{path.stem}__cashflows.csv").open(newline="") as file:
        rows = list(csv.DictReader(file))
    assert len(rows) == 20
    expected = fixture["expected"]
    assert sum(float(row["pv_usd"]) for row in rows) == pytest.approx(expected["npv"], abs=0.005, rel=0)

    instrument = fixture["instrument"]
    spec = instrument["instrument"]["spec"]
    today = date.fromisoformat(fixture["metadata"]["valuation_date"])
    market = calibrate(fixture["market"]["envelope"]).market
    curve = market.get_discount(spec["discount_curve_id"])
    assert spec["day_count"] == "act_360"
    assert spec["forward_curve_id"] == spec["discount_curve_id"]
    overnight = spec["overnight_coupon"]
    calendar = HolidayCalendar(overnight["payment_calendar_id"])
    model = fixture["model"]
    cap = price_instrument(instrument, market, today, model=model, metrics=["hw_sigma_vega"])
    start = date.fromisoformat(spec["start_date"])
    maturity = date.fromisoformat(spec["maturity"])
    spec["rate_option_type"] = "caplet"
    tol = {k: fixture["tolerances"]["npv"][k] for k in ("abs", "rel")}
    native_total = analytic_vega = intrinsic_gap = absolute_gap = 0.0
    residuals = {}
    for row in rows:
        payment = date.fromisoformat(row["payment_date"])
        end = start + timedelta(days=int(row["days"]))
        assert payment == add_business_days(end, overnight["payment_lag_days"], calendar)
        observed = float(row["pv_usd"])
        intrinsic = float(row["intrinsic_pv_usd"])
        # The two components and total are each displayed to cents.
        assert intrinsic + float(row["time_pv_usd"]) == pytest.approx(observed, abs=0.015, rel=0)
        spec.update(start_date=start.isoformat(), maturity=end.isoformat())
        caplet = price_instrument(instrument, market, today, model=model, metrics=["hw_sigma_vega"])
        pv, vega, model_intrinsic = _swpm_caplet(spec, curve, today, start, end, payment)
        assert caplet.price == pytest.approx(pv, abs=1e-6, rel=0), payment
        assert caplet.metrics["hw_sigma_vega"] == pytest.approx(vega, abs=0.05, rel=0), payment
        native_total += caplet.price
        analytic_vega += vega
        intrinsic_gap += model_intrinsic - intrinsic
        difference = caplet.price - observed
        absolute_gap += abs(difference)
        if caplet.price != pytest.approx(observed, **tol):
            residuals[row["payment_date"]] = f"{difference:+.2f}"
        start = end

    assert start == maturity
    assert native_total == pytest.approx(cap.price, abs=1e-6, rel=0)
    print(
        f"Analytic USD per 0.01 HW sigma {analytic_vega:.8f}, intrinsic difference {intrinsic_gap:+.2f}, sum of absolute PV differences {absolute_gap:.2f}"
    )
    assert expected["hw_sigma_vega"] == pytest.approx(analytic_vega, abs=1e-6, rel=0)
    assert cap.metrics["hw_sigma_vega"] == pytest.approx(analytic_vega, abs=0.05, rel=0)
    if residuals:
        print("SWPM caplet PV differences (USD)", residuals)
    # Until Bloomberg supplies the calibration, the ordinary golden test bounds
    # the outstanding aggregate discrepancy. A matching total must never mask
    # compensating cashflow errors. Strict mode always checks every caplet.
    strict = os.getenv("GOLDEN_IGNORE_NON_EXECUTABLE", "").strip().lower() in {"1", "true", "yes", "on"}
    if strict or cap.price == pytest.approx(expected["npv"], **tol):
        assert not residuals, f"SWPM caplet PV differences (USD) {residuals}"


def test_swpm_cap_hw_sigma_vega_matches_price_derivative() -> None:
    """Hold the curves and mean reversion fixed and differentiate the cap price per 0.01 sigma."""
    fixture = json.loads((BLOOMBERG / "cap_floor/usd_cap_5y_atm_black.json").read_text())
    instrument = fixture["instrument"]
    config = instrument["instrument"]["spec"]["instrument_pricing_overrides"]["model_config"]
    sigma = config["hw1f_sigma"]
    market = calibrate(fixture["market"]["envelope"]).market
    today = date.fromisoformat(fixture["metadata"]["valuation_date"])
    model = fixture["model"]
    result = price_instrument(instrument, market, today, model=model, metrics=["hw_sigma_vega"])

    def price(shift: float) -> float:
        config["hw1f_sigma"] = sigma + shift
        return price_instrument(instrument, market, today, model=model, metrics=[]).price

    # Extrapolate two smaller central differences to remove the leading squared-step error.
    h = 0.000025
    fine = (price(h) - price(-h)) / (2 * h)
    coarse = (price(2 * h) - price(-2 * h)) / (4 * h)
    vega = 0.01 * (4 * fine - coarse) / 3
    # The production one-basis-point difference retains its own truncation error.
    assert result.metrics["hw_sigma_vega"] == pytest.approx(vega, abs=0.05, rel=0)


def test_bhccn_callable_bond_uses_archived_quotes() -> None:
    """Keep the DES/YAS and OAS1 references distinct on the original callable bond."""
    fixture = json.loads((BLOOMBERG / "bond/bhccn_10_2032_callable_bloomberg.json").read_text())
    instrument = fixture["instrument"]
    spec = instrument["instrument"]["spec"]
    as_of = date.fromisoformat(fixture["metadata"]["valuation_date"])
    assert as_of == date(2026, 5, 1)
    assert spec["settlement_days"] == 2
    assert spec["attributes"]["meta"]["oas_settlement_date"] == "2026-05-05"
    assert spec["call_put"]["calls"]
    assert spec["instrument_pricing_overrides"]["market_quotes"]["quoted_clean_price_pct"] == 103.3975
    expected = fixture["expected"]
    assert expected["ytm"] == 0.09242
    assert expected["option_free_ytm"] == 0.08815
    assert expected["embedded_option_value"] == -19_800.0

    market = calibrate(fixture["market"]["envelope"]).market
    result = price_instrument(instrument, market, as_of, model=fixture["model"], metrics=["ytm", "oas"])
    for key in ("ytm", "oas"):
        assert result.metrics[key] == pytest.approx(expected[key], abs=fixture["tolerances"][key]["abs"], rel=0)
