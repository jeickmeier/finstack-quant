"""Finstack's cobalt theme and shared notebook chart helpers.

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
from math import isfinite
from typing import TYPE_CHECKING, Any, Literal, cast, override

from finstack_quant.reporting._theme import (
    _ADVERSE,
    _COBALT,
    _GRID,
    _INK,
    _LABEL,
    _MUTED,
    _SECONDARY,
    _colormap,
)

if TYPE_CHECKING:
    from matplotlib.axes import Axes
    from matplotlib.typing import ColorType
    import numpy as np
    import numpy.typing as npt


_SERIES = (_COBALT, _SECONDARY, _INK, "#54A8EF", "#6556B3", _MUTED, "#004DA1", "#42B5BF", "#59457B", "#4775A6")


def _font(*, mono: bool = False) -> str:
    """Use Plex when installed, otherwise the corresponding Matplotlib font."""
    from matplotlib.font_manager import get_font_names

    family = "IBM Plex Mono" if mono else "IBM Plex Sans"
    if family in get_font_names():
        return family
    return "DejaVu Sans Mono" if mono else "DejaVu Sans"


def _sign_colors(values: Iterable[float], *, losses: bool = False) -> list[str]:
    """Use gold for losses and slate for other negative values."""
    negative = _ADVERSE if losses else _MUTED
    return [negative if value < 0 else _COBALT for value in values]


def _dark(background: ColorType) -> bool:
    """Check the brightness of a caller's Matplotlib background."""
    from matplotlib.colors import to_rgb

    r, g, b = to_rgb(background)
    return 0.299 * r + 0.587 * g + 0.114 * b < 0.5


def _tenor_years(label: str) -> float | None:
    """Return a tenor's approximate year fraction when the label is recognized."""
    from finstack_quant.core.dates import Tenor

    try:
        return Tenor.parse(label).to_years_approx()
    except ValueError:
        return None


def _axes(ax: Axes | None, *, title: str, xlabel: str, ylabel: str, grid: Literal["x", "y"] = "y") -> Axes:
    """Create only when needed, keeping user labels and any pre-existing artists."""
    if ax is None:
        try:
            from matplotlib import pyplot as plt
        except ModuleNotFoundError as error:
            if error.name != "matplotlib":
                raise
            raise ModuleNotFoundError("Install finstack-quant-py[plots] to draw notebook charts.") from error
        _, ax = plt.subplots(figsize=(7.5, 3.8), layout="constrained", facecolor="white")
    from matplotlib.transforms import Affine2D

    font = _font()
    ink, label = ("white", _GRID) if _dark(ax.figure.get_facecolor()) else (_INK, _LABEL)
    if not ax.has_data():
        if _dark(ax.get_facecolor()):
            ax.set_facecolor("white")
        ax.set_prop_cycle(color=_SERIES)
        ax.set_axisbelow(True)
        ax.grid(visible=False, which="both")
        ax.grid(visible=True, axis=grid, color=_GRID, alpha=1, linewidth=0.7, linestyle="-")
        ax.spines[:].set_visible(False)
        ax.tick_params(which="both", length=0, pad=6, colors=label, labelsize=9, labelfontfamily=font)
    if not (ax.get_title("left") or ax.get_title("center") or ax.get_title("right")):
        # Shift the default title visually. set_title resets its transform when a caller replaces it.
        weight = "semibold" if font == "IBM Plex Sans" else "bold"
        text = ax.set_title(title, ha="left", fontsize=12, fontfamily=font, fontweight=weight, color=ink, pad=12)
        text.set_transform(Affine2D().translate(-text.get_position()[0], 0) + text.get_transform())
    if not ax.get_xlabel():
        ax.set_xlabel(xlabel, color=label, fontfamily=font, fontsize=10, labelpad=7)
    if not ax.get_ylabel():
        ax.set_ylabel(ylabel, color=label, fontfamily=font, fontsize=10, labelpad=7)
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


def _amount(value: float, *, sign: bool = False, factor: float = 1.0) -> str:
    """Write an amount for a label: two decimals in millions or billions, else whole units from 1,000 up."""
    plus = "+" if sign else ""
    value /= factor
    if factor > 1:
        return f"{value:{plus}z,.2f}"
    return f"{value:{plus}z,.0f}" if abs(value) >= 1_000 else f"{value:{plus}z,.4g}"


_SUFFIXES = {1.0: "", 1e6: " m", 1e9: " bn"}


def _scale(values: Iterable[float | None]) -> tuple[float, str]:
    """Choose the display factor and label suffix for monetary amounts from their largest magnitude.

    Amounts below one million keep whole units; larger ones read in millions
    or billions. Only tick and label text change, never the plotted data.

    Examples:
    --------
    >>> from finstack_quant.reporting.plots._style import _scale
    >>> _scale([2_500.0, -900.0]), _scale([210_360_000.0]), _scale([4.2e9])
    ((1.0, ''), (1000000.0, ' m'), (1000000000.0, ' bn'))
    """
    peak = max((abs(v) for v in values if v is not None and isfinite(v)), default=0.0)
    if peak >= 1e9:
        return 1e9, " bn"
    if peak >= 1e6:
        return 1e6, " m"
    return 1.0, ""


def _unit(values: Iterable[float], currency: object, unit: str | None) -> tuple[float, str]:
    """Return the display factor and label unit: a caller's unit unscaled, else the currency with its scale."""
    if unit:
        return 1.0, unit
    factor, suffix = _scale(values)
    return factor, f"{currency}{suffix}"


def _money_axis_drawn(ax: Axes, label: str) -> None:
    """Scale a drawn vertical amount axis from its data extent, for stacks that exceed any single amount."""
    factor, suffix = _scale(ax.dataLim.intervaly)
    if suffix and ax.get_ylabel() == label:
        ax.yaxis.label.set_text(f"{label[:-1]}{suffix})" if label.endswith(")") else f"{label}{suffix}")
    _money_axis(ax, factor)


def _money_axis(ax: Axes, factor: float, *, axis: Literal["x", "y"] = "y") -> float:
    """Write amount ticks divided by the display factor with thousands separators, never offsets or exponents.

    Call after _axes with the factor whose suffix the label carries. The axis
    keeps the scale of an earlier Finstack amount chart, as an overlay or a
    shared axis does, and rewrites this panel's own label to that scale. A
    caller's label without the suffix keeps whole units. Returns the factor
    in effect, for bar and cell labels.
    """
    from matplotlib.ticker import Formatter

    target = ax.xaxis if axis == "x" else ax.yaxis
    label = target.label.get_text()
    earlier = getattr(target.get_major_formatter(), "finstack_factor", None)
    if earlier is not None:
        # This panel's label carries this call's suffix; restate it at the scale the axis keeps.
        if earlier != factor and _SUFFIXES[factor] and _SUFFIXES[factor] in label:
            target.label.set_text(label.replace(_SUFFIXES[factor], _SUFFIXES[earlier], 1))
        elif earlier != factor and not _SUFFIXES[factor] and _SUFFIXES[earlier] not in label:
            suffix = _SUFFIXES[earlier]
            target.label.set_text(f"{label[:-1]}{suffix})" if label.endswith(")") else f"{label}{suffix}")
        factor = earlier
    elif _SUFFIXES[factor] not in label:
        factor = 1.0

    class _Amounts(Formatter):
        decimals = 0
        finstack_factor = factor

        def set_locs(self, locs: list[float]) -> None:
            super().set_locs(locs)
            scaled = [loc / factor for loc in locs]
            # Use the fewest decimals that write every tick exactly, so 0.5 steps never print as 0, 0, 1, 1.
            self.decimals = next(
                (d for d in range(7) if all(abs(round(v, d) - v) <= 1e-9 * max(1.0, abs(v)) for v in scaled)), 6
            )

        @override
        def __call__(self, x: float, pos: int | None = None) -> str:
            return f"{x / factor:z,.{self.decimals}f}"

    target.set_major_formatter(_Amounts())
    return factor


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


def _legend(ax: Axes, loc: str = "best") -> None:
    """Keep earlier labeled artists when the caller overlays a series.

    ``loc`` takes any Matplotlib legend location, or "outside" to place a
    one-column legend to the right of the plotting area, clear of the data.
    """
    _, labels = ax.get_legend_handles_labels()
    if labels:
        outside = loc == "outside"
        columns = 1 if outside or any(len(label) > 20 for label in labels) else 2
        ax.legend(
            prop={"family": _font(), "size": 9},
            labelcolor="white" if _dark(ax.get_facecolor()) else _INK,
            ncols=columns,
            facecolor=ax.get_facecolor(),
            edgecolor="none",
            framealpha=0.94,
            # Matplotlib types loc as a literal; callers pass any of its location names.
            loc=cast("Any", "upper left" if outside else loc),
            bbox_to_anchor=(1.01, 1.0) if outside else None,
        )


def _heatmap(
    ax: Axes,
    values: Sequence[Sequence[float]],
    xlabels: Sequence[str],
    ylabels: Sequence[str],
    *,
    limit: float | None,
    fmt: str = ".2f",
    factor: float = 1.0,
) -> Axes:
    """Use a symmetric scale for signed data and a sequential scale for levels; cell text shows value / factor."""
    import numpy as np

    data = np.asarray(values, dtype=float)
    if not data.size or data.shape != (len(ylabels), len(xlabels)):
        raise ValueError("Provide a nonempty matrix aligned to both sets of labels.")
    span = limit or 1.0
    image = ax.imshow(
        data,
        cmap=_colormap(signed=limit is not None),
        vmin=None if limit is None else -span,
        vmax=None if limit is None else span,
        interpolation="nearest",
        aspect="auto",
    )
    ax.grid(visible=False)
    ny, nx = data.shape
    # Thin labels, never data. Keep exact coordinates for reading cells with the cursor.
    dx, dy = max(1, (nx + 11) // 12), max(1, (ny + 14) // 15)
    rotate = nx > 6 or any(len(label) > 8 for label in xlabels)
    ax.set_xticks(
        range(0, nx, dx),
        list(xlabels[::dx]),
        rotation=35 if rotate else 0,
        ha="right" if rotate else "center",
        rotation_mode="anchor",
    )
    ax.set_yticks(range(0, ny, dy), list(ylabels[::dy]))
    if nx <= 12 and ny <= 12:
        ax.set_xticks(np.arange(nx - 1) + 0.5, minor=True)
        ax.set_yticks(np.arange(ny - 1) + 0.5, minor=True)
        ax.grid(visible=True, which="minor", color="white", linewidth=1, linestyle="-")
        # Choose the higher-contrast foreground using relative luminance in linear RGB.
        rgb = image.to_rgba(data)[..., :3]
        linear = np.where(rgb <= 0.04045, rgb / 12.92, ((rgb + 0.055) / 1.055) ** 2.4)
        luminance = linear @ [0.2126, 0.7152, 0.0722]
        font = _font(mono=True)
        for (i, j), value in np.ndenumerate(data):
            if np.isfinite(value):
                color = "black" if luminance[i, j] > 0.179 else "white"
                ax.text(
                    j,
                    i,
                    format(value / factor, fmt),
                    ha="center",
                    va="center",
                    fontsize=9 if nx <= 6 else 8,
                    fontfamily=font,
                    color=color,
                )
    return ax


def _log_axis(ax: Axes, levels: Iterable[float]) -> None:
    """Put the horizontal axis on a log scale with plain-number ticks at the supplied levels.

    An overlay on an axis already on this scale keeps the earlier series' ticks too.
    """
    from matplotlib.ticker import FuncFormatter, NullFormatter

    earlier = ax.get_xticks() if ax.get_xscale() == "log" else []
    ticks = sorted({*levels, *earlier})
    if not ticks or ticks[0] <= 0:
        raise ValueError("A logarithmic axis needs positive levels.")
    ax.set_xscale("log")
    ax.set_xticks(ticks)
    ax.xaxis.set_major_formatter(FuncFormatter(lambda x, _: f"{x:z,.0f}" if x == round(x) else f"{x:z.6g}"))
    ax.xaxis.set_minor_formatter(NullFormatter())


def _integer_ticks(ax: Axes) -> None:
    from matplotlib.ticker import MaxNLocator

    ax.xaxis.set_major_locator(MaxNLocator(integer=True, min_n_ticks=1))


def _intervals(
    ax: Axes,
    rows: Iterable[tuple[float, float, float | None, float | None]],
    level: float,
    *,
    horizontal: bool = False,
    prefix: str = "",
    band: str | None = None,
) -> None:
    """Draw supplied limits directly and distinguish estimates withheld from inference."""
    positions: list[float] = []
    estimates: list[float] = []
    lower: list[float] = []
    upper: list[float] = []
    missing: list[float] = []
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
        (line,) = ax.plot(x, y, "o", label=f"{prefix}{level * 100:g}% {band or 'pointwise CI'}")
        draw = ax.hlines if horizontal else ax.vlines
        draw(positions, lower, upper, colors=line.get_color(), linewidth=1.6)
    if missing:
        x, y = (points, missing) if horizontal else (missing, points)
        unavailable = "Interval unavailable" if band else "CI unavailable"
        ax.plot(x, y, "x", markersize=7, markeredgewidth=1.8, label=f"{prefix}{unavailable}")
    _legend(ax)


def _fan_band(
    ax: Axes,
    periods: npt.ArrayLike,
    lower: npt.ArrayLike,
    upper: npt.ArrayLike,
    *,
    color: ColorType,
    label: str,
    alpha: float = 0.18,
) -> None:
    """Shade consecutive intervals and draw isolated ones as whiskers without bridging gaps."""
    import numpy as np

    x, lo, hi = (np.asarray(row, dtype=float) for row in (periods, lower, upper))
    valid = np.isfinite(lo) & np.isfinite(hi)
    adjacent = valid[1:] & valid[:-1]
    joined = np.r_[adjacent, False] | np.r_[False, adjacent]
    if joined.any():
        ax.fill_between(x, lo, hi, where=joined, color=color, alpha=alpha, label=label)
    single = valid & ~joined
    if single.any():
        ax.vlines(
            x[single],
            lo[single],
            hi[single],
            color=color,
            linewidth=4,
            alpha=min(1, 3 * alpha),
            label="_nolegend_" if joined.any() else label,
        )


def _waterfall(
    ax: Axes,
    labels: Sequence[str],
    values: Sequence[float],
    closing: tuple[str, float],
    *,
    opening: bool = False,
    losses: bool = False,
    annotate: bool = False,
) -> Axes:
    """Position each signed bar at the previous endpoint and the engine total at zero."""
    total_label, total = closing
    colors = _sign_colors(values, losses=losses)
    if opening:
        colors[0] = _INK
    # Cumulative offsets locate the floating bars only. Keep the supplied total independent.
    offsets = list(accumulate(values, initial=0.0))
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    bars = ax.bar(range(len(values) + 1), [*values, total], bottom=[*offsets[:-1], 0.0], color=[*colors, _INK])
    for bar in bars:
        bar.sticky_edges.y.clear()
    if annotate:
        ax.bar_label(
            bars,
            labels=[f"{v:z,.2f}" if opening and i == 0 else f"{v:+z,.2f}" for i, v in enumerate(values)]
            + [f"{total:z,.2f}"],
            padding=3,
            fontsize=8,
            color=_INK,
            fontfamily=_font(mono=True),
        )
        ax.margins(y=0.12)
    for i, offset in enumerate(offsets[1:]):
        ax.plot([i + 0.4, i + 0.6], [offset, offset], color=_MUTED, linewidth=0.8)
    ticks = [*labels, total_label]
    rotate = len(ticks) > 6 or any(len(label) > 8 for label in ticks)
    ax.set_xticks(
        range(len(ticks)),
        ticks,
        rotation=30 if rotate else 0,
        ha="right" if rotate else "center",
        rotation_mode="anchor",
    )
    return ax
