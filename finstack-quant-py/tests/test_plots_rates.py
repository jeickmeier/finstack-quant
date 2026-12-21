"""Exercise settlement, indexation and swaption diagnostics on native results."""

from __future__ import annotations

from datetime import date
import json

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.ticker import PercentFormatter
import numpy as np
import pytest

from finstack_quant.core.market_data import (
    DiscountCurve,
    ForwardCurve,
    FxMatrix,
    HazardCurve,
    InflationCurve,
    InflationExpectedRelease,
    InflationIndex,
    InflationObservation,
    MarketContext,
    SabrParameterData,
    VolCube,
    VolCubeExpirySlice,
)
from finstack_quant.core.money import Money
from finstack_quant.models.volatility import materialize_cube_expiry_slice
from finstack_quant.reporting import plots
from finstack_quant.valuations.instruments import (
    Bond,
    FxForward,
    FxSwap,
    InflationLinkedBond,
    InstrumentCashflowEnvelope,
    InterestRateSwap,
    XccySwap,
    instrument_cashflows,
    price_instrument,
)

_DAY = "2023-09-29"


@pytest.fixture
def market() -> MarketContext:
    fx = FxMatrix(None)
    fx.set_quotes([("EUR", "USD", 1.10)])
    return (
        MarketContext()
        .insert_fx(fx)
        .insert(DiscountCurve.flat("USD-OIS", _DAY, 0.045, "act_365f"))
        .insert(DiscountCurve.flat("EUR-OIS", _DAY, 0.032, "act_365f"))
        .insert(ForwardCurve.flat("USD-SOFR-3M", _DAY, 0.046, "act_365f"))
        .insert(ForwardCurve.flat("EUR-EURIBOR-3M", _DAY, 0.034, "act_365f"))
    )


def test_fx_reconciliation_uses_signed_translated_pvs(market: MarketContext) -> None:
    figure = Figure()
    for instrument, ax in zip((FxForward.example(), FxSwap.example()), figure.subplots(1, 2), strict=True):
        result = instrument_cashflows(instrument, market, _DAY, "discounting")
        assert plots.cashflow_pv_bridge(result, ax=ax) is ax
        payments = result.flows
        assert payments[0]["currency"] == "EUR"
        assert payments[0]["pv"] != float(payments[0]["native_pv"]["amount"])
        assert [bar.get_height() for bar in ax.patches[:-1]] == [row["pv"] for row in payments]
        assert ax.patches[-1].get_height() == pytest.approx(price_instrument(instrument, market, _DAY).price)
        assert ax.patches[-1].get_y() == 0
        assert "EUR notional" in ax.get_xticklabels()[0].get_text()
        assert ax.get_ylabel() == "Present value (USD m)"
    FigureCanvasAgg(figure).draw()


def test_bridge_preserves_recoveries_and_rejects_a_failed_reconciliation(market: MarketContext) -> None:
    market.insert(HazardCurve.flat("ISSUER", _DAY, 0.08, 0.4, "act_365f"))
    bond = Bond.zero_coupon("B", Money(100, "USD"), _DAY, "2023-10-10", "continuous", "USD-OIS")
    bond = bond.to_builder().credit_curve_id("ISSUER").build()
    result = instrument_cashflows(bond, market, _DAY, "hazard_rate")
    full, failed = Figure().subplots(1, 2)
    plots.cashflow_pv_bridge(result, ax=full)
    assert result.flows[0]["native_pv"] is None  # Excluded issue-date funding.
    assert len(full.patches) == len(result.flows[1:]) + len(result.recovery) + 1
    assert full.patches[0].get_height() == result.recovery[0]["pv"]
    assert len(full.get_xticklabels()) < len(full.patches)
    payload = json.loads(result.to_json())
    payload["reconciles_with_base_value"] = False
    with pytest.raises(ValueError, match="does not reconcile"):
        plots.cashflow_pv_bridge(InstrumentCashflowEnvelope.from_json(json.dumps(payload)), ax=failed)
    assert not failed.has_data()


def test_leg_pv_preserves_each_payment_across_currencies_and_kinds(market: MarketContext) -> None:
    swap, xccy, missing = Figure().subplots(1, 3)
    fixed_float = instrument_cashflows(InterestRateSwap.example(), market, _DAY, "discounting")
    floating = instrument_cashflows(XccySwap.example(), market, _DAY, "discounting")
    assert plots.leg_pv(fixed_float, ax=swap) is swap
    assert {line.get_label() for line in swap.lines[1:]} == {"USD · fixed", "USD · floating"}
    plots.leg_pv(floating, kind="floating", ax=xccy)
    series = {line.get_label(): line for line in xccy.lines[1:]}
    assert set(series) == {"EUR · floating", "USD · floating"}
    assert xccy.get_ylabel() == "Payment PV (USD)"
    for currency in ("EUR", "USD"):
        rows = [row for row in floating.flows if row["currency"] == currency and row["kind"] == "floating"]
        line = series[f"{currency} · floating"]
        np.testing.assert_array_equal(line.get_ydata(), [row["pv"] for row in rows])
        np.testing.assert_array_equal(line.get_xdata(), np.array([row["date"] for row in rows], dtype="datetime64[D]"))
    with pytest.raises(ValueError, match="No priced payments"):
        plots.leg_pv(floating, kind="fixed", ax=missing)
    with pytest.raises(ValueError, match="inflation index ratio"):
        plots.inflation_index_ratio(fixed_float, ax=missing)
    assert not missing.has_data()


def test_inflation_ratio_keeps_the_coupon_and_principal_on_maturity(market: MarketContext) -> None:
    curve = InflationCurve(
        "US-CPI", _DAY, [(0, 100), (12, 130)], day_count="act_365f", interp="linear", extrapolation="extend"
    )
    index = InflationIndex("US-CPI", [InflationObservation("2023-08-01", 99.8, "2023-09-15")], "USD", _DAY)
    months = [date(y, m, 1) for y in range(2023, 2035) for m in range(1, 13)]
    releases = [InflationExpectedRelease(d, date(d.year + (d.month == 12), d.month % 12 + 1, 15), _DAY) for d in months]
    market.insert(curve).insert_inflation_index(index.with_expected_releases(releases))
    bond = InflationLinkedBond.example().to_builder().deflation_protection("none").build()
    result = instrument_cashflows(bond, market, _DAY, "discounting")
    ax = Figure().subplots()
    assert plots.inflation_index_ratio(result, ax=ax) is ax
    line = ax.lines[-1]
    dates = np.asarray(line.get_xdata())
    assert dates[-1] == dates[-2]
    np.testing.assert_array_equal(line.get_ydata(), [row["inflation_index_ratio"] for row in result.flows])


@pytest.fixture
def cube() -> VolCube:
    nodes = [SabrParameterData(0.03, 0.5, 0.4, -0.2)] * 6
    return VolCube("USD", [1.0, 2.0], [2.0, 5.0, 10.0], nodes, [0.02, 0.023, 0.025, 0.03, 0.034, 0.036])


def test_sabr_grid_coordinates_and_missing_shift(cube: VolCube) -> None:
    rates, rho, missing = Figure().subplots(1, 3)
    assert plots.sabr_grid(cube, ax=rates) is rates
    np.testing.assert_array_equal(rates.images[0].get_array(), [[0.02, 0.023, 0.025], [0.03, 0.034, 0.036]])
    assert [t.get_text() for t in rates.get_xticklabels()] == ["2", "5", "10"]
    assert rates.texts[0].get_text() == "2.00%"
    plots.sabr_grid(cube, "rho", ax=rho)
    assert rho.images[0].get_clim() == (-1, 1)
    with pytest.raises(ValueError, match="No shift"):
        plots.sabr_grid(cube, "shift", ax=missing)
    assert not missing.has_data()


def test_swaption_smile_keeps_quote_conventions_and_tenor_order(cube: VolCube) -> None:
    figure = Figure()
    normal, black, shifted = figure.subplots(1, 3)
    # Independent decimal Hagan expansion at the three forwards, beta 0.5, nu 0.4, rho -0.2.
    # Normal values are in bp. Black values are decimal vols. Allow only binary64 rounding.
    for convention, panel, expected in (
        (
            "normal",
            normal,
            [
                [42.80848903598252, 49.0472100577127, 60.418575831482435],
                [46.05117518102396, 49.05025667462693, 59.110962902905534],
                [48.572661648323454, 49.5071074490824, 58.350999016407265],
            ],
        ),
        (
            "lognormal",
            black,
            [
                [0.21444019274433004, 0.19917092560366262, 0.20966983711165726],
                [0.21491175840259283, 0.18644624299927548, 0.19265402000462076],
                [0.21713372585105473, 0.18076907792281138, 0.1830492256865773],
            ],
        ),
    ):
        grid = materialize_cube_expiry_slice(cube, 1.0, [0.02, 0.03, 0.04], convention)
        assert plots.swaption_smile(grid, ax=panel) is panel
        assert isinstance(panel.xaxis.get_major_formatter(), PercentFormatter)
        assert isinstance(panel.yaxis.get_major_formatter(), PercentFormatter) == (convention == "lognormal")
        for line, row in zip(panel.lines, expected, strict=True):
            np.testing.assert_allclose(line.get_ydata(), row, rtol=1e-13, atol=0)
            np.testing.assert_array_equal(line.get_xdata(), [0.02, 0.03, 0.04])
    grid = VolCubeExpirySlice(
        "USD",
        1.0,
        [5.0, 10.0],
        [0.02, 0.03],
        [0.2, 0.3, 0.22, 0.31],
        quote_type="shifted_black_lognormal",
        displacements=[0.01, 0.02],
    )
    plots.swaption_smile(grid, ax=shifted)
    assert shifted.lines[0].get_label().endswith("shift 1.00%")
    assert shifted.lines[1].get_label().endswith("shift 2.00%")
    FigureCanvasAgg(figure).draw()
