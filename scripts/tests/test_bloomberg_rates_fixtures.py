"""Independent rate risk and price checks using the archived SWPM and OAS terms."""

import csv
from datetime import date
import json
import os
from pathlib import Path

import pytest

from finstack_quant.calibration import calibrate
from finstack_quant.core.dates import HolidayCalendar, add_business_days
from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations.instruments import CapFloor, ForwardRateAgreement, price_instrument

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
    # Reuse the trade terms with the calibration example's curve IDs and
    # standard direct risk settings. Leave the SWPM 10 bp scenario intact.
    fixture = json.loads((BLOOMBERG / "fra/usd_fra_3x6.json").read_text())
    ticket = ForwardRateAgreement.from_json(json.dumps(fixture["instrument"]))
    trade = (
        ForwardRateAgreement
        .builder()
        .id("FRA-DIRECT-RISK")
        .notional(ticket.notional)
        .start_date(ticket.start_date)
        .maturity(ticket.maturity)
        .fixed_rate(ticket.fixed_rate)
        .day_count(ticket.day_count)
        .fixing_date(ticket.fixing_date)
        .fixing_calendar_id(ticket.fixing_calendar_id)
        .fixing_business_day_convention(ticket.fixing_business_day_convention)
        .reset_lag_days(ticket.reset_lag_days)
        .side(ticket.side)
        .discount_curve_id("USD-OIS")
        .forward_curve_id("USD-SOFR-3M")
        .build()
    )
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


def test_swpm_cap_cashflow_reconciliation() -> None:
    """Compare every native caplet with its HW1F reference and with the SWPM screen."""
    path = BLOOMBERG / "cap_floor/usd_cap_5y_atm_black.json"
    fixture = json.loads(path.read_text())
    with path.with_name(f"{path.stem}__cashflows.csv").open(newline="") as file:
        screen = list(csv.DictReader(file))
    hw1f_path = BLOOMBERG.parents[3] / "fixtures" / f"{path.stem}__hw1f.csv"
    with hw1f_path.open(newline="") as file:
        reference = list(csv.DictReader(file))
    assert len(screen) == len(reference) == 20

    # The SWPM summary NPV is the sum of the displayed payments, each shown to cents.
    assert sum(float(row["pv_usd"]) for row in screen) == pytest.approx(fixture["expected"]["npv"], abs=0.005, rel=0)
    # Reconcile the HW1F caplet CSV sums against the cap-level regression pins.
    assert sum(float(row["pv_usd"]) for row in reference) == pytest.approx(257_834.9977767918, abs=1e-6, rel=0)
    assert sum(float(row["hw_sigma_vega_usd"]) for row in reference) == pytest.approx(
        fixture["expected"]["hw_sigma_vega"], abs=1e-6, rel=0
    )

    ticket = CapFloor.from_json(json.dumps(fixture["instrument"]))
    today = fixture["metadata"]["valuation_date"]
    market = calibrate(fixture["market"]["envelope"]).market
    model = fixture["model"]
    assert ticket.start_date.isoformat() == reference[0]["start_date"]
    assert ticket.maturity.isoformat() == reference[-1]["maturity"]
    assert ticket.forward_curve_id == ticket.discount_curve_id
    assert fixture["instrument"]["instrument"]["spec"]["day_count"] == "act_360"
    # Curve 490 bootstrap + analytical HW1F caplet reconciliation described in
    # cap_floor/RECONCILIATION.md. PV in USD, vega in USD per 0.01 sigma.
    cap = price_instrument(ticket, market, today, model=model, metrics=["hw_sigma_vega"])
    assert cap.price == pytest.approx(257_834.9977767918, abs=1e-6, rel=0)
    assert cap.metrics["hw_sigma_vega"] == pytest.approx(fixture["expected"]["hw_sigma_vega"], abs=0.05, rel=0)

    tol = {k: fixture["tolerances"]["npv"][k] for k in ("abs", "rel")}
    overnight = ticket.overnight_coupon
    assert overnight is not None
    calendar = HolidayCalendar(overnight["payment_calendar_id"])
    fixing_calendar = HolidayCalendar(overnight["fixing_calendar_id"])
    previous_end = ticket.start_date
    native_total = 0.0
    residuals = {}
    for row, expected in zip(screen, reference, strict=True):
        payment = row["payment_date"]
        assert payment == expected["payment_date"]
        start = date.fromisoformat(expected["start_date"])
        end = date.fromisoformat(expected["maturity"])
        assert start == previous_end
        assert (end - start).days == int(row["days"])
        assert fixing_calendar.is_business_day(start)
        assert fixing_calendar.is_business_day(end)
        assert add_business_days(end, overnight["payment_lag_days"], calendar).isoformat() == payment
        previous_end = end
        caplet = ticket.to_builder().rate_option_type("caplet").start_date(start).maturity(end).build()
        result = price_instrument(caplet, market, today, model=model, metrics=["hw_sigma_vega"])
        assert result.price == pytest.approx(float(expected["pv_usd"]), abs=1e-6, rel=0), payment
        assert result.metrics["hw_sigma_vega"] == pytest.approx(
            float(expected["hw_sigma_vega_usd"]), abs=0.05, rel=0
        ), payment
        native_total += result.price
        observed = float(row["pv_usd"])
        # The two SWPM components and their total are each displayed to cents.
        assert float(row["intrinsic_pv_usd"]) + float(row["time_pv_usd"]) == pytest.approx(observed, abs=0.015, rel=0)
        difference = result.price - observed
        # The recorded per-payment gap to SWPM may not move.
        assert difference == pytest.approx(float(expected["hw1f_minus_swpm_usd"]), abs=1e-6, rel=0), payment
        if result.price != pytest.approx(observed, **tol):
            residuals[payment] = f"{difference:+.2f}"

    assert previous_end == ticket.maturity
    assert native_total == pytest.approx(cap.price, abs=1e-6, rel=0)
    if residuals:
        print("SWPM caplet PV differences (USD)", residuals)
    # Until Bloomberg supplies the calibration, known_non_executable.json bounds
    # the aggregate discrepancy in the golden runners. A matching total must
    # never mask compensating cashflow errors. Strict mode checks every caplet.
    strict = os.getenv("GOLDEN_IGNORE_NON_EXECUTABLE", "").strip().lower() in {"1", "true", "yes", "on"}
    if strict or cap.price == pytest.approx(fixture["expected"]["npv"], **tol):
        assert not residuals, f"SWPM caplet PV differences (USD) {residuals}"


def test_bhccn_callable_bond_uses_archived_quotes() -> None:
    """Keep the DES/YAS and OAS1 references distinct on the original callable bond."""
    fixture = json.loads((BLOOMBERG / "bond/bhccn_10_2032_callable_bloomberg.json").read_text())
    instrument = fixture["instrument"]
    spec = instrument["instrument"]["spec"]
    as_of = date.fromisoformat(fixture["metadata"]["valuation_date"])
    assert as_of == date(2026, 5, 1)
    assert spec["settlement_days"] == 2
    # YAS and ASW list weekend payments on both 2028 coupon dates.
    assert spec["cashflow_spec"]["fixed"]["business_day_convention"] == "unadjusted"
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
