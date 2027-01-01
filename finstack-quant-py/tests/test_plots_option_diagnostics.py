"""Option charts preserve captured node keys, rollback decisions and payoff units."""

from datetime import date

from matplotlib.figure import Figure
from matplotlib.ticker import PercentFormatter
import numpy as np
import pytest

from finstack_quant.core.dates import DayCount, VolatilityClock
from finstack_quant.core.market_data import DiscountCurve, FxDeltaVolSurface, MarketContext, VolSurface
from finstack_quant.models.capture import TreeDataset
from finstack_quant.models.monte_carlo import EuropeanPricer
from finstack_quant.valuations.instruments import Bond, EquityOption, price_instrument


def _put_tree(steps: int = 3, start: int = 0, levels: int = 4) -> TreeDataset:
    as_of = date(2024, 1, 1)
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.05, "act_365f"))
    market.insert_price("EQ", 100.0, "USD")
    market.insert(
        VolSurface(
            "EQ-VOL",
            [0.5, 1.0],
            [90, 100, 110],
            [[0.2, 0.2, 0.2], [0.2, 0.2, 0.2]],
            secondary_axis="strike",
            quote_type="black_lognormal",
            interpolation_mode="vol",
            expiry_clock=VolatilityClock(as_of, DayCount.ACT_365F),
        )
    )
    option = (
        EquityOption
        .builder()
        .id("AMERICAN-PUT")
        .underlying_ticker("EQ")
        .spot_id("EQ")
        .strike(100.0)
        .option_type("put")
        .exercise_style("american")
        .expiry(date(2024, 12, 31))
        .day_count("act_365f")
        .settlement("cash")
        .quantity(25.0)
        .currency("USD")
        .discount_curve_id("USD-OIS")
        .vol_surface_id("EQ-VOL")
        .build()
    )
    result = price_instrument(
        option,
        market,
        as_of,
        "tree",
        [],
        extras={
            "instrument_pricing_overrides": {
                "model_config": {"tree_steps": steps},
            },
            "capture": {"tree": {"levels": levels, "start_step": start}},
        },
    )
    tree = result.capture.tree
    assert tree is not None
    # Independent Leisen-Reimer rollback for the 365-day 5% put. Only the grid size varies.
    root, premium = {3: (5.885807949745299, 147.14519874363248), 15: (6.062059671292749, 151.55149178231872)}[steps]
    assert tree.quantity == 25
    assert tree.root_value == pytest.approx(root, abs=1e-11)
    assert result.price == pytest.approx(premium, abs=1e-9)
    return tree


def test_pricing_tree_preserves_node_keys_conditional_branches_and_native_quote() -> None:
    tree = _put_tree()
    ax = Figure().subplots()
    assert tree.plot(ax=ax) is ax
    assert "USD" in ax.get_title()
    assert "unit premium" in ax.get_title()
    nodes = tree.nodes_table().to_records()
    edges = tree.edges_table().to_records()
    loc = {(node["step"], node["index"]): (node["step"], node["spot"]) for node in nodes}
    labels = {text.get_position(): text.get_text() for text in ax.texts}
    assert len(labels) == len(nodes) + len(edges)
    for node in nodes:
        caption = labels[node["step"], node["spot"]]
        assert node["decision"].capitalize() in caption
        assert f"V {node['value']:z,.2f}" in caption
    segments = ax.collections[0].get_segments()
    for segment, edge in zip(segments, edges, strict=True):
        start = loc[edge["step"], edge["parent"]]
        end = loc[edge["step"] + 1, edge["child"]]
        np.testing.assert_array_equal(segment, [start, end])
        midpoint = (edge["step"] + 0.5, (start[1] + end[1]) / 2)
        assert labels[midpoint] == f"{edge['probability']:.1%}"


def test_truncated_pricing_tree_uses_original_steps_and_distinguishes_decisions() -> None:
    tree = _put_tree(steps=15, start=9, levels=4)
    ax = Figure().subplots()
    ax.set_title("Retained window")
    tree.plot(ax=ax)
    assert ax.get_title() == "Retained window"
    assert "15" in ax.get_xlabel()
    np.testing.assert_array_equal(ax.get_xticks(), [9, 10, 11, 12])
    assert not ax.texts
    assert len(ax.collections[0].get_segments()) == tree.edges_table().num_rows
    decisions = {collection.get_label(): collection.get_offsets() for collection in ax.collections[1:]}
    assert set(decisions) == {"Hold", "Exercise"}
    for label, points in decisions.items():
        expected = [(n["step"], n["spot"]) for n in tree.nodes_table().to_records() if n["decision"] == label.lower()]
        np.testing.assert_array_equal(points, expected)
    # The put is exercised on every retained step, so no step guides are drawn.
    assert not ax.lines
    sizes = {collection.get_label(): collection.get_sizes()[0] for collection in ax.collections[1:]}
    assert sizes == {"Hold": 20, "Exercise": 40}


def test_tree_single_step_and_suppressed_annotations() -> None:
    ax = _put_tree(levels=1).plot(ax=Figure().subplots())
    assert len(ax.texts) == 1
    assert ax.get_ylim()[0] < 100.0 < ax.get_ylim()[1]
    ax = _put_tree().plot(probabilities=False, ax=Figure().subplots())
    assert len(ax.texts) == 10
    ax = _put_tree().plot(annotate=False, ax=Figure().subplots())
    assert not ax.texts
    assert len(ax.collections) == 4


def test_exercise_values_display_recorded_alternatives_and_decisions() -> None:
    tree = _put_tree()
    ax = Figure().subplots()
    assert tree.plot.exercise_values(step=2, ax=ax) is ax
    level = sorted((n for n in tree.nodes_table().to_records() if n["step"] == 2), key=lambda n: n["spot"])
    for field, line in zip(["continuation", "exercise_value"], ax.lines, strict=True):
        np.testing.assert_array_equal(line.get_xdata(), [node["spot"] for node in level])
        np.testing.assert_array_equal(line.get_ydata(), [node[field] for node in level])
    exercised = [(node["spot"], node["value"]) for node in level if node["decision"] == "exercise"]
    np.testing.assert_array_equal(ax.collections[0].get_offsets(), exercised)
    with pytest.raises(ValueError, match="continuation"):
        tree.plot.exercise_values(step=3, ax=ax)
    with pytest.raises(ValueError, match="captured step"):
        tree.plot.exercise_values(step=-1, ax=ax)
    assert len(ax.lines) == 2


def test_callable_bond_separates_redemption_from_node_value_including_coupon() -> None:
    bond = Bond.example_callable()
    as_of = date(2025, 1, 15)
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, as_of, 0.04, "act_365f"))
    result = price_instrument(
        bond,
        market,
        as_of,
        model="tree",
        extras={
            "capture": {"tree": {"levels": 25}},
            "instrument_pricing_overrides": {
                "model_config": {
                    "tree_model": "hull_white",
                    "hw1f_mean_reversion": 0.03,
                    "hw1f_sigma": 0.01,
                    "tree_steps": 100,
                }
            },
        },
    )
    tree = result.capture.tree
    ax = tree.plot(ax=Figure().subplots())
    assert isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)
    step = next(row["step"] for row in tree.nodes_table().to_records() if row["call_value"] is not None)
    ax = tree.plot.exercise_values(step=step, ax=Figure().subplots())
    rows = sorted((n for n in tree.nodes_table().to_records() if n["step"] == step), key=lambda n: n["short_rate"])
    assert isinstance(ax.xaxis.get_major_formatter(), PercentFormatter)
    np.testing.assert_array_equal(ax.lines[1].get_ydata(), [node["call_value"] for node in rows])
    called = [node for node in rows if node["decision"] == "call"]
    assert any(node["call_value"] != node["value"] for node in called)
    np.testing.assert_array_equal(ax.collections[0].get_offsets(), [(n["short_rate"], n["value"]) for n in called])


def test_payoff_distribution_counts_physical_paths_in_a_retained_sample() -> None:
    market = {
        "spot": 100,
        "strike": 110,
        "rate": 0.05,
        "dividend_yield": 0.0,
        "volatility": 0.2,
        "time_to_expiry": 1.0,
        "option_type": "put",
    }
    result = EuropeanPricer(80, 42, False, False).price_gbm(
        market,
        {"type": "uniform", "expiry": 1.0, "num_steps": 8},
        capture={"mode": "sample", "count": 24, "seed": "17"},
        currency="USD",
    )
    paths = result.capture.paths
    ax = Figure().subplots()
    assert paths.plot.payoff_distribution(bins=7, ax=ax) is ax
    # Independent NumPy worksheet with Philox4x32-10, seed 42, eight exact
    # log-GBM steps and continuously discounted put payoffs. The lowest
    # seed-17 capture scores select these physical paths in ID order.
    ids = [2, 3, 11, 13, 16, 17, 19, 22, 28, 37, 42, 50, 51, 54, 56, 57, 58, 63, 68, 70, 72, 73, 76, 79]
    assert paths.outcomes_table().to_dict()["path_id"] == ids
    # Seven equal bins over [0, 34.86212766563666]. The middle two payoffs
    # are 6.387684681143841 and 7.784829641222693 before binary64 roundoff.
    np.testing.assert_array_equal([bar.get_height() for bar in ax.patches], [10, 4, 2, 3, 2, 2, 1])
    assert paths.distribution["median"] == pytest.approx(7.086257161183267, rel=0, abs=1e-11)
    np.testing.assert_allclose(ax.lines[0].get_xdata(), [7.086257161183267, 7.086257161183267], rtol=0, atol=1e-11)
    assert "24 of 80" in ax.get_title()
    assert "USD" in ax.get_xlabel()
    with pytest.raises(ValueError, match="positive"):
        paths.plot.payoff_distribution(bins=0, ax=ax)


@pytest.mark.parametrize("wings", [False, True])
def test_fx_delta_smile_follows_native_put_to_call_pillars_and_expiry_order(wings: bool) -> None:
    ten = {"rr_10d": [0.012, 0.013], "bf_10d": [0.009, 0.011]} if wings else {}
    surface = FxDeltaVolSurface("FX", "EUR/USD", [0.25, 1.0], [0.08, 0.09], [0.01, 0.015], [0.005, 0.007], **ten)
    ax = Figure().subplots()
    assert surface.plot(expiries=[1.0, 0.25], ax=ax) is ax
    assert isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)
    # Exact rational evaluation of each binary64 ATM + BF ± RR/2, rounded
    # once per quote. Rows follow the requested one-year then quarterly order.
    expected = (
        [[0.0945, 0.0895, 0.09, 0.1045, 0.1075], [0.083, 0.08, 0.08, 0.09, 0.095]]
        if wings
        else [[0.0895, 0.09, 0.1045], [0.08, 0.08, 0.09]]
    )
    for row, line in zip(expected, ax.lines, strict=True):
        np.testing.assert_array_equal(line.get_ydata(), row)
    for expiries in ([], [2.0], [1.0, 1.0]):
        with pytest.raises(ValueError, match="quoted expiries"):
            surface.plot(expiries=expiries, ax=ax)
    assert len(ax.lines) == 2


def test_payoff_distribution_draws_another_outcome_column_with_the_run_estimate() -> None:
    market = {
        "spot": 100,
        "strike": 110,
        "rate": 0.05,
        "dividend_yield": 0.0,
        "volatility": 0.2,
        "time_to_expiry": 1.0,
        "option_type": "put",
    }
    result = EuropeanPricer(80, 42, False, False).price_gbm(
        market,
        {"type": "uniform", "expiry": 1.0, "num_steps": 8},
        capture={"mode": "sample", "count": 24, "seed": "17"},
        currency="USD",
    )
    paths = result.capture.paths
    ax = Figure().subplots()
    assert paths.plot.payoff_distribution(outcome="settlement", estimate=7.5, bins=6, ax=ax) is ax
    assert sum(bar.get_height() for bar in ax.patches) == 24
    assert ax.get_xlabel().startswith("Settlement (USD")
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), [7.5, 7.5])
    assert ax.get_legend_handles_labels()[1] == ["Run estimate"]
    with pytest.raises(ValueError, match="draw_spread_attribution"):
        paths.plot.payoff_distribution(outcome="draw_spread_attribution", ax=ax)
    with pytest.raises(ValueError, match="outcome column"):
        paths.plot.payoff_distribution(outcome="carry", ax=ax)
