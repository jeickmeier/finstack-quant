"""Compare instrument, credit and contribution panels against native result coordinates."""

from __future__ import annotations

from datetime import date
import json
from pathlib import Path

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.patches import Rectangle
from matplotlib.ticker import PercentFormatter
import numpy as np
import pandas as pd
import pytest

from finstack_quant.attribution import AttributionInputs, PnlAttribution, attribute_pnl, attribute_return_contribution
from finstack_quant.cashflows import sculpt_debt
from finstack_quant.core.market_data import BaseCorrelationCurve, DiscountCurve, HazardCurve, MarketContext
from finstack_quant.reporting import plots
from finstack_quant.valuations import ValuationResult, VarResult
from finstack_quant.valuations.instruments import Bond, InstrumentCashflowEnvelope, price_instrument


def _market(day: str, rate: float = 0.04) -> MarketContext:
    return MarketContext().insert(DiscountCurve.flat(Bond.example().discount_curve_id, day, rate, "act_365f"))


@pytest.fixture
def value() -> ValuationResult:
    return price_instrument(Bond.example(), _market("2025-01-15"), "2025-01-15", metrics=["ytm", "dv01"])


def test_metric_comparison_preserves_values_and_rejects_ambiguous_sets(value: ValuationResult) -> None:
    payload = json.loads(value.to_json())
    payload["instrument_id"] = "B"
    payload["value"]["currency"] = "EUR"
    payload["measures"]["ytm"] = 0.018
    other = ValuationResult.from_json(json.dumps(payload))
    fig = Figure()
    first, second = fig.subplots(1, 2)
    assert plots.metric_comparison([value], ax=first) is first
    assert first.patches[0].get_height() == value.price
    plots.metric_comparison([other, value], "ytm", ax=second)
    assert [p.get_height() for p in second.patches] == [other["ytm"], value["ytm"]]
    assert isinstance(second.yaxis.get_major_formatter(), PercentFormatter)
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="single currency"):
        plots.metric_comparison([other, value], "dv01", ax=ax)
    with pytest.raises(ValueError, match="single valuation"):
        plots.metric_comparison([value, value], ax=ax)
    with pytest.raises(KeyError, match="cs01"):
        plots.metric_comparison([value], "cs01", ax=ax)
    payload["as_of"] = "2025-01-16"
    with pytest.raises(ValueError, match="date"):
        plots.metric_comparison([value, ValuationResult.from_json(json.dumps(payload))], "ytm", ax=ax)
    assert not ax.has_data()
    FigureCanvasAgg(fig).draw()


def test_credit_pillars_keep_end_of_interval_and_detachment_units() -> None:
    hazard = HazardCurve("A", "2025-01-15", [(1, 0.01), (3.5, 0.03)], recovery_rate=0.4, day_count="act_365f")
    curve = BaseCorrelationCurve("5y", [(3, 0.25), (7, 0.39), (10, 0.45)])
    left, right = Figure().subplots(1, 2)
    hazard.plot(ax=left)
    assert left.lines[0].get_drawstyle() == "steps-pre"
    np.testing.assert_array_equal(left.lines[0].get_xdata(), [0, *hazard.knots])
    np.testing.assert_array_equal(left.lines[0].get_ydata()[1:], hazard.hazard_rates)
    curve.plot(ax=right)
    np.testing.assert_array_equal(right.lines[0].get_xdata(), curve.detachment_points)
    np.testing.assert_array_equal(right.lines[0].get_ydata(), curve.correlations)
    assert right.xaxis.get_major_formatter().xmax == 100
    assert right.yaxis.get_major_formatter().xmax == 1


def test_credit_quote_collisions_and_nonstandard_tenors(value: ValuationResult) -> None:
    payload = json.loads(value.to_json())
    payload["measures"] = {
        "bucketed_cs01": 999,
        "bucketed_cs01::A::11y": 0,
        "bucketed_cs01::A::5y@2030-01-15@q2": -3,
        "bucketed_cs01::A::5y@2030-01-10@q1": 5,
        "bucketed_cs01::A::6m": 8,
        "bucketed_cs01::B::5y": -2,
        "bucketed_dv01::OIS::1.004y": 4,
    }
    result = ValuationResult.from_json(json.dumps(payload))
    ax = result.plot.bucketed_cs01(curve_id="A", ax=Figure().subplots())
    assert [p.get_height() for p in ax.patches if isinstance(p, Rectangle)] == [8, 5, -3, 0]
    assert [t.get_text() for t in ax.get_xticklabels()] == ["6m", "5y@2030-01-10@q1", "5y@2030-01-15@q2", "11y"]
    with pytest.raises(ValueError, match="bucketed_cs01"):
        result.plot.bucketed_cs01(curve_id="unknown", ax=ax)
    dv = result.plot.key_rate_dv01(ax=Figure().subplots())
    assert dv.get_xticklabels()[0].get_text() == "1.004y"


def test_cashflow_profile_requires_native_currency_and_preserves_payment_dates() -> None:
    fixture = json.loads((Path(__file__).parent / "fixtures/currency_ladder.json").read_text())
    envelope = InstrumentCashflowEnvelope.from_json(json.dumps(fixture["envelope"]))
    ax = Figure().subplots()
    with pytest.raises(ValueError, match=r"EUR.*USD"):
        envelope.plot(ax=ax)
    with pytest.raises(ValueError, match="matching"):
        envelope.plot(kind="fee", currency="USD", ax=ax)
    assert not ax.has_data()
    envelope.plot(currency="EUR", kind="fixed", ax=ax)
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), [date(2026, 1, 15)])
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), [10.0])


@pytest.mark.parametrize("case", ["capitalizing", "tied"])
def test_schedule_and_sculpting_use_distinct_economic_dates(case: str) -> None:
    requests = Path(__file__).parents[2] / "finstack-quant-wasm/tests/facade/parity/sculpting_requests.json"
    result = sculpt_debt(json.loads(requests.read_text())[case])
    data = result.to_arrow().to_dict()
    fig = Figure(figsize=(12, 7))
    (cash, principal), (service, coverage) = fig.subplots(2, 2)
    result.schedule.plot(ax=cash)
    assert "Pik" not in cash.get_legend_handles_labels()[1]
    balance = result.schedule.outstanding_by_date()
    result.schedule.plot.outstanding_balance(ax=principal)
    assert principal.lines[0].get_drawstyle() == "steps-post"
    np.testing.assert_array_equal(principal.lines[0].get_xdata(), [day for day, _ in balance])
    np.testing.assert_array_equal(principal.lines[0].get_ydata(), [m.amount for _, m in balance])
    result.plot(ax=service)
    result.plot(coverage=True, ax=coverage)
    for panel, fields in [(service, ("cfads", "total_debt_service")), (coverage, ("actual_dscr", "target_dscr"))]:
        for line, key in zip(panel.lines, fields, strict=True):
            np.testing.assert_array_equal(line.get_xdata(), data["accrual_end"])
            np.testing.assert_array_equal(line.get_ydata(), data[key])
    FigureCanvasAgg(fig).draw()


def test_pnl_detail_does_not_plot_totals_and_their_children_together() -> None:
    t0, t1 = "2025-01-15", "2025-02-18"
    attr = attribute_pnl(
        Bond.example(),
        AttributionInputs(
            market_t0=_market(t0), market_t1=_market(t1, 0.041), as_of_t0=t0, as_of_t1=t1, method="parallel"
        ),
    )
    cols = attr.to_carry_detail_table().to_dict()
    ax = attr.plot.detail(ax=Figure().subplots())
    assert [p.get_width() for p in ax.patches if isinstance(p, Rectangle)] == cols["amount"][1:]
    with pytest.raises(ValueError, match="No credit_factor"):
        attr.plot.detail(component="credit_factor", ax=ax)
    payload = json.loads(attr.to_json())
    money = {"currency": "USD", "amount": "1"}
    payload["credit_factor_detail"] = {
        "model_id": "test-model/abcdef0123456789",
        "generic_pnl": money,
        "levels": [{"level_name": "sector", "total": money, "by_bucket": {"Industry": money}}],
        "adder_pnl_total": money,
        "curve_shape_pnl": money,
        "adder_magnitude": money,
    }
    credit = PnlAttribution.from_json(json.dumps(payload))
    panel = credit.plot.detail(component="credit_factor", ax=Figure().subplots())
    assert [t.get_text() for t in panel.get_yticklabels()] == ["Generic", "sector", "Adder", "Curve Shape"]


def test_return_contributions_preserve_signed_groups_and_active_contributions() -> None:
    positions = pd.DataFrame({
        "id": ["A", "B"],
        "weight": [0.4, 0.6],
        "return": [0.03, -0.01],
        "benchmark_weight": [0.6, 0.4],
        "benchmark_return": [0.02, -0.02],
        "group:sector": ["A", "B"],
    })
    result = attribute_return_contribution(
        positions, factors=[{"factor": "Rates", "exposure": 0.4, "factor_return": 0.05}]
    )
    for view, expected in [
        ("instrument", [r["contribution"] for r in result.instrument_contribution]),
        ("active", [r["active_contribution"] for r in result.instrument_contribution]),
        ("group:sector", [r["contribution"] for r in result.group_contribution["sector"]]),
        ("factor", [result.factor_contribution[0]["contribution"], result.specific_return]),
    ]:
        ax = result.plot(by=view, ax=Figure().subplots())
        assert [p.get_width() for p in ax.patches if isinstance(p, Rectangle)] == expected
        formatter = ax.xaxis.get_major_formatter()
        assert isinstance(formatter, PercentFormatter)
        assert formatter.xmax == 1
    with pytest.raises(ValueError, match="No contributions"):
        result.plot(by="group:absent", ax=ax)


def test_scenario_distribution_uses_portfolio_thresholds_without_return_formatting() -> None:
    risk = VarResult.from_json(
        '{"var": -8.0, "expected_shortfall": -12.0, "pnl_distribution": [-12.0, 4.0],'
        ' "num_scenarios": 2, "confidence_level": 0.75, "tail_mass": 0.5}'
    )
    ax = risk.plot(currency="CAD", bins=2, ax=Figure().subplots())
    assert [p.get_height() for p in ax.patches if isinstance(p, Rectangle)] == [1, 1]
    assert [np.asarray(line.get_xdata())[0] for line in ax.lines] == [risk.var, risk.expected_shortfall]
    assert ax.get_xlabel() == "P&L (CAD)"
    assert not isinstance(ax.xaxis.get_major_formatter(), PercentFormatter)
    with pytest.raises(ValueError, match="positive integer"):
        risk.plot(currency="CAD", bins=0, ax=ax)


def test_parallel_cs01_uses_scalar_once_and_preserves_sign(value: ValuationResult) -> None:
    bond = price_instrument(Bond.example(), _market("2025-01-15"), "2025-01-15", metrics=["cs01"])
    payload = json.loads(bond.to_json())
    payload["instrument_id"] = "Index swap"
    payload["measures"] = {"cs01": 42, "cs01::Index": 42, "bucketed_cs01::Index::3y": 10}
    swap = ValuationResult.from_json(json.dumps(payload))
    fig = Figure()
    panel = fig.subplots()
    assert plots.cs01([bond, swap], ax=panel) is panel
    assert [p.get_width() for p in panel.patches if isinstance(p, Rectangle)] == [bond["cs01"], 42]
    assert [t.get_text() for t in panel.get_yticklabels()] == [bond.instrument_id, "Index swap\nIndex"]
    assert panel.get_xlabel() == "CS01 (USD / bp)"
    assert bond["cs01"] < 0
    FigureCanvasAgg(fig).draw()
    with pytest.raises(ValueError, match="one valuation"):
        plots.cs01([bond, bond])
    with pytest.raises(TypeError, match=r"result\.plot\.cs01"):
        plots.cs01(bond)  # type: ignore[arg-type]
    with pytest.raises(KeyError, match="cs01"):
        value.plot.cs01()
    single = swap.plot.cs01(ax=Figure().subplots())
    assert [p.get_width() for p in single.patches if isinstance(p, Rectangle)] == [42]
    payload["value"]["currency"] = "EUR"
    with pytest.raises(ValueError, match="single currency"):
        plots.cs01([bond, ValuationResult.from_json(json.dumps(payload))])
    payload["as_of"] = "2025-01-16"
    with pytest.raises(ValueError, match="common date"):
        plots.cs01([bond, ValuationResult.from_json(json.dumps(payload))])


def test_outstanding_balance_starts_from_the_balance_drawn_before_the_first_event() -> None:
    fixture = json.loads((Path(__file__).parent / "fixtures/currency_ladder.json").read_text())["envelope"]
    row = {
        **fixture["flows"][0],
        "currency": "USD",
        "native_amount": {"amount": "10", "currency": "USD"},
        "native_pv": {"amount": "1", "currency": "USD"},
        "pv": 1.0,
    }
    interest = {
        **row,
        "date": "2025-04-15",
        "kind": "floating",
        "accrual_start": "2025-01-15",
        "accrual_end": "2025-04-15",
        "accrual_notional": 4_000_000.0,
        "closing_outstanding": {"amount": "7000000", "currency": "USD"},
    }
    draw = {
        **row,
        "date": "2025-04-15",
        "kind": "notional",
        "principal_delta": {"amount": "3000000", "currency": "USD"},
        "principal_date": "2025-04-15",
        "closing_outstanding": {"amount": "7000000", "currency": "USD"},
    }
    opening = {
        "opening_date": "2025-01-15",
        "balance": {"amount": "4000000", "currency": "USD"},
        "through_date": "2025-04-15",
    }
    envelope = InstrumentCashflowEnvelope.from_json(
        json.dumps({**fixture, "opening": opening, "flows": [interest, draw], "total_pv": 2.0})
    )
    ax = envelope.plot.outstanding_balance(ax=Figure().subplots())
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), [date(2025, 1, 15), date(2025, 4, 15)])
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), [4_000_000.0, 7_000_000.0])
