"""Monetary axes read without formatter patches, and the loss, FRTB and Merton path charts draw engine results."""

from __future__ import annotations

from datetime import date
import json
from pathlib import Path

from matplotlib.axes import Axes
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.ticker import PercentFormatter
import pytest

from finstack_quant.attribution import PnlAttribution
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.margin import FrtbSensitivities
from finstack_quant.models.correlation import PortfolioLossResult
from finstack_quant.models.credit import MertonModel
from finstack_quant.models.credit.recovery_waterfall import RecoveryClaim, allocate_recovery
from finstack_quant.models.liquidity import AlmgrenChrissModel, TradeParams
from finstack_quant.reporting import plots
from finstack_quant.statements import Evaluator, ModelBuilder, NormalizationResult, StatementResult, WaterfallSpec
from finstack_quant.statements_analytics import CorporateValuationResult
from finstack_quant.valuations.instruments import Bond, StructuredCredit, price_instrument

_ROOT = Path(__file__).resolve().parent


def _ticks(ax: Axes, axis: str = "y") -> list[str]:
    FigureCanvasAgg(ax.figure).draw()
    labels = ax.get_yticklabels() if axis == "y" else ax.get_xticklabels()
    return [label.get_text() for label in labels]


def _valuation(enterprise: str, debt: str, equity: str) -> CorporateValuationResult:
    def money(amount: str) -> dict[str, str]:
        return {"amount": amount, "currency": "USD"}

    return CorporateValuationResult.from_json(
        json.dumps({
            "enterprise_value": money(enterprise),
            "equity_value": money(equity),
            "net_debt": money(debt),
            "other_equity_claims": money("0"),
            "valuation_discount": money("0"),
            "terminal_value_pv": money("0"),
        })
    )


def test_amounts_from_one_million_read_in_millions_with_the_scale_in_the_label() -> None:
    ax = plots.equity_bridge(_valuation("210000000", "40000000", "170000000"), ax=Figure().subplots())
    assert ax.get_ylabel() == "Value (USD m)"
    # The bars keep currency units, so an overlay at the reported value lands on the total bar.
    assert ax.patches[-1].get_height() == 170_000_000
    assert "200" in _ticks(ax)
    assert not any("e+" in tick or "," in tick for tick in _ticks(ax))


def test_amounts_below_one_million_keep_whole_units_with_thousands_separators() -> None:
    ax = plots.equity_bridge(_valuation("250000", "50000", "200000"), ax=Figure().subplots())
    assert ax.get_ylabel() == "Value (USD)"
    assert "200,000" in _ticks(ax)


def test_amounts_from_one_billion_read_in_billions() -> None:
    builder = ModelBuilder("issuer").periods("2025..2026", "2025")
    builder.value_money("revenue", [("2025", Money(1_200_000_000.0, "USD")), ("2026", Money(1_400_000_000.0, "USD"))])
    ax = plots.statement_trend(Evaluator().evaluate(builder.build()), ["revenue"], ax=Figure().subplots())
    assert ax.get_ylabel() == "USD bn"
    assert ax.patches[0].get_height() == 1_200_000_000.0
    # Steps of 0.2 bn need one decimal: no repeated or rounded-away ticks.
    ticks = _ticks(ax)
    assert len(set(ticks)) == len(ticks)
    assert "1.2" in ticks


def test_small_amount_ticks_keep_the_decimals_their_step_needs() -> None:
    ax = plots.equity_bridge(_valuation("2.5", "0.5", "2"), ax=Figure().subplots())
    ticks = _ticks(ax)
    assert len(set(ticks)) == len(ticks)
    assert "0.5" in ticks
    assert "-0" not in ticks


def test_a_supplied_unit_names_the_values_and_keeps_them_unscaled() -> None:
    builder = ModelBuilder("issuer").periods("2025..2026", "2025")
    builder.value("revenue", [("2025", 1_250.0), ("2026", 1_400.0)])
    result = Evaluator().evaluate(builder.build())
    ax = plots.statement_trend(result, ["revenue"], unit="USD millions", ax=Figure().subplots())
    assert ax.get_ylabel() == "USD millions"
    assert "1,400" in _ticks(ax)
    bridge = plots.equity_bridge(_valuation("2400", "400", "2000"), unit="USD m", ax=Figure().subplots())
    assert bridge.get_ylabel() == "Value (USD m)"
    assert "2,000" in _ticks(bridge)


def test_scenario_comparison_scales_portfolio_pnl_and_names_its_rows() -> None:
    ax = plots.scenario_comparison({"Up": 1_500_000.0, "Down": -2_250_000.0}, ylabel="Position", ax=Figure().subplots())
    # Scalar values carry no currency, so they keep their units with separators.
    assert ax.get_xlabel() == "Value"
    assert ax.get_ylabel() == "Position"
    assert [t.get_text() for t in ax.texts] == ["+1,500,000", "-2,250,000"]
    assert "-2,000,000" in _ticks(ax, "x")


def test_pnl_waterfall_omits_buckets_below_the_currency_minor_unit() -> None:
    payload = json.loads((_ROOT / "data" / "attribution_bond.json").read_text())
    payload["result_invalid"] = False
    payload["residual"]["amount"] = "-0.000000000000000000000002"
    ax = plots.pnl_waterfall(PnlAttribution.from_json(json.dumps(payload)), ax=Figure().subplots())
    assert "Residual" not in [tick.get_text() for tick in ax.get_xticklabels()]
    payload["residual"]["amount"] = "0.01"
    ax = plots.pnl_waterfall(PnlAttribution.from_json(json.dumps(payload)), ax=Figure().subplots())
    assert "Residual" in [tick.get_text() for tick in ax.get_xticklabels()]


def test_portfolio_loss_draws_paths_engine_tail_measures_and_attachments() -> None:
    # Five equally likely losses; at 80% confidence the engine reports VaR 60 and ES 120.
    result = PortfolioLossResult.from_losses([0.0, 0.0, 60.0, 60.0, 120.0], 0.8)
    ax = plots.portfolio_loss(result, notional=200.0, attachments=[0.3], label="Pool", ax=Figure().subplots())
    assert ax.get_xlabel() == "Pool loss (% of notional)"
    assert ax.get_yscale() == "log"
    assert len(ax.patches) == 1  # one filled step outline of the 30 bins
    verticals = [line.get_xdata()[0] for line in ax.lines]
    assert verticals == [result.var, result.expected_shortfall, 60.0]
    assert [t.get_text() for t in ax.get_legend().get_texts()] == ["Pool", "Pool · VaR 80%", "Pool · ES"]
    assert "30%" in _ticks(ax, "x")
    tail = plots.portfolio_loss(result, kind="exceedance", currency="USD", ax=Figure().subplots())
    assert tail.get_xlabel() == "Loss (USD)"
    assert tail.get_ylabel() == "Share of paths losing more"
    with pytest.raises(ValueError, match="notional"):
        plots.portfolio_loss(result, attachments=[0.03], ax=Figure().subplots())
    with pytest.raises(ValueError, match="histogram or exceedance"):
        plots.portfolio_loss(result, kind="density", ax=Figure().subplots())  # type: ignore[arg-type]


def test_frtb_sensitivities_order_vertices_by_maturity_and_state_the_convention() -> None:
    book = FrtbSensitivities("USD")
    book.add_girr_delta("USD", "USD-OIS", "10Y", -50_000.0)
    book.add_girr_delta("USD", "USD-OIS", "2Y", 20_000.0)
    book.add_girr_delta("USD", "USD-OIS", "0.25Y", 1_000.0)
    book.add_equity_delta("SPX", 11, 7_000.0)
    ax = plots.frtb_sensitivities(book, "girr", ax=Figure().subplots())
    assert [t.get_text() for t in ax.get_xticklabels()] == ["0.25Y", "2Y", "10Y"]
    assert [patch.get_height() for patch in ax.patches] == [1_000.0, 20_000.0, -50_000.0]
    assert ax.get_title() == "FRTB GIRR delta · USD per 1 pp rate move"
    assert ax.get_ylabel() == "Delta (USD)"
    equity = plots.frtb_sensitivities(book, "equity", ax=Figure().subplots())
    assert [t.get_text() for t in equity.get_xticklabels()] == ["SPX"]
    with pytest.raises(ValueError, match="No fx delta"):
        plots.frtb_sensitivities(book, "fx", ax=Figure().subplots())


def test_simulated_paths_draws_merton_asset_paths() -> None:
    paths = MertonModel(100.0, 0.25, 80.0, 0.05).simulate_paths(6, 10, 1.0, seed=42, antithetic=False)
    ax = plots.simulated_paths(paths, count=4, ax=Figure().subplots())
    assert ax.get_ylabel() == "Asset value"
    assert len(ax.lines) == 4
    assert list(ax.lines[1].get_ydata()) == paths.path(1)
    assert list(ax.lines[0].get_xdata()) == paths.times


def test_recovery_waterfall_reads_an_estate_allocation() -> None:
    claims = [
        RecoveryClaim(
            id=name,
            seniority=rank,
            priority=priority,
            principal=60.0,
            accrued=0.0,
            penalties=0.0,
            collateral_haircut=0.0,
            collateral_value=None,
        )
        for name, rank, priority in (("senior", "senior_unsecured", 1), ("junior", "subordinated", 2))
    ]
    # Absolute priority: an estate of 100 pays the senior 60 in full and the junior 40 of its 60.
    ax = plots.recovery_waterfall(allocate_recovery(100.0, claims), currency="USD", ax=Figure().subplots())
    assert [t.get_text() for t in ax.get_yticklabels()] == ["senior · 100.0%", "junior · 66.7%"]
    assert [p.get_width() for p in ax.patches] == [60.0, 40.0, 0.0, 20.0]
    assert ax.get_xlabel() == "Claim (USD)"
    with pytest.raises(ValueError, match="omit case"):
        plots.recovery_waterfall(allocate_recovery(100.0, claims), "Stress", ax=Figure().subplots())


def test_normalization_walk_uses_capped_add_backs_and_the_engine_total() -> None:
    result = NormalizationResult.from_json(
        '{"value_type":{"type":"monetary","currency":"USD"},"period":"2025Q1","base_value":120000000.0,'
        '"final_value":146000000.0,"adjustments":[{"adjustment_id":"r","name":"Restructuring","raw_amount":30000000.0,'
        '"capped_amount":26000000.0,"is_capped":true,"adjusted_value":146000000.0}]}'
    )
    ax = plots.normalization_walk(result, ax=Figure().subplots())
    assert [p.get_height() for p in ax.patches] == [120_000_000.0, 26_000_000.0, 146_000_000.0]
    assert ax.get_ylabel() == "Value (USD m)"


def _trend(amount: float) -> StatementResult:
    builder = ModelBuilder("issuer").periods("2025..2026", "2025")
    builder.value_money("debt", [("2025", Money(amount, "USD")), ("2026", Money(amount, "USD"))])
    return Evaluator().evaluate(builder.build())


@pytest.mark.parametrize(
    ("first", "second", "label"), [(400_000.0, 2_000_000.0, "USD"), (2_000_000.0, 400_000.0, "USD m")]
)
def test_overlays_keep_the_first_charts_scale_and_label(first: float, second: float, label: str) -> None:
    ax = plots.statement_trend(_trend(first), ["debt"], ax=Figure().subplots())
    plots.statement_trend(_trend(second), ["debt"], ax=ax)
    assert ax.get_ylabel() == label
    ticks = _ticks(ax)
    # Ticks read 2,000,000 under "USD", or 2 under "USD m": never a mix.
    assert ("2,000,000" in ticks) == (label == "USD")


def test_shared_axes_restate_each_panels_label_at_the_shared_scale() -> None:
    left, right = Figure().subplots(1, 2, sharey=True)
    plots.statement_trend(_trend(2_000_000.0), ["debt"], ax=left)
    plots.statement_trend(_trend(400_000.0), ["debt"], ax=right)
    assert (left.get_ylabel(), right.get_ylabel()) == ("USD m", "USD m")
    assert "2.00" in _ticks(left)


def test_a_callers_own_label_keeps_whole_units() -> None:
    ax = Figure().subplots()
    ax.set_ylabel("Debt outstanding")
    plots.statement_trend(_trend(2_000_000.0), ["debt"], ax=ax)
    assert ax.get_ylabel() == "Debt outstanding"
    assert "2,000,000" in _ticks(ax)


def test_a_declared_fraction_under_a_callers_unit_keeps_decimal_ticks() -> None:
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f"))
    mark = price_instrument(bond, market, bond.issue_date, metrics=["ytm"])
    assert mark.metric_units()["ytm"] == "decimal"
    percent = plots.metric_history([mark], "ytm", ax=Figure().subplots())
    assert isinstance(percent.yaxis.get_major_formatter(), PercentFormatter)
    plain = plots.metric_history([mark], "ytm", unit="Yield (decimal)", ax=Figure().subplots())
    assert not isinstance(plain.yaxis.get_major_formatter(), PercentFormatter)
    assert not any(tick.endswith("%") for tick in _ticks(plain))


def test_capital_structure_cashflows_stack_the_engine_totals() -> None:
    bond = Bond.fixed("A", Money(100.0, "USD"), 0.06, date(2025, 1, 1), date(2025, 12, 31), "short_front", "OIS")
    builder = ModelBuilder("issuer").periods("2025Q1..Q4", None)
    builder.value("cash", [(q, 30.0) for q in ("2025Q1", "2025Q2", "2025Q3", "2025Q4")])
    spec = WaterfallSpec(
        priority_of_payments=["fees", "interest", "amortization", "equity"], available_cash_node="cash"
    )
    flows = Evaluator().evaluate(builder.add_debt("A", bond).waterfall(spec).build()).cs_cashflows
    ax = plots.capital_structure_cashflows(flows, ax=Figure().subplots())
    interest = [patch.get_height() for patch in ax.patches[:4]]
    principal = [patch.get_height() for patch in ax.patches[4:8]]
    assert interest == [flows.get_component("interest_expense_cash", "total", p) for p in flows.periods]
    assert principal == [flows.get_component("principal_payment", "total", p) for p in flows.periods]
    # Each principal bar starts on top of that period's interest bar.
    assert [patch.get_y() for patch in ax.patches[4:8]] == interest


def test_yield_curve_smooth_forwards_read_the_engine_rate_table() -> None:
    curve = DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f")
    ax = plots.yield_curve(curve, smooth=True, label="flat", ax=Figure().subplots())
    forwards = ax.lines[1]
    assert forwards.get_label() == "Fwd · flat"
    assert len(forwards.get_xdata()) == 200
    # A flat 4% continuous curve has a 4% forward everywhere.
    assert all(rate == pytest.approx(0.04, abs=1e-12) for rate in forwards.get_ydata())


def test_execution_cost_orders_horizons_and_plots_engine_amounts() -> None:
    model = AlmgrenChrissModel(1e-7, 1e-4, 0.5)
    estimates = {days: model.estimate_cost(TradeParams(10_000.0, days, 0.02, 100.0)) for days in (5.0, 1.0)}
    ax = plots.execution_cost(estimates, currency="USD", ax=Figure().subplots())
    assert list(ax.lines[0].get_xdata()) == [1.0, 5.0]
    assert list(ax.lines[0].get_ydata()) == [estimates[1.0].total_cost, estimates[5.0].total_cost]
    assert list(ax.lines[2].get_ydata()) == [estimates[1.0].execution_risk, estimates[5.0].execution_risk]
    with pytest.raises(ValueError, match="positive horizons"):
        plots.execution_cost({0.0: estimates[1.0]}, ax=Figure().subplots())


def test_pool_balances_draw_collateral_and_only_funded_accounts() -> None:
    deal = StructuredCredit.example()
    market = MarketContext().insert(DiscountCurve.flat(deal.discount_curve_id, deal.closing_date, 0.04, "act_365f"))
    diagnostics = deal.run_simulation(market, deal.closing_date).diagnostics
    ax = plots.pool_balances(diagnostics, ax=Figure().subplots())
    table = diagnostics.to_arrow().to_dict()
    assert ax.lines[0].get_label() == "Collateral"
    assert list(ax.lines[0].get_ydata()) == table["pool_balance"]
    funded = {"Reserve": "reserve_balance", "Spread account": "spread_account", "Funding account": "funding_account"}
    expected = [label for label, column in funded.items() if any(table[column])]
    assert [line.get_label() for line in ax.lines[1:]] == expected
