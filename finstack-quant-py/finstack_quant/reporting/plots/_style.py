"""Shared axes and scale choices for notebook plots.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.reporting.plots._style import _axes
>>> ax = Figure().subplots()
>>> _axes(ax, title="Exposure", xlabel="Date", ylabel="USD") is ax
True
"""

from __future__ import annotations

from collections.abc import Iterable, Sequence
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from matplotlib.axes import Axes


def _axes(ax: Axes | None, *, title: str, xlabel: str, ylabel: str) -> Axes:
    """Create only when needed, keeping user labels and any pre-existing artists."""
    if ax is None:
        try:
            from matplotlib import pyplot as plt
        except ModuleNotFoundError as error:
            if error.name != "matplotlib":
                raise
            raise ModuleNotFoundError("Install finstack-quant-py[plots] to draw notebook charts.") from error
        _, ax = plt.subplots(figsize=(7.5, 3.8), layout="constrained")
    if not ax.has_data():
        ax.set_axisbelow(True)
        ax.grid(visible=True, axis="y", alpha=0.22, linewidth=0.7)
        ax.spines[["right", "top"]].set_visible(False)
    if not ax.get_title():
        ax.set_title(title, fontsize=11, fontweight="bold", pad=10)
    if not ax.get_xlabel():
        ax.set_xlabel(xlabel)
    if not ax.get_ylabel():
        ax.set_ylabel(ylabel)
    return ax


def _percent(ax: Axes) -> None:
    """Keep native decimal coordinates for overlays."""
    from matplotlib.ticker import PercentFormatter

    ax.yaxis.set_major_formatter(PercentFormatter(xmax=1))


def _legend(ax: Axes) -> None:
    """Keep earlier labeled artists when the caller overlays a series."""
    _, labels = ax.get_legend_handles_labels()
    if labels:
        columns = 1 if any(len(label) > 20 for label in labels) else 2
        ax.legend(fontsize="small", ncols=columns, facecolor=ax.get_facecolor(), edgecolor="none", framealpha=0.92)


def _heatmap(
    ax: Axes,
    values: Sequence[Sequence[float]],
    xlabels: Sequence[str],
    ylabels: Sequence[str],
    *,
    limit: float | None,
    fmt: str = ".2f",
) -> Axes:
    """Use a symmetric scale for signed data and a sequential scale for levels."""
    import numpy as np

    data = np.asarray(values, dtype=float)
    if not data.size or data.shape != (len(ylabels), len(xlabels)):
        raise ValueError("Provide a nonempty matrix aligned to both sets of labels.")
    span = limit or 1.0
    image = ax.imshow(
        data,
        cmap="viridis" if limit is None else "RdBu",
        vmin=None if limit is None else -span,
        vmax=None if limit is None else span,
        interpolation="nearest",
        aspect="auto",
    )
    ax.grid(visible=False)
    ny, nx = data.shape
    # Thin labels, never data. Keep exact coordinates for reading cells with the cursor.
    dx, dy = max(1, (nx + 11) // 12), max(1, (ny + 14) // 15)
    ax.set_xticks(range(0, nx, dx), list(xlabels[::dx]), rotation=35, ha="right", rotation_mode="anchor")
    ax.set_yticks(range(0, ny, dy), list(ylabels[::dy]))
    if nx <= 10 and ny <= 12:
        colors = image.to_rgba(data)
        for (i, j), value in np.ndenumerate(data):
            if np.isfinite(value):
                r, g, b, _ = colors[i, j]
                color = "black" if 0.299 * r + 0.587 * g + 0.114 * b > 0.56 else "white"
                ax.text(j, i, format(value, fmt), ha="center", va="center", fontsize=8, color=color)
    return ax


def _integer_ticks(ax: Axes) -> None:
    from matplotlib.ticker import MaxNLocator

    ax.xaxis.set_major_locator(MaxNLocator(integer=True, min_n_ticks=1))


def _intervals(
    ax: Axes,
    rows: Iterable[tuple[int, float, float | None, float | None]],
    level: float,
    *,
    horizontal: bool = False,
    prefix: str = "",
) -> None:
    """Draw supplied limits directly and distinguish estimates withheld from inference."""
    positions: list[int] = []
    estimates: list[float] = []
    lower: list[float] = []
    upper: list[float] = []
    missing: list[int] = []
    points: list[float] = []
    for position, estimate, lo, hi in rows:
        if lo is None or hi is None:
            missing.append(position)
            points.append(estimate)
        else:
            positions.append(position)
            estimates.append(estimate)
            lower.append(lo)
            upper.append(hi)
    if estimates:
        x, y = (estimates, positions) if horizontal else (positions, estimates)
        (line,) = ax.plot(x, y, "o", label=f"{prefix}{level * 100:g}% pointwise CI")
        draw = ax.hlines if horizontal else ax.vlines
        draw(positions, lower, upper, colors=line.get_color(), linewidth=1.6)
    if missing:
        x, y = (points, missing) if horizontal else (missing, points)
        ax.plot(x, y, "x", markersize=7, markeredgewidth=1.8, label=f"{prefix}CI unavailable")
    _legend(ax)
