"""Verify DCF, statement and scenario charts against native result fields."""

from __future__ import annotations

from datetime import date
from decimal import Decimal
import json

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant import econ, reporting, statements as st, statements_analytics as sa
from finstack_quant.attribution import PnlAttribution
from finstack_quant.core.dates import DayCount, VolatilityClock
from finstack_quant.core.market_data import DiscountCurve, MarketContext, VolSurface
from finstack_quant.core.money import Money
from finstack_quant.portfolio import Portfolio, Position, ScenarioPnl, scenario_pnl
from finstack_quant.reporting import plots
from finstack_quant.reporting.plots._scenarios import _horizon_bars
from finstack_quant.scenarios import (
    HorizonResult,
    OperationSpec,
    ScenarioSpec,
    compute_horizon_return,
    normalize_horizon_return,
)
from finstack_quant.valuations.instruments import Bond, Equity, EquityOption

_PARALLEL_HORIZON = {
    "method": "parallel",
    "execution_policy": "parallel",
    "full_cross_attribution": False,
    "residual_abs": 1,
    "residual_fraction": 0.001,
}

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
    horizon = compute_horizon_return(
        bond,
        market,
        day,
        cases[0],
        controls=_PARALLEL_HORIZON,
    )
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


def _quoted_holding(position_id: str, ticker: str, currency: str) -> Position:
    share = (
        Equity
        .builder()
        .id(ticker)
        .ticker(ticker)
        .currency(currency)
        .quantity(1.0)
        .spot_id(f"{ticker}-SPOT")
        .discount_curve_id(f"{currency}-OIS")
        .build()
    )
    return Position(position_id, share, 1.0)


def test_comparison_refuses_mixed_currencies_and_nonfinite_scenarios() -> None:
    # One quoted share in each native currency at 100. A 1% price rise
    # yields a gain of one local unit in each separate portfolio.
    markets = {}
    for currency in ("USD", "EUR"):
        market = MarketContext().insert_price("FUND-SPOT", 100.0, currency)
        position = _quoted_holding("fund", "FUND", currency)
        book = Portfolio.builder("book", currency, "2025-01-15").position(position).build()
        case = ScenarioSpec("up", [OperationSpec.equity_price_pct(["FUND-SPOT"], 1.0)])
        [priced] = scenario_pnl(book, [case], market)
        pnl = ScenarioPnl.from_json(priced.pnl.to_json())
        assert (pnl.currency, pnl.base_value, pnl.total) == (currency, 100.0, 1.0)
        markets[currency] = pnl
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="currency"):
        plots.scenario_comparison(markets, ax=ax)
    with pytest.raises(ValueError, match="finite"):
        plots.scenario_comparison({"stress": np.nan}, ax=ax)
    with pytest.raises(TypeError, match="labeled"):
        plots.scenario_comparison(list(markets.values()), ax=ax)
    assert not ax.has_data()


def test_horizon_rejects_mixed_buckets_before_drawing_and_preserves_reconciliation_flags() -> None:
    # The USD 1 loss on USD 100 remains a valid standalone return. An EUR
    # component cannot be part of a USD-only horizon, even as an unavailable ratio.
    standalone = normalize_horizon_return(Money(100, "USD"), Money(-1, "USD"), "2025-01-15", "2025-01-15")
    assert standalone["total_return"] == pytest.approx(-0.01)
    with pytest.raises(ValueError, match="Currency mismatch"):
        normalize_horizon_return(Money(100, "USD"), Money(-1, "EUR"), "2025-01-15", "2025-01-15")

    day = "2025-01-15"
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    change = OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, 25.0)
    result = compute_horizon_return(bond, market, day, ScenarioSpec("plot-test", [change]), controls=_PARALLEL_HORIZON)
    ax = Figure().subplots()
    mixed = json.loads(result.to_json())
    mixed["attribution"]["rates_curves_pnl"]["currency"] = "EUR"
    with pytest.raises(ValueError, match="Currency mismatch"):
        HorizonResult.from_json(json.dumps(mixed)).plot(ax=ax)
    assert not ax.has_data()
    assert not ax.get_title()

    bad = json.loads(result.to_json())
    bad["attribution"]["residual"]["amount"] = "100000"
    with pytest.raises(ValueError, match="buckets do not reconcile"):
        HorizonResult.from_json(json.dumps(bad)).plot(ax=ax)
    flagged = json.loads(result.to_json())
    flagged["attribution"]["result_invalid"] = True
    with pytest.raises(ValueError, match="inconsistent horizon dates or attribution elections"):
        HorizonResult.from_json(json.dumps(flagged)).plot(ax=ax)
    assert not ax.has_data()
    assert not ax.get_title()
    # A standalone attribution can carry these flags for inspection. A
    # checked horizon rejects them before any chart can be constructed.
    bad["attribution"]["result_invalid"] = True
    ax.set_title("Rates desk")
    PnlAttribution.from_json(json.dumps(bad["attribution"])).plot(ax=ax)
    assert ax.get_title() == "Rates desk"
    assert "Invalid result" in ax.texts[0].get_text()
    assert "Residual outside tolerance" in ax.texts[0].get_text()


def test_horizon_bars_include_cross_factor_and_residual_and_add_up_to_the_total() -> None:
    # The original cash controls on USD 100 are standalone chart inputs.
    # Use the production normalizer on each exact amount, with no synthetic
    # attribution or local sum. The independent reconciled total is -4.2%.
    opening = Money(100, "USD")
    day = "2025-01-15"
    contributions = {
        name: normalize_horizon_return(opening, Money.from_decimal(Decimal(amount), "USD"), day, day)["total_return"]
        for name, amount in [
            ("rates_curves", "-3"),
            ("credit_curves", "-1.5"),
            ("cross_factor", "-0.2"),
            ("residual", "0.1"),
            ("carry", "0.4"),
        ]
    }
    total = normalize_horizon_return(opening, Money.from_decimal(Decimal("-4.2"), "USD"), day, day)
    ax = _horizon_bars(contributions, total["total_return"], "Horizon returns", Figure().subplots())
    labels = [tick.get_text() for tick in ax.get_xticklabels()]
    heights = [p.get_height() for p in ax.patches]
    assert labels == ["Carry", "Rates", "Credit", "Cross-Factor", "Residual", "Total"]
    assert heights == pytest.approx([0.004, -0.03, -0.015, -0.002, 0.001, -0.042], abs=1e-15)
    assert heights[-1] == pytest.approx(-0.042, abs=1e-15)


def test_horizon_drops_round_off_buckets_but_keeps_a_cent() -> None:
    # Exact USD inputs on USD 100. A 1e-14 USD credit amount is round-off
    # (1e-16 return). A cent of rates P&L is visible (1e-4 return).
    opening = Money(100, "USD")
    day = "2025-01-15"
    carry = normalize_horizon_return(opening, Money(1, "USD"), day, day)
    credit = normalize_horizon_return(opening, Money.from_decimal(Decimal("0.00000000000001"), "USD"), day, day)
    rates = normalize_horizon_return(opening, Money.from_decimal(Decimal("0.01"), "USD"), day, day)
    total = normalize_horizon_return(opening, Money.from_decimal(Decimal("1.01"), "USD"), day, day)
    ax = _horizon_bars(
        {"carry": carry["total_return"], "credit_curves": credit["total_return"]},
        carry["total_return"],
        "Horizon returns",
        Figure().subplots(),
    )
    assert [tick.get_text() for tick in ax.get_xticklabels()] == ["Carry", "Total"]
    assert [p.get_height() for p in ax.patches] == [0.01, 0.01]
    ax = _horizon_bars(
        {"carry": carry["total_return"], "rates_curves": rates["total_return"]},
        total["total_return"],
        "Horizon returns",
        Figure().subplots(),
    )
    assert [tick.get_text() for tick in ax.get_xticklabels()] == ["Carry", "Rates", "Total"]
    assert [p.get_height() for p in ax.patches] == [0.01, 0.0001, 0.0101]


def test_priced_horizon_chart_attributes_spot_volatility_and_discount_interactions() -> None:
    # SCENARIOS-015. The option and market are the dated European call from
    # horizon_theta_parity.rs. An independent erfc worksheet gives all eight
    # marks, the signed pair terms and the third-order residual (record 015).
    day = date(2025, 1, 1)
    call = EquityOption.european({
        "id": "CALL",
        "ticker": "EQUITY",
        "strike": 100.0,
        "expiry": "2027-01-01",
        "quantity": 100.0,
        "currency": "USD",
        "option_type": "call",
        "discount_curve_id": "USD-OIS",
    })
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", day, 0.0, "act_365f"))
    market.insert_price("EQUITY-SPOT", 100.0, currency="USD")
    market.insert(
        VolSurface(
            "EQUITY-VOL",
            [1.0, 2.0],
            [90.0, 100.0, 110.0],
            [[0.20, 0.20, 0.20], [0.25, 0.25, 0.25]],
            secondary_axis="strike",
            quote_type="black_lognormal",
            interpolation_mode="vol",
            expiry_clock=VolatilityClock(day, DayCount.ACT_365F),
        )
    )
    pair = [
        OperationSpec.equity_price_pct(["EQUITY-SPOT"], 10.0),
        OperationSpec.vol_surface_parallel_pct("EQUITY-VOL", 25.0),
    ]
    controls = {**_PARALLEL_HORIZON, "full_cross_attribution": True}
    result = compute_horizon_return(call, market, day, ScenarioSpec("pair", pair), controls=controls)
    assert result.initial_value == pytest.approx(1403.1620480133383, abs=1e-8)
    assert result.terminal_value == pytest.approx(2378.1023073848437, abs=1e-8)
    ax = result.plot(ax=Figure().subplots())
    assert [tick.get_text() for tick in ax.get_xticklabels()] == ["Vol", "Market Scalars", "Cross-Factor", "Total"]
    assert [p.get_height() for p in ax.patches] == pytest.approx(
        [0.2509838597608312, 0.4484538776153977, -0.004621154536156636, 0.6948165828400724], abs=1e-11
    )
    moves = [*pair, OperationSpec.curve_parallel_bp("discount", "USD-OIS", 10.0)]
    joint = compute_horizon_return(call, market, day, ScenarioSpec("triple", moves), controls=controls)
    for priced in (joint, HorizonResult.from_json(joint.to_json())):
        assert priced.terminal_value == pytest.approx(2388.0680303392423, abs=1e-8)
        ax = priced.plot(ax=Figure().subplots())
        assert [tick.get_text() for tick in ax.get_xticklabels()] == [
            "Rates",
            "Vol",
            "Market Scalars",
            "Cross-Factor",
            "Residual",
            "Total",
        ]
        assert [p.get_height() for p in ax.patches] == pytest.approx(
            [
                0.007102332170762867,
                0.25042414782107075,
                0.44966914456464596,
                -0.004966388466572469,
                -0.0003103210790718128,
                0.7019189150108353,
            ],
            abs=1e-11,
        )


def test_batch_distinguishes_unapplied_shocks_from_clean_zero_pnl() -> None:
    day = "2025-01-15"
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    book = Portfolio.builder("desk", "USD", day).position(Position("lot", bond, 1.0)).build()
    # Mandatory missing or unsupported targets now fail before a batch exists.
    loans = ScenarioSpec("Loans", [OperationSpec.instrument_spread_bp_by_type(["term_loan"], 25)])
    correlation = ScenarioSpec("Correlation", [OperationSpec.asset_correlation_pts([bond.id], 0.05)])
    flat = ScenarioSpec("Flat", [OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, 0)])
    with pytest.raises(ValueError, match="No instruments matched"):
        scenario_pnl(book, [loans, correlation, flat], market)
    with pytest.raises(ValueError, match="asset correlation shock"):
        scenario_pnl(book, [correlation, flat], market)

    # Keep both advisory categories distinct from a clean zero. The USD bond
    # is unaffected by the empty bucket and by a discrepancy in the JPY cross.
    from finstack_quant.core.market_data import FxMatrix, VolSurface

    fx = FxMatrix("USD")
    fx.set_quotes([("EUR", "USD", 1.2), ("USD", "JPY", 150.0), ("EUR", "JPY", 180.0)])
    market.insert_fx(fx).insert(
        VolSurface(
            "RTY",
            [0.5, 1.0],
            [100.0],
            [[0.2], [0.2]],
            secondary_axis="strike",
            quote_type="black_lognormal",
            interpolation_mode="vol",
        )
    )
    cases = [
        ScenarioSpec("Vol up", [OperationSpec.vol_surface_bucket_pct("RTY", 10.0, [])]),
        ScenarioSpec("Cross", [OperationSpec.market_fx_pct("EUR", "USD", 10.0, "cashflow_date")]),
        flat,
    ]
    batch = scenario_pnl(book, cases, market)
    ax = plots.scenario_comparison(batch, ax=Figure().subplots())
    assert [p.get_width() for p in ax.patches] == [0, 0, 0]
    assert [tick.get_text() for tick in ax.get_yticklabels()] == [
        "Vol up\nWarning · vol surface bucket empty selection",
        "Cross\nWarning · fx triangulation inconsistent",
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
            controls=_PARALLEL_HORIZON,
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
    # Position IDs label one quoted share of each fund. The USD 50
    # bond fund loses 10% and the USD 50 swap fund gains 4%.
    market = MarketContext().insert_price("BOND-FUND-SPOT", 50.0, "USD").insert_price("SWAP-FUND-SPOT", 50.0, "USD")
    book = (
        Portfolio
        .builder("book", "USD", "2025-01-15")
        .position(_quoted_holding("bond", "BOND-FUND", "USD"))
        .position(_quoted_holding("swap", "SWAP-FUND", "USD"))
        .build()
    )
    moves = [
        OperationSpec.equity_price_pct(["BOND-FUND-SPOT"], -10.0),
        OperationSpec.equity_price_pct(["SWAP-FUND-SPOT"], 4.0),
    ]
    [priced] = scenario_pnl(book, [ScenarioSpec("funds", moves)], market)
    pnl = ScenarioPnl.from_json(priced.pnl.to_json())
    assert (pnl.currency, pnl.base_value, pnl.total) == ("USD", 100.0, -3.0)
    assert pnl.by_position == {"bond": -5.0, "swap": 2.0}
    positions = pnl.plot(ax=Figure().subplots())
    assert [p.get_width() for p in positions.patches] == [-5.0, 2.0]
    assert [t.get_text() for t in positions.get_yticklabels()] == ["bond", "swap"]
    assert positions.get_ylabel() == "Position"
    assert positions.get_xlabel() == "P&L (USD)"
    named = pnl.plot(unit="Loss by line", ylabel="Line", ax=Figure().subplots())
    assert (named.get_xlabel(), named.get_ylabel()) == ("Loss by line", "Line")
    empty_book = Portfolio.builder("empty", "USD", "2025-01-15").build()
    [empty_item] = scenario_pnl(empty_book, [ScenarioSpec("base", [])], MarketContext())
    assert empty_item.pnl.by_position == {}
    with pytest.raises(ValueError, match="No positions"):
        empty_item.pnl.plot(ax=ax)

    # A standalone headline may also omit position detail even with a loss.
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
