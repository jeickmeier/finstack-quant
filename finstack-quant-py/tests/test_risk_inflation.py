"""Independent inflation calibration, stub pricing and Fisher breakeven controls."""

from __future__ import annotations

import datetime
from decimal import Decimal
import json

import pytest

from finstack_quant.attribution import AttributionInputs, attribute_pnl
from finstack_quant.calibration import (
    CalibrationEnvelope,
    CalibrationEnvelopeError,
    CalibrationPlan,
    CalibrationStep,
    InflationCurveParams,
    InflationQuote,
    calibrate,
)
from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import (
    DiscountCurve,
    InflationCurve,
    InflationExpectedRelease,
    InflationIndex,
    InflationObservation,
    MarketContext,
)
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import Bond, InflationLinkedBond, InflationSwap, price_instrument

_EUR_SERIES = {
    "series_id": "EU-HICP",
    "reference_base": "fixture=100",
    "seasonally_adjusted": False,
    "currency": "EUR",
    "selection": "first",
}
_GBP_SERIES = {
    "series_id": "UK-RPI",
    "reference_base": "fixture=100",
    "seasonally_adjusted": False,
    "currency": "GBP",
    "selection": "first",
}
_USD_SERIES = {
    "series_id": "US-CPI-U",
    "reference_base": "fixture=100",
    "seasonally_adjusted": False,
    "currency": "USD",
    "selection": "first",
}


def _rpi_envelope(rate: float, method: str | dict[str, object], lag: str = "none") -> CalibrationEnvelope:
    params = InflationCurveParams(
        curve_id="UK-RPI",
        currency="GBP",
        base_date="2025-01-15",
        discount_curve_id="GBP-SONIA",
        index="UK-RPI",
        observation_lag=lag,
        base_cpi=100.0,
        source_base_date="2025-01-01",
        source_base_cpi=100.0,
        day_count="act_365f",
        calendar_id=None,
        method=method,
        interpolation="linear",
        extrapolation="flat",
    )
    plan = CalibrationPlan([CalibrationStep("UK-RPI", params)], id="rpi", quote_sets={"UK-RPI": ["ZC1Y"]})
    quote = InflationQuote.inflation_swap("ZC1Y", "2026-01-15", rate, "UK-RPI", "UK-RPI")
    index = InflationIndex("UK-RPI", [], _GBP_SERIES, "2025-01-15").with_expected_releases([
        InflationExpectedRelease("2026-01-01", "2026-02-15", "2025-01-15")
    ])
    discount = DiscountCurve.flat("GBP-SONIA", "2025-01-15", 0.0, "act_365f")
    return CalibrationEnvelope(plan, [quote, index], [{"kind": "discount_curve", **json.loads(discount.to_json())}])


def test_an_inflation_index_is_a_typed_market_datum() -> None:
    """A typed InflationIndex enters an envelope as the same datum as its tagged dict."""
    typed = _rpi_envelope(0.02, "bootstrap")
    index = InflationIndex("UK-RPI", [], _GBP_SERIES, "2025-01-15").with_expected_releases([
        InflationExpectedRelease("2026-01-01", "2026-02-15", "2025-01-15")
    ])
    tagged = CalibrationEnvelope(
        typed.plan,
        [typed.market_data[0], {"kind": "inflation_fixings", **json.loads(index.to_json())}],
        typed.prior_market,
    )

    assert typed.market_data[1]["kind"] == "inflation_fixings"
    assert typed.to_json() == tagged.to_json()


@pytest.mark.parametrize(
    ("method", "solver"),
    [
        ("bootstrap", "sequential_bootstrap"),
        ({"global_solve": {"use_analytical_jacobian": False}}, "global_fit_lm_weighted_lsq"),
    ],
)
@pytest.mark.parametrize(
    ("rate", "endpoint", "residual"),
    [(0.02, 102.0, 0.0), (-0.01, 99.0, 0.0), (1e-17, 100.0, -1e-17), (-1e-17, 100.0, 1e-17)],
)
def test_rpi_calibration_endpoint_and_quote_residual(
    method: str | dict[str, object], solver: str, rate: float, endpoint: float, residual: float
) -> None:
    # UK-RPI uses one full year and a January step fixing. At unit DF the
    # tiny quotes imply 100 ± 1e-15, both rounding to a CPI of 100. Only
    # the signed contractual coupon remains in the per-unit residual.
    result = calibrate(_rpi_envelope(rate, method))
    report = result.step_report("UK-RPI")
    assert result.success
    assert report.success
    assert report.solver_method == solver
    assert report.residual_units == "pv_per_unit_notional"
    assert report.residuals == {"ZC1Y": residual}
    curve = result.market.get_inflation_curve("UK-RPI")
    assert curve.get_series() == _GBP_SERIES
    assert curve.base_date == datetime.date(2025, 1, 1)
    assert curve.knots == [0.0, 1.0]
    assert curve.cpi("2025-01-01") == 100.0
    assert curve.cpi("2026-01-01") == endpoint


def test_rpi_day_lag_rejection() -> None:
    with pytest.raises(CalibrationEnvelopeError, match="day-based observation lags"):
        calibrate(_rpi_envelope(0.02, "bootstrap", "60D"))


def _stub(base: float) -> InflationSwap:
    return InflationSwap.from_json(
        json.dumps({
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "inflation_swap",
                "spec": {
                    "id": "ADJ",
                    "notional": {"amount": "1000000000000000", "currency": "USD"},
                    "start_date": "2025-01-01",
                    "maturity": "2025-04-01",
                    "fixed_rate": "0",
                    "inflation_index_id": "US-CPI-U",
                    "inflation_series": _USD_SERIES,
                    "discount_curve_id": "USD-OIS",
                    "day_count": "act_365f",
                    "business_day_convention": "unadjusted",
                    "side": "pay",
                    "lag": {"months": 3},
                    "interpolation": "step",
                    "base_cpi": base,
                    "attributes": {},
                },
            },
        })
    )


@pytest.mark.parametrize(
    ("base", "pv", "par", "par_tolerance"),
    [
        (80.0, 250_000_000_000_000.0, 1.4718604091701963, 1e-15),
        (100.00000000000001, -0.14210854715202, -5.763291078943033e-16, 3e-31),
        (99.99999999999999, 0.14210854715202006, 5.763291078943036e-16, 3e-31),
    ],
)
def test_published_cpi_over_irregular_stub(base: float, pv: float, par: float, par_tolerance: float) -> None:
    # Independent 120-digit Decimal worksheet, also in rates/tests/inflation_swap/pricing.rs.
    # January CPI 100, unit DF, 90/365 year. Par annualizes the exact CPI ratio.
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2025-01-31", 0.0, "act_365f"))
    market.insert_inflation_index(
        InflationIndex("US-CPI-U", [InflationObservation("2025-01-01", 100.0, "2025-01-31")], _USD_SERIES, "2025-01-31")
    )
    result = price_instrument(_stub(base), market, "2025-01-31", metrics=["par_rate", "pv_inflation"])
    assert abs(result["par_rate"] - par) < par_tolerance
    assert abs(result["pv_inflation"] - pv) < 1.2e-16
    assert abs(result.value.amount - pv) < 1.2e-16
    assert result.value.currency == Currency("USD")


def test_published_revision_does_not_satisfy_first_release_swap() -> None:
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2025-01-31", 0.0, "act_365f"))
    market.insert_inflation_index(
        InflationIndex(
            "US-CPI-U",
            [InflationObservation("2025-01-01", 101.0, "2025-01-31")],
            {**_USD_SERIES, "selection": "revision-1"},
            "2025-01-31",
        )
    )
    contract = _stub(80.0)
    assert contract.inflation_series == _USD_SERIES
    with pytest.raises(ValueError, match="series or release selection"):
        price_instrument(contract, market, "2025-01-31")


def test_stub_rejects_zero_cpi() -> None:
    with pytest.raises(ValueError, match="Values must be positive"):
        _stub(0.0)


def _linker(
    maturity: str,
    frequency: str,
    knots: list[tuple[float, float]],
    *,
    nominal_clean_price_pct: float | None = None,
) -> float:
    builder = (
        InflationLinkedBond
        .builder()
        .id("CPI-BOND")
        .notional(Money(1_000_000.0, Currency("USD")))
        .issue_date("2025-01-01")
        .maturity(maturity)
        .real_coupon(Decimal("0.04"))
        .frequency(frequency)
        .day_count("30_360")
        .base_date("2025-01-01")
        .base_cpi(100.0)
        .indexation_method("tips")
        .lag("none")
        .deflation_protection("none")
        .business_day_convention("unadjusted")
        .stub("none")
        .discount_curve_id("USD-OIS")
        .inflation_index_id("US-CPI")
        .inflation_series(_USD_SERIES)
        .instrument_pricing_overrides({"market_quotes": {"quoted_clean_price_pct": 100.0}})
        .attributes({})
    )
    if nominal_clean_price_pct is not None:
        benchmark = (
            Bond
            .builder()
            .id("NOM-BENCH")
            .notional(Money(1_000_000.0, Currency("USD")))
            .issue_date("2025-01-01")
            .maturity(maturity)
            .cashflow_spec({
                "fixed": {
                    "coupon_type": "cash",
                    "rate": "0",
                    "schedule": {
                        "frequency": {"count": 1, "unit": "years"},
                        "day_count": "30_360",
                        "business_day_convention": "unadjusted",
                        "calendar_id": "usny",
                        "stub": "none",
                        "grid": "natural",
                        "payment_lag_days": 0,
                        "adjust_accrual_dates": False,
                    },
                }
            })
            .quote_compounding("periodic(1)")
            .discount_curve_id("USD-OIS")
            .settlement_convention({
                "settlement_days": 0,
                "settlement_calendar_id": "usny",
                "ex_coupon_days": 0,
                "ex_coupon_after_record": False,
                "ex_coupon_calendar_id": "usny",
            })
            .instrument_pricing_overrides({"market_quotes": {"quoted_clean_price_pct": nominal_clean_price_pct}})
            .build()
        )
        builder = builder.nominal_benchmark_bond(benchmark)
    bond = builder.build()
    market = MarketContext().insert(
        DiscountCurve("USD-OIS", "2025-01-01", knots, day_count="act_365f", interp="log_linear", extrapolation="extend")
    )
    market.insert(
        InflationCurve(
            "US-CPI",
            "2025-01-01",
            [(0.0, 100.0), (2.0, 100.0)],
            series=_USD_SERIES,
            day_count="act_365f",
            interp="linear",
            extrapolation="flat",
        )
    )
    market.insert_inflation_index(
        InflationIndex(
            "US-CPI", [InflationObservation("2025-01-01", 100.0, "2025-01-01")], _USD_SERIES, "2025-01-01"
        ).with_expected_releases([
            InflationExpectedRelease("2025-02-01", "2025-03-15", "2025-01-01"),
            InflationExpectedRelease("2025-03-01", "2025-04-15", "2025-01-01"),
            InflationExpectedRelease("2025-07-01", "2025-08-15", "2025-01-01"),
            InflationExpectedRelease("2025-08-01", "2025-09-15", "2025-01-01"),
            InflationExpectedRelease("2026-01-01", "2026-02-15", "2025-01-01"),
            InflationExpectedRelease("2026-02-01", "2026-03-15", "2025-01-01"),
        ])
    )
    return price_instrument(bond, market, "2025-01-01", metrics=["breakeven_inflation"])["breakeven_inflation"]


@pytest.mark.parametrize(
    ("df", "expected"),
    [
        (0.970873786407767, -0.00999615532487506),
        (0.9999999999999999, -0.0388312187620145),
        (1.0000000000000002, -0.03883121876201482),
    ],
)
def test_linker_fisher_breakeven(df: float, expected: float) -> None:
    # Offline 120-digit Decimal, exact input DF. The par real coupon yields
    # 4.04% effective; the 1y zero-coupon nominal benchmark priced at 100*df
    # has annual yield 1/df - 1. Fisher uses (1/df) / 1.0404 - 1.
    # Allow 1e-12 for the real-yield solve.
    actual = _linker(
        "2026-01-01",
        "6M",
        [(0.0, 1.0), (0.5, 0.9950371902099892), (1.0, df)],
        nominal_clean_price_pct=100.0 * df,
    )
    assert abs(actual - expected) < 1e-12


def test_linker_requires_nominal_benchmark_bond() -> None:
    # Breakeven inflation rejects implicit curve-zero fallback and requires an
    # explicit comparable nominal benchmark bond (Rec 05 §4).
    with pytest.raises(ValueError, match=r"breakeven_inflation.*nominal_benchmark_bond"):
        _linker("2026-01-01", "6M", [(0.0, 1.0), (0.5, 0.9950371902099892), (1.0, 0.970873786407767)])


def _cpi_market(one_year: float, two_year: float, unrelated: float) -> MarketContext:
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2025-01-01", 0.0, "act_365f"))
    market.insert_inflation_index(
        InflationIndex("US-CPI", [], _USD_SERIES, "2025-01-01").with_expected_releases([
            InflationExpectedRelease("2026-01-01", "2026-02-12", "2025-01-01")
        ])
    )
    market.insert(
        InflationCurve(
            "US-CPI",
            "2025-01-01",
            [(0.0, 100.0), (0.5, 100.0), (1.0, one_year), (2.0, two_year), (3.0, 100.0), (30.0, 100.0)],
            series=_USD_SERIES,
            day_count="act_365f",
            interp="linear",
            extrapolation="flat",
        )
    )
    market.insert(
        InflationCurve(
            "EU-HICP",
            "2025-01-01",
            [(0.0, 100.0), (30.0, unrelated)],
            series=_EUR_SERIES,
            day_count="act_365f",
            interp="linear",
            extrapolation="flat",
        )
    )
    return market


@pytest.mark.parametrize(
    ("one_year", "two_year", "shift_bp", "pnl"),
    [
        (100.00000000000001, 100.0, 1.578983857244667e-13, 0.01578983857244667),
        (99.99999999999999, 100.0, -1.578983857244667e-13, -0.01578983857244667),
        (101.0, 99.0, 5.541596785133283, 554159678513.3282),
    ],
)
def test_cpi_metric_attribution(one_year: float, two_year: float, shift_bp: float, pnl: float) -> None:
    # Independent 120-digit Decimal. Average the one-year growth change,
    # the two-year square-root growth change and seven zeros in bp.
    # Unit discount gives USD 1e11 per bp. The 1bp finite difference
    # amplifies CPI rounding by about 1e4, hence 2e-12 relative on P&L.
    trade = (
        InflationSwap
        .builder()
        .id("CPI-ATTR")
        .notional(Money(1e15, Currency("USD")))
        .start_date("2025-01-01")
        .maturity("2026-01-01")
        .fixed_rate(Decimal("0"))
        .base_cpi(100.0)
        .inflation_index_id("US-CPI")
        .inflation_series(_USD_SERIES)
        .discount_curve_id("USD-OIS")
        .day_count("act_365f")
        .business_day_convention("unadjusted")
        .side("pay")
        .lag("none")
        .interpolation("step")
        .attributes({})
        .build()
    )
    inputs = AttributionInputs(
        _cpi_market(100.0, 100.0, 100.0),
        _cpi_market(one_year, two_year, 180.0),
        "2025-01-01",
        "2025-01-01",
        "metrics_based",
        metrics=["inflation01"],
    )
    result = attribute_pnl(trade, inputs)
    assert not result.result_invalid
    (step,) = result.sensitivity_steps
    assert step["factor"] == "Inflation"
    assert step["move_unit"] == "basis_point"
    assert step["market_move"] == pytest.approx(shift_bp, rel=2e-15, abs=0.0)
    assert result.inflation_curves_pnl == pytest.approx(pnl, rel=2e-12, abs=0.0)
