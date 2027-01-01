"""Fixed income charts retain the engine's quote, exit and settlement conventions."""

from __future__ import annotations

from datetime import date
import json

from matplotlib.figure import Figure
from matplotlib.ticker import PercentFormatter
import numpy as np
import pytest

from finstack_quant import reporting
from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, HazardCurve, MarketContext, ScalarTimeSeries
from finstack_quant.core.money import Money
from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel, ToggleExerciseModel
from finstack_quant.reporting import plots
from finstack_quant.valuations.instruments import (
    Bond,
    BondWorkoutLadder,
    ConvertibleBond,
    MertonMcConfig,
    PikMode,
    PikSchedule,
    PriceExtras,
    TermLoan,
    bond_breakeven_ladder,
    bond_workout_ladder,
    compute_quotes,
    convertible_spot_ladder,
    price_instrument,
)
from tests._bond_factory import make_fixed_bond

DAY = date(2025, 3, 17)
MARKET = (
    MarketContext()
    .insert(DiscountCurve.flat("USD-OIS", DAY, 0.04, "act_365f"))
    .insert(DiscountCurve.flat("USD-TREASURY", DAY, 0.04, "act_365f"))
    .insert(ForwardCurve.flat("USD-SOFR-3M", DAY, 0.04, "act_365f"))
)


def _quote(price: float) -> PriceExtras:
    return PriceExtras(
        instrument_pricing_overrides={
            "market_quotes": {"quoted_clean_price_pct": price},
            "model_config": {"asw_forward_curve_id": "USD-SOFR-3M", "asw_index_id": "USD-SOFR-3M"},
        }
    )


def test_sorted_quotes_retain_signed_basis_points_and_decimal_yields() -> None:
    bond = Bond.example()
    quotes = [compute_quotes(bond, MARKET, DAY, {"clean_price_pct": p}) for p in (95.0, 105.0, 100.0)]
    left, right = Figure().subplots(1, 2)
    assert reporting.PriceYield(quotes).plot(ax=left, label="Treasury") is left
    assert reporting.PriceSpread(quotes).plot(ax=right) is right
    assert left.lines[0].get_label() == "Treasury"
    assert isinstance(left.xaxis.get_major_formatter(), PercentFormatter)
    # Offline semiannual DCF for the 4.25% Treasury at 18 March settlement.
    # 119/181 periods to the next coupon. Spread uses dated payments on ACT/365F.
    # Root tolerances are in decimal yield and basis points respectively.
    yields = [0.03583773361088505, 0.04249311445339443, 0.04955271008280193]
    assert left.lines[0].get_xdata() == pytest.approx(yields, abs=1e-10)
    assert left.lines[0].get_ydata() == pytest.approx([105, 100, 95])
    assert right.lines[0].get_xdata() == pytest.approx(
        [-46.11471337969089, 20.3527535623331, 90.85718199378576], abs=1e-6
    )
    assert right.lines[0].get_ydata() == pytest.approx([105, 100, 95])
    assert np.asarray(right.lines[0].get_xdata())[0] < 0
    reporting.PriceYield(quotes).plot(measure="ytw", label="Worst", ax=left)
    assert left.lines[1].get_xdata() == pytest.approx(yields, abs=1e-10)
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
    reporting.PriceSpread(grid).plot(spread="discount_margin", ax=left)
    reporting.PriceYield(grid).plot(ax=right)
    assert left.get_xlabel() == "Discount margin (bp)"
    assert left.lines[0].get_label() == loan.id
    # Quarterly DCF on $14.6m drawn at 19 March settlement. QuantLib SOFR calendar,
    # 4% continuous forward zero, 400 bp margin, 25 bp usage and $150k quarterly paydown.
    # Spread uses ACT/365F discount times and quarterly compounding. Yield uses annual ACT/360 XIRR.
    assert left.lines[0].get_xdata() == pytest.approx(
        [318.02061147820035, 437.3354500299521, 564.6148180934408], abs=1e-6
    )
    assert right.lines[0].get_xdata() == pytest.approx(
        [0.0729209481315648, 0.08537748187025562, 0.09878419609889877], abs=1e-10
    )
    for ax in (left, right):
        assert ax.lines[0].get_ydata() == pytest.approx([105, 100, 95])


def test_inconsistent_or_unavailable_quotes_are_rejected() -> None:
    ax = Figure().subplots()
    quote = compute_quotes(Bond.example(), MARKET, DAY, {"clean_price_pct": 99.0})
    with pytest.raises(ValueError, match="unavailable"):
        reporting.PriceSpread([quote]).plot(spread="discount_margin", ax=ax)
    with pytest.raises(ValueError, match="distinct"):
        reporting.PriceYield([quote, quote]).plot(ax=ax)
    with pytest.raises(ValueError, match="yield"):
        reporting.PriceYield([quote]).plot(measure="z_spread", ax=ax)
    with pytest.raises(ValueError, match="at least"):
        reporting.PriceSpread([]).plot(ax=ax)
    bond = price_instrument(Bond.example(), MARKET, DAY, metrics=["ytm"], extras=_quote(98))
    loan = price_instrument(TermLoan.example(), MARKET, DAY, metrics=["ytm"], extras=_quote(99))
    with pytest.raises(ValueError, match="one instrument"):
        reporting.PriceYield({98: bond, 99: loan}).plot(ax=ax)
    with pytest.raises(KeyError, match="z_spread"):
        reporting.PriceSpread({98: bond}).plot(ax=ax)
    with pytest.raises(ValueError, match="finite"):
        reporting.PriceYield({np.nan: bond}).plot(ax=ax)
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
        # Independent 1 bp forward change in dirty PV and flat-curve spread in bp.
        # The amortizer quotes per 100 of the USD 840,000 still owed after two repayments of 80,000.
        [[7.305359402945966, -33.12301433481782], [2.27405814709499, 126.77201247908827]],
        rtol=0,
        atol=1e-6,
    )
    assert [t.get_text() for t in ax.texts] == [r.instrument_id for r in marks]
    second = plots.spread_duration(
        marks, spread="i_spread", duration="duration_mod", annotate=False, ax=Figure().subplots()
    )
    assert not second.texts
    np.testing.assert_allclose(
        np.asarray(second.collections[0].get_offsets()),
        # Modified duration and street yield less the multi-curve USD-SOFR-3M par swap rate.
        [[7.299035084501764, -32.91391329166317], [2.269911727019531, 127.01644810046805]],
        rtol=0,
        atol=1e-6,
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
        .instrument_pricing_overrides({
            "market_quotes": {"quoted_clean_price_pct": clean},
            "model_config": {"asw_forward_curve_id": "USD-SOFR-3M", "asw_index_id": "USD-SOFR-3M"},
        })
        .build()
    )
    ladder = bond_workout_ladder(bond, MARKET, DAY)
    left, right = Figure().subplots(1, 2)
    assert ladder.plot(ax=left) is left
    assert ladder.plot(measure="i_spread", ax=right) is right
    assert isinstance(left.xaxis.get_major_formatter(), PercentFormatter)
    # 5% coupons to 103/101/100 calls and par maturity. Independently bisected
    # 30/360 yields on dated call payments and contractual maturity slots against
    # the quote plus 64 days accrued, then compared with the multi-curve
    # USD-SOFR-3M par swap rates to each exit on the flat 4% curves.
    yields, spreads = {
        92.0: (
            [0.11507855971359837, 0.07681182727681901, 0.06678637191593739, 0.06189109175131979],
            [745.7739544905731, 363.2963539555595, 263.27679026455183, 214.364582433774],
        ),
        108.0: (
            [0.021227691457270437, 0.030157063048968036, 0.034695157496756, 0.039179536338252996],
            [-192.73472807270954, -103.25128832379217, -57.63535392759332, -12.750971697199285],
        ),
    }[clean]
    assert [item.get_offsets()[0, 0] for item in left.collections] == pytest.approx(yields, abs=1e-10)
    assert [item.get_offsets()[0, 0] for item in right.collections] == pytest.approx(spreads, abs=1e-6)
    assert len(ladder.rows) == 4
    for i, row in enumerate(ladder.rows):
        label = left.get_yticklabels()[i].get_text()
        assert row.date.isoformat() in label
        assert row.kind.capitalize() in label
        assert ("YTW" in label) == row.is_worst
        assert row.i_spread is not None
        assert left.collections[i].get_offsets()[0, 0] == row.yield_rate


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
    ax = ladder.plot(ax=Figure().subplots())
    assert ax.texts[0].get_text() == "Unavailable"
    assert "YTW" in ax.get_yticklabels()[0].get_text()
    assert len(ax.collections) == len(ladder.rows) - 1


def test_breakeven_horizons_pair_calendar_dates_with_signed_moves_and_carry() -> None:
    ladder = bond_breakeven_ladder(
        Bond.example(), MARKET, DAY, ["3M", "1M", "1Y"], {"target": "z_spread", "mode": "iterative"}
    )
    left, right = Figure().subplots(1, 2)
    assert ladder.plot(ax=left) is left
    ladder.plot(measure="carry", ax=right)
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
    assert ladder.plot(ax=ax) is ax
    assert ax.lines[0].get_xdata() == pytest.approx([50.0, 100.0, 200.0])
    assert ax.lines[0].get_ydata() == pytest.approx([r.price for r in rows])
    assert ax.lines[1].get_ydata() == pytest.approx([r.conversion_value for r in rows])
    assert ax.lines[2].get_ydata() == pytest.approx([r.bond_floor for r in rows])
    assert ax.lines[3].get_xdata() == pytest.approx([ladder.market_spot, ladder.market_spot])
    for key in ("hedge_ratio", "conversion_premium"):
        ratio = ladder.plot(measure=key, ax=Figure().subplots())
        assert isinstance(ratio.yaxis.get_major_formatter(), PercentFormatter)
        assert ratio.lines[0].get_ydata() == pytest.approx([getattr(r, key) for r in rows])


def test_pik_toggle_plots_engine_shares_in_ascending_sweep_order() -> None:
    bond = (
        make_fixed_bond("T", Money(100, "USD"), 0.08, "2025-01-15", "2027-01-15", "none", "USD-OIS")
        .to_builder()
        .instrument_pricing_overrides({
            "model_config": {"mc_paths": 64, "mc_antithetic": True, "mc_seed_scenario": "base"}
        })
        .build()
    )
    runs = {
        assets: bond.price_merton_mc(
            MertonMcConfig(
                MertonModel(
                    assets, 0.25, 80.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
                ),
                0.4,
                4,
            )
            .pik_schedule(PikSchedule.uniform(PikMode.toggle(0.08, 0.10)))
            .toggle_model(ToggleExerciseModel.threshold("leverage", 0.8, "above")),
            0.04,
            "2025-01-15",
        )
        for assets in (180.0, 90.0)
    }
    ax = reporting.PikToggle(runs).plot(currency="USD", ax=Figure().subplots())
    pik, default = ax.lines
    assert pik.get_xdata().tolist() == [90.0, 180.0]
    assert pik.get_ydata().tolist() == [runs[90.0].average_pik_fraction, runs[180.0].average_pik_fraction]
    assert default.get_ydata().tolist() == [
        runs[90.0].path_statistics.default_rate,
        runs[180.0].path_statistics.default_rate,
    ]
    assert ax.get_xlabel() == "Firm asset value (USD)"
    assert isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)
    with pytest.raises(ValueError, match="toggle run"):
        reporting.PikToggle({}).plot(ax=Figure().subplots())
