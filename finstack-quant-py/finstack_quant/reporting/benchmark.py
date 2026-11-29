"""Benchmark-relative tear sheet: alpha/beta, capture, rolling greeks, relative series.

Pure presentation over ``analytics.Performance`` (the engine computes; this
formats). Decimal metrics are scaled x100 only for percent display, matching the
``performance.py`` idiom. Mirrors ``performance_tearsheet``: pass a ``Performance``
built with a benchmark column and select the fund with ``ticker``.

Examples:
--------
>>> import pandas as pd
>>> from finstack_quant.analytics import Performance
>>> from finstack_quant.reporting.benchmark import benchmark_tearsheet
>>> dates = pd.bdate_range("2025-01-02", periods=80)
>>> fund = [0.001 if i % 2 else -0.0004 for i in range(80)]
>>> bench = [0.0008 if i % 3 else -0.0003 for i in range(80)]
>>> perf = Performance.from_returns(
...     pd.DataFrame({"Fund": fund, "Benchmark": bench}, index=dates),
...     initial_date="2024-12-31",
...     frequency="daily",
...     benchmark_ticker="Benchmark",
... )
>>> benchmark_tearsheet(perf, risk_free_rate=0.0, window=20, sections=[]).title
'Fund'
"""

from __future__ import annotations

import datetime as dt
from typing import TYPE_CHECKING, Any

from . import charts, format as fmt, tables
from .document import KPI, Section, TearSheet, _render_sections, _resolve_sections
from .statements_common import _normalize_record
from .theme import INSTITUTIONAL, Theme

if TYPE_CHECKING:
    from finstack_quant.analytics import GreeksResult

__all__ = [
    "ALL_SECTIONS",
    "benchmark_tearsheet",
]

ALL_SECTIONS = ["summary", "relative", "rolling", "multifactor"]


def _section_summary(
    perf: Any,
    t: int,
    rf: float,
    greeks: GreeksResult,
    information_ratio: str,
    capture_ratio: str,
) -> Section:
    b = perf.beta()[t]
    regression = tables.kv_table(
        [
            ("Alpha (ann.)", fmt._decimal_pct(greeks.alpha, signed=True), fmt.sign_class(greeks.alpha)),
            ("Beta", fmt.ratio(greeks.beta), ""),
            ("Beta 95% CI", f"[{fmt.ratio(b.ci_lower)}, {fmt.ratio(b.ci_upper)}]", ""),
            ("R-Squared", fmt.ratio(greeks.r_squared), ""),
            ("Adjusted R-Squared", fmt.ratio(greeks.adjusted_r_squared), ""),
        ],
    )
    active = tables.kv_table(
        [
            ("Tracking Error", fmt._decimal_pct(perf.tracking_error().to_list()[t]), ""),
            ("Information Ratio", information_ratio, ""),
            ("Treynor", fmt._decimal_pct(perf.treynor(rf).to_list()[t], signed=True), ""),
            ("M-Squared", fmt._decimal_pct(perf.m_squared(rf).to_list()[t], signed=True), ""),
        ],
    )
    capture = tables.kv_table(
        [
            ("Up Capture", fmt.ratio(perf.up_capture().to_list()[t]), ""),
            ("Down Capture", fmt.ratio(perf.down_capture().to_list()[t]), ""),
            ("Capture Ratio", capture_ratio, ""),
            ("Batting Average", fmt._decimal_pct(perf.batting_average().to_list()[t]), ""),
        ],
    )
    return Section("Benchmark-Relative Statistics", f'<div class="statgrid">{regression}{active}{capture}</div>')


def _section_relative(perf: Any, t: int, theme: Theme) -> Section:
    dates = perf.get_paired_dates(t)
    op = perf.cumulative_returns_outperformance()[t]
    dd = perf.drawdown_difference()[t]
    op_svg = charts.line_chart(
        dates,
        [v * 100.0 for v in op],
        theme=theme,
        area=True,
        y_pct=True,
        zero=True,
        color=theme.ink,
        fill=charts.rgba(theme.ink, 0.12),
        height=190,
    )
    dd_svg = charts.line_chart(
        dates,
        [v * 100.0 for v in dd],
        theme=theme,
        area=True,
        y_pct=True,
        zero=True,
        color=theme.secondary,
        fill=charts.rgba(theme.secondary, 0.13),
        height=190,
    )
    return Section(
        "Relative to Benchmark",
        f'<div class="grid2"><div><p class="sub">Cumulative excess return</p>{op_svg}</div>'
        f'<div><p class="sub">Relative drawdown</p>{dd_svg}</div></div>',
    )


def _section_rolling(perf: Any, t: int, window: int, risk_free_rate: float, theme: Theme) -> Section | None:
    rg = perf.rolling_greeks(t, window=window, risk_free_rate=risk_free_rate)
    if len(rg.dates) == 0:
        return None
    dates = list(rg.dates)
    a_svg = charts.line_chart(
        dates, [float(v) * 100.0 for v in rg.alphas], theme=theme, y_pct=True, color=theme.ink, height=170
    )
    b_svg = charts.line_chart(dates, [float(v) for v in rg.betas], theme=theme, color=theme.secondary, height=170)
    return Section(
        f"Rolling {window}-Period Alpha & Beta",
        f'<div class="grid2"><div><p class="sub">Rolling alpha (ann.)</p>{a_svg}</div>'
        f'<div><p class="sub">Rolling beta</p>{b_svg}</div></div>',
    )


def _section_multifactor(mf: Any, factor_names: list[str] | None) -> Section | None:
    if mf is None:
        return None
    data = _normalize_record(
        mf,
        module="finstack_quant.analytics",
        cls_name="MultiFactorResult",
        noun="multi_factor",
        fields=("alpha", "betas", "r_squared", "adjusted_r_squared", "residual_vol"),
    )
    alpha = data.get("alpha")
    betas = data.get("betas")
    if betas is None:
        betas = []
    rows = [
        (
            "Alpha (ann.)",
            fmt._decimal_pct(alpha, signed=True),
            fmt.sign_class(alpha) if isinstance(alpha, (int, float)) else "",
        )
    ]
    names = factor_names or [f"Factor {i + 1}" for i in range(len(betas))]
    for i, beta in enumerate(betas):
        label = names[i] if i < len(names) else f"Factor {i + 1}"
        rows.append((f"{label} Beta", fmt.ratio(float(beta)), ""))
    rows.append(("R-Squared", fmt.ratio(data.get("r_squared")), ""))
    rows.append(("Adjusted R-Squared", fmt.ratio(data.get("adjusted_r_squared")), ""))
    rv = data.get("residual_vol")
    rows.append(("Residual Vol", fmt._decimal_pct(rv), ""))
    return Section("Multi-Factor Attribution", tables.kv_table(rows))


def benchmark_tearsheet(
    perf: Any,
    *,
    ticker: int | None = None,
    risk_free_rate: float,
    window: int,
    multi_factor: Any = None,
    factor_names: list[str] | None = None,
    title: str | None = None,
    subtitle: str | None = None,
    sections: list[str] | None = None,
    theme: Theme = INSTITUTIONAL,
    generated: dt.date | None = None,
) -> TearSheet:
    """Build a benchmark-relative :class:`TearSheet` from an ``analytics.Performance``.

    Parameters
    ----------
    perf : analytics.Performance
        A performance engine built with a benchmark column (``benchmark_ticker=``).
    ticker : int, optional
        Zero-based column index of the fund (default: the first non-benchmark column).
    risk_free_rate : float
        Explicit annual-effective decimal cash, finite and greater than -1,
        used for ``greeks``/``treynor``/``m_squared`` and rolling alpha.
    window : int
        Explicit positive observation count for ``rolling_greeks``.
    multi_factor : MultiFactorResult | dict, optional
        A pre-computed ``multi_factor_greeks`` result; enables the multi-factor section.
    factor_names : list[str], optional
        Labels for the multi-factor betas (default ``Factor 1..n``).
    title : str, optional
        Optional main report heading; defaults derive from the ticker names.
    subtitle : str, optional
        Optional secondary heading shown below ``title``.
    sections : list[str], optional
        Subset of :data:`ALL_SECTIONS` in the desired order (default: all).
    theme : Theme
        Visual theme.
    generated : datetime.date, optional
        "Generated" stamp; pass a fixed date for reproducible output.

    Raises:
    ------
    ValueError
        If sections are unknown, benchmark selection is absent, or analytics inputs are invalid.

    Returns:
    -------
    TearSheet
        Benchmark-relative report for the selected fund series and sections.

    Examples:
    --------
    >>> import pandas as pd
    >>> from finstack_quant.analytics import Performance
    >>> from finstack_quant.reporting.benchmark import benchmark_tearsheet
    >>> dates = pd.bdate_range("2025-01-02", periods=80)
    >>> fund = [0.001 if i % 2 else -0.0004 for i in range(80)]
    >>> bench = [0.0008 if i % 3 else -0.0003 for i in range(80)]
    >>> perf = Performance.from_returns(
    ...     pd.DataFrame({"Fund": fund, "Benchmark": bench}, index=dates),
    ...     initial_date="2024-12-31",
    ...     frequency="daily",
    ...     benchmark_ticker="Benchmark",
    ... )
    >>> benchmark_tearsheet(perf, risk_free_rate=0.0, window=20, sections=[]).title
    'Fund'
    """
    wanted = _resolve_sections(sections, ALL_SECTIONS)

    names = list(perf.get_ticker_names())
    bench_idx = perf.get_benchmark_idx()
    if bench_idx is None:
        raise ValueError("benchmark report requires an explicitly selected benchmark")
    t = ticker if ticker is not None else next((i for i in range(len(names)) if i != bench_idx), 0)

    greeks = perf.greeks(risk_free_rate)[t]
    information_ratio = fmt.ratio(perf.information_ratio().to_list()[t])
    capture_ratio = fmt.ratio(perf.capture_ratio().to_list()[t])

    secs = _render_sections(
        wanted,
        {
            "summary": lambda: _section_summary(perf, t, risk_free_rate, greeks, information_ratio, capture_ratio),
            "relative": lambda: _section_relative(perf, t, theme),
            "rolling": lambda: _section_rolling(perf, t, window, risk_free_rate, theme),
            "multifactor": lambda: _section_multifactor(multi_factor, factor_names),
        },
    )
    kpis = [
        KPI("Alpha (ann.)", fmt._decimal_pct(greeks.alpha, signed=True), fmt.sign_class(greeks.alpha)),
        KPI("Beta", fmt.ratio(greeks.beta), ""),
        KPI("Information Ratio", information_ratio, ""),
        KPI("Capture Ratio", capture_ratio, ""),
    ]

    fund_name = names[t] if t < len(names) else "Fund"
    bench_name = names[bench_idx] if 0 <= bench_idx < len(names) else "Benchmark"
    return TearSheet(
        theme=theme,
        eyebrow="Benchmark-Relative Review",
        title=title or str(fund_name),
        subtitle=subtitle if subtitle is not None else f"vs {bench_name}",
        kpis=kpis,
        sections=secs,
        generated=generated,
        footer_left=str(title or fund_name),
    )
