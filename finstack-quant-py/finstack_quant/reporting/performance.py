"""Performance tear sheet: render an analytics.Performance into HTML.

Reads only the engine's exported DataFrames — it never recomputes analytics.
The primary series is selected positionally by ``ticker``.

Examples:
--------
>>> import pandas as pd
>>> from finstack_quant.analytics import Performance
>>> from finstack_quant.reporting.performance import performance_tearsheet
>>> dates = pd.bdate_range("2025-01-02", periods=80)
>>> returns = [0.001 if i % 2 else -0.0004 for i in range(80)]
>>> perf = Performance.from_returns(
...     pd.DataFrame({"Fund": returns}, index=dates),
...     initial_date="2024-12-31",
...     frequency="daily",
...     benchmark_ticker="Fund",
... )
>>> performance_tearsheet(
...     perf, risk_free_rate=0.0, mar=0.0, omega_threshold=0.0, confidence=0.95, window=20, sections=[]
... ).title
'Fund'
"""

from __future__ import annotations

import datetime as dt
from typing import Any

from . import charts, format as fmt, tables
from .document import KPI, Section, TearSheet, _resolve_sections
from .theme import INSTITUTIONAL, Theme

__all__ = [
    "ALL_SECTIONS",
    "performance_tearsheet",
]

ALL_SECTIONS = ["summary", "cumulative", "stats", "drawdown", "rolling", "monthly", "annual", "drawdowns"]


def _section_cumulative(cum_dates: list[Any], cum_series: list[float], theme: Theme) -> Section:
    return Section(
        "Cumulative Return",
        charts.line_chart(
            cum_dates,
            cum_series,
            theme=theme,
            area=True,
            y_pct=True,
            zero=True,
            color=theme.ink,
            fill=charts.rgba(theme.ink, 0.12),
            height=210,
        ),
    )


def _section_stats(row: Any, total_return: float, confidence: float) -> Section:
    col_a = tables.kv_table(
        [
            ("Total Return", fmt.pct(total_return, signed=True), fmt.sign_class(total_return)),
            ("Annualised Return", fmt._decimal_pct(row["cagr"], signed=True), fmt.sign_class(row["cagr"])),
            (
                "Geometric Mean",
                fmt._decimal_pct(row["geometric_mean"], signed=True),
                fmt.sign_class(row["geometric_mean"]),
            ),
            ("Mean Return", fmt._decimal_pct(row["mean_return"], signed=True), fmt.sign_class(row["mean_return"])),
        ],
    )
    col_b = tables.kv_table(
        [
            ("Annualised Volatility", fmt._decimal_pct(row["volatility"]), ""),
            ("Sharpe Ratio", fmt.ratio(row["sharpe"]), ""),
            ("Sortino Ratio", fmt.ratio(row["sortino"]), ""),
            ("Calmar Ratio", fmt.ratio(row["calmar"]), ""),
            ("Max Drawdown", fmt._decimal_pct(row["max_drawdown"], signed=True), "neg"),
        ],
    )
    col_c = tables.kv_table(
        [
            ("Skewness", fmt.ratio(row["skewness"]), ""),
            ("Excess Kurtosis", fmt.ratio(row["kurtosis"]), ""),
            (f"Value-at-Risk ({confidence:.1%})", fmt._decimal_pct(row["value_at_risk"], signed=True), "neg"),
            ("Expected Shortfall", fmt._decimal_pct(row["expected_shortfall"], signed=True), "neg"),
            ("Ulcer Index", fmt.ratio(row["ulcer_index"]), ""),
        ],
    )
    return Section("Risk & Return Statistics", f'<div class="statgrid">{col_a}{col_b}{col_c}</div>')


def _section_drawdown(perf: Any, ticker: int, theme: Theme) -> Section:
    dd_series = [v * 100.0 for v in perf.get_drawdown_series()[ticker]]
    return Section(
        "Drawdown",
        charts.line_chart(
            perf.get_active_dates_for_ticker(perf.get_ticker_names()[ticker]),
            dd_series,
            theme=theme,
            area=True,
            y_pct=True,
            ymax=0.0,
            color=theme.neg,
            fill=charts.rgba(theme.neg, 0.13),
            height=150,
        ),
    )


def _section_rolling(perf: Any, ticker: int, window: int, risk_free_rate: float, theme: Theme) -> Section:
    rs = perf.rolling_sharpe(ticker, window=window, risk_free_rate=risk_free_rate).to_pandas()
    rv = perf.rolling_volatility(ticker, window=window).to_pandas()
    rs_svg = charts.line_chart(fmt._dates_of(rs), rs.iloc[:, 0].tolist(), theme=theme, color=theme.ink, height=170)
    rv_svg = charts.line_chart(
        fmt._dates_of(rv),
        [v * 100.0 for v in rv.iloc[:, 0].tolist()],
        theme=theme,
        y_pct=True,
        color=theme.secondary,
        height=170,
    )
    return Section(
        f"Rolling {window}-Observation Sharpe & Volatility",
        f'<div class="grid2"><div>{rs_svg}</div><div>{rv_svg}</div></div>',
    )


def _build_heatmap_data(perf: Any, ticker: int) -> tuple[dict[int, list[Any]], dict[int, float]]:
    m_col = perf.periodic_returns("monthly")[ticker]
    a_col = perf.periodic_returns("annual")[ticker]
    annual_by_year = {ix.year: v * 100.0 for ix, v in a_col}
    by_year: dict[int, list[Any]] = {}
    for ix, v in m_col:
        by_year.setdefault(ix.year, [None] * 12)[ix.month - 1] = v * 100.0
    return by_year, annual_by_year


def _section_drawdowns(perf: Any, ticker: int) -> Section:
    dd_rows = [
        {
            "Peak → Trough": f"{fmt.fmt_date(ep.start)} → {fmt.fmt_date(ep.valley)}",
            "Depth": ep.max_drawdown * 100.0,
            "Length": f"{int(ep.duration_days)} days",
            "Recovery": "ongoing" if ep.end is None else fmt.fmt_date(ep.end),
        }
        for ep in perf.drawdown_details(perf.get_ticker_names()[ticker], n=5)
    ]
    return Section(
        "Worst Drawdowns",
        tables.data_table(
            dd_rows,
            columns=["Peak → Trough", "Depth", "Length", "Recovery"],
            formats={"Depth": lambda v: fmt.pct(v, signed=True)},
            neg_columns={"Depth"},
        ),
    )


def performance_tearsheet(
    perf: Any,
    *,
    risk_free_rate: float,
    mar: float,
    omega_threshold: float,
    confidence: float,
    window: int,
    ticker: int = 0,
    title: str | None = None,
    subtitle: str | None = None,
    sections: list[str] | None = None,
    theme: Theme = INSTITUTIONAL,
    generated: dt.date | None = None,
) -> TearSheet:
    """Build a performance :class:`TearSheet` from an ``analytics.Performance``.

    Parameters
    ----------
    perf : analytics.Performance
        A constructed performance engine (the caller owns its config).
    risk_free_rate : float
        Annual-effective decimal cash rate, finite and greater than -1.
    mar : float
        Finite per-observation minimum acceptable decimal return.
    omega_threshold : float
        Independent finite per-observation decimal hurdle for Omega.
    confidence : float
        Explicit tail confidence strictly between 0.5 and 1.
    window : int
        Positive observation count for the rolling charts.
    ticker : int, default 0
        Zero-based column index of the primary series.
    title : str, optional
        Optional main report heading; defaults derive from the primary series.
    subtitle : str, optional
        Optional secondary heading shown below ``title``.
    sections : list[str], optional
        Subset of :data:`ALL_SECTIONS` in the desired order (default: all).
    theme : Theme
        Visual theme (default :data:`INSTITUTIONAL`).
    generated : datetime.date, optional
        "Generated" stamp; pass a fixed date for reproducible output.

    Returns:
    -------
    TearSheet
        Performance report for the selected series and report sections.

    Raises:
    ------
    ValueError
        If sections are unknown or any required analytics input is invalid.
    IndexError
        If ``ticker`` is outside the available performance-series columns.

    Examples:
    --------
    >>> import pandas as pd
    >>> from finstack_quant.analytics import Performance
    >>> from finstack_quant.reporting.performance import performance_tearsheet
    >>> dates = pd.bdate_range("2025-01-02", periods=80)
    >>> returns = [0.001 if i % 2 else -0.0004 for i in range(80)]
    >>> perf = Performance.from_returns(
    ...     pd.DataFrame({"Fund": returns}, index=dates),
    ...     initial_date="2024-12-31",
    ...     frequency="daily",
    ...     benchmark_ticker="Fund",
    ... )
    >>> performance_tearsheet(
    ...     perf, risk_free_rate=0.0, mar=0.0, omega_threshold=0.0, confidence=0.95, window=20, sections=[]
    ... ).title
    'Fund'
    """
    wanted = _resolve_sections(sections, ALL_SECTIONS)

    summary = perf.to_pandas(risk_free_rate, mar, omega_threshold, confidence)
    col = perf.get_ticker_names()[ticker]
    row = summary.iloc[ticker]

    cum_series = [v * 100.0 for v in perf.cumulative_returns()[ticker]]
    cum_dates = perf.get_active_dates_for_ticker(col)
    total_return = cum_series[-1] if cum_series else float("nan")

    by_year, annual_by_year = (
        _build_heatmap_data(perf, ticker) if {"monthly", "annual"}.intersection(wanted) else ({}, {})
    )
    years = sorted(by_year)

    secs: list[Section] = []
    for section in dict.fromkeys(wanted):
        match section:
            case "cumulative":
                secs.append(_section_cumulative(cum_dates, cum_series, theme))
            case "stats":
                secs.append(_section_stats(row, total_return, confidence))
            case "drawdown":
                secs.append(_section_drawdown(perf, ticker, theme))
            case "rolling":
                secs.append(_section_rolling(perf, ticker, window, risk_free_rate, theme))
            case "monthly":
                rows = [(y, by_year[y], annual_by_year.get(y)) for y in years]
                secs.append(
                    Section(
                        "Monthly & Annual Returns",
                        tables.heatmap(rows, theme=theme),
                        subtitle="Green = positive, red = negative; shade scales with magnitude. Final column is the compounded year.",
                    )
                )
            case "annual":
                labels = [str(y) for y in years]
                values = [annual_by_year.get(y, float("nan")) for y in years]
                secs.append(Section("Annual Returns", charts.bar_chart(labels, values, theme=theme, y_pct=True)))
            case "drawdowns":
                secs.append(_section_drawdowns(perf, ticker))

    # Header / KPIs
    start_d, end_d = (cum_dates[0], cum_dates[-1]) if cum_dates else (None, None)
    auto_subtitle = (
        f"{fmt.fmt_date(start_d)} - {fmt.fmt_date(end_d)} ({len(cum_dates)} observations)"
        if start_d is not None
        else None
    )
    kpis = []
    if "summary" in wanted:
        kpis = [
            KPI("Total Return", fmt.pct(total_return, signed=True), fmt.sign_class(total_return)),
            KPI("CAGR", fmt._decimal_pct(row["cagr"], signed=True), fmt.sign_class(row["cagr"])),
            KPI("Sharpe", fmt.ratio(row["sharpe"]), ""),
            KPI("Max Drawdown", fmt._decimal_pct(row["max_drawdown"], signed=True), "neg"),
        ]

    return TearSheet(
        theme=theme,
        eyebrow="Performance Review",
        title=title or str(col),
        subtitle=subtitle if subtitle is not None else auto_subtitle,
        kpis=kpis,
        sections=secs,
        generated=generated,
        footer_left=str(title or col),
    )
