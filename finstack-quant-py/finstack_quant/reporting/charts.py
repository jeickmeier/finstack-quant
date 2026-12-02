"""Hand-built inline-SVG chart primitives (no matplotlib).

Every chart returns a self-contained ``<svg>`` string sized via ``viewBox`` with
``width:100%; height:auto`` so it scales uniformly inside the report container.
Values are plotted in their display units; ``y_pct=True`` only appends ``%`` to
axis tick labels. ``None``/``NaN`` values are skipped.

Examples:
--------
>>> from finstack_quant.reporting.charts import rgba
>>> rgba("#10243f", 0.5)
'rgba(16,36,63,0.5)'
"""

from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass
import html
import math
from typing import Any

from . import format as fmt
from .theme import Theme

__all__ = [
    "bar_chart",
    "cashflow_ladder",
    "color_scale",
    "fan_chart",
    "line_chart",
    "nice_ticks",
    "rgba",
    "tornado_chart",
    "waterfall_chart",
]

_W = 620
_MINUS = chr(0x2212)  # U+2212 MINUS SIGN (used in value labels)


def _xml_attr(s: str) -> str:
    """Escape a string for double-quoted XML attributes and ``<title>`` text."""
    return html.escape(s, quote=False).replace('"', "&quot;")


def _coord(value: int | float) -> str:
    return f"{value:.1f}" if isinstance(value, float) else str(value)


@dataclass(frozen=True)
class _PlotFrame:
    """Shared SVG plot-area geometry and coordinate helpers."""

    ml: int
    mr: int
    mt: int
    mb: int
    height: int

    @property
    def pw(self) -> int:
        return _W - self.ml - self.mr

    @property
    def ph(self) -> int:
        return self.height - self.mt - self.mb

    @property
    def right(self) -> int:
        return _W - self.mr

    @property
    def bottom(self) -> int:
        return self.height - self.mb

    @property
    def bounds(self) -> tuple[int, int]:
        return (self.mt, self.mt + self.ph)

    def x_index(self, i: int, n: int) -> float:
        return self.ml + (i / (n - 1) if n > 1 else 0) * self.pw

    def y_scale(self, lo: float, hi: float) -> Callable[[float], float]:
        mt, ph, span = self.mt, self.ph, hi - lo
        return lambda v: mt + (1 - (v - lo) / span) * ph


def _svg_text(
    x: int | float,
    y: int | float,
    text: str,
    *,
    anchor: str,
    size: float,
    fill: str,
    font: str,
) -> str:
    return (
        f'<text x="{_coord(x)}" y="{_coord(y)}" text-anchor="{anchor}" font-size="{size:g}" '
        f'fill="{fill}" font-family="{_xml_attr(font)}">{text}</text>'
    )


def _hover_rect(
    *,
    x: int | float,
    y: int | float,
    width: int | float,
    height: int | float,
    cx: float,
    cy: float,
    label: str,
    val: str,
    title: str | None = None,
    fill: str | None = None,
    fill_opacity: str | None = None,
) -> str:
    escaped_label = _xml_attr(label)
    escaped_title = _xml_attr(title) if title is not None else f"{escaped_label} · {val}"
    style = f' fill="{fill}" fill-opacity="{fill_opacity}"' if fill is not None else ""
    return (
        f'<rect class="fq-hb" x="{_coord(x)}" y="{_coord(y)}" width="{_coord(width)}" height="{_coord(height)}"'
        f'{style} data-cx="{cx:.1f}" data-cy="{cy:.1f}" data-label="{escaped_label}" data-val="{val}">'
        f"<title>{escaped_title}</title></rect>"
    )


def rgba(hex_color: str, alpha: float) -> str:
    """Convert an RGB hex color to a CSS ``rgba(...)`` string.

    Parameters
    ----------
    hex_color : str
        Six-digit RGB color, with or without a leading ``#``.
    alpha : float
        Opacity from ``0.0`` (transparent) through ``1.0`` (opaque).

    Returns:
    -------
    str
        CSS ``rgba(red,green,blue,alpha)`` color string.

    Raises:
    ------
    ValueError
        If a parsed red, green, or blue component is empty or contains
        non-hexadecimal characters.

    Examples:
    --------
    >>> from finstack_quant.reporting.charts import rgba
    >>> rgba("#10243f", 0.5)
    'rgba(16,36,63,0.5)'
    """
    h = hex_color.lstrip("#")
    r, g, b = int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)
    return f"rgba({r},{g},{b},{alpha})"


def nice_ticks(vmin: float, vmax: float, target: int = 4) -> list[float]:
    """Return evenly spaced, human-friendly tick values spanning a range.

    Parameters
    ----------
    vmin : float
        Minimum displayed axis value before tick rounding.
    vmax : float
        Maximum displayed axis value before tick rounding.
    target : int
        Approximate desired number of intervals; defaults to four.

    Returns:
    -------
    list[float]
        Rounded tick values covering the complete input range.

    Notes:
    -----
    This helper does not raise; a degenerate range (empty, inverted, or narrower
    than ``1e-9`` of its magnitude) is expanded before rounding.

    Examples:
    --------
    >>> from finstack_quant.reporting.charts import nice_ticks
    >>> nice_ticks(-1, 3)
    [-1, 0.0, 1, 2, 3]
    """
    # A range below float resolution of its values (a constant series that
    # rounding made non-constant) is degenerate too: its step would vanish.
    if vmax - vmin <= 1e-9 * max(1.0, abs(vmin), abs(vmax)):
        vmax = vmin + max(1.0, 1e-9 * abs(vmin))
    raw = (vmax - vmin) / target
    mag = 10 ** math.floor(math.log10(raw)) if raw > 0 else 1.0
    n = raw / mag
    step = (1 if n < 1.5 else 2 if n < 3 else 5 if n < 7 else 10) * mag
    start = math.floor(vmin / step) * step
    end = math.ceil(vmax / step) * step
    out: list[float] = []
    eps = step * 1e-9
    v = start
    while v <= end + eps:
        out.append(0.0 if abs(v) < eps else v)
        v += step
    return out


def _axis_domain(lo: float, hi: float) -> tuple[float, float, list[float]]:
    ticks = nice_ticks(lo, hi)
    return ticks[0], ticks[-1], ticks


def _y_gridlines(
    frame: _PlotFrame,
    ticks: list[float],
    y: Callable[[float], float],
    theme: Theme,
    label: Callable[[float], str],
    *,
    font_size: float = 10,
) -> list[str]:
    parts: list[str] = []
    for tick in ticks:
        yy = y(tick)
        stroke = theme.grid if abs(tick) < 1e-9 else theme.faint
        parts.append(f'<line x1="{frame.ml}" y1="{yy:.1f}" x2="{frame.right}" y2="{yy:.1f}" stroke="{stroke}"/>')
        parts.append(
            _svg_text(
                frame.ml - 6,
                yy + 3.0,
                label(tick),
                anchor="end",
                size=font_size,
                fill=theme.muted,
                font=theme.font_num,
            )
        )
    return parts


def _svg_wrap(height: int, parts: Sequence[str] = (), *, plot_bounds: tuple[int, int] | None = None) -> str:
    body = "".join(parts)
    if plot_bounds is not None:
        top, bottom = plot_bounds
        body += (
            f'<line class="fq-cross" x1="0" x2="0" y1="{top}" y2="{bottom}" '
            f'style="visibility:hidden" pointer-events="none"/>'
            '<circle class="fq-mk" r="3.5" cx="0" cy="0" style="visibility:hidden" pointer-events="none"/>'
        )
    return f'<svg viewBox="0 0 {_W} {height}" xmlns="http://www.w3.org/2000/svg">{body}</svg>'


def _year(d: Any) -> int | None:
    if hasattr(d, "year"):
        return int(d.year)
    text = str(d)
    if len(text) >= 4 and text[:4].isdigit():
        return int(text[:4])
    return None


def _hover_span(frame: _PlotFrame, cx: float, band_w: float, count: int) -> tuple[float, float]:
    if count <= 1:
        return float(frame.ml), float(frame.pw)
    x0 = max(float(frame.ml), cx - band_w / 2)
    x1 = min(float(frame.right), cx + band_w / 2)
    return x0, max(x1 - x0, 0.1)


def color_scale(v: Any, theme: Theme, cap: float = 8.0) -> tuple[str, str]:
    """Return background and foreground colors for a heatmap cell.

    Parameters
    ----------
    v : Any
        Value in percentage points; missing values receive a transparent cell.
    theme : Theme
        Report palette providing positive, negative, grid, and text colors.
    cap : float
        Absolute percentage-point value that maps to maximum shading intensity.

    Returns:
    -------
    tuple[str, str]
        CSS background and foreground colors for the heatmap cell.

    Notes:
    -----
    This helper does not raise; missing values receive a transparent cell.

    Examples:
    --------
    >>> from finstack_quant.reporting.charts import color_scale
    >>> from finstack_quant.reporting.theme import INSTITUTIONAL
    >>> color_scale(None, INSTITUTIONAL)
    ('transparent', '#cfc8b8')
    """
    if not fmt._is_number(v):
        return ("transparent", theme.grid)
    mag = min(abs(float(v)) / cap, 1.0)
    alpha = mag * 0.85 + 0.05
    base = theme.pos if v >= 0 else theme.neg
    bg = rgba(base, round(alpha, 3))
    fg = "#ffffff" if mag > 0.55 else "#23303f"
    return (bg, fg)


def _tick_label(t: float, y_pct: bool) -> str:
    return f"{t:.0f}%" if y_pct else f"{t:.1f}"


def _tip_val(v: float, y_pct: bool) -> str:
    """Tooltip value string (2 dp, % suffix when y_pct)."""
    return f"{v:.2f}%" if y_pct else f"{v:.2f}"


def _x_label_numeric(v: float) -> str:
    return f"{v:.0f}" if abs(v - round(v)) < 1e-9 else f"{v:.1f}"


def _x_tick(xx: float, bottom: int, label: str, theme: Theme) -> list[str]:
    return [
        f'<line x1="{xx:.1f}" y1="{bottom}" x2="{xx:.1f}" y2="{bottom + 4}" stroke="{theme.muted}"/>',
        _svg_text(xx, bottom + 15, label, anchor="middle", size=10, fill=theme.muted, font=theme.font_num),
    ]


def _x_ticks_numeric(dates: list[Any], n: int, bottom: int, theme: Theme, x: Callable[[int], float]) -> list[str]:
    """Return SVG tick + label elements for a numeric x-axis (5 evenly-spaced ticks)."""
    parts: list[str] = []
    n_ticks = 5
    seen: set[int] = set()
    for k in range(n_ticks):
        i = round(k * (n - 1) / (n_ticks - 1)) if n > 1 else 0
        if i in seen:
            continue
        seen.add(i)
        parts.extend(_x_tick(x(i), bottom, _x_label_numeric(float(dates[i])), theme))
    return parts


def _x_ticks_date(dates: list[Any], bottom: int, theme: Theme, x: Callable[[int], float]) -> list[str]:
    """Return SVG tick + label elements for a date or period-label x-axis."""
    n = len(dates)
    if n == 0:
        return []
    years = [_year(d) for d in dates]
    if all(yr is not None for yr in years) and len(set(years)) > 1:
        parts: list[str] = []
        prev_year = None
        for i, yr in enumerate(years):
            if yr != prev_year:
                parts.extend(_x_tick(x(i), bottom, str(yr), theme))
                prev_year = yr
        return parts
    parts = []
    n_ticks = min(5, n)
    seen: set[int] = set()
    for k in range(n_ticks):
        i = round(k * (n - 1) / (n_ticks - 1)) if n_ticks > 1 else 0
        if i in seen:
            continue
        seen.add(i)
        parts.extend(_x_tick(x(i), bottom, _xml_attr(fmt.fmt_date(dates[i])), theme))
    return parts


def line_chart(
    dates: list[Any],
    values: list[Any],
    *,
    theme: Theme,
    area: bool = False,
    y_pct: bool = False,
    zero: bool = False,
    ymin: float | None = None,
    ymax: float | None = None,
    color: str | None = None,
    fill: str | None = None,
    height: int = 190,
    x_numeric: bool = False,
) -> str:
    """Render a line or area SVG chart with date or numeric x-axis.

    Parameters
    ----------
    dates : list[Any]
        X-axis values aligned one-for-one with ``values``; dates may be date-like
        objects or strings, while numeric axes use numeric values.
    values : list[Any]
        Y-axis values aligned with ``dates``; ``None`` and ``NaN`` are skipped.
    theme : Theme
        Report palette and typography used for SVG elements.
    area : bool
        Whether to fill the area beneath the line; defaults to ``False``.
    y_pct : bool
        Whether y-axis labels append ``%`` to values already in percentage points.
    zero : bool
        Whether to include zero in the automatically chosen y-axis range.
    ymin : float or None
        Optional explicit lower y-axis bound before tick rounding.
    ymax : float or None
        Optional explicit upper y-axis bound before tick rounding.
    color : str or None
        Optional CSS stroke color; ``None`` uses the theme ink color.
    fill : str or None
        Optional CSS area-fill color; ``None`` derives a translucent stroke color.
    height : int
        SVG viewbox height in pixels; defaults to ``190``.
    x_numeric : bool
        Whether to render ``dates`` as numeric rather than calendar x-axis labels.

    Returns:
    -------
    str
        Self-contained SVG markup for the plotted series.

    Notes:
    -----
    This helper does not raise; missing or non-finite values are skipped so the SVG still renders.

    Examples:
    --------
    >>> from finstack_quant.reporting.charts import line_chart
    >>> from finstack_quant.reporting.theme import INSTITUTIONAL
    >>> line_chart(["2025-01-01", "2025-02-01"], [1.0, 2.0], theme=INSTITUTIONAL).startswith("<svg")
    True
    """
    color = color or theme.ink
    frame = _PlotFrame(48, 14, 12, 24, height)
    n = len(values)
    valid = [(i, float(v)) for i, v in enumerate(values) if fmt._is_number(v)]
    if not valid:
        return _svg_wrap(height)

    lo = ymin if ymin is not None else min(v for _, v in valid)
    hi = ymax if ymax is not None else max(v for _, v in valid)
    if zero:
        lo, hi = min(lo, 0.0), max(hi, 0.0)
    lo, hi, ticks = _axis_domain(lo, hi)

    def x(i: int) -> float:
        return frame.x_index(i, n)

    y = frame.y_scale(lo, hi)
    parts = _y_gridlines(frame, ticks, y, theme, lambda tick: _tick_label(tick, y_pct))
    # x ticks
    if x_numeric:
        parts.extend(_x_ticks_numeric(dates, n, frame.bottom, theme, x))
    else:
        parts.extend(_x_ticks_date(dates, frame.bottom, theme, x))
    pts = " ".join(f"{x(i):.1f},{y(v):.1f}" for i, v in valid)
    if area:
        base = y(0.0 if zero else lo)
        parts.append(
            f'<polygon points="{x(valid[0][0]):.1f},{base:.1f} {pts} {x(valid[-1][0]):.1f},{base:.1f}" '
            f'fill="{fill or rgba(color, 0.12)}"/>'
        )
    parts.append(f'<polyline points="{pts}" fill="none" stroke="{color}" stroke-width="1.6" stroke-linejoin="round"/>')
    # interactive overlay: transparent hover bands (native <title> + JS hook)
    max_bands = 500
    valid_for_bands = valid
    if len(valid) > max_bands:
        stride = max(1, math.ceil(len(valid) / max_bands))
        valid_for_bands = valid[::stride]
    band_w = frame.pw / (len(valid_for_bands) - 1) if len(valid_for_bands) > 1 else float(frame.pw)
    for i, v in valid_for_bands:
        cx, cy = x(i), y(v)
        bx, bw = _hover_span(frame, cx, band_w, len(valid_for_bands))
        label = _x_label_numeric(float(dates[i])) if x_numeric else fmt.fmt_date(dates[i])
        parts.append(
            _hover_rect(
                x=bx,
                y=frame.mt,
                width=bw,
                height=frame.ph,
                cx=cx,
                cy=cy,
                label=label,
                val=_tip_val(v, y_pct),
            )
        )
    return _svg_wrap(height, parts, plot_bounds=frame.bounds)


def cashflow_ladder(
    periods: list[str],
    coupon: list[float],
    principal: list[float],
    *,
    theme: Theme,
    pv: list[float] | None = None,
    height: int = 210,
) -> str:
    """Stacked coupon+principal bars per period, with an optional dashed PV-overlay line.

    Values are in display units (e.g. $ millions). Each period gets a transparent
    full-height hover band with a native ``<title>`` summarising the flow.

    Parameters
    ----------
    periods : list[str]
        Payment-period labels aligned with every cashflow series.
    coupon : list[float]
        Coupon cashflows in displayed currency units, aligned with ``periods``.
    principal : list[float]
        Principal cashflows in displayed currency units, aligned with ``periods``.
    theme : Theme
        Report palette and typography used for SVG elements.
    pv : list[float] or None
        Optional present-value overlay in the same units and order as cashflows.
    height : int
        SVG viewbox height in pixels; defaults to ``210``.

    Returns:
    -------
    str
        Self-contained SVG markup for the stacked cashflow ladder.

    Notes:
    -----
    This helper does not raise; missing or non-finite values are skipped so the SVG still renders.

    Examples:
    --------
    >>> from finstack_quant.reporting.charts import cashflow_ladder
    >>> from finstack_quant.reporting.theme import INSTITUTIONAL
    >>> cashflow_ladder(["Q1"], [1.0], [10.0], theme=INSTITUTIONAL).startswith("<svg")
    True
    """
    if not periods:
        return _svg_wrap(height)
    frame = _PlotFrame(52, 14, 12, 24, height)
    coupons = [0.0 if not fmt._is_number(v) else float(v) for v in coupon]
    principals = [0.0 if not fmt._is_number(v) else float(v) for v in principal]
    pvs = None if pv is None else [None if not fmt._is_number(v) else float(v) for v in pv]
    totals = [coupons[i] + principals[i] for i in range(len(periods))]
    bounds_vals = [*coupons, *principals, *totals, *([v for v in pvs if v is not None] if pvs is not None else [])]
    lo = min(0.0, *bounds_vals)
    hi = max(0.0, *bounds_vals)
    ticks = nice_ticks(lo, hi, 4)
    lo = ticks[0]
    hi = ticks[-1] if ticks[-1] > lo else lo + 1.0
    y = frame.y_scale(lo, hi)

    gap = frame.pw / len(periods)
    bw = gap * 0.55
    parts = _y_gridlines(frame, ticks, y, theme, "{:,.0f}".format, font_size=9.5)
    for i, lab in enumerate(periods):
        cx = frame.ml + i * gap + gap / 2
        yc0, yc1 = y(0.0), y(coupons[i])
        parts.append(
            f'<rect x="{cx - bw / 2:.1f}" y="{min(yc0, yc1):.1f}" width="{bw:.1f}" height="{abs(yc0 - yc1):.1f}" '
            f'fill="{theme.ink}" fill-opacity="0.85"/>'
        )
        if principals[i] != 0.0:
            if coupons[i] == 0.0 or (coupons[i] > 0) == (principals[i] > 0):
                yp0, yp1 = yc1, y(coupons[i] + principals[i])
            else:
                yp0, yp1 = yc0, y(principals[i])
            parts.append(
                f'<rect x="{cx - bw / 2:.1f}" y="{min(yp0, yp1):.1f}" width="{bw:.1f}" height="{abs(yp0 - yp1):.1f}" '
                f'fill="{theme.accent}" fill-opacity="0.85"/>'
            )
        parts.append(
            _svg_text(
                cx, frame.bottom + 15, _xml_attr(lab), anchor="middle", size=9.5, fill=theme.muted, font=theme.font_num
            )
        )
        pvtxt = f" · pv {pvs[i]:,.2f}" if pvs is not None and pvs[i] is not None else ""
        title = f"{lab} · coupon {coupons[i]:,.2f} · principal {principals[i]:,.2f}{pvtxt}"
        parts.append(
            _hover_rect(
                x=cx - gap / 2,
                y=frame.mt,
                width=gap,
                height=frame.ph,
                cx=cx,
                cy=y(totals[i]),
                label=lab,
                val=f"{totals[i]:,.2f}",
                title=title,
            )
        )
    if pvs is not None:
        pts = " ".join(f"{frame.ml + i * gap + gap / 2:.1f},{y(v):.1f}" for i, v in enumerate(pvs) if v is not None)
        if pts:
            parts.append(
                f'<polyline points="{pts}" fill="none" stroke="{theme.pos}" stroke-width="1.6" stroke-dasharray="4 3"/>'
            )
    return _svg_wrap(height, parts, plot_bounds=frame.bounds)


def waterfall_chart(
    labels: list[str],
    deltas: list[Any],
    *,
    theme: Theme,
    total_label: str = "Total",
    total: Any = None,
    height: int = 210,
) -> str:
    """Render a contribution waterfall (bridge).

    Each ``deltas[i]`` is a signed contribution; bar ``i`` floats from the running
    cumulative ``cum_i`` to ``cum_i + deltas[i]``, and a final anchored bar spans
    ``[0, total]`` labelled ``total_label``, where ``total`` is the caller's
    reported figure when given and ``Σ deltas`` otherwise. Positive steps use ``theme.pos``,
    negative ``theme.neg``, and the total bar ``theme.ink``. Reuses the axis,
    gridline, value-label, and hover-band (``fq-hb``/``fq-cross``/``fq-mk``)
    conventions of :func:`bar_chart`. Deterministic.

    Parameters
    ----------
    labels : list[str]
        Contribution labels aligned one-for-one with ``deltas``.
    deltas : list[Any]
        Signed contribution values in display units; missing values become zero.
    theme : Theme
        Report palette and typography used for SVG elements.
    total_label : str
        Label shown on the final cumulative-total bar.
    total : Any
        Reported total to anchor the final bar on (for example a figure taken
        from a Rust result); ``None`` uses the sum of ``deltas``.
    height : int
        SVG viewbox height in pixels; defaults to ``210``.

    Returns:
    -------
    str
        Self-contained SVG markup for the contribution bridge and total.

    Notes:
    -----
    This helper does not raise; missing or non-finite values are skipped so the SVG still renders.

    Examples:
    --------
    >>> from finstack_quant.reporting.charts import waterfall_chart
    >>> from finstack_quant.reporting.theme import INSTITUTIONAL
    >>> waterfall_chart(["Carry"], [2.0], theme=INSTITUTIONAL).startswith("<svg")
    True
    """
    frame = _PlotFrame(56, 14, 12, 40, height)
    ds = [0.0 if not fmt._is_number(v) else float(v) for v in deltas]
    n = len(ds)

    cum = [0.0]
    for d in ds:
        cum.append(cum[-1] + d)
    total = cum[-1] if total is None or not fmt._is_number(total) else float(total)

    levels = [*cum, 0.0, total]
    lo, hi = min(0.0, *levels), max(0.0, *levels)
    lo, hi, ticks = _axis_domain(lo, hi)
    y = frame.y_scale(lo, hi)
    parts = _y_gridlines(frame, ticks, y, theme, "{:,.0f}".format)

    nbars = n + 1
    gap = frame.pw / max(nbars, 1)
    bw = gap * 0.62

    def _bar(i: int, level_top: float, level_bot: float, value: float, lab: str, col: str, anchored: bool) -> None:
        cx = frame.ml + i * gap + gap / 2
        y_top, y_bot = y(level_top), y(level_bot)
        sign = "+" if value >= 0 else _MINUS
        valstr = f"{sign}{abs(value):,.0f}"
        parts.append(
            _hover_rect(
                x=cx - bw / 2,
                y=min(y_top, y_bot),
                width=bw,
                height=max(abs(y_bot - y_top), 1.0),
                cx=cx,
                cy=min(y_top, y_bot),
                label=lab,
                val=valstr,
                fill=col,
                fill_opacity="0.9" if anchored else "0.82",
            )
        )
        parts.append(
            _svg_text(
                cx, frame.bottom + 14, _xml_attr(lab), anchor="middle", size=9.5, fill=theme.muted, font=theme.font_sans
            )
        )
        vy = min(y_top, y_bot) - 4 if value >= 0 else max(y_top, y_bot) + 12
        parts.append(_svg_text(cx, vy, valstr, anchor="middle", size=9.5, fill="#23303f", font=theme.font_num))

    for i, d in enumerate(ds):
        col = theme.pos if d >= 0 else theme.neg
        _bar(i, cum[i + 1], cum[i], d, labels[i], col, anchored=False)
        cx = frame.ml + i * gap + gap / 2
        x_from = cx + bw / 2
        x_to = frame.ml + (i + 1) * gap + gap / 2 - bw / 2
        yy = y(cum[i + 1])
        parts.append(
            f'<line x1="{x_from:.1f}" y1="{yy:.1f}" x2="{x_to:.1f}" y2="{yy:.1f}" '
            f'stroke="{theme.faint}" stroke-dasharray="2 2"/>'
        )

    _bar(n, total, 0.0, total, total_label, theme.ink, anchored=True)

    return _svg_wrap(height, parts, plot_bounds=frame.bounds)


def bar_chart(labels: list[str], values: list[Any], *, theme: Theme, y_pct: bool = False, height: int = 190) -> str:
    """Render a categorical bar-chart SVG with value labels.

    Parameters
    ----------
    labels : list[str]
        Category labels aligned one-for-one with ``values``.
    values : list[Any]
        Signed values in display units; missing values are rendered as zero.
    theme : Theme
        Report palette and typography used for SVG elements.
    y_pct : bool
        Whether y-axis and bar labels append ``%`` to percentage-point values.
    height : int
        SVG viewbox height in pixels; defaults to ``190``.

    Returns:
    -------
    str
        Self-contained SVG markup for the categorical bars.

    Notes:
    -----
    This helper does not raise; missing or non-finite values are skipped so the SVG still renders.

    Examples:
    --------
    >>> from finstack_quant.reporting.charts import bar_chart
    >>> from finstack_quant.reporting.theme import INSTITUTIONAL
    >>> bar_chart(["A"], [1.0], theme=INSTITUTIONAL).startswith("<svg")
    True
    """
    if not labels or not values:
        return _svg_wrap(height)
    frame = _PlotFrame(48, 14, 12, 24, height)
    nums = [0.0 if not fmt._is_number(v) else float(v) for v in values]
    lo, hi = min(0.0, *nums), max(0.0, *nums)
    lo, hi, ticks = _axis_domain(lo, hi)
    y = frame.y_scale(lo, hi)

    parts = _y_gridlines(frame, ticks, y, theme, "{:.0f}%".format if y_pct else "{:.0f}".format)
    gap = frame.pw / max(len(labels), 1)
    bw = gap * 0.62
    for i, lab in enumerate(labels):
        cx = frame.ml + i * gap + gap / 2
        v = nums[i]
        y0, y1 = y(0.0), y(v)
        col = theme.pos if v >= 0 else theme.neg
        parts.append(
            _hover_rect(
                x=cx - bw / 2,
                y=min(y0, y1),
                width=bw,
                height=abs(y1 - y0),
                cx=cx,
                cy=min(y0, y1),
                label=lab,
                val=_tip_val(v, y_pct),
                fill=col,
                fill_opacity="0.82",
            )
        )
        parts.append(
            _svg_text(
                cx, frame.bottom + 15, _xml_attr(lab), anchor="middle", size=10, fill=theme.muted, font=theme.font_num
            )
        )
        vy = y1 - 4 if v >= 0 else y1 + 12
        vlabel = f"{'+' if v >= 0 else ''}{v:.0f}%" if y_pct else f"{v:,.0f}"
        parts.append(_svg_text(cx, vy, vlabel, anchor="middle", size=9.5, fill="#23303f", font=theme.font_num))
    return _svg_wrap(height, parts, plot_bounds=frame.bounds)


def tornado_chart(
    entries: list[tuple[str, Any, Any]],
    *,
    theme: Theme,
    height: int | None = None,
) -> str:
    """Render a horizontal tornado (diverging bars) for sensitivity entries.

    ``entries`` is ``[(label, downside, upside)]``, drawn top-down in the given order.
    Each row draws a downside bar (left of the zero baseline, ``theme.neg``) and
    an upside bar (right, ``theme.pos``). Reuses the value-axis, gridline, and
    hover-band (``fq-hb``/``fq-cross``/``fq-mk``) conventions of the other
    charts. Deterministic.

    Parameters
    ----------
    entries : list[tuple[str, Any, Any]]
        ``(label, downside, upside)`` sensitivity rows in display order (the
        Rust ``generate_tornado_entries`` order); values use shared display units.
    theme : Theme
        Report palette and typography used for SVG elements.
    height : int or None
        Optional SVG viewbox height; ``None`` scales automatically by row count.

    Returns:
    -------
    str
        Self-contained SVG markup for the downside and upside sensitivity bars.

    Notes:
    -----
    This helper does not raise; missing or non-finite values are skipped so the SVG still renders.

    Examples:
    --------
    >>> from finstack_quant.reporting.charts import tornado_chart
    >>> from finstack_quant.reporting.theme import INSTITUTIONAL
    >>> tornado_chart([("Revenue", -1.0, 2.0)], theme=INSTITUTIONAL).startswith("<svg")
    True
    """
    n = len(entries)
    row_h = 26
    ml, mr, mt, mb = 132, 16, 14, 26  # wide left margin for category labels
    height = height if height is not None else mt + mb + max(n, 1) * row_h
    frame = _PlotFrame(ml, mr, mt, mb, height)

    downs = [0.0 if not fmt._is_number(d) else float(d) for _, d, _ in entries]
    ups = [0.0 if not fmt._is_number(u) else float(u) for _, _, u in entries]
    lo = min(0.0, *downs, *ups) if entries else 0.0
    hi = max(0.0, *downs, *ups) if entries else 1.0
    lo, hi, ticks = _axis_domain(lo, hi)

    def x(v: float) -> float:
        return frame.ml + (v - lo) / (hi - lo) * frame.pw

    x0 = x(0.0)
    parts: list[str] = []
    for t in ticks:
        xx = x(t)
        stroke = theme.grid if abs(t) < 1e-9 else theme.faint
        parts.append(f'<line x1="{xx:.1f}" y1="{frame.mt}" x2="{xx:.1f}" y2="{frame.bottom}" stroke="{stroke}"/>')
        parts.append(
            _svg_text(
                xx, frame.bottom + 16, f"{t:,.0f}", anchor="middle", size=10, fill=theme.muted, font=theme.font_num
            )
        )

    bh = row_h * 0.6
    for i, (label, _, _) in enumerate(entries):
        cy = frame.mt + i * row_h + row_h / 2
        text_label = str(label)
        parts.append(
            _svg_text(
                frame.ml - 8,
                cy + 3.0,
                _xml_attr(text_label),
                anchor="end",
                size=10.5,
                fill=theme.ink,
                font=theme.font_sans,
            )
        )
        for value, col in ((downs[i], theme.neg), (ups[i], theme.pos)):
            xv = x(value)
            xa, xb = min(x0, xv), max(x0, xv)
            sign = "+" if value >= 0 else _MINUS
            valstr = f"{sign}{abs(value):,.0f}"
            parts.append(
                _hover_rect(
                    x=xa,
                    y=cy - bh / 2,
                    width=max(xb - xa, 0.5),
                    height=bh,
                    cx=xv,
                    cy=cy,
                    label=text_label,
                    val=valstr,
                    fill=col,
                    fill_opacity="0.82",
                )
            )

    parts.append(f'<line x1="{x0:.1f}" y1="{frame.mt}" x2="{x0:.1f}" y2="{frame.bottom}" stroke="{theme.ink}"/>')
    return _svg_wrap(height, parts, plot_bounds=frame.bounds)


def fan_chart(
    periods: list[str],
    p_low: list[Any],
    p_mid: list[Any],
    p_high: list[Any],
    *,
    theme: Theme,
    y_pct: bool = False,
    height: int = 200,
) -> str:
    """Render a Monte-Carlo fan: a shaded band between ``p_low``/``p_high`` plus a median line.

    The median (``p_mid``) line is drawn over evenly spaced ``periods`` (category x-axis).
    The three series align by index; ``None``/``NaN`` entries are skipped for the
    band/line.

    The three percentile series must align with ``periods`` by index. An interior
    gap (a period missing from the band) is bridged by a straight segment rather
    than splitting the band into separate polygons.

    Reuses the gridline + hover-band conventions of :func:`line_chart`. Deterministic.

    Parameters
    ----------
    periods : list[str]
        Category labels aligned one-for-one with all percentile series.
    p_low : list[Any]
        Lower-percentile series in display units, aligned with ``periods``.
    p_mid : list[Any]
        Median-percentile series in display units, aligned with ``periods``.
    p_high : list[Any]
        Upper-percentile series in display units, aligned with ``periods``.
    theme : Theme
        Report palette and typography used for SVG elements.
    y_pct : bool
        Whether y-axis labels append ``%`` to percentage-point values.
    height : int
        SVG viewbox height in pixels; defaults to ``200``.

    Returns:
    -------
    str
        Self-contained SVG markup for the percentile band and median line.

    Notes:
    -----
    This helper does not raise; missing or non-finite values are skipped so the SVG still renders.

    Examples:
    --------
    >>> from finstack_quant.reporting.charts import fan_chart
    >>> from finstack_quant.reporting.theme import INSTITUTIONAL
    >>> fan_chart(["Q1", "Q2"], [1, 2], [2, 3], [3, 4], theme=INSTITUTIONAL).startswith("<svg")
    True
    """
    frame = _PlotFrame(48, 14, 12, 26, height)
    n = len(periods)
    vals = [float(v) for v in (*p_low, *p_mid, *p_high) if fmt._is_number(v)]
    if not vals or n == 0:
        return _svg_wrap(height)

    lo, hi = min(vals), max(vals)
    lo, hi, ticks = _axis_domain(lo, hi)

    def x(i: int) -> float:
        return frame.x_index(i, n)

    y = frame.y_scale(lo, hi)
    parts = _y_gridlines(frame, ticks, y, theme, lambda tick: _tick_label(tick, y_pct))
    for i, lab in enumerate(periods):
        parts.append(
            _svg_text(
                x(i),
                frame.bottom + 15,
                _xml_attr(str(lab)),
                anchor="middle",
                size=9.5,
                fill=theme.muted,
                font=theme.font_num,
            )
        )

    band_idx = [i for i in range(n) if fmt._is_number(p_low[i]) and fmt._is_number(p_high[i])]
    if band_idx:
        top = " ".join(f"{x(i):.1f},{y(float(p_high[i])):.1f}" for i in band_idx)
        bot = " ".join(f"{x(i):.1f},{y(float(p_low[i])):.1f}" for i in reversed(band_idx))
        parts.append(f'<polygon points="{top} {bot}" fill="{rgba(theme.accent, 0.15)}"/>')

    mid = [(i, float(p_mid[i])) for i in range(n) if fmt._is_number(p_mid[i])]
    if mid:
        pts = " ".join(f"{x(i):.1f},{y(v):.1f}" for i, v in mid)
        parts.append(
            f'<polyline points="{pts}" fill="none" stroke="{theme.ink}" stroke-width="1.6" stroke-linejoin="round"/>'
        )

    band_w = frame.pw / (n - 1) if n > 1 else float(frame.pw)
    for i, lab in enumerate(periods):
        cx = x(i)
        bx, bw = _hover_span(frame, cx, band_w, n)
        lo_v = _tip_val(float(p_low[i]), y_pct) if fmt._is_number(p_low[i]) else "·"
        mid_v = _tip_val(float(p_mid[i]), y_pct) if fmt._is_number(p_mid[i]) else "·"
        hi_v = _tip_val(float(p_high[i]), y_pct) if fmt._is_number(p_high[i]) else "·"
        cy = y(float(p_mid[i])) if fmt._is_number(p_mid[i]) else float(frame.mt)
        title = f"{lab} · p50 {mid_v} · [{lo_v}, {hi_v}]"
        parts.append(
            _hover_rect(
                x=bx,
                y=frame.mt,
                width=bw,
                height=frame.ph,
                cx=cx,
                cy=cy,
                label=str(lab),
                val=_xml_attr(mid_v),
                title=title,
            )
        )

    return _svg_wrap(height, parts, plot_bounds=frame.bounds)
