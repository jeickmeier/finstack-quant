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
from itertools import accumulate
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from matplotlib.axes import Axes
    import numpy as np
    import numpy.typing as npt


_INK = "#10243f"
_MUTED = "#7a8190"
_POS = "#1b6b4f"
_NEG = "#9b2335"
_SECONDARY = "#3a5a82"


def _tenor_years(label: str) -> float | None:
    """Return a tenor's approximate year fraction when the label is recognized."""
    from finstack_quant.core.dates import Tenor

    try:
        return Tenor.parse(label).to_years_approx()
    except ValueError:
        return None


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


def _date_ticks(ax: Axes) -> None:
    from matplotlib.dates import AutoDateLocator, ConciseDateFormatter

    locator = AutoDateLocator(minticks=3, maxticks=7)
    ax.xaxis.set_major_locator(locator)
    ax.xaxis.set_major_formatter(ConciseDateFormatter(locator))


def _format_path(ax: Axes, *, percent: bool = True) -> Axes:
    _date_ticks(ax)
    if percent:
        _percent(ax)
    _legend(ax)
    return ax


def _period_ticks(ax: Axes, labels: list[str]) -> None:
    """Thin long fiscal calendars without discarding observations."""
    step = max(1, (len(labels) + 9) // 10)
    ax.set_xticks(range(0, len(labels), step), labels[::step], rotation=35 if len(labels) > 6 else 0)


def _closing_dates(ax: Axes, dates: npt.NDArray[np.datetime64]) -> None:
    """Keep December observations under their December year on sparse date axes."""
    import numpy as np

    if len(dates) > 8:
        _date_ticks(ax)
        return
    labels = np.datetime_as_string(dates, unit="D").tolist()
    if all(label.endswith("-12-31") for label in labels):
        labels = [label[:4] for label in labels]
    ax.set_xticks(dates, labels, rotation=30 if len(labels) > 3 and len(labels[0]) > 4 else 0)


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
    if nx <= 12 and ny <= 12:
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


def _waterfall(
    ax: Axes, labels: Sequence[str], values: Sequence[float], total_label: str, total: float, *, annotate: bool = False
) -> Axes:
    """Position each signed bar at the previous endpoint and the engine total at zero."""
    colors = [_POS if v > 0 else _NEG for v in values]
    # Cumulative offsets locate the floating bars only. Keep the supplied total independent.
    offsets = list(accumulate(values, initial=0.0))
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    bars = ax.bar(range(len(values) + 1), [*values, total], bottom=[*offsets[:-1], 0.0], color=[*colors, _INK])
    for bar in bars:
        bar.sticky_edges.y.clear()
    if annotate:
        ax.bar_label(bars, labels=[f"{v:z,.2f}" for v in [*values, total]], padding=3, fontsize=8)
        ax.margins(y=0.12)
    for i, offset in enumerate(offsets[1:]):
        ax.plot([i + 0.4, i + 0.6], [offset, offset], color=_MUTED, linewidth=0.8)
    ax.set_xticks(range(len(values) + 1), [*labels, total_label], rotation=30, ha="right", rotation_mode="anchor")
    return ax
