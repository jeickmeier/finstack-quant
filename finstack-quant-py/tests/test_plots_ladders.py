"""The plotted shock coordinates, signs and sensitivity units come from native risk ladders."""

from datetime import date

from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant.core.dates import DayCount, VolatilityClock
from finstack_quant.core.market_data import DiscountCurve, MarketContext, VolSurface
from finstack_quant.reporting import plots
from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import Bond, EquityOption, RiskLadder, price_instrument, risk_ladder

_DAY = date(2024, 2, 1)
_SHOCKS = [-25.0, -5.0, 0.0, 5.0, 10.0, 25.0]


@pytest.fixture(scope="module")
def option_ladder() -> RiskLadder:
    option = EquityOption.example()
    market = MarketContext().insert(DiscountCurve.flat(option.discount_curve_id, _DAY, 0.04, "act_365f"))
    market.insert(
        VolSurface(
            option.vol_surface_id,
            [0.25, 0.5],
            [4000, 4500, 5000],
            [[0.2, 0.2, 0.2], [0.2, 0.2, 0.2]],
            secondary_axis="strike",
            quote_type="black_lognormal",
            interpolation_mode="vol",
            expiry_clock=VolatilityClock(_DAY, DayCount.ACT_365F),
        )
    )
    assert option.div_yield_id is not None
    market.insert_price(option.spot_id, 4500.0, "USD").insert_price(option.div_yield_id, 0.015)

    def reprice(shock: float) -> ValuationResult:
        op = OperationSpec.equity_price_pct([option.spot_id], shock)
        shifted = apply_scenario(ScenarioSpec("SPX", [op]), market, _DAY)
        return price_instrument(option, shifted.market, _DAY)

    return risk_ladder(reprice, spot=4500.0, shocks=_SHOCKS)


def test_equity_ladder_against_black_scholes(option_ladder: RiskLadder) -> None:
    # Independent Black-Scholes worksheet. 141 ACT/365 days, 100 calls, 1.5% dividend yield.
    # Neighbours are USD 4.50 apart from each mark. Allow cancellation in second differences.
    np.testing.assert_allclose(
        option_ladder.pv,
        [
            210.6255434332418,
            13670.653222239274,
            24282.669249201215,
            38406.88133214812,
            55480.34955133962,
            116882.78739217267,
        ],
        rtol=0,
        atol=1e-8,
    )
    np.testing.assert_allclose(
        option_ladder.pnl,
        [-24072.043705767974, -10612.016026961941, 0.0, 14124.212082946906, 31197.680302138404, 92600.11814297145],
        rtol=0,
        atol=1e-8,
    )
    np.testing.assert_allclose(
        option_ladder.delta,
        [
            1.4751220616095868,
            39.02395142609849,
            55.239731076118105,
            69.86935915802476,
            81.29590164973908,
            96.78765711528831,
        ],
        rtol=0,
        atol=1e-9,
    )
    np.testing.assert_allclose(
        option_ladder.gamma,
        [
            0.008890188565393696,
            0.0719122084257923,
            0.07021649720730766,
            0.05860843903523077,
            0.042739022238593966,
            0.008725144643118077,
        ],
        rtol=0,
        atol=1e-10,
    )


@pytest.fixture(scope="module")
def bond_ladder() -> RiskLadder:
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, _DAY, 0.04, "act_365f"))

    def reprice(shock: float) -> ValuationResult:
        op = OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, shock)
        shifted = apply_scenario(ScenarioSpec("rates", [op]), market, _DAY)
        return price_instrument(bond, shifted.market, _DAY)

    return risk_ladder(reprice, shocks=_SHOCKS, step=0.5)


@pytest.mark.parametrize("field", ["gamma", "delta", "pnl"])
def test_ladder_preserves_irregular_shocks_signs_and_units(
    field: str, option_ladder: RiskLadder, bond_ladder: RiskLadder
) -> None:
    for ladder, xlabel, unit in [(option_ladder, "Spot shock (%)", "spot unit"), (bond_ladder, "Shock (bp)", "bp")]:
        plot = ladder.plot if field == "pnl" else getattr(ladder.plot, field)
        figure = Figure()
        ax = figure.subplots()
        assert plot(ax=ax) is ax
        assert figure.axes == [ax]
        np.testing.assert_array_equal(ax.lines[0].get_xdata(), _SHOCKS)
        np.testing.assert_array_equal(ax.lines[0].get_ydata(), getattr(ladder, field))
        assert ax.lines[0].get_label() == ladder.instrument_id
        assert ax.get_xlabel() == xlabel
        ylabel = {"delta": f"Delta (USD / {unit})", "gamma": f"Gamma (USD / {unit}²)", "pnl": "P&L (USD)"}
        assert ax.get_ylabel() == ylabel[field]
        assert ax.xaxis.get_major_formatter()(5) == "+5"
        assert ax.xaxis.get_major_formatter()(0) == "0"
        assert ax.xaxis.get_major_formatter()(-5) == "-5"
        np.testing.assert_array_equal(ax.lines[1].get_xdata(), [0, 0])
        if field == "pnl":
            np.testing.assert_array_equal(ax.lines[2].get_ydata(), [0, 0])
            assert ax.lines[0].get_ydata()[2] == 0.0


def test_bond_signed_delta_is_not_inverted_or_compressed_by_the_origin(bond_ladder: RiskLadder) -> None:
    ax = bond_ladder.plot.delta(ax=Figure().subplots())
    assert max(bond_ladder.delta) < 0.0
    assert ax.get_ylim()[1] < 0.0


def test_overlay_preserves_existing_labels_and_does_not_duplicate_zero_lines(option_ladder: RiskLadder) -> None:
    ax = Figure().subplots()
    ax.set_title("Scenario comparison")
    ax.set_xlabel("Move from initial spot (%)")
    option_ladder.plot(ax=ax, label="First run")
    option_ladder.plot(ax=ax, label="Second run")
    assert ax.get_title() == "Scenario comparison"
    assert ax.get_xlabel() == "Move from initial spot (%)"
    assert ax.get_legend_handles_labels()[1] == ["First run", "Second run"]
    assert len(ax.lines) == 4


def test_ladder_charts_have_one_route(option_ladder: RiskLadder) -> None:
    for name in ("pnl_ladder", "delta_ladder", "gamma_ladder"):
        assert name not in plots.__all__
        assert not hasattr(plots, name)
    assert not hasattr(option_ladder.plot, "pnl")
    assert not hasattr(option_ladder.to_arrow(), "plot")
