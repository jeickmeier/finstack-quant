"""The plotted shock coordinates, signs and sensitivity units come from native risk ladders."""

from datetime import date

from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting import plots
from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import Bond, EquityOption, price_instrument, risk_ladder

_DAY = date(2024, 2, 1)
_SHOCKS = [-25.0, -5.0, 0.0, 5.0, 10.0, 25.0]


@pytest.fixture(scope="module")
def option_ladder() -> ArrowTable:
    option = EquityOption.example()
    market = MarketContext().insert(DiscountCurve.flat(option.discount_curve_id, _DAY, 0.04, "act_365f"))
    assert option.div_yield_id is not None
    market.insert_price(option.spot_id, 4500.0, "USD").insert_price(option.div_yield_id, 0.015)

    def reprice(shock: float) -> ValuationResult:
        op = OperationSpec.equity_price_pct([option.spot_id], shock)
        shifted = apply_scenario(ScenarioSpec("SPX", [op]), market, _DAY)
        return price_instrument(
            option,
            shifted.market,
            _DAY,
            extras={"instrument_pricing_overrides": {"market_quotes": {"implied_volatility": 0.2}}},
        )

    return risk_ladder(reprice, spot=4500.0, shocks=_SHOCKS)


@pytest.fixture(scope="module")
def bond_ladder() -> ArrowTable:
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, _DAY, 0.04, "act_365f"))

    def reprice(shock: float) -> ValuationResult:
        op = OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, shock)
        shifted = apply_scenario(ScenarioSpec("rates", [op]), market, _DAY)
        return price_instrument(bond, shifted.market, _DAY)

    return risk_ladder(reprice, shocks=_SHOCKS, step=0.5)


@pytest.mark.parametrize("field", ["gamma", "delta", "pnl"])
def test_ladder_preserves_irregular_shocks_signs_and_units(
    field: str, option_ladder: ArrowTable, bond_ladder: ArrowTable
) -> None:
    plot = getattr(plots, f"{field}_ladder")
    for table, xlabel, unit in [(option_ladder, "Spot shock (%)", "spot unit"), (bond_ladder, "Shock (bp)", "bp")]:
        values = table.to_dict()
        figure = Figure()
        ax = figure.subplots()
        assert plot(table, ax=ax) is ax
        assert figure.axes == [ax]
        np.testing.assert_array_equal(ax.lines[0].get_xdata(), _SHOCKS)
        np.testing.assert_array_equal(ax.lines[0].get_ydata(), values[field])
        assert ax.lines[0].get_label() == values["instrument_id"][0]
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


def test_bond_signed_delta_is_not_inverted_or_compressed_by_the_origin(bond_ladder: ArrowTable) -> None:
    ax = plots.delta_ladder(bond_ladder, ax=Figure().subplots())
    assert max(bond_ladder.to_dict()["delta"]) < 0.0
    assert ax.get_ylim()[1] < 0.0


def test_overlay_preserves_existing_labels_and_does_not_duplicate_zero_lines(option_ladder: ArrowTable) -> None:
    ax = Figure().subplots()
    ax.set_title("Scenario comparison")
    ax.set_xlabel("Move from initial spot (%)")
    plots.pnl_ladder(option_ladder, ax=ax, label="First run")
    plots.pnl_ladder(option_ladder, ax=ax, label="Second run")
    assert ax.get_title() == "Scenario comparison"
    assert ax.get_xlabel() == "Move from initial spot (%)"
    assert ax.get_legend_handles_labels()[1] == ["First run", "Second run"]
    assert len(ax.lines) == 4


def test_unrelated_arrow_table_is_rejected_before_drawing() -> None:
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, _DAY, 0.04, "act_365f"))
    result = price_instrument(bond, market, _DAY)
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="risk_ladder"):
        plots.gamma_ladder(result.to_arrow(), ax=ax)
    assert not ax.has_data()
