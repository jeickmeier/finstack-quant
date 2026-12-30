"""Draw complete Econ exhibits or compose selected panels on Matplotlib axes.

Examples:
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("exhibit_spec.schema.json"))["examples"][0]
    >>> len(econ.exhibit(spec).plot().axes)
    2
"""

from __future__ import annotations

from itertools import pairwise
from typing import TYPE_CHECKING, Literal, NamedTuple

from ._accessor import _ObjectPlots
from ._style import _GRID, _INK, _SERIES, _colormap, _dark, _font

if TYPE_CHECKING:
    from collections.abc import Sequence
    from typing import overload

    from matplotlib.artist import Artist
    from matplotlib.axes import Axes
    from matplotlib.figure import Figure

    from finstack_quant._wire.econ import ExhibitPanel, ExhibitSeries
    from finstack_quant.econ import ExhibitFit

_Interval = Literal["band", "dashed", "band_dashed", "whisker"]
_Kind = Literal["line", "step", "scatter", "bar", "heatmap"]
_Theme = Literal["paper", "dark"]
_Frame = Literal["open", "box"]
_DARK = ("#84B5FF", "#53CCBA", "#FFB777", "#E79CF5", "#E6E883")


class _Style(NamedTuple):
    kind: _Kind
    interval: _Interval
    page: str
    frame: _Frame


def _style(kind: _Kind, interval: _Interval | None, theme: _Theme, background: str | None, frame: _Frame) -> _Style:
    if kind not in ("line", "step", "scatter", "bar", "heatmap"):
        raise ValueError("Unknown exhibit chart kind")
    if theme not in ("paper", "dark") or frame not in ("open", "box"):
        raise ValueError("Unknown exhibit theme or frame")
    if kind == "heatmap" and interval is not None:
        raise ValueError("Heatmaps cannot display uncertainty intervals")
    if interval is None:
        interval = "whisker" if kind in ("scatter", "bar") else "band"
    if interval not in ("band", "dashed", "band_dashed", "whisker"):
        raise ValueError("Unknown interval style")
    if kind in ("scatter", "bar") and interval != "whisker":
        raise ValueError("Scatter and bar charts use whisker intervals")
    page = "#0B1A2A" if theme == "dark" else "white"
    return _Style(kind, interval, page if background is None else background, frame)


def _label(row: ExhibitSeries) -> str:
    labels = [row["variable"]]
    if shock := row.get("shock"):
        labels.append(f"{shock} shock")
    if group := row.get("group"):
        labels.append(group)
    if band := row.get("band"):
        level = band.get("level")
        labels.append(band["kind"] if level is None else f"{level:.6g} {band['kind']}")
    return " · ".join(labels)


def _limits(bounds: Sequence[float]) -> tuple[float, float]:
    lo, hi = bounds
    pad = (hi - lo) * 0.06 or max(1.0, abs(lo) * 0.06)
    return lo - pad, hi + pad


def _draw_series(ax: Axes, row: ExhibitSeries, style: _Style, color: str, width: float, offset: float) -> Artist:
    from matplotlib.patches import Patch
    import numpy as np

    x = np.asarray(row["x"], dtype=float) + offset
    y = np.asarray(row["y"], dtype=float)
    drawstyle = "steps-post" if style.kind == "step" else "default"
    label = _label(row)
    if style.kind == "bar":
        visible = np.isfinite(y)
        ax.bar(x[visible], y[visible], width=width, color=color, label=label)
    if band := row.get("band"):
        # Null endpoints break both polygons and lines. Whiskers use the original
        # bounds directly, even when the estimate lies outside a percentile interval.
        low, high = np.asarray(band["lower"], dtype=float), np.asarray(band["upper"], dtype=float)
        if style.interval in ("band", "band_dashed"):
            ax.fill_between(x, low, high, color=color, alpha=0.2, step="post" if style.kind == "step" else None)
        if style.interval == "band":
            defined = np.isfinite(low)
            isolated = defined & ~np.r_[False, defined[:-1]] & ~np.r_[defined[1:], False]
            if isolated.any():
                ax.vlines(x[isolated], low[isolated], high[isolated], color=color)
        if style.interval in ("dashed", "band_dashed"):
            ax.plot(x, low, x, high, color=color, linestyle="--", marker="_", linewidth=1, drawstyle=drawstyle)
        if style.interval == "whisker":
            ink = "white" if _dark(ax.get_facecolor()) else _INK
            stroke = ink if style.kind == "bar" else color
            ax.vlines(x, low, high, color=stroke)
            ax.plot(x, low, x, high, color=stroke, marker="_", linestyle="none")
    if style.kind == "scatter":
        return ax.scatter(x, y, color=color, label=label, zorder=3)
    if style.kind == "bar":
        # All cells in a row can be absent on a shared axis.
        return Patch(color=color)
    return ax.plot(x, y, color=color, marker="o", markersize=4, label=label, drawstyle=drawstyle)[0]


def _draw_paths(ax: Axes, panel: ExhibitPanel, style: _Style, ink: str, *, owned: bool) -> None:
    rows = panel["series"]
    first = rows[0]
    if labels := first.get("x_labels"):
        ax.set_xticks(first["x"], labels, rotation=30, ha="right")
    palette = _DARK if _dark(ax.get_facecolor()) else _SERIES
    if legend := ax.get_legend():
        handles, names = [], []
        for handle, text in zip(legend.legend_handles, legend.get_texts(), strict=True):
            if handle is not None:
                handles.append(handle)
                names.append(text.get_text())
    else:
        handles, names = ax.get_legend_handles_labels()
    prior = len(handles)
    width = 0.0
    if style.kind == "bar":
        x = first["x"]
        spacing = min((b - a for a, b in pairwise(x)), default=1.0)
        width = 0.8 * spacing / len(rows)
    for i, row in enumerate(rows):
        offset = (i - (len(rows) - 1) / 2) * width
        handles.append(_draw_series(ax, row, style, palette[(prior + i) % len(palette)], width, offset))
        names.append(_label(row))
    if owned:
        if style.kind == "bar":
            # Autoscale the union of the bar extents across shared axes.
            left, right = panel["x_range"]
            edge = len(rows) * width / 2
            ax.update_datalim([(left - edge, 0), (right + edge, 0)])
        else:
            ax.set_xlim(*_limits(panel["x_range"]))
        lo, hi = panel["y_range"]
        if style.kind == "bar":
            lo, hi = min(lo, 0), max(hi, 0)
        ax.set_ylim(*_limits((lo, hi)))
    ax.legend(
        handles,
        names,
        loc="upper center" if owned else "best",
        bbox_to_anchor=(0.5, -0.32 if labels else -0.24) if owned else None,
        frameon=False,
        fontsize=9,
        labelcolor=ink,
    )


def _draw_heatmap(ax: Axes, panel: ExhibitPanel, ink: str) -> None:
    """Preserve numeric x positions, including uneven spacing and event anchors."""
    import numpy as np

    rows = panel["series"]
    x = np.asarray(rows[0]["x"], dtype=float)
    edges = np.diff(x) / 2 if len(x) > 1 else np.array([0.5])
    horizontal = np.r_[x[0] - edges[0], x[1:] - edges, x[-1] + edges[-1]]
    values = np.asarray([row["y"] for row in rows], dtype=float)
    # Shared y in the source means a shared scale for the values, not shared row labels.
    lo, hi = panel["y_range"]
    signed = lo < 0
    if signed:
        hi = max(-lo, hi)
        lo = -hi
    elif lo == hi:
        lo, hi = _limits((lo, hi))
    ax.grid(visible=False)
    mesh = ax.pcolormesh(
        horizontal,
        np.arange(len(rows) + 1) - 0.5,
        values,
        cmap=_colormap(signed=signed).with_extremes(bad="#BDBDBD"),
        vmin=lo,
        vmax=hi,
    )
    ax.set_ylim(len(rows) - 0.5, -0.5)
    ax.set_yticks(range(len(rows)), [_label(row) for row in rows])
    if labels := rows[0].get("x_labels"):
        ax.set_xticks(x, labels, rotation=30, ha="right")
    elif len(x) <= 12:
        ax.set_xticks(x)
    bar = ax.figure.colorbar(mesh, ax=ax)
    bar.ax.tick_params(colors=ink, labelsize=9)
    bar.set_label(panel["unit"], color=ink)
    bar.ax.yaxis.label.set_usetex(False)
    bar.ax.yaxis.label.set_parse_math(False)


def _draw_panel(fit: ExhibitFit, panel: ExhibitPanel, style: _Style, ax: Axes, *, owned: bool) -> Axes:
    from matplotlib.text import Text

    rows = panel["series"]
    if style.kind in ("bar", "heatmap") and any(row["x"] != rows[0]["x"] for row in rows):
        raise ValueError("Bar charts and heatmaps require aligned x coordinates within each panel")
    if style.kind == "heatmap" and any(row.get("band") for row in rows):
        raise ValueError("A heatmap cannot display uncertainty intervals")
    if style.kind == "heatmap" and ax.has_data():
        raise ValueError("Use empty axes for a heatmap")
    preserved = {item: item.get_text() for item in ax.findobj(Text) if item.get_text()} if not owned else {}
    ink = "white" if _dark(ax.figure.get_facecolor()) else _INK
    if not ax.has_data():
        ax.set_facecolor(style.page)
        ax.spines[:].set_color(ink)
        ax.spines[["right", "top"]].set_visible(style.frame == "box")
        ax.tick_params(colors=ink, labelsize=9)
        ax.set_axisbelow(True)
        ax.grid(axis="y", color="#394D61" if _dark(style.page) else _GRID, linewidth=0.7)
    inside = "white" if _dark(ax.get_facecolor()) else _INK
    if not any(ax.get_title(side) for side in ("left", "center", "right")):
        ax.set_title(panel["label"], color=ink, weight="bold", fontsize=12)
    if not ax.get_xlabel():
        ax.set_xlabel(f"{fit.x_label} ({fit.x_unit})", color=ink)
    if style.kind == "heatmap":
        _draw_heatmap(ax, panel, ink)
    else:
        if not ax.get_ylabel():
            ax.set_ylabel(panel["unit"], color=ink)
        _draw_paths(ax, panel, style, ink if owned else inside, owned=owned)
    for i, note in enumerate(panel["annotations"]):
        x = note["x"]
        ax.axvline(x, color=inside, linestyle=":", linewidth=1)
        ax.text(
            x,
            0.96 - i * 0.09,
            note["text"],
            transform=ax.get_xaxis_transform(),
            color=inside,
            fontsize=9,
            va="top",
            ha="right" if x > sum(ax.get_xlim()) / 2 else "left",
            bbox={"facecolor": ax.get_facecolor(), "edgecolor": "none", "alpha": 0.85},
        )
    # Treat all exhibit text as plain data, including labels containing dollar signs.
    font = _font()
    for artist in ax.findobj(Text):
        if preserved.get(artist) == artist.get_text():
            continue
        artist.set_fontfamily(font)
        artist.set_usetex(False)
        artist.set_parse_math(False)
    return ax


class ExhibitFitPlots(_ObjectPlots):
    """Draw native Econ panels with their units, uncertainty, notes and provenance.

    Examples:
        >>> import json
        >>> from finstack_quant import econ
        >>> spec = json.loads(econ.schema.get("exhibit_spec.schema.json"))["examples"][0]
        >>> figure = econ.exhibit(spec).plot(columns=1, interval="whisker")
        >>> figure.axes[0].get_title()
        'Prices'
    """

    __slots__ = ()
    _obj: ExhibitFit

    if TYPE_CHECKING:

        @overload
        def __call__(
            self,
            *,
            ax: None = None,
            kind: _Kind = "line",
            columns: int = 2,
            figsize: tuple[float, float] | None = None,
            theme: _Theme = "paper",
            interval: _Interval | None = None,
            background: str | None = None,
            frame: _Frame = "open",
        ) -> Figure: ...

        @overload
        def __call__(
            self,
            *,
            ax: Axes,
            kind: _Kind = "line",
            theme: _Theme = "paper",
            interval: _Interval | None = None,
            background: str | None = None,
            frame: _Frame = "open",
        ) -> Axes: ...

    def __call__(
        self,
        *,
        ax: Axes | None = None,
        kind: _Kind = "line",
        columns: int = 2,
        figsize: tuple[float, float] | None = None,
        theme: _Theme = "paper",
        interval: _Interval | None = None,
        background: str | None = None,
        frame: _Frame = "open",
    ) -> Figure | Axes:
        """Render the full layout or draw a single-panel exhibit onto caller-owned axes.

        Args:
            ax: Existing Matplotlib axes for a single panel. For one panel from a grid use plot.panel.
                Caller titles and labels are retained. Heatmaps require empty axes and add a colorbar.
            kind: Use "line" (default), "step" (post), "scatter", grouped "bar" or "heatmap".
                Bars and heatmaps require aligned x positions in each panel. Heatmaps show each
                path as a row, mark missing values in gray and require data without intervals.
            columns: Positive maximum panels per row, default two. Only applies to new figures.
            figsize: Positive finite width and height in inches for a new figure.
                By default allow 5.6 inches per column and 3.8 inches per row plus
                0.8 inches for labels. Omit this and ``columns`` when supplying axes.
            theme: Use "paper" (default) for a white page or "dark" for light labels on a navy page.
            interval: Show stored endpoints as "band", "dashed", "band_dashed" or "whisker".
                Lines and steps default to ribbons. Scatter and bar accept whiskers only.
                Leave unset for heatmaps. Missing coordinates break lines and intervals.
                Bands are never recomputed.
            background: Matplotlib color for the page and axes. Defaults to the selected theme.
            frame: Use "open" (default) for left and bottom spines or "box" for a complete frame.

        Returns:
            Figure or Axes: A new figure for the entire exhibit, or the same supplied axes.

        Raises:
            ModuleNotFoundError: If the optional Matplotlib dependency is missing.
            ValueError: If style or layout options are invalid, the selected geometry cannot
                represent the series, or existing axes cannot accommodate the exhibit.

        Examples:
            >>> import json
            >>> from finstack_quant import econ
            >>> spec = json.loads(econ.schema.get("exhibit_spec.schema.json"))["examples"][0]
            >>> figure = econ.exhibit(spec).plot(theme="dark", figsize=(10, 5))
            >>> len(figure.axes)
            2
        """
        from math import isfinite

        from matplotlib.figure import Figure

        fit = self._obj
        panels = fit.panels
        style = _style(kind, interval, theme, background, frame)
        if ax is not None:
            if len(panels) != 1:
                raise ValueError("A multi-panel exhibit requires a figure or plot.panel(selection, ax=ax)")
            if figsize is not None or columns != 2:
                raise ValueError("Figure size and columns cannot be set on caller-owned axes")
            return _draw_panel(fit, panels[0], style, ax, owned=False)
        if not panels or isinstance(columns, bool) or not isinstance(columns, int) or columns < 1:
            raise ValueError("An exhibit requires panels and a positive column count")
        columns = min(columns, len(panels))
        rows = (len(panels) + columns - 1) // columns
        if figsize is None:
            figsize = (5.6 * columns, 3.8 * rows + 0.8)
        if len(figsize) != 2 or not all(isfinite(v) and v > 0 for v in figsize):
            raise ValueError("Figure size requires positive finite width and height in inches")
        ink = "white" if _dark(style.page) else _INK
        fig = Figure(figsize=figsize, layout="constrained", facecolor=style.page)
        if len(panels) > 1 or panels[0]["label"] != fit.title:
            fig.suptitle(
                fit.title, fontsize=15, weight="bold", color=ink, fontfamily=_font(), usetex=False, parse_math=False
            )
        fig.supxlabel(fit.source, fontsize=9, color=ink, fontfamily=_font(), usetex=False, parse_math=False)
        # Allocate all panels first so colorbar axes follow them in figure.axes.
        for index in range(len(panels)):
            first = fig.axes[0] if index else None
            fig.add_subplot(
                rows,
                columns,
                index + 1,
                sharex=first if fit.shared_x else None,
                sharey=first if fit.shared_y and kind != "heatmap" else None,
            )
        for panel, target in zip(panels, fig.axes, strict=True):
            _draw_panel(fit, panel, style, target, owned=True)
        return fig

    def panel(
        self,
        selection: str | int,
        *,
        ax: Axes | None = None,
        kind: _Kind = "line",
        interval: _Interval | None = None,
        theme: _Theme = "paper",
        background: str | None = None,
        frame: _Frame = "open",
    ) -> Axes:
        """Draw one panel by exact label or zero-based position, preserving the native series order.

        Args:
            selection: Exact panel label or zero-based index in the selected exhibit.
            ax: Existing Matplotlib axes to receive the chart. Omit for a new single-panel figure.
                Caller titles and labels are retained. Heatmaps require empty axes and add a colorbar.
            kind: Draw "line" (default), "step" (post), "scatter", grouped "bar" or "heatmap".
                Bars and heatmaps require matching x positions. Heatmaps mark missing
                values in gray and require data without intervals.
            interval: Stored endpoints as "band" (line and step default), "dashed",
                "band_dashed" or "whisker". Scatter and bar use whiskers only.
                Leave unset for heatmaps.
            theme: Use "paper" (default) for a light background or "dark" for a navy background.
            background: Optional Matplotlib color overriding the theme background on empty axes.
            frame: Use "open" (default) for left and bottom spines or "box" for all four.

        Returns:
            Axes: The supplied axes or a new one, ready for composition or export.

        Raises:
            ModuleNotFoundError: If the optional Matplotlib dependency is missing.
            ValueError: If the label, position, layout, geometry or style is invalid.

        Examples:
            >>> import json
            >>> from matplotlib.figure import Figure
            >>> from finstack_quant import econ
            >>> spec = json.loads(econ.schema.get("exhibit_spec.schema.json"))["examples"][0]
            >>> ax = Figure().subplots()
            >>> econ.exhibit(spec).plot.panel("Prices", ax=ax, kind="scatter") is ax
            True
        """
        from matplotlib.figure import Figure

        fit = self._obj
        panels = fit.panels
        if isinstance(selection, str):
            panel = next((p for p in panels if p["label"] == selection), None)
        elif isinstance(selection, int) and not isinstance(selection, bool) and 0 <= selection < len(panels):
            panel = panels[selection]
        else:
            panel = None
        if panel is None:
            raise ValueError(f"Unknown panel {selection!r}. Available panels: {[p['label'] for p in panels]}")
        style = _style(kind, interval, theme, background, frame)
        owned = ax is None
        if ax is None:
            ax = Figure(figsize=(7.5, 4.5), layout="constrained", facecolor=style.page).subplots()
        return _draw_panel(fit, panel, style, ax, owned=owned)
