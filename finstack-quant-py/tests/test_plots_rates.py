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

_USD_SERIES = {
    "series_id": "US-CPI-U",
    "reference_base": "fixture=100",
    "seasonally_adjusted": False,
    "currency": "USD",
    "selection": "first",
}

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
        assert result.plot.pv_bridge(ax=ax) is ax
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
    result.plot.pv_bridge(ax=full)
    assert result.flows[0]["native_pv"] is None  # Excluded issue-date funding.
    assert len(full.patches) == len(result.flows[1:]) + len(result.recovery) + 1
    assert full.patches[0].get_height() == result.recovery[0]["pv"]
    assert len(full.get_xticklabels()) < len(full.patches)
    payload = json.loads(result.to_json())
    payload["reconciles_with_base_value"] = False
    with pytest.raises(ValueError, match="cannot restore non-reconciling cashflow envelope"):
        InstrumentCashflowEnvelope.from_json(json.dumps(payload)).plot.pv_bridge(ax=failed)
    assert not failed.has_data()


def test_leg_pv_preserves_each_payment_across_currencies_and_kinds(market: MarketContext) -> None:
    swap, xccy, missing = Figure().subplots(1, 3)
    fixed_float = instrument_cashflows(InterestRateSwap.example(), market, _DAY, "discounting")
    floating = instrument_cashflows(XccySwap.example(), market, _DAY, "discounting")
    assert fixed_float.plot.leg_pv(ax=swap) is swap
    assert {line.get_label() for line in swap.lines[1:]} == {"USD · fixed", "USD · floating"}
    floating.plot.leg_pv(kind="floating", ax=xccy)
    series = {line.get_label(): line for line in xccy.lines[1:]}
    assert set(series) == {"EUR · floating", "USD · floating"}
    assert xccy.get_ylabel() == "Payment PV (USD)"
    for currency in ("EUR", "USD"):
        rows = [row for row in floating.flows if row["currency"] == currency and row["kind"] == "floating"]
        line = series[f"{currency} · floating"]
        np.testing.assert_array_equal(line.get_ydata(), [row["pv"] for row in rows])
        np.testing.assert_array_equal(line.get_xdata(), np.array([row["date"] for row in rows], dtype="datetime64[D]"))
    with pytest.raises(ValueError, match="No priced payments"):
        floating.plot.leg_pv(kind="fixed", ax=missing)
    with pytest.raises(ValueError, match="inflation index ratio"):
        fixed_float.plot.inflation_index_ratio(ax=missing)
    assert not missing.has_data()


def test_inflation_ratio_keeps_the_coupon_and_principal_on_maturity(market: MarketContext) -> None:
    curve = InflationCurve(
        "US-CPI",
        _DAY,
        [(0, 100), (12, 130)],
        series=_USD_SERIES,
        day_count="act_365f",
        interp="linear",
        extrapolation="extend",
    )
    index = InflationIndex("US-CPI", [InflationObservation("2023-08-01", 99.8, "2023-09-15")], _USD_SERIES, _DAY)
    months = [date(y, m, 1) for y in range(2023, 2035) for m in range(1, 13)]
    releases = [InflationExpectedRelease(d, date(d.year + (d.month == 12), d.month % 12 + 1, 15), _DAY) for d in months]
    market.insert(curve).insert_inflation_index(index.with_expected_releases(releases))
    bond = InflationLinkedBond.example().to_builder().deflation_protection("none").build()
    result = instrument_cashflows(bond, market, _DAY, "discounting")
    ax = Figure().subplots()
    assert result.plot.inflation_index_ratio(ax=ax) is ax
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
    assert cube.plot(ax=rates) is rates
    np.testing.assert_array_equal(rates.images[0].get_array(), [[0.02, 0.023, 0.025], [0.03, 0.034, 0.036]])
    assert [t.get_text() for t in rates.get_xticklabels()] == ["2", "5", "10"]
    assert rates.texts[0].get_text() == "2.00%"
    cube.plot("rho", ax=rho)
    assert rho.images[0].get_clim() == (-1, 1)
    with pytest.raises(ValueError, match="No shift"):
        cube.plot("shift", ax=missing)
    assert not missing.has_data()


def test_swaption_smile_keeps_quote_conventions_and_tenor_order(cube: VolCube) -> None:
    figure = Figure()
    normal, black, shifted = figure.subplots(1, 3)
    # Independent 80-digit Decimal exact CEV distance with the Hagan midpoint
    # correction at the three forwards, beta 0.5, nu 0.4, rho -0.2.
    # Normal values are in bp. Black values are decimal vols. Allow only binary64 rounding.
    for convention, panel, expected in (
        (
            "normal",
            normal,
            [
                [42.80848903598252, 49.057540739895515, 60.509842489845646],
                [46.051605418757966, 49.052040283650655, 59.15648961725874],
                [48.57484974212741, 49.507345165348646, 58.37755396972489],
            ],
        ),
        (
            "black_lognormal",
            black,
            [
                [0.21444019274433002, 0.19921287371390642, 0.20998648777611334],
                [0.21491376623234032, 0.1864530225204093, 0.1928023833737648],
                [0.2171435071748475, 0.18076994589378922, 0.1831325234809983],
            ],
        ),
    ):
        grid = materialize_cube_expiry_slice(cube, 1.0, [0.02, 0.03, 0.04], convention, "vol", "SABR-EXPIRY")
        assert grid.plot(ax=panel) is panel
        assert isinstance(panel.xaxis.get_major_formatter(), PercentFormatter)
        assert isinstance(panel.yaxis.get_major_formatter(), PercentFormatter) == (convention == "black_lognormal")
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
    grid.plot(ax=shifted)
    assert shifted.lines[0].get_label().endswith("shift 1.00%")
    assert shifted.lines[1].get_label().endswith("shift 2.00%")
    FigureCanvasAgg(figure).draw()
