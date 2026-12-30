"""Publication controls from the Stage 9.6 Cholesky example and explicit interval coordinates."""

from __future__ import annotations

from base64 import b64decode
import json
from pathlib import Path
import re
import runpy

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.collections import LineCollection, PathCollection, QuadMesh
from matplotlib.container import BarContainer
from matplotlib.figure import Figure
import numpy as np
from PIL import Image
import pytest

from finstack_quant import econ

_ROOT = Path(__file__).resolve().parents[2]
_SCRIPT = _ROOT / "finstack-quant-py/examples/scripts/publication.py"
_INPUT = _ROOT / "finstack-quant/econ/examples/publication.json"


def _intervals() -> econ.ExhibitFit:
    return econ.exhibit(json.loads(_INPUT.read_text(encoding="utf-8"))["intervals"])


def test_exhibit_order_gap_uncertainty_and_annotations() -> None:
    fit = _intervals()
    figure = fit.plot(figsize=(10, 5), interval="band_dashed")
    prices, output = figure.axes
    assert [prices.get_title(), output.get_title()] == ["Prices", "Output"]
    assert prices.get_shared_x_axes().joined(prices, output)
    assert prices.get_shared_y_axes().joined(prices, output)
    assert output.get_xlabel() == "Horizon (quarters)"
    assert output.get_ylabel() == "percent"
    assert output.texts[0].get_text() == "Policy <A> & B"
    assert output.lines[3].get_xdata() == [1, 1]
    low, high, estimate = output.lines[:3]
    np.testing.assert_array_equal(estimate.get_xdata(), [0, 1, 2, 3])
    np.testing.assert_array_equal(estimate.get_ydata(), [-2, -1, np.nan, 0.25])
    np.testing.assert_array_equal(low.get_ydata(), [-3, -2, np.nan, -0.25])
    np.testing.assert_array_equal(high.get_ydata(), [-1, 0, np.nan, 0.75])
    assert len(output.collections[0].get_paths()) == 2
    isolated = fit.plot(interval="band").axes[1].collections[1]
    assert isinstance(isolated, LineCollection)
    np.testing.assert_array_equal(isolated.get_segments()[0], [[3, -0.25], [3, 0.75]])
    dashed = fit.plot(interval="dashed").axes[1]
    assert not dashed.collections
    np.testing.assert_array_equal(dashed.lines[0].get_ydata(), [-3, -2, np.nan, -0.25])
    bars = fit.plot(interval="whisker").axes[1].collections[0]
    assert isinstance(bars, LineCollection)
    np.testing.assert_array_equal(bars.get_segments()[0], [[0, -3], [0, -1]])
    np.testing.assert_array_equal(bars.get_segments()[3], [[3, -0.25], [3, 0.75]])
    canvas = FigureCanvasAgg(figure)
    canvas.draw()
    for ax in figure.axes:
        for artist in (ax.title, ax.get_legend(), ax.xaxis.label, ax.yaxis.label, *ax.texts):
            assert artist is not None
            assert figure.bbox.contains(*artist.get_window_extent().get_points()[0])
            assert figure.bbox.contains(*artist.get_window_extent().get_points()[1])


def test_offline_publication_controls_and_exports(tmp_path: Path) -> None:
    example = runpy.run_path(str(_SCRIPT))
    names, views, bands, differences, summary = example["_python_views"]()
    assert names == ["output", "prices"]
    assert len(views) == 9
    grouped = views[0].plot()
    assert [ax.get_title() for ax in grouped.axes] == ["output", "prices"]
    np.testing.assert_allclose(grouped.axes[0].lines[0].get_ydata(), [2, 1, 0.5], atol=1e-11, rtol=0)
    single = views[-1].plot()
    assert len(single.axes) == 1
    assert len(single.axes[0].lines) == 1
    np.testing.assert_allclose(single.axes[0].lines[0].get_ydata(), [1, 0.5, 0.25], atol=1e-11, rtol=0)
    # Paired group differences and percentile limits in reference/2026-12-30-shared.md.
    series = differences.panels[0]["series"][0]
    assert series["x"] == [0.25, 0.75]
    np.testing.assert_allclose(series["y"], [3, 12], atol=1e-10, rtol=0)
    np.testing.assert_allclose(series["band"]["lower"], [2, 3.45], atol=1e-10, rtol=0)
    np.testing.assert_allclose(series["band"]["upper"], [12, 15], atol=1e-10, rtol=0)
    assert "Amount [q=0.25]" in summary
    document = json.dumps({
        "names": names,
        "responses": [json.loads(view.to_json()) for view in views],
        "intervals": json.loads(bands.to_json()),
        "differences": json.loads(differences.to_json()),
        "summary": summary,
    })
    restored = example["_read_views"](document)
    assert restored == (names, views, bands, differences, summary)
    example["_publish"](tmp_path, restored)
    assert (tmp_path / "responses.pdf").read_bytes().startswith(b"%PDF-")
    svg = (tmp_path / "intervals.svg").read_text(encoding="utf-8")
    assert "Policy &lt;A&gt; &amp; B" in svg
    assert "Demand &lt;supply&gt; &amp; policy" in svg
    assert "DejaVu Sans" in svg or "IBM Plex Sans" in svg
    assert "prices" in (tmp_path / "single.svg").read_text(encoding="utf-8")
    with Image.open(tmp_path / "intervals.png") as image:
        assert image.size == (1800, 900)
        assert image.info["dpi"] == pytest.approx((180, 180), abs=0.02)
    html = (tmp_path / "index.html").read_text(encoding="utf-8")
    assert "default-src 'none'; img-src data:" in html
    assert "<script" not in html
    assert "Demand &lt;supply&gt; &amp; policy" in html
    assert 'id="v2"' in html
    assert 'id="s2"' in html
    assert 'class="v2 s2"' in html
    images = re.findall(r'src="data:image/svg\+xml;base64,([^"]+)"', html)
    assert len(images) == 11
    assert "Amount [q=0.75]" in html
    assert (tmp_path / "differences.png").read_bytes().startswith(b"\x89PNG")
    for encoded in images:
        svg = b64decode(encoded, validate=True)
        assert b"<svg" in svg
        assert b'href="http' not in svg


def test_selection_and_style_errors() -> None:
    source = json.loads(_INPUT.read_text(encoding="utf-8"))["intervals"]
    with pytest.raises(ValueError, match="unknown"):
        econ.exhibit({**source, "variables": ["absent"]})
    fit = econ.exhibit(source)
    with pytest.raises(ValueError, match="interval"):
        fit.plot(interval="invented")  # ty: ignore[invalid-argument-type]
    with pytest.raises(ValueError, match="column"):
        fit.plot(columns=0)
    with pytest.raises(ValueError, match="size"):
        fit.plot(figsize=(8, 0))


def _overlay() -> econ.ExhibitFit:
    return econ.exhibit({
        "title": "Sales",
        "source": "Synthetic",
        "x_label": "Month",
        "x_unit": "index",
        "panels": "overlay",
        "data": {
            "series": [
                {
                    "variable": "Net",
                    "unit": "USD",
                    "x": [0, 1, 3],
                    "x_labels": ["Jan", "Feb", "Apr"],
                    "y": [-2, None, 1],
                },
                {
                    "variable": "Gross",
                    "unit": "USD",
                    "x": [0, 1, 3],
                    "x_labels": ["Jan", "Feb", "Apr"],
                    "y": [1.5, 3, 4],
                },
            ]
        },
    })


def test_overlay_into_caller_axes_keeps_labels_artists_and_legend() -> None:
    fig = Figure()
    ax = fig.subplots()
    ax.set(title="Custom title", xlabel="Custom x", ylabel="Custom y")
    (reference,) = ax.plot([0, 3], [2, -1])
    ax.legend(["Reference"])
    text = ax.text(1, 0, r"$x^2$", parse_math=True)
    assert _overlay().plot(ax=ax) is ax
    assert fig.axes == [ax]
    assert ax.lines[0] is reference
    assert text.get_parse_math()
    assert (ax.get_title(), ax.get_xlabel(), ax.get_ylabel()) == ("Custom title", "Custom x", "Custom y")
    legend = ax.get_legend()
    assert legend is not None
    assert [t.get_text() for t in legend.get_texts()] == ["Reference", "Net", "Gross"]
    np.testing.assert_array_equal(ax.lines[1].get_ydata(), [-2, np.nan, 1])


def test_panel_steps_scatter_and_bar_keep_gaps_and_interval_coordinates() -> None:
    fit = _intervals()
    target = Figure().subplots()
    ax = fit.plot.panel("Output", ax=target, kind="step", interval="band_dashed")
    assert ax is target
    assert len(ax.collections[0].get_paths()) == 2
    assert all(line.get_drawstyle() == "steps-post" for line in ax.lines[:3])
    np.testing.assert_array_equal(ax.lines[2].get_ydata(), [-2, -1, np.nan, 0.25])
    assert ax.texts[0].get_text() == "Policy <A> & B"

    scatter = fit.plot.panel(1, kind="scatter", theme="dark")
    assert scatter.get_title() == "Output"
    assert scatter.title.get_color() == "white"
    whiskers, points = scatter.collections
    assert isinstance(whiskers, LineCollection)
    assert isinstance(points, PathCollection)
    np.testing.assert_array_equal(whiskers.get_segments()[0], [[0, -3], [0, -1]])
    offsets = points.get_offsets()
    assert isinstance(offsets, np.ma.MaskedArray)
    np.testing.assert_array_equal(offsets.mask, [[False, False], [False, False], [True, True], [False, False]])
    np.testing.assert_array_equal(offsets[:2], [[0, -2], [1, -1]])
    np.testing.assert_array_equal(offsets[3], [3, 0.25])

    bars = fit.plot(kind="bar").axes[1]
    series = bars.containers[0]
    assert isinstance(series, BarContainer)
    np.testing.assert_array_equal(series.datavalues, [-2, -1, 0.25])
    limits = bars.collections[0]
    assert isinstance(limits, LineCollection)
    np.testing.assert_array_equal(limits.get_segments()[3], [[3, -0.25], [3, 0.75]])


def test_grouped_bars_keep_the_missing_slot_and_category_positions() -> None:
    ax = _overlay().plot(kind="bar").axes[0]
    net, gross = ax.containers
    assert isinstance(net, BarContainer)
    assert isinstance(gross, BarContainer)
    np.testing.assert_array_equal(net.datavalues, [-2, 1])
    np.testing.assert_array_equal(gross.datavalues, [1.5, 3, 4])
    assert net.patches[0].get_x() < gross.patches[0].get_x()
    assert net.patches[1].get_x() > gross.patches[1].get_x()
    np.testing.assert_array_equal(ax.get_xticks(), [0, 1, 3])
    assert [t.get_text() for t in ax.get_xticklabels()] == ["Jan", "Feb", "Apr"]


def test_heatmap_raw_cells_gaps_and_scale() -> None:
    fig = Figure(layout="constrained")
    ax = fig.subplots()
    assert _overlay().plot(ax=ax, kind="heatmap") is ax
    FigureCanvasAgg(fig).draw()
    mesh = ax.collections[0]
    assert isinstance(mesh, QuadMesh)
    assert mesh.get_clim() == (-4, 4)
    assert mesh.colorbar is not None
    assert mesh.colorbar.ax.get_ylabel() == "USD"
    assert [t.get_text() for t in ax.get_yticklabels()] == ["Net", "Gross"]
    assert [t.get_text() for t in ax.get_xticklabels()] == ["Jan", "Feb", "Apr"]
    cells = mesh.get_array()
    coordinates = mesh.get_coordinates()
    assert isinstance(cells, np.ma.MaskedArray)
    assert isinstance(coordinates, np.ndarray)
    np.testing.assert_array_equal(cells.mask, [[False, True, False], [False, False, False]])
    assert cells[0, 0] == -2
    assert cells[0, 2] == 1
    np.testing.assert_array_equal(cells[1], [1.5, 3, 4])
    np.testing.assert_array_equal(coordinates[0, :, 0], [-0.5, 0.5, 2, 4])


def test_panel_and_geometry_errors_leave_existing_axes_untouched() -> None:
    fit = _intervals()
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="multi-panel"):
        fit.plot(ax=ax)
    for selection in (-1, 2, "Demand"):
        with pytest.raises(ValueError, match="Unknown panel"):
            fit.plot.panel(selection, ax=ax)
    with pytest.raises(ValueError, match="intervals"):
        fit.plot.panel(0, ax=ax, kind="heatmap")
    with pytest.raises(ValueError, match="whisker"):
        fit.plot.panel(0, ax=ax, kind="scatter", interval="band")
    staggered = econ.exhibit({
        "title": "Sales",
        "source": "Synthetic",
        "x_label": "Month",
        "x_unit": "index",
        "panels": "overlay",
        "data": {
            "series": [
                {"variable": "Net", "unit": "USD", "x": [0, 1], "y": [-2, 1]},
                {"variable": "Gross", "unit": "USD", "x": [0, 2], "y": [1.5, 3]},
            ]
        },
    })
    with pytest.raises(ValueError, match="aligned"):
        staggered.plot(ax=ax, kind="heatmap")
    with pytest.raises(ValueError, match="aligned"):
        staggered.plot(ax=ax, kind="bar")
    assert not ax.has_data()
    ax.plot([0, 1], [2, 3])
    with pytest.raises(ValueError, match="empty axes"):
        _overlay().plot(ax=ax, kind="heatmap")
    assert len(ax.lines) == 1
