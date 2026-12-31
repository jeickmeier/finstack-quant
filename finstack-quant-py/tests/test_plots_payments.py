"""Verify signed settlement charts against schedule, valuation, fixing and accrual outputs."""

from __future__ import annotations

from datetime import date
from decimal import Decimal
import json
from pathlib import Path

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.patches import Rectangle
from matplotlib.ticker import PercentFormatter
import numpy as np
import pytest

from finstack_quant.cashflows.accrual import AccrualIndex
from finstack_quant.cashflows.aggregation import aggregate_by_period
import finstack_quant.cashflows.builder as cfb
from finstack_quant.cashflows.builder import (
    CashFlowMeta,
    CashFlowSchedule,
    CouponType,
    FloatingCouponSpec,
    FloatingRateSpec,
    ScheduleParams,
)
from finstack_quant.cashflows.fixings import ProjectedFixing
from finstack_quant.core.cashflow import CashFlow
from finstack_quant.core.dates import Tenor, build_periods
from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.reporting import plots
from finstack_quant.valuations.instruments import (
    InstrumentCashflowEnvelope,
    InterestRateSwap,
    RevolvingCredit,
    TermLoan,
    instrument_cashflows,
)

_AS_OF = date(2023, 12, 15)


@pytest.fixture
def market() -> MarketContext:
    discount = DiscountCurve.flat("USD-OIS", _AS_OF, 0.04, "act_365f")
    forward = ForwardCurve(
        "USD-SOFR-3M",
        _AS_OF,
        [(0.25, 0.987), (1, 0.951), (2, 0.91), (5, 0.82), (10, 0.68)],
        interp="log_linear",
        extrapolation="extend",
        day_count="act_360",
        index_tenor="3M",
    )
    return MarketContext().insert(discount).insert(forward)


@pytest.fixture
def floating(market: MarketContext) -> CashFlowSchedule:
    rate = FloatingRateSpec(
        index_id="USD-SOFR-3M",
        forward_curve_id="USD-SOFR-3M",
        spread_bp=Decimal("150"),
        gearing="1",
        gearing_includes_spread=True,
        reset_lag_days=2,
        compounding="simple",
    )
    terms = ScheduleParams(
        stub="short_front",
        grid="natural",
        adjust_accrual_dates=False,
        frequency=Tenor.quarterly(),
        day_count="act_360",
        calendar_id="weekends_only",
        business_day_convention="modified_following",
    )
    return (
        CashFlowSchedule
        .builder()
        .principal(Money(1_000_000, "USD"), date(2024, 1, 15), date(2024, 1, 15), date(2026, 1, 15))
        .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
        .amortization(cfb.AmortizationSpec.NONE)
        .floating_cf(FloatingCouponSpec(rate_spec=rate, schedule=terms, coupon_type=CouponType.CASH))
        .build(market, _AS_OF)
    )


def test_swap_gross_cash_net_markers_and_native_pv_use_separate_sources(market: MarketContext) -> None:
    swap = instrument_cashflows(InterestRateSwap.example(), market, _AS_OF, "discounting")
    grid = build_periods("2024Q1..Q4")
    fig = Figure(figsize=(12, 4))
    cash, pv = fig.subplots(1, 2)
    assert swap.plot.buckets(grid, ax=cash) is cash
    assert swap.plot.buckets(grid, pv=True, ax=pv) is pv
    payments = [(date.fromisoformat(r["date"]), Money(r["amount"], r["currency"])) for r in swap.flows]
    native_cash = aggregate_by_period(payments, grid)
    native_pv = swap.native_pv_by_period(grid)
    assert "2024Q1" not in native_cash
    assert [tick.get_text() for tick in cash.get_xticklabels()] == [str(p.id) for p in grid]
    net = next(line for line in cash.lines if line.get_label() == "Net cash")
    np.testing.assert_array_equal(net.get_xdata(), [1, 2, 3])
    np.testing.assert_array_equal(net.get_ydata(), [native_cash[str(p.id)]["USD"].amount for p in grid.periods[1:]])
    assert [bar.get_height() for bar in pv.patches] == [native_pv[str(p.id)]["USD"].amount for p in grid.periods[1:]]
    assert sorted(bar.get_height() for bar in cash.patches) == sorted(m.amount for d, m in payments if d.year == 2024)
    assert all(bar.get_y() == 0 for bar in cash.patches)
    FigureCanvasAgg(fig).draw()


def test_same_kind_opposite_signs_and_zero_cash_principal_markers() -> None:
    day = date(2024, 4, 1)
    rows = [
        CashFlow(day, Money(0, "USD"), "amortization", 0.0, principal=(Money(-20, "USD"), day)),
        CashFlow(day, Money(20, "USD"), "fixed", 0.5),
        CashFlow(day, Money(-20, "USD"), "fixed", 0.5),
    ]
    schedule = CashFlowSchedule.from_flows(rows, None, CashFlowMeta(representation="contractual"))
    grid = build_periods("2024Q1..Q4")
    ax = schedule.plot.buckets(grid, ax=Figure().subplots())
    # CASHFLOWS-012 keeps the zero settlement for a principal-capable row.
    assert sorted(patch.get_height() for patch in ax.patches if isinstance(patch, Rectangle)) == [-20, 0, 20]
    assert ax.patches[0].get_facecolor() == ax.patches[1].get_facecolor()
    assert sorted(ax.get_legend_handles_labels()[1]) == ["Amortization", "Fixed", "Net cash"]
    np.testing.assert_array_equal(ax.lines[-1].get_ydata(), [0.0])
    np.testing.assert_array_equal(ax.lines[-1].get_xdata(), [1])
    profile = schedule.plot(ax=Figure().subplots())
    assert profile.get_legend_handles_labels()[1] == ["Fixed", "Amortization"]
    np.testing.assert_array_equal(profile.lines[0].get_ydata(), [-20.0, 20.0])
    np.testing.assert_array_equal(profile.lines[1].get_ydata(), [0.0])


def test_currency_must_be_selected_for_both_cash_and_pv() -> None:
    fixture = json.loads((Path(__file__).parent / "fixtures/currency_ladder.json").read_text())
    envelope = InstrumentCashflowEnvelope.from_json(json.dumps(fixture["envelope"]))
    grid = build_periods("2026Q1..Q4")
    for pv, expected in ((False, 10), (True, 9)):
        ax = Figure().subplots()
        with pytest.raises(ValueError, match=r"EUR.*USD"):
            envelope.plot.buckets(grid, pv=pv, ax=ax)
        assert not ax.has_data()
        envelope.plot.buckets(grid, pv=pv, currency="EUR", ax=ax)
        assert isinstance(ax.patches[0], Rectangle)
        assert ax.patches[0].get_height() == expected
        assert ax.get_ylabel().endswith("(EUR)")


def test_fee_selection_excludes_principal_and_coupons(market: MarketContext) -> None:
    facility = instrument_cashflows(RevolvingCredit.example(), market, _AS_OF, "discounting")
    grid = build_periods("2024Q1..Q2")
    kinds = ["facility_fee", "commitment_fee", "usage_fee"]
    ax = facility.plot.buckets(grid, kinds=kinds, ax=Figure().subplots())
    selected = [r for r in facility.flows if r["kind"] in kinds and r["date"] == "2024-04-01"]
    bars = [p for p in ax.patches if isinstance(p, Rectangle)]
    np.testing.assert_allclose([p.get_height() for p in bars], [r["amount"] for r in selected], rtol=1e-14)
    assert bars[1].get_y() == bars[0].get_height()
    np.testing.assert_array_equal(ax.lines[-1].get_xdata(), [1])
    rates = facility.plot.coupon_rates(ax=Figure().subplots())
    assert rates.get_legend_handles_labels()[1] == ["Floating"]


def test_payment_errors_leave_the_axes_empty(floating: CashFlowSchedule) -> None:
    grid = build_periods("2024Q1..Q4")
    ax = Figure().subplots()
    with pytest.raises(TypeError, match="pv"):
        floating.plot.buckets(grid, pv=True, ax=ax)
    with pytest.raises(ValueError, match="kinds"):
        floating.plot.buckets(grid, kinds=["floating", "fee"], ax=ax)
    with pytest.raises(TypeError, match="PeriodPlan"):
        floating.plot.buckets([], ax=ax)
    with pytest.raises(ValueError, match="period"):
        floating.plot.buckets(build_periods("2030Q1..Q4"), ax=ax)
    with pytest.raises(TypeError, match="PeriodPlan"):
        floating.plot.buckets(grid.periods, ax=ax)
    assert not ax.has_data()


def test_delayed_draw_tracks_closing_balances_including_tied_dates(market: MarketContext) -> None:
    loan = instrument_cashflows(TermLoan.example_floating_with_ddtl(), market, _AS_OF, "discounting")
    rows = [r for r in loan.flows if r.get("principal_date")]
    ax = loan.plot.outstanding_balance(ax=Figure().subplots())
    assert ax.lines[0].get_drawstyle() == "steps-post"
    assert rows[1]["principal_date"] == rows[2]["principal_date"]
    assert rows[1]["closing_outstanding"] == rows[2]["closing_outstanding"]
    assert len(set(ax.lines[0].get_xdata())) == len(ax.lines[0].get_xdata())
    # The facility opens undrawn on January 15. Its first draw is in April.
    assert ax.lines[0].get_xdata()[0] == date(2024, 1, 15)
    assert ax.lines[0].get_ydata()[0] == 0.0
    assert ax.lines[0].get_xdata()[1] == date(2024, 4, 15)
    assert ax.lines[0].get_ydata()[-1] == 0.0
    swap = instrument_cashflows(InterestRateSwap.example(), market, _AS_OF, "discounting")
    with pytest.raises(ValueError, match="principal"):
        swap.plot.outstanding_balance(ax=ax)


def test_coupon_reset_and_projection_coordinates(floating: CashFlowSchedule) -> None:
    fig = Figure(figsize=(12, 4))
    paid, reset, raw = fig.subplots(1, 3)
    assert floating.plot.coupon_rates(ax=paid) is paid
    assert floating.plot.coupon_rates(on_reset=True, ax=reset) is reset
    observations = floating.get_meta().projected_fixings
    assert floating.plot.projected_fixings(rate=True, ax=raw) is raw
    assert isinstance(raw.yaxis.get_major_formatter(), PercentFormatter)
    assert paid.get_xlabel() == "Payment date"
    assert reset.get_xlabel() == "Reset date"
    np.testing.assert_array_equal(paid.lines[0].get_xdata(), [f.date for f in floating.coupons()])
    np.testing.assert_array_equal(reset.lines[0].get_xdata(), [f.reset_date for f in floating.coupons()])
    np.testing.assert_array_equal(reset.lines[0].get_ydata(), [f.rate for f in floating.coupons()])
    np.testing.assert_array_equal(raw.lines[0].get_xdata(), [f.date for f in observations])
    np.testing.assert_array_equal(raw.lines[0].get_ydata(), [f.value for f in observations])
    np.testing.assert_array_equal(reset.lines[1].get_ydata(), raw.lines[0].get_ydata())
    FigureCanvasAgg(fig).draw()


def test_swap_rates_exclude_fixed_leg_only_in_reset_view(market: MarketContext) -> None:
    swap = instrument_cashflows(InterestRateSwap.example(), market, _AS_OF, "discounting")
    paid = swap.plot.coupon_rates(ax=Figure().subplots())
    reset = swap.plot.coupon_rates(on_reset=True, ax=Figure().subplots())
    assert sorted(paid.get_legend_handles_labels()[1]) == ["Fixed", "Floating", "Index"]
    assert sorted(reset.get_legend_handles_labels()[1]) == ["Floating", "Index"]
    fixed = next(line for line in paid.lines if line.get_label() == "Fixed")
    np.testing.assert_array_equal(fixed.get_ydata(), [r["rate"] for r in swap.flows if r["kind"] == "fixed"])


def test_schedule_without_fixings_leaves_axes_empty() -> None:
    schedule = (
        CashFlowSchedule
        .builder()
        .principal(Money(1000, "USD"), "2025-01-15", "2025-01-15", "2026-01-15")
        .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
        .amortization(cfb.AmortizationSpec.NONE)
        .build()
    )
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="series"):
        schedule.plot.projected_fixings(ax=ax)
    assert not ax.has_data()
    assert not hasattr(plots, "projected_fixings")


def test_fixing_selection_keeps_fx_units_and_exact_dates() -> None:
    key = "FX-EUR-USD"
    rows = [
        ProjectedFixing(key, "2025-03-01", 1.09, "2024-12-31", "FX"),
        ProjectedFixing(key, "2025-02-01", 1.10, "2024-12-31", "FX"),
        ProjectedFixing(key, "2025-01-01", 1.11, "2024-12-31", "FX"),
        ProjectedFixing("USD-SOFR", "2025-01-01", 0.03, "2024-12-31", "OIS"),
    ]
    schedule = CashFlowSchedule.from_flows([], None, CashFlowMeta(representation="projected", projected_fixings=rows))
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="series"):
        schedule.plot.projected_fixings(ax=ax)
    with pytest.raises(ValueError, match="series"):
        schedule.plot.projected_fixings(index_id="UNKNOWN", ax=ax)
    assert not ax.has_data()
    schedule.plot.projected_fixings(index_id=key, ax=ax)
    assert not isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), [1.11, 1.10, 1.09])


def test_accrual_overlay_keeps_native_ex_coupon_rebate(floating: CashFlowSchedule) -> None:
    days = [date(2024, 4, day) for day in [7, 8, 14, 15]]
    regular = AccrualIndex.build(floating, "USD", [])
    ex_coupon = AccrualIndex.build(floating, "USD", [date(2024, 4, 8), None, None, None, None, None, None, None])
    ax = Figure().subplots()
    for invalid in ([], [days[1], days[0]], [days[0], days[0]]):
        with pytest.raises(ValueError, match="strictly increasing"):
            regular.plot(invalid, ax=ax)
    assert regular.plot(days, label="Standard", ax=ax) is ax
    assert ex_coupon.plot(days, label="Ex-coupon", ax=ax) is ax
    assert ax.get_legend_handles_labels()[1] == ["Standard", "Ex-coupon"]
    regular_values, ex_values = (np.asarray(line.get_ydata()) for line in ax.lines[:2])
    assert regular_values[1] > 0 > ex_values[1]
    np.testing.assert_array_equal(ax.lines[1].get_ydata(), [ex_coupon.get_accrued(day).amount for day in days])
    assert ex_values[-1] == 0
