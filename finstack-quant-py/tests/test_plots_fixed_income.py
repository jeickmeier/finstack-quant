"""Fixed income charts retain the engine's quote, exit and settlement conventions."""

from __future__ import annotations

from datetime import date
import json

from matplotlib.figure import Figure
from matplotlib.ticker import PercentFormatter
import numpy as np
import pytest

from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, HazardCurve, MarketContext, ScalarTimeSeries
from finstack_quant.reporting import plots
from finstack_quant.valuations.instruments import (
    Bond,
    BondWorkoutLadder,
    ConvertibleBond,
    PriceExtras,
    TermLoan,
    bond_breakeven_ladder,
    bond_workout_ladder,
    compute_quotes,
    convertible_spot_ladder,
    price_instrument,
)

DAY = date(2025, 3, 17)
MARKET = (
    MarketContext()
    .insert(DiscountCurve.flat("USD-OIS", DAY, 0.04, "act_365f"))
    .insert(DiscountCurve.flat("USD-TREASURY", DAY, 0.04, "act_365f"))
)


def _quote(price: float) -> PriceExtras:
    return PriceExtras(instrument_pricing_overrides={"market_quotes": {"quoted_clean_price_pct": price}})


def test_sorted_quotes_retain_signed_basis_points_and_decimal_yields() -> None:
    bond = Bond.example()
    quotes = [compute_quotes(bond, MARKET, DAY, {"clean_price_pct": p}) for p in (95.0, 105.0, 100.0)]
    left, right = Figure().subplots(1, 2)
    assert plots.price_yield(quotes, ax=left, label="Treasury") is left
    assert plots.price_spread(quotes, ax=right) is right
    assert left.lines[0].get_label() == "Treasury"
    assert isinstance(left.xaxis.get_major_formatter(), PercentFormatter)
    ordered = [quotes[1], quotes[2], quotes[0]]
    assert left.lines[0].get_xdata() == pytest.approx([q.ytm for q in ordered])
    assert left.lines[0].get_ydata() == pytest.approx([q.clean_price_pct for q in ordered])
    assert right.lines[0].get_xdata() == pytest.approx([q.z_spread * 10_000 for q in ordered if q.z_spread is not None])
    assert right.lines[0].get_ydata() == pytest.approx([105, 100, 95])
    assert np.asarray(right.lines[0].get_xdata())[0] < 0
    plots.price_yield(quotes, measure="ytw", label="Worst", ax=left)
    assert left.lines[1].get_xdata() == pytest.approx([q.ytw for q in ordered])
    assert left.get_legend_handles_labels()[1] == ["Treasury", "Worst"]


def test_floating_term_loan_uses_input_quotes_and_solved_margins() -> None:
    loan = TermLoan.example_floating_with_ddtl()
    resets = ["2024-01-11", "2024-04-11", "2024-07-11", "2024-10-10", "2025-01-13"]
    fixings = ScalarTimeSeries("FIXING:USD-SOFR-3M", [(d, 0.04) for d in resets], "step", "error")
    market = MARKET.insert(ForwardCurve.flat("USD-SOFR-3M", DAY, 0.04, "act_360")).insert_series(fixings)
    grid = {
        p: price_instrument(loan, market, DAY, metrics=["discount_margin", "ytm"], extras=_quote(p))
        for p in [95.0, 100.0, 105.0]
    }
    left, right = Figure().subplots(1, 2)
    plots.price_spread(grid, spread="discount_margin", ax=left)
    plots.price_yield(grid, ax=right)
    assert left.get_xlabel() == "Discount margin (bp)"
    assert left.lines[0].get_label() == loan.id
    assert left.lines[0].get_xdata() == pytest.approx([grid[p]["discount_margin"] * 10_000 for p in reversed(grid)])
    assert right.lines[0].get_xdata() == pytest.approx([grid[p]["ytm"] for p in reversed(grid)])
    for ax in (left, right):
        assert ax.lines[0].get_ydata() == pytest.approx([105, 100, 95])


def test_inconsistent_or_unavailable_quotes_are_rejected() -> None:
    ax = Figure().subplots()
    quote = compute_quotes(Bond.example(), MARKET, DAY, {"clean_price_pct": 99.0})
    with pytest.raises(ValueError, match="unavailable"):
        plots.price_spread([quote], spread="discount_margin", ax=ax)
    with pytest.raises(ValueError, match="distinct"):
        plots.price_yield([quote, quote], ax=ax)
    with pytest.raises(ValueError, match="yield"):
        plots.price_yield([quote], measure="z_spread", ax=ax)
    with pytest.raises(ValueError, match="at least"):
        plots.price_spread([], ax=ax)
    bond = price_instrument(Bond.example(), MARKET, DAY, metrics=["ytm"], extras=_quote(98))
    loan = price_instrument(TermLoan.example(), MARKET, DAY, metrics=["ytm"], extras=_quote(99))
    with pytest.raises(ValueError, match="one instrument"):
        plots.price_yield({98: bond, 99: loan}, ax=ax)
    with pytest.raises(KeyError, match="z_spread"):
        plots.price_spread({98: bond}, ax=ax)
    with pytest.raises(ValueError, match="finite"):
        plots.price_yield({np.nan: bond}, ax=ax)
    assert not ax.has_data()


def test_relative_value_preserves_each_security_and_both_metric_choices() -> None:
    metrics = ["spread_duration", "z_spread", "duration_mod", "i_spread"]
    marks = [
        price_instrument(bond, MARKET, DAY, metrics=metrics, extras=_quote(p))
        for bond, p in [(Bond.example(), 104), (Bond.example_amortizing(), 97)]
    ]
    ax = Figure().subplots()
    assert plots.spread_duration(marks, ax=ax) is ax
    np.testing.assert_allclose(
        np.asarray(ax.collections[0].get_offsets()),
        np.array([[r["spread_duration"], 10_000 * r["z_spread"]] for r in marks]),
    )
    assert [t.get_text() for t in ax.texts] == [r.instrument_id for r in marks]
    second = plots.spread_duration(
        marks, spread="i_spread", duration="duration_mod", annotate=False, ax=Figure().subplots()
    )
    assert not second.texts
    np.testing.assert_allclose(
        np.asarray(second.collections[0].get_offsets()),
        np.array([[r["duration_mod"], 10_000 * r["i_spread"]] for r in marks]),
    )
    with pytest.raises(ValueError, match="one mark"):
        plots.spread_duration([marks[0], marks[0]], ax=ax)
    with pytest.raises(ValueError, match="duration"):
        plots.spread_duration(marks, duration="ytm", ax=ax)


@pytest.mark.parametrize("clean", [92.0, 108.0])
def test_workout_ladder_marks_native_worst_and_preserves_exit_dates(clean: float) -> None:
    bond = (
        Bond
        .example_callable()
        .to_builder()
        .instrument_pricing_overrides({"market_quotes": {"quoted_clean_price_pct": clean}})
        .build()
    )
    ladder = bond_workout_ladder(bond, MARKET, DAY)
    left, right = Figure().subplots(1, 2)
    assert plots.workout_ladder(ladder, ax=left) is left
    assert plots.workout_ladder(ladder, measure="i_spread", ax=right) is right
    assert isinstance(left.xaxis.get_major_formatter(), PercentFormatter)
    for i, row in enumerate(ladder.rows):
        label = left.get_yticklabels()[i].get_text()
        assert row.date.isoformat() in label
        assert row.kind.capitalize() in label
        assert ("YTW" in label) == row.is_worst
        assert row.i_spread is not None
        assert left.collections[i].get_offsets()[0, 0] == row.yield_rate
        assert right.collections[i].get_offsets()[0, 0] == pytest.approx(row.i_spread * 10_000)


def test_absent_exit_yield_is_visibly_unavailable() -> None:
    bond = (
        Bond
        .example_callable()
        .to_builder()
        .instrument_pricing_overrides({"market_quotes": {"quoted_clean_price_pct": 108.0}})
        .build()
    )
    payload = json.loads(bond_workout_ladder(bond, MARKET, DAY).to_json())
    payload["rows"][0]["yield_rate"] = None
    ladder = BondWorkoutLadder.from_json(json.dumps(payload))
    ax = plots.workout_ladder(ladder, ax=Figure().subplots())
    assert ax.texts[0].get_text() == "Unavailable"
    assert "YTW" in ax.get_yticklabels()[0].get_text()
    assert len(ax.collections) == len(ladder.rows) - 1


def test_breakeven_horizons_pair_calendar_dates_with_signed_moves_and_carry() -> None:
    ladder = bond_breakeven_ladder(
        Bond.example(), MARKET, DAY, ["3M", "1M", "1Y"], {"target": "z_spread", "mode": "iterative"}
    )
    left, right = Figure().subplots(1, 2)
    assert plots.breakeven_ladder(ladder, ax=left) is left
    plots.breakeven_ladder(ladder, measure="carry", ax=right)
    rows = [ladder.rows[i] for i in (1, 0, 2)]
    assert np.asarray(left.lines[0].get_xdata()).tolist() == [date(2025, 4, 17), date(2025, 6, 17), date(2026, 3, 17)]
    assert left.lines[0].get_ydata() == pytest.approx([r.breakeven_bp for r in rows])
    assert right.lines[0].get_ydata() == pytest.approx([r.carry for r in rows])
    assert "USD" in right.get_ylabel()


def test_convertible_ladder_keeps_position_values_separate_from_ratios() -> None:
    market = (
        MARKET
        .insert(DiscountCurve.flat("USD-IG", DAY, 0.04, "act_365f"))
        .insert(HazardCurve.flat("USD-CREDIT-BBB", DAY, 0.025, 0.0, "act_365f"))
        .insert_price("TECH", 100.0, "USD")
        .insert_price("TECH-VOL", 0.3)
    )
    ladder = convertible_spot_ladder(ConvertibleBond.example(), market, DAY, [200.0, 50.0, 100.0])
    rows = sorted(ladder.rows, key=lambda row: row.spot)
    ax = Figure().subplots()
    assert plots.convertible_ladder(ladder, ax=ax) is ax
    assert ax.lines[0].get_xdata() == pytest.approx([50.0, 100.0, 200.0])
    assert ax.lines[0].get_ydata() == pytest.approx([r.price for r in rows])
    assert ax.lines[1].get_ydata() == pytest.approx([r.conversion_value for r in rows])
    assert ax.lines[2].get_ydata() == pytest.approx([r.bond_floor for r in rows])
    assert ax.lines[3].get_xdata() == pytest.approx([ladder.market_spot, ladder.market_spot])
    for key in ("hedge_ratio", "conversion_premium"):
        ratio = plots.convertible_ladder(ladder, measure=key, ax=Figure().subplots())
        assert isinstance(ratio.yaxis.get_major_formatter(), PercentFormatter)
        assert ratio.lines[0].get_ydata() == pytest.approx([getattr(r, key) for r in rows])
