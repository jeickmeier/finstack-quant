"""Check the visual conventions shared by the public notebook charts."""

from matplotlib import pyplot as plt, rc_context, rcParams
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.colors import to_hex
from matplotlib.figure import Figure
import numpy as np
import pandas as pd
import pytest

from finstack_quant.analytics import Performance, multi_factor_greeks
from finstack_quant.core.market_data import DiscountCurve, VolSurface
from finstack_quant.reporting import plots


def test_theme_is_local_to_the_chart_and_overlays_advance_the_cycle() -> None:
    curve = DiscountCurve.flat("USD", "2025-01-15", 0.04, "act_365f")
    with rc_context({"axes.prop_cycle": plt.cycler(color=["tomato"]), "axes.grid": True}):
        # Read the values so Matplotlib resolves its lazy backend before the first figure.
        before = dict(rcParams)
        ax = plots.yield_curve(curve, forwards=False)
        try:
            plots.yield_curve(DiscountCurve.flat("CAD", "2025-01-15", 0.03, "act_365f"), forwards=False, ax=ax)
            assert [to_hex(line.get_color()) for line in ax.lines] == ["#145bec", "#007c9c"]
            assert ax.title.get_ha() == "left"
            assert to_hex(ax.title.get_color()) == "#051c32"
            assert all(not spine.get_visible() for spine in ax.spines.values())
            assert all(line.get_visible() for line in ax.get_ygridlines())
            assert not any(line.get_visible() for line in ax.get_xgridlines())
            assert [t.get_text() for t in ax.get_legend().get_texts()] == [line.get_label() for line in ax.lines]
            assert dict(rcParams) == before
            assert Figure().subplots().plot([0, 1])[0].get_color() == "tomato"
        finally:
            plt.close(ax.figure)


def test_populated_axes_keep_the_callers_labels_artists_and_colors() -> None:
    fig = Figure()
    ax = fig.subplots()
    ax.set_prop_cycle(color=["purple", "teal"])
    ax.set_title("Desk view", loc="left")
    ax.set_xlabel("Tenor")
    (reference,) = ax.plot([0, 1], [0.04, 0.04], label="Target")
    plots.yield_curve(DiscountCurve.flat("USD", "2025-01-15", 0.03, "act_365f"), forwards=False, ax=ax)
    FigureCanvasAgg(fig).draw()
    assert ax.lines[0] is reference
    assert [line.get_color() for line in ax.lines] == ["purple", "teal"]
    assert ax.get_title("left") == "Desk view"
    assert ax.get_title("center") == ""
    assert ax.get_xlabel() == "Tenor"


def test_replacing_the_title_restores_matplotlib_alignment_on_a_dark_figure() -> None:
    with plt.style.context("dark_background"):
        fig = Figure()
        ax = plots.scenario_comparison({"Base": 1.0}, ax=fig.subplots())
        canvas = FigureCanvasAgg(fig)
        canvas.draw()
        assert ax.title.get_window_extent().x0 == pytest.approx(ax.bbox.x0)
        assert to_hex(ax.title.get_color()) == "#ffffff"
        assert to_hex(ax.get_facecolor()) == "#ffffff"
        ax.set_title("Portfolio scenario review")
        canvas.draw()
        title = ax.title.get_window_extent()
        assert (title.x0 + title.x1) / 2 == pytest.approx((ax.bbox.x0 + ax.bbox.x1) / 2)


def test_gold_distinguishes_downside_from_negative_exposure() -> None:
    fig = Figure()
    left, right = fig.subplots(1, 2)
    plots.scenario_comparison({"Up": 3, "Down": -2}, unit="P&L (USD)", ax=left)
    result = multi_factor_greeks([0.03, 0.02, 0.01], [[0.0, 0.01, 0.02]], 12.0, "excess")
    plots.factor_betas(result, ax=right)
    FigureCanvasAgg(fig).draw()
    assert [to_hex(p.get_facecolor()) for p in left.patches] == ["#145bec", "#b7822b"]
    assert right.patches[0].get_width() < 0
    assert to_hex(right.patches[0].get_facecolor()) == "#788fa9"
    assert all(line.get_visible() for line in left.get_xgridlines())
    assert not any(line.get_visible() for line in left.get_ygridlines())


def test_signed_and_level_heatmaps_use_distinct_scales_and_contrasting_text() -> None:
    frame = pd.DataFrame(
        {"A": [0.01, -0.02, 0.03], "B": [-0.01, 0.02, -0.03]}, index=pd.bdate_range("2025-01-02", periods=3)
    )
    perf = Performance.from_returns(frame, initial_date="2024-12-31")
    fig = Figure()
    signed, levels = fig.subplots(1, 2)
    plots.correlation_heatmap(perf.correlation_matrix(), ax=signed)
    surface = VolSurface(
        "EQ",
        [0.1, 1.0],
        [80.0, 100.0],
        [[0.3, 0.2], [0.23, 0.21]],
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )
    plots.volatility_surface(surface, ax=levels)
    FigureCanvasAgg(fig).draw()
    assert [to_hex(signed.images[0].to_rgba(v)) for v in (-1.0, 0.0, 1.0)] == ["#86551e", "#fafaf9", "#00295d"]
    assert [to_hex(levels.images[0].to_rgba(v)) for v in (0.2, 0.3)] == ["#edf6ff", "#00295d"]
    for panel in (signed, levels):
        image = panel.images[0]
        for text in panel.texts:
            x, y = map(int, text.get_position())
            rgb = np.asarray(image.to_rgba(image.get_array()[y, x])[:3])
            linear = np.where(rgb <= 0.04045, rgb / 12.92, ((rgb + 0.055) / 1.055) ** 2.4)
            lum = float(linear @ [0.2126, 0.7152, 0.0722])
            ratio = (lum + 0.05) / 0.05 if text.get_color() == "black" else 1.05 / (lum + 0.05)
            assert ratio >= 4.5
