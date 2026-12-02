"""Scenario & sensitivity tear sheet.

Driver tornado, scenario comparison, Monte-Carlo percentile fan, and variance
vs baseline.

Pure presentation — every input is a pre-built shape (tornado entries, a
``{scenario: value}`` dict, a Monte-Carlo fan dict, a ``run_variance`` result).
No engine wiring or financial calculation; tornado rows keep the Rust order and
the only transform is display-unit percent scaling.

Examples:
--------
>>> from finstack_quant.reporting.scenario import scenario_tearsheet
>>> scenario_tearsheet(sections=[]).title
'Scenario & Sensitivity'
"""

from __future__ import annotations

from collections.abc import Sequence
import datetime as dt
from typing import Any

from . import charts, format as fmt
from .document import KPI, Section, TearSheet, _render_sections, _resolve_sections
from .statements_common import _normalize_record, _section_variance
from .theme import INSTITUTIONAL, Theme

__all__ = [
    "ALL_SECTIONS",
    "scenario_tearsheet",
]

ALL_SECTIONS = ["tornado", "scenarios", "montecarlo", "variance"]


def _section_tornado(tornado: Any, theme: Theme) -> Section | None:
    if not tornado:
        return None
    entries = getattr(tornado, "entries", tornado)
    if not isinstance(entries, (list, tuple)):
        raise TypeError(f"tornado must be a list of tornado entries; got {type(entries).__name__}")
    rows: list[tuple[str, Any, Any]] = []
    for entry in entries:
        data = _normalize_record(
            entry,
            module="finstack_quant.statements_analytics",
            cls_name="TornadoEntry",
            noun="tornado entry",
            fields=("parameter_id", "downside", "upside"),
        )
        rows.append((str(data.get("parameter_id")), data.get("downside"), data.get("upside")))
    return Section(
        "Driver Sensitivity",
        charts.tornado_chart(rows, theme=theme),
        subtitle="Impact of low/high driver shifts on the target metric.",
    )


def _section_scenarios(scenarios: Any, theme: Theme) -> Section | None:
    if scenarios is None:
        return None
    if isinstance(scenarios, dict):
        named_results = scenarios.items()
    elif isinstance(scenarios, Sequence) and not isinstance(scenarios, (str, bytes)):
        if any(not hasattr(item, "scenario_id") or not hasattr(item, "pnl") for item in scenarios):
            raise TypeError("scenario comparison sequences must contain labeled scenario batch items")
        named_results = [(item.scenario_id, item.pnl) for item in scenarios]
    else:
        raise TypeError("scenarios must be a mapping or an ordered scenario batch")
    items = []
    currencies = set()
    for label, result in named_results:
        if hasattr(result, "total") and hasattr(result, "currency"):
            currencies.add(result.currency)
            items.append((label, result.total))
        elif isinstance(result, (int, float)):
            items.append((label, result))
    if len(currencies) > 1:
        raise ValueError("scenario P&L must use one base currency")
    if not items:
        return None
    labels = [k for k, _ in items]
    values = [v for _, v in items]
    return Section("Scenario Comparison", charts.bar_chart(labels, values, theme=theme))


def _section_montecarlo(monte_carlo: Any, breach_probability: Any, theme: Theme) -> Section | None:
    if not monte_carlo or not isinstance(monte_carlo, dict):
        return None
    periods = monte_carlo.get("periods") or []
    if not periods:
        return None
    p_low = list(monte_carlo.get("p_low") or [])
    p_mid = list(monte_carlo.get("p_mid") or [])
    p_high = list(monte_carlo.get("p_high") or [])
    n = len(periods)
    if len(p_low) != n or len(p_mid) != n or len(p_high) != n:
        return None
    body = charts.fan_chart(list(periods), p_low, p_mid, p_high, theme=theme)
    subtitle = None
    if (probability := fmt._decimal_pct(breach_probability)) != fmt._PLACEHOLDER:
        subtitle = f"Breach probability: {probability}"
    return Section("Monte Carlo Distribution", body, subtitle=subtitle)


def _monte_carlo_fan(monte_carlo: Any, target_metric: str | None) -> Any:
    if not hasattr(monte_carlo, "percentile_by_period"):
        return monte_carlo
    metrics = monte_carlo.metrics
    metric = target_metric if target_metric is not None else (metrics[0] if len(metrics) == 1 else None)
    if metric not in metrics:
        raise ValueError("target_metric must select one of the simulated metrics")
    periods = monte_carlo.forecast_periods
    fan: dict[str, list[str] | list[float]] = {"periods": periods}
    for key, level in (("p_low", 0.05), ("p_mid", 0.5), ("p_high", 0.95)):
        values = monte_carlo.percentile_by_period(metric, level)
        if values is None or any(period not in values for period in periods):
            raise ValueError(f"Monte Carlo fan requires percentile {level:g} for all forecast periods")
        fan[key] = [values[period] for period in periods]
    return fan


def _mc_last(monte_carlo: Any, key: str) -> float | None:
    if not isinstance(monte_carlo, dict):
        return None
    arr = monte_carlo.get(key) or []
    return arr[-1] if arr else None


def scenario_tearsheet(
    *,
    tornado: Any = None,
    scenarios: Any = None,
    monte_carlo: Any = None,
    variance: Any = None,
    breach_probability: float | None = None,
    target_metric: str | None = None,
    title: str | None = None,
    subtitle: str | None = None,
    sections: list[str] | None = None,
    theme: Theme = INSTITUTIONAL,
    generated: dt.date | None = None,
) -> TearSheet:
    """Build a scenario & sensitivity :class:`TearSheet`.

    All data inputs are optional; each section renders only when its input is
    supplied (graceful degradation). ``sections`` selects sections in rendering order.

    Parameters
    ----------
    tornado : list[TornadoEntry | dict], optional
        ``generate_tornado_entries`` output (typed entries or dicts with
        ``parameter_id``/``downside``/``upside``), in Rust order.
    scenarios : dict or sequence of ScenarioPnlBatchItem, optional
        A mapping from scenario names to numeric metric values or typed
        ScenarioPnl results, or an ordered portfolio scenario P&L batch.
        Typed P&L uses the portfolio base currency, which must agree across
        the comparison.
    monte_carlo : MonteCarloResults or dict, optional
        A typed result with the 5th, 50th and 95th percentiles configured, or a pre-extracted fan: ``{"periods": [...], "p_low": [...], "p_mid": [...], "p_high": [...]}``.
    variance : VarianceReport | dict, optional
        A ``run_variance`` result (typed or dict).
    breach_probability : float, optional
        Fraction (e.g. ``0.12``) used for the breach KPI and the MC caption.
    target_metric : str, optional
        Metric for the report subtitle and typed Monte Carlo fan. Required for
        a typed result with multiple metrics.
    title : str, optional
        Optional main report heading for the scenario analysis.
    subtitle : str, optional
        Optional secondary heading shown below ``title``.
    sections : list[str], optional
        Subset of :data:`ALL_SECTIONS` (default: all).
    theme : Theme
        Visual theme.
    generated : datetime.date, optional
        "Generated" stamp; pass a fixed date for reproducible output.

    Raises:
        ValueError: If ``sections`` contains an unknown section name or scenario
            P&L mixes base currencies, or required Monte Carlo metrics or
            percentiles are unavailable.
        TypeError: If ``scenarios`` is neither a mapping nor a labeled scenario
            batch, ``tornado`` does not supply tornado entries, or
            ``variance`` is neither a variance report nor a dict.

    Returns:
    -------
    TearSheet
        Scenario report containing the selected available sensitivity sections.

    Examples:
    --------
    >>> from finstack_quant.reporting.scenario import scenario_tearsheet
    >>> scenario_tearsheet(sections=[]).title
    'Scenario & Sensitivity'
    """
    wanted = _resolve_sections(sections, ALL_SECTIONS)

    if "montecarlo" in wanted:
        monte_carlo = _monte_carlo_fan(monte_carlo, target_metric)
    secs = _render_sections(
        wanted,
        {
            "tornado": lambda: _section_tornado(tornado, theme),
            "scenarios": lambda: _section_scenarios(scenarios, theme),
            "montecarlo": lambda: _section_montecarlo(monte_carlo, breach_probability, theme),
            "variance": lambda: _section_variance(variance),
        },
    )

    kpis: list[KPI] = []
    has_mc_data = any(_mc_last(monte_carlo, key) is not None for key in ("p_low", "p_mid", "p_high"))
    if "montecarlo" in wanted and (has_mc_data or fmt._is_number(breach_probability)):
        breach = fmt._decimal_pct(breach_probability)
        kpis = [
            KPI("P5 (Downside)", fmt.money(_mc_last(monte_carlo, "p_low")), ""),
            KPI("Median (P50)", fmt.money(_mc_last(monte_carlo, "p_mid")), ""),
            KPI("P95 (Upside)", fmt.money(_mc_last(monte_carlo, "p_high")), ""),
            KPI("Breach Prob.", breach, ""),
        ]

    return TearSheet(
        theme=theme,
        eyebrow="Scenario & Sensitivity",
        title=title or "Scenario & Sensitivity",
        subtitle=subtitle if subtitle is not None else (f"Target metric: {target_metric}" if target_metric else None),
        kpis=kpis,
        sections=secs,
        generated=generated,
        footer_left=title or "Scenario & Sensitivity",
    )
