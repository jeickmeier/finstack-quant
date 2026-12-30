"""Draw complete, ordered Econ exhibits without changing the stored coordinates.

Examples:
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("exhibit_spec.schema.json"))["examples"][0]
    >>> len(econ.exhibit(spec).plot().axes)
    2
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Any, Literal

from ._accessor import _ObjectPlots
from ._style import _GRID, _INK, _SERIES, _font

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence

    from matplotlib.axes import Axes
    from matplotlib.figure import Figure
    from matplotlib.lines import Line2D

    from finstack_quant.econ import ExhibitFit

_Interval = Literal["band", "dashed", "band_dashed", "whisker"]
_DARK = ("#84B5FF", "#53CCBA", "#FFB777", "#E79CF5", "#E6E883")


def _series(ax: Axes, row: Mapping[str, Any], color: str, interval: _Interval) -> tuple[Line2D, str]:
    import numpy as np

    x = row["x"]
    labels = [row["variable"]]
    if shock := row.get("shock"):
        labels.append(f"{shock} shock")
    if group := row.get("group"):
        labels.append(group)
    if categories := row.get("x_labels"):
        ax.set_xticks(x, categories, rotation=30, ha="right")
    if band := row.get("band"):
        kind = band["kind"]
        level = band.get("level")
        labels.append(kind if level is None else f"{level} {kind}")
        # Float arrays turn null endpoints into NaNs, breaking lines and polygons at each gap.
        low, high = np.asarray(band["lower"], dtype=float), np.asarray(band["upper"], dtype=float)
        if interval in ("band", "band_dashed"):
            ax.fill_between(x, low, high, color=color, alpha=0.2)
        if interval == "band":
            # Isolated intervals have zero ribbon width. Preserve their vertical extent.
            defined = np.isfinite(low)
            isolated = defined & ~np.r_[False, defined[:-1]] & ~np.r_[defined[1:], False]
            if isolated.any():
                ax.vlines(np.asarray(x)[isolated], low[isolated], high[isolated], color=color)
        if interval in ("dashed", "band_dashed"):
            ax.plot(x, low, x, high, color=color, linestyle="--", marker="_", linewidth=1)
        if interval == "whisker":
            ax.vlines(x, low, high, color=color)
            ax.plot(x, low, x, high, color=color, marker="_", linestyle="none")
    (line,) = ax.plot(x, np.asarray(row["y"], dtype=float), color=color, marker="o", markersize=4)
    return line, " · ".join(labels)


def _limits(bounds: Sequence[float]) -> tuple[float, float]:
    lo, hi = bounds
    pad = (hi - lo) * 0.06 or max(1.0, abs(lo) * 0.06)
    return lo - pad, hi + pad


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

    def __call__(
        self,
        *,
        columns: int = 2,
        figsize: tuple[float, float] | None = None,
        theme: Literal["paper", "dark"] = "paper",
        interval: _Interval = "band",
        background: str | None = None,
        frame: Literal["open", "box"] = "open",
    ) -> Figure:
        """Render one figure in native panel order with shared axes as specified in the exhibit.

        Args:
            columns: Positive maximum panels per row, default two.
            figsize: Positive width and height in inches. Omit for a size based on the panel grid.
            theme: Use "paper" for a white page or "dark" for light labels on a navy page.
            interval: Show stored endpoints as "band", "dashed", "band_dashed" or "whisker".
                Missing coordinates break the line and interval. Bands are never recomputed.
            background: Matplotlib color for the page and axes. Defaults to the selected theme.
            frame: Use "open" for left and bottom spines or "box" for a complete frame.

        Returns:
            Figure: A detached Matplotlib figure ready for display or export with savefig.

        Raises:
            ModuleNotFoundError: If the optional Matplotlib dependency is missing.
            ValueError: If the layout, colors, theme, frame or interval style are invalid.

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
        from matplotlib.text import Text

        fit = self._obj
        panels = fit.panels
        if not panels or not isinstance(columns, int) or columns < 1:
            raise ValueError("An exhibit requires panels and a positive column count")
        if theme not in ("paper", "dark") or frame not in ("open", "box"):
            raise ValueError("Unknown exhibit theme or frame")
        if interval not in ("band", "dashed", "band_dashed", "whisker"):
            raise ValueError("Unknown interval style")
        columns = min(columns, len(panels))
        rows = (len(panels) + columns - 1) // columns
        if figsize is None:
            figsize = (5.6 * columns, 3.8 * rows + 0.8)
        if len(figsize) != 2 or not all(isfinite(v) and v > 0 for v in figsize):
            raise ValueError("Figure size requires positive finite width and height in inches")
        page, ink, palette, grid = (
            ("#0B1A2A", "white", _DARK, "#394D61") if theme == "dark" else ("white", _INK, _SERIES, _GRID)
        )
        page = page if background is None else background
        fig = Figure(figsize=figsize, layout="constrained", facecolor=page)
        fig.suptitle(fit.title, fontsize=15, weight="bold", color=ink)
        fig.supxlabel(fit.source, fontsize=9, color=ink)
        for index, panel in enumerate(panels):
            first = fig.axes[0] if index else None
            ax = fig.add_subplot(
                rows,
                columns,
                index + 1,
                facecolor=page,
                sharex=first if fit.shared_x else None,
                sharey=first if fit.shared_y else None,
            )
            ax.set_title(panel["label"], color=ink, weight="bold", fontsize=12)
            ax.set_xlabel(f"{fit.x_label} ({fit.x_unit})", color=ink)
            ax.set_ylabel(panel["unit"], color=ink)
            ax.spines[:].set_color(ink)
            ax.spines[["right", "top"]].set_visible(frame == "box")
            ax.tick_params(colors=ink, labelsize=9)
            ax.set_axisbelow(True)
            ax.grid(axis="y", color=grid, linewidth=0.7)
            handles, labels = zip(
                *(_series(ax, row, palette[i % len(palette)], interval) for i, row in enumerate(panel["series"])),
                strict=True,
            )
            ax.set_xlim(*_limits(panel["x_range"]))
            ax.set_ylim(*_limits(panel["y_range"]))
            ax.legend(
                handles,
                labels,
                loc="upper center",
                bbox_to_anchor=(0.5, -0.24),
                frameon=False,
                fontsize=9,
                labelcolor=ink,
            )
            for i, note in enumerate(panel["annotations"]):
                x = note["x"]
                ax.axvline(x, color=ink, linestyle=":", linewidth=1)
                ax.text(
                    x,
                    0.96 - i * 0.09,
                    note["text"],
                    transform=ax.get_xaxis_transform(),
                    color=ink,
                    fontsize=9,
                    va="top",
                    ha="right" if x > sum(ax.get_xlim()) / 2 else "left",
                    bbox={"facecolor": page, "edgecolor": "none", "alpha": 0.85},
                )
        # Labels are plain data, even if a notebook enables TeX or they contain dollar signs.
        font = _font()
        for artist in fig.findobj(Text):
            artist.set_fontfamily(font)
            artist.set_usetex(False)
            artist.set_parse_math(False)
        return fig
