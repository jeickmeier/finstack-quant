"""Publication controls from the Stage 9.6 Cholesky example and explicit interval coordinates."""

from __future__ import annotations

from base64 import b64decode
import json
from pathlib import Path
import re
import runpy

from matplotlib.backends.backend_agg import FigureCanvasAgg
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
    np.testing.assert_array_equal(isolated.get_segments()[0], [[3, -0.25], [3, 0.75]])
    dashed = fit.plot(interval="dashed").axes[1]
    assert not dashed.collections
    np.testing.assert_array_equal(dashed.lines[0].get_ydata(), [-3, -2, np.nan, -0.25])
    bars = fit.plot(interval="whisker").axes[1].collections[0]
    np.testing.assert_array_equal(bars.get_segments()[0], [[0, -3], [0, -1]])
    np.testing.assert_array_equal(bars.get_segments()[3], [[3, -0.25], [3, 0.75]])
    canvas = FigureCanvasAgg(figure)
    canvas.draw()
    for ax in figure.axes:
        for artist in (ax.title, ax.get_legend(), ax.xaxis.label, ax.yaxis.label, *ax.texts):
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
    # Paired group differences and percentile limits in golden/2026-12-30-shared.md.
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
        fit.plot(interval="invented")
    with pytest.raises(ValueError, match="column"):
        fit.plot(columns=0)
    with pytest.raises(ValueError, match="size"):
        fit.plot(figsize=(8, 0))
