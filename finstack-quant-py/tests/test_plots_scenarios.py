"""Verify DCF, statement and scenario charts against native result fields."""

from __future__ import annotations

import json

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant import econ, reporting, statements as st, statements_analytics as sa
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.portfolio import Portfolio, Position, ScenarioPnl, scenario_pnl
from finstack_quant.reporting import plots
from finstack_quant.scenarios import HorizonResult, OperationSpec, ScenarioSpec, compute_horizon_return
from finstack_quant.valuations.instruments import Bond

_DAY = "2024-12-31"
type _Plan = tuple[st.FinancialModelSpec, st.StatementResult, sa.CorporateDcfRequest]


@pytest.fixture
def plan() -> _Plan:
    model = (
        st
        .ModelBuilder("test-issuer")
        .periods("2024..2026", "2024")
        .currency("USD")
        .source_snapshot("close")
        .value_money("ufcf", [("2024", Money(100, "USD"))])
        .availability_dates("ufcf", [("2024", _DAY)])
        .forecast("ufcf", st.ForecastSpec.normal(4, 8, 42))
        .build()
    )
    results = st.Evaluator().evaluate_with_market(model, MarketContext(), _DAY, _DAY)
    request = sa.CorporateDcfRequest(
        cut=sa.StatementValuationCut(_DAY, _DAY, "USD"),
        inputs=sa.DcfInputs(wacc=0.10, terminal_value=sa.TerminalValueSpec.gordon_growth(0.02)),
        projection=sa.DcfProjection(
            terminal_date="2026-12-31", normalized_annual_fcff=sa.TerminalFcffBasis.trailing_additive()
        ),
        options=sa.DcfOptions(
            equity_bridge=sa.EquityBridge(total_debt=50, cash=75, minority_interest=25),
            valuation_discounts=sa.ValuationDiscounts(dlom=0.10),
        ),
    )
    return model, results, request


def test_bridge_and_discounted_flows_share_currency_and_use_reported_totals(plan: _Plan) -> None:
    result = sa.evaluate_dcf_from_results(*plan)
    fig = Figure()
    left, right = fig.subplots(1, 2)
    assert result.plot(ax=left) is left
    assert result.plot.cashflows(ax=right) is right
    FigureCanvasAgg(fig).draw()
    # Offline PCG64 stream v1 and Box–Muller. Discount year-end cash flows at 10% (ACT/365.25),
    # grow the final cash flow at 2% in perpetuity, then apply 10% illiquidity.
    assert [p.get_height() for p in left.patches] == pytest.approx(
        [1355.345573234316, 25, -25, -135.53455732343159, 1219.8110159108844], abs=1e-9
    )
    assert "USD" in left.get_ylabel()
    assert [p.get_height() for p in right.patches] == pytest.approx([114.13057155846255, 110.12499984014512], abs=1e-10)
    np.testing.assert_allclose(
        right.collections[0].get_offsets()[:, 1], [103.76183386661164, 91.02427195401485], rtol=0, atol=1e-10
    )
    assert [t.get_text() for t in right.get_xticklabels()] == ["2025", "2026"]
    data = {
        "net_debt": {"amount": "20", "currency": "CAD"},
        "enterprise_value": {"amount": "100", "currency": "USD"},
        "equity_value": {"amount": "80", "currency": "USD"},
        "other_equity_claims": {"amount": "0", "currency": "USD"},
        "terminal_value_pv": {"amount": "60", "currency": "USD"},
        "valuation_discount": {"amount": "0", "currency": "USD"},
    }
    with pytest.raises(ValueError, match="currency"):
        sa.CorporateValuationResult.from_json(json.dumps(data)).plot(ax=left)


def test_dcf_grid_masks_unavailable_combinations_without_sorting_axes(plan: _Plan) -> None:
    grid = sa.dcf_sensitivity_grid(*plan, sa.DcfSensitivityGridSpec([0.10, 0.09], [0.02, 0.095]))
    ax = grid.plot(terminal="growth", ax=Figure().subplots())
    values = ax.images[0].get_array()
    assert values[0, 0] == pytest.approx(1355.345573234316, abs=1e-9)
    assert values[0, 1] == pytest.approx(20129.10166374986, abs=1e-8)
    assert values[1, 0] == pytest.approx(1548.1992583305482, abs=1e-9)
    assert np.ma.is_masked(values[1, 1])
    assert [t.get_text() for t in ax.get_xticklabels()] == ["2%", "9.5%"]
    assert [t.get_text() for t in ax.get_yticklabels()] == ["10%", "9%"]
    with pytest.raises(ValueError, match="growth or multiple"):
        grid.plot(terminal="unknown", ax=ax)


def test_dcf_grid_labels_cells_in_millions_from_one_million() -> None:
    grid = sa.DcfSensitivityGridResult.from_json(
        '{"baseline_enterprise_value":{"amount":"210300000","currency":"USD"},'
        '"axes":{"wacc_values":[0.1],"terminal_values":[0.02,0.03]},'
        '"cells":[[{"status":"priced","level":0.02,"enterprise_value":{"amount":"210300000","currency":"USD"},'
        '"change":{"amount":"0","currency":"USD"}},'
        '{"status":"priced","level":0.03,"enterprise_value":{"amount":"1234.6","currency":"USD"},'
        '"change":{"amount":"-210298765.4","currency":"USD"}}]]}'
    )
    ax = grid.plot(terminal="growth", ax=Figure().subplots())
    assert ax.get_title() == "Enterprise value (USD m)"
    assert [t.get_text() for t in ax.texts] == ["210.3", "0.0"]


def test_tornado_preserves_low_high_direction_unavailable_endpoints_and_rank(plan: _Plan) -> None:
    report = sa.dcf_sensitivity_on_results(
        *plan,
        {
            "wacc": {"low": "0.09", "high": "0.01"},
            "terminal": {"parameter": "stable_growth", "shocks": {"low": "0.005", "high": "0.005"}},
        },
    )
    ax = report.plot(ax=Figure().subplots())
    assert [t.get_text() for t in ax.get_yticklabels()] == ["terminal_growth", "wacc"]
    # WACC of 1% is inadmissible with 2% terminal growth. The remaining
    # shocks give growth of 1.5% and 2.5% or a discount rate of 11%.
    assert [p.get_width() for p in ax.patches] == pytest.approx(
        [-73.62257290398293, 83.43891595784658, -150.00804847910194], abs=1e-9
    )
    assert [t.get_text() for t in ax.texts] == ["N/A"]
    assert "USD" in ax.get_xlabel()


def test_statement_tornado_keeps_signed_impacts_and_rejects_combined_shocks() -> None:
    builder = st.ModelBuilder("margin").periods("2025Q1..Q2", "2025Q1")
    builder.value("cost", {"2025Q1": 9.0, "2025Q2": 10.0})
    builder.value("sales", {"2025Q1": 18.0, "2025Q2": 20.0})
    builder.compute("margin", "sales - cost")
    model = builder.build()
    drivers = [
        sa.ParameterSpec("sales", "2025Q2", 20.0, [19.0, 21.0]),
        sa.ParameterSpec("cost", "2025Q2", 10.0, [4.0, 8.0]),
    ]
    result = sa.run_sensitivity(model, sa.SensitivityConfig("diagonal", drivers, ["margin"]))
    ax = Figure().subplots()
    assert result.plot.tornado("margin", "2025Q2", unit="Δ margin", ax=ax) is ax
    # The base margin is 10. Both lower costs lift it, to 16 and 12.
    assert [tick.get_text() for tick in ax.get_yticklabels()] == ["cost@2025Q2", "sales@2025Q2"]
    assert [p.get_width() for p in ax.patches] == [6, -1, 2, 1]
    assert ax.get_xlabel() == "Δ margin"
    assert not hasattr(plots, "tornado")

    empty = Figure().subplots()
    grid = sa.run_sensitivity(model, sa.SensitivityConfig("full_grid", drivers, ["margin"]))
    with pytest.raises(ValueError, match="full-grid"):
        grid.plot.tornado("margin", "2025Q2", ax=empty)
    with pytest.raises(ValueError, match=r"(?i)period"):
        result.plot.tornado("margin", "invalid", ax=empty)
    assert not empty.has_data()


def test_fan_and_distribution_read_configured_quantiles(plan: _Plan) -> None:
    model, results, request = plan
    settings = st.MonteCarloConfig(60, 7, ["ufcf"], [0.1, 0.5, 0.9], include_path_data=True)
    samples = st.Evaluator().evaluate_monte_carlo(model, settings, MarketContext(), _DAY, _DAY)
    distribution = sa.evaluate_dcf_monte_carlo(model, results, samples, request)
    fig = Figure()
    fan, histogram = fig.subplots(1, 2)
    samples.plot("ufcf", bounds=(0.1, 0.9), ax=fan)
    # Same independent worksheet for v1 streams 0..59, linear sample quantiles
    # and ten equal-width bins between the lowest and highest equity value.
    np.testing.assert_allclose(fan.lines[0].get_ydata(), [105.78994184566967, 108.57892592447426], rtol=0, atol=1e-10)
    assert [t.get_text() for t in fan.get_xticklabels()] == samples.forecast_periods
    band = fan.collections[0].get_paths()[0].vertices[:, 1]
    for value in [90.89702450690129, 90.2601052890762, 115.3529759047243, 122.05091245075789]:
        assert any(v == pytest.approx(value, abs=1e-10) for v in band)
    distribution.plot(metric="equity_value", bins=10, ax=histogram)
    assert len(histogram.patches) == 10
    assert [p.get_height() for p in histogram.patches] == [1, 7, 6, 7, 7, 10, 11, 5, 5, 1]
    assert [line.get_xdata()[0] for line in histogram.lines] == pytest.approx(
        [994.5229198505266, 1190.7918878101134, 1343.7048660181856], abs=1e-9
    )
    FigureCanvasAgg(fig).draw()
    empty = Figure().subplots()
    with pytest.raises(ValueError, match="percentile"):
        samples.plot("ufcf", ax=empty)
    with pytest.raises(ValueError, match="bracketing"):
        samples.plot("ufcf", bounds=(0.5, 0.9), ax=empty)
    with pytest.raises(ValueError, match="bins"):
        distribution.plot(bins=0, ax=empty)
    assert not empty.has_data()


def test_variance_bridge_preserves_explicit_unexplained_step() -> None:
    def case(value: float) -> st.StatementResult:
        model = st.ModelBuilder("plan").periods("2025..2025").value("sales", [("2025", value)])
        return st.Evaluator().evaluate(model.compute("profit", "sales * 0.4").build())

    bridge = sa.variance_bridge(case(100), case(120), "profit", "2025", ["sales"], "Budget", "Revision")
    ax = bridge.plot(ax=Figure().subplots())
    assert [p.get_height() for p in ax.patches] == [40, 20, -12, 48]
    assert [t.get_text() for t in ax.get_xticklabels()] == ["Budget", "sales", "Unexplained", "Revision"]


def test_horizon_and_batch_keep_return_and_pnl_scales_separate() -> None:
    day = "2025-01-15"
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    book = Portfolio.builder("desk", "USD", day).position(Position("lot", bond, 1.0)).build()
    cases = [
        ScenarioSpec("rates", [OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, shock)], name=name)
        for shock, name in ((25.0, "Rates +25 bp"), (-25.0, None))
    ]
    batch = scenario_pnl(book, cases, market)
    horizon = compute_horizon_return(bond, market, day, cases[0])
    fig = Figure()
    first, second = fig.subplots(1, 2)
    plots.scenario_comparison(batch, ax=first)
    horizon.plot(ax=second)
    # $21,250 semiannual coupons on USNY following dates through Jan 2034.
    # Offline DCF at 4.25% and 3.75% against the 4% base, ACT/365F.
    assert [p.get_width() for p in first.patches] == pytest.approx([-19071.80054966535, 19478.979105960578], abs=1e-6)
    assert first.get_xlabel() == "P&L (USD)"
    # Rows read by scenario name, as ScenarioPnlBatchItem.concat does; the unnamed one falls back to its ID.
    assert [t.get_text() for t in first.get_yticklabels()] == ["Rates +25 bp", "rates"]
    assert second.patches[-1].get_height() == pytest.approx(-0.018783226719983892, abs=1e-12)
    assert second.patches[0].get_height() == pytest.approx(-0.018783226719983892, abs=1e-12)
    assert "%" in second.yaxis.get_major_formatter()(0.05)
    FigureCanvasAgg(fig).draw()


def test_comparison_refuses_mixed_currencies_and_nonfinite_scenarios() -> None:
    markets = {
        currency: ScenarioPnl.from_json(
            json.dumps({
                "total": {"amount": "1", "currency": currency},
                "by_position": {},
                "base_value": {"amount": "100", "currency": currency},
            })
        )
        for currency in ("USD", "EUR")
    }
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="currency"):
        plots.scenario_comparison(markets, ax=ax)
    with pytest.raises(ValueError, match="finite"):
        plots.scenario_comparison({"stress": np.nan}, ax=ax)
    with pytest.raises(TypeError, match="labeled"):
        plots.scenario_comparison(list(markets.values()), ax=ax)
    assert not ax.has_data()


def _horizon_report(
    rate_currency: str,
    residual: str,
    *,
    invalid: bool,
    total: str = "-1",
    rates: str = "-1",
    buckets: dict[str, str] | None = None,
) -> HorizonResult:
    # Independent, deliberately inconsistent inputs for the report validator.
    zero = {"amount": "0", "currency": "USD"}
    usd = {field: {"amount": amount, "currency": "USD"} for field, amount in (buckets or {}).items()}
    return HorizonResult.from_json(
        json.dumps({
            "initial_value": {"amount": "100", "currency": "USD"},
            "terminal_value": {"amount": "99", "currency": "USD"},
            "scenario_report": {
                "operations_applied": 1,
                "expanded_operations": 1,
                "user_operations": 1,
                "changes": {
                    "all_dirty": True,
                    "as_of_changed": False,
                    "changed_instrument_indices": [],
                    "market_targets": [],
                },
                "warnings": [],
            },
            "attribution": {
                "total_pnl": {"amount": total, "currency": "USD"},
                "rates_curves_pnl": {"amount": rates, "currency": rate_currency},
                "carry": zero,
                "credit_curves_pnl": zero,
                "fx_pnl": zero,
                "fx_translation_pnl": zero,
                "inflation_curves_pnl": zero,
                "market_scalars_pnl": zero,
                "vol_pnl": zero,
                "model_params_pnl": zero,
                "cross_factor_pnl": zero,
                "correlations_pnl": zero,
                **usd,
                "result_invalid": invalid,
                "residual": {"amount": residual, "currency": "USD"},
                "meta": {
                    "t0": "2025-01-15",
                    "t1": "2025-01-15",
                    "instrument_id": "bond",
                    "method": "parallel",
                    "notes": [],
                    "num_repricings": 2,
                    "tolerance_abs": 1,
                    "tolerance_pct": 0.01,
                    "rounding": {
                        "mode": "bankers",
                        "ingest_scale_by_currency": {},
                        "output_scale_by_currency": {},
                        "tolerances": {"generic_epsilon": 1e-10},
                        "version": 1,
                    },
                },
            },
        })
    )


def test_horizon_rejects_mixed_buckets_before_drawing_and_preserves_reconciliation_flags() -> None:
    mixed = _horizon_report("EUR", "0", invalid=False)
    assert mixed.total_return == pytest.approx(-0.01)
    assert np.isnan(mixed.factor_contribution("rates_curves"))
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="Currency mismatch"):
        mixed.plot(ax=ax)
    assert not ax.has_data()
    assert not ax.get_title()

    bad = _horizon_report("USD", "100000", invalid=True)
    ax.set_title("Rates desk")
    bad.plot(ax=ax)
    assert ax.get_title() == "Rates desk"
    assert "Invalid result" in ax.texts[0].get_text()
    assert "Residual outside tolerance" in ax.texts[0].get_text()


def test_horizon_bars_include_cross_factor_and_residual_and_add_up_to_the_total() -> None:
    # Opening value 100 USD. Buckets: rates -3, credit -1.5, cross-factor -0.2,
    # residual 0.1, carry 0.4; total -4.2, so the total return is -4.2%.
    result = _horizon_report(
        "USD",
        "0.1",
        invalid=False,
        total="-4.2",
        rates="-3",
        buckets={"carry": "0.4", "credit_curves_pnl": "-1.5", "cross_factor_pnl": "-0.2"},
    )
    ax = result.plot(ax=Figure().subplots())
    labels = [tick.get_text() for tick in ax.get_xticklabels()]
    heights = [p.get_height() for p in ax.patches]
    assert labels == ["Carry", "Rates", "Credit", "Cross-Factor", "Residual", "Total"]
    assert heights == pytest.approx([0.004, -0.03, -0.015, -0.002, 0.001, -0.042], abs=1e-15)
    assert sum(heights[:-1]) == pytest.approx(heights[-1], abs=1e-15)


def test_horizon_drops_round_off_buckets_but_keeps_a_cent() -> None:
    # Opening value 100 USD, carry-only roll of +1: a 1e-14 USD credit amount is
    # round-off (1e-16 return) and is not drawn; a 0.01 USD rates amount is real
    # P&L (1e-4 return) and is drawn.
    roundoff = _horizon_report(
        "USD", "0", invalid=False, total="1", rates="0", buckets={"carry": "1", "credit_curves_pnl": "0.00000000000001"}
    )
    ax = roundoff.plot(ax=Figure().subplots())
    assert [tick.get_text() for tick in ax.get_xticklabels()] == ["Carry", "Total"]
    cent = _horizon_report("USD", "0", invalid=False, total="1.01", rates="0.01", buckets={"carry": "1"})
    ax = cent.plot(ax=Figure().subplots())
    assert [tick.get_text() for tick in ax.get_xticklabels()] == ["Carry", "Rates", "Total"]


def test_batch_distinguishes_unapplied_shocks_from_clean_zero_pnl() -> None:
    day = "2025-01-15"
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    book = Portfolio.builder("desk", "USD", day).position(Position("lot", bond, 1.0)).build()
    cases = [
        ScenarioSpec("Loans", [OperationSpec.instrument_spread_bp_by_type(["term_loan"], 25)]),
        ScenarioSpec("Correlation", [OperationSpec.asset_correlation_pts(0.05)]),
        ScenarioSpec("Flat", [OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, 0)]),
    ]
    batch = scenario_pnl(book, cases, market)
    ax = plots.scenario_comparison(batch, ax=Figure().subplots())
    assert [p.get_width() for p in ax.patches] == [0, 0, 0]
    assert [tick.get_text() for tick in ax.get_yticklabels()] == [
        "Loans\nWarning · unresolved target",
        "Correlation\nWarning · correlation shock no match",
        "Flat",
    ]


def test_horizon_sweep_plots_engine_total_returns_against_the_shock() -> None:
    day = "2025-01-15"
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    results = {
        shock: compute_horizon_return(
            bond,
            market,
            day,
            ScenarioSpec("rates", [OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, shock)]),
        )
        for shock in (25.0, 0.0)
    }
    ax = reporting.HorizonSweep(results).plot(xlabel="Rates (bp)", ax=Figure().subplots())
    line = ax.lines[0]
    assert line.get_xdata().tolist() == [0.0, 25.0]
    # Same 25 bp instantaneous shock as test_horizon_and_batch_keep_return_and_pnl_scales_separate.
    assert line.get_ydata()[1] == pytest.approx(-0.018783226719983892, abs=1e-12)
    assert ax.get_xlabel() == "Rates (bp)"
    assert "%" in ax.yaxis.get_major_formatter()(0.05)
    with pytest.raises(ValueError, match="horizon result"):
        reporting.HorizonSweep({}).plot(ax=Figure().subplots())


def _simulation(rows: list[tuple[int, float | None, float | None, float | None]]) -> econ.ArdlSimulation:
    """Load stored forecast summaries through the native result decoder."""
    distribution = {
        "negative_frequency": None,
        "seed": 7,
        "replications": 8,
        "successful": 8,
        "blocks": 4,
        "failures": {},
        "draws": None,
    }
    steps = [
        {"period": period, "p10": lo, "p50": mid, "p90": hi, "distribution": distribution}
        for period, lo, mid, hi in rows
    ]
    return econ.ArdlSimulation.from_json(json.dumps({"steps": steps, "residual_dependence": None}))


def test_quantile_fan_overlays_scenarios_with_a_reference_level() -> None:
    ax = Figure().subplots()
    periods = ["2025Q4", "2026Q1"]
    base = _simulation([(13, 4e6, 8e6, 14e6), (14, 3e6, 8.5e6, 15e6)])
    downside = _simulation([(13, -0.3e6, 3.5e6, 8e6), (14, 0.5e6, 4e6, 9e6)])
    assert not hasattr(plots, "quantile_fan")
    assert base.plot(periods, label="base", currency="USD", ax=ax) is ax
    downside.plot(
        periods,
        label="downside",
        currency="USD",
        references={"Budget": 10e6},
        ax=ax,
    )
    assert ax.lines[0].get_ydata().tolist() == [8e6, 8.5e6]
    assert ax.lines[1].get_ydata().tolist() == [3.5e6, 4e6]
    assert list(ax.lines[2].get_ydata()) == [10e6, 10e6]
    assert ax.get_ylabel() == "Forecast (USD m)"
    assert ax.get_legend_handles_labels()[1] == [
        "base · median",
        "base · P10 to P90",
        "downside · median",
        "downside · P10 to P90",
        "Budget",
    ]
    with pytest.raises(ValueError, match="per period"):
        base.plot(["2025Q4"], ax=Figure().subplots())


def test_quantile_fan_marks_a_reference_on_one_period_and_places_the_legend_outside() -> None:
    periods = ["2025Q3", "2025Q4"]
    simulation = _simulation([(12, 4e6, 8e6, 14e6), (13, 3e6, 8.5e6, 15e6)])
    ax = simulation.plot(
        periods,
        currency="USD",
        references={"Budget (Q4)": ("2025Q4", 10e6)},
        legend_loc="outside",
        ax=Figure().subplots(),
    )
    np.testing.assert_array_equal(ax.collections[-1].get_offsets(), [[1, 10e6]])
    assert ax.get_legend().get_bbox_to_anchor() is not None
    with pytest.raises(ValueError, match="reference period"):
        simulation.plot(periods, references={"X": ("2026Q1", 1.0)})


def test_simulation_fan_defaults_to_ordinals_and_rejects_missing_quantiles() -> None:
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="Missing forecast quantiles"):
        _simulation([(13, None, None, None)]).plot(ax=ax)
    assert not ax.has_data()
    _simulation([(13, 1.0, 2.0, 3.0)]).plot(ax=ax)
    assert [t.get_text() for t in ax.get_xticklabels()] == ["13"]


def test_scenario_comparison_scales_plain_amounts_and_breaks_one_scenario_down_by_position() -> None:
    ax = plots.scenario_comparison(
        {"Revenue": -4_000_000.0, "EBITDA": 1_500_000.0},
        unit="Actual less plan",
        currency="USD",
        ax=Figure().subplots(),
    )
    assert ax.get_xlabel() == "Actual less plan (USD m)"
    assert [p.get_width() for p in ax.patches] == [-4_000_000.0, 1_500_000.0]
    assert [t.get_text() for t in ax.texts] == ["-4.00", "+1.50"]
    pnl = ScenarioPnl.from_json(
        json.dumps({
            "total": {"amount": "-3", "currency": "USD"},
            "by_position": {"bond": {"amount": "-5", "currency": "USD"}, "swap": {"amount": "2", "currency": "USD"}},
            "base_value": {"amount": "100", "currency": "USD"},
        })
    )
    positions = pnl.plot(ax=Figure().subplots())
    assert [p.get_width() for p in positions.patches] == [-5.0, 2.0]
    assert [t.get_text() for t in positions.get_yticklabels()] == ["bond", "swap"]
    assert positions.get_ylabel() == "Position"
    assert positions.get_xlabel() == "P&L (USD)"
    named = pnl.plot(unit="Loss by line", ylabel="Line", ax=Figure().subplots())
    assert (named.get_xlabel(), named.get_ylabel()) == ("Loss by line", "Line")
    empty = json.loads(pnl.to_json())
    empty["by_position"] = {}
    with pytest.raises(ValueError, match="No positions"):
        ScenarioPnl.from_json(json.dumps(empty)).plot(ax=ax)
    with pytest.raises(TypeError):
        plots.scenario_comparison(pnl, ax=ax)


def test_dcf_distribution_marks_labelled_reference_values() -> None:
    p = {"model_id": "m", "model_content_hash": "0" * 64, "observation_cutoff": "full_snapshot", "run_id": "r"}
    paths = [
        {
            "path_id": i,
            "enterprise_value": {"amount": ev, "currency": "USD"},
            "equity_value": {"amount": ev, "currency": "USD"},
        }
        for i, ev in enumerate(["100", "130"])
    ]
    sample = sa.DcfDistributionResult.from_json(json.dumps({"provenance": p, "paths": paths, "quantiles": []}))
    ax = sample.plot(bins=2, references={"Base case": 115.0}, ax=Figure().subplots())
    assert list(ax.lines[0].get_xdata()) == [115.0, 115.0]
    assert ax.get_legend_handles_labels()[1] == ["Base case"]


def test_dcf_grid_labels_levels_in_full() -> None:
    grid = sa.DcfSensitivityGridResult.from_json(
        json.dumps({
            "baseline_enterprise_value": {"amount": "100", "currency": "USD"},
            "axes": {"wacc_values": [0.1076875], "terminal_values": [0.025]},
            "cells": [
                [
                    {
                        "status": "priced",
                        "level": 0.025,
                        "enterprise_value": {"amount": "100", "currency": "USD"},
                        "change": {"amount": "0", "currency": "USD"},
                    }
                ]
            ],
        })
    )
    ax = grid.plot(terminal="growth", ax=Figure().subplots())
    assert [t.get_text() for t in ax.get_yticklabels()] == ["10.76875%"]
    assert [t.get_text() for t in ax.get_xticklabels()] == ["2.5%"]
