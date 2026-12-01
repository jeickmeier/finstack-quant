"""Portfolio book-summary tear sheet: holdings, exposure, sensitivities, cashflows.

Pure presentation — reads pre-computed ``value_portfolio`` / ``aggregate_metrics``
/ ``aggregate_full_cashflows`` outputs and lays them out. The only value handling
is parsing decimal-string ``Money`` amounts, sorting, top-N selection, and
formatting; no financial calculation.

Examples:
--------
>>> from finstack_quant.reporting.portfolio import portfolio_tearsheet
>>> valuation = {"total_base_currency": {"amount": "0", "currency": "USD"}}
>>> portfolio_tearsheet(valuation, sections=[]).title
'Portfolio'
"""

from __future__ import annotations

import datetime as dt
from html import escape
import json
import math
from typing import TYPE_CHECKING, Any

from . import charts, format as fmt, tables
from .document import KPI, Section, TearSheet, _render_sections, _resolve_sections
from .statements_common import _is_native_result, _native_as_of, json_or_dict
from .theme import INSTITUTIONAL, Theme

if TYPE_CHECKING:
    from finstack_quant.portfolio import PortfolioCashflows, PortfolioMetrics

__all__ = [
    "ALL_SECTIONS",
    "portfolio_tearsheet",
]

ALL_SECTIONS = ["holdings", "exposure", "sensitivities", "buckets", "cashflows"]
_HOLDINGS_TOP_N = 15
_HEADLINE_METRICS = ["dv01", "cs01", "theta", "delta", "gamma", "vega", "rho", "pv01"]


def _abs_key(value: float | None) -> float:
    return abs(value) if value is not None and math.isfinite(value) else 0.0


def _section_holdings(val: dict[str, Any]) -> Section | None:
    pvs = val.get("position_values") or {}
    if not pvs:
        return None
    degraded = set(val.get("degraded_positions") or [])
    rows = []
    for pid, p in pvs.items():
        base_amt, _ = fmt._money_parts(p.get("value_base"))
        nat_amt, nat_currency = fmt._money_parts(p.get("value_native"))
        label = f"{pid} (PV only)" if pid in degraded else str(pid)
        rows.append((base_amt, label, p.get("entity_id"), fmt.money(nat_amt, nat_currency)))
    rows.sort(key=lambda r: _abs_key(r[0]), reverse=True)
    shown = rows[:_HOLDINGS_TOP_N]
    table_rows = [
        {"Position": label, "Entity": entity, "Native": native, "Base": base} for base, label, entity, native in shown
    ]
    body = tables.data_table(
        table_rows,
        columns=["Position", "Entity", "Native", "Base"],
        formats={"Base": fmt.money},
        neg_columns={"Base"},
    )
    sub = f"Top {len(shown)} of {len(rows)} positions by base value." if len(rows) > len(shown) else None
    return Section("Holdings", body, subtitle=sub)


def _section_exposure(val: dict[str, Any], theme: Theme) -> Section | None:
    by_ent = val.get("by_entity") or {}
    if not by_ent:
        return None
    items = sorted(
        ((ent, fmt._money_parts(m)[0]) for ent, m in by_ent.items()), key=lambda kv: _abs_key(kv[1]), reverse=True
    )
    chart = charts.bar_chart([k for k, _ in items], [v for _, v in items], theme=theme)
    table = tables.data_table(
        [{"Entity": k, "Base": v} for k, v in items],
        columns=["Entity", "Base"],
        formats={"Base": fmt.money},
        neg_columns={"Base"},
    )
    return Section("Exposure by Entity", f'<div class="grid2"><div>{chart}</div><div>{table}</div></div>')


def _section_sensitivities(metrics: PortfolioMetrics | None) -> Section | None:
    if metrics is None:
        return None
    agg = metrics.aggregated
    present = [m for m in _HEADLINE_METRICS if m in agg]
    if not present:
        return None
    entities: list[str] = []
    seen: set[str] = set()
    for m in present:
        for e in agg[m].get("by_entity") or {}:
            if e not in seen:
                seen.add(e)
                entities.append(e)
    entities.sort()
    rows = []
    for m in present:
        a = agg[m]
        be = a.get("by_entity") or {}
        row = {"Metric": m.upper(), "Total": fmt.money(a.get("total"))}
        for e in entities:
            row[e] = fmt.money(be.get(e))
        rows.append(row)
    return Section(
        "Aggregated Sensitivities",
        tables.data_table(rows, columns=["Metric", "Total", *entities]),
    )


def _bucket_chart(metrics: PortfolioMetrics, base: str, theme: Theme) -> str | None:
    items = [(components[-1], total) for components, total, _ in metrics.metric_series(base) if components]
    if not items:
        return None
    items.sort(key=lambda kv: years if (years := fmt._tenor_years(kv[0])) is not None else math.inf)
    return charts.bar_chart([t for t, _ in items], [v for _, v in items], theme=theme)


def _section_buckets(metrics: PortfolioMetrics | None, theme: Theme) -> Section | None:
    if metrics is None:
        return None
    dv = _bucket_chart(metrics, "bucketed_dv01", theme)
    cs = _bucket_chart(metrics, "bucketed_cs01", theme)
    parts = []
    if dv is not None:
        parts.append(f'<div><p class="sub">Bucketed DV01 by tenor</p>{dv}</div>')
    if cs is not None:
        parts.append(f'<div><p class="sub">Bucketed CS01 by tenor</p>{cs}</div>')
    if not parts:
        return None
    body = f'<div class="grid2">{"".join(parts)}</div>' if len(parts) == 2 else parts[0]
    return Section("Tenor Risk Profile", body)


def _section_cashflows(cashflows: PortfolioCashflows | None, theme: Theme) -> Section | None:
    if cashflows is None:
        return None
    by_date = cashflows.by_date
    if not by_date:
        return None
    rows = []
    for date, per_currency in by_date.items():
        for currency, per_kind in per_currency.items():
            for kind, amount in per_kind.items():
                value, label = fmt._money_parts(amount)
                if label != currency:
                    raise ValueError("cashflow currency key must match its Money currency")
                rows.append({"Date": date, "Currency": currency, "Kind": kind, "Amount": fmt.money(value, currency)})

    currencies = sorted({currency for per_currency in by_date.values() for currency in per_currency})
    parts = []
    for currency in currencies:
        pairs = sorted(cashflows.net_in_currency_by_date(currency))
        if pairs:
            dates, values = zip(*pairs, strict=True)
            parts.append(
                f'<p class="sub">{escape(currency)} cashflows</p>'
                + charts.bar_chart(list(dates), list(values), theme=theme)
            )
    parts.append(tables.data_table(rows, columns=["Date", "Currency", "Kind", "Amount"]))
    return Section(
        "Cashflow Ladder", "".join(parts), subtitle="Native-currency cashflows, shown separately by currency."
    )


def portfolio_tearsheet(
    valuation: Any,
    *,
    metrics: Any = None,
    cashflows: Any = None,
    title: str | None = None,
    subtitle: str | None = None,
    sections: list[str] | None = None,
    theme: Theme = INSTITUTIONAL,
    generated: dt.date | None = None,
) -> TearSheet:
    """Build a portfolio book-summary :class:`TearSheet`.

    Parameters
    ----------
    valuation : PortfolioValuation | dict
        A typed ``value_portfolio`` result or its parsed dictionary.
    metrics : PortfolioMetrics | dict, optional
        A typed ``aggregate_metrics`` result or its parsed dictionary;
        enables the sensitivities and buckets sections.
    cashflows : PortfolioCashflows | dict, optional
        A typed ``aggregate_full_cashflows`` result or its full canonical wire
        dictionary. Enables the cashflow ladder.
    title : str, optional
        Optional main report heading for the portfolio summary.
    subtitle : str, optional
        Optional secondary heading shown below ``title``.
    sections : list[str], optional
        Subset of :data:`ALL_SECTIONS` in the desired display order (default: all).
    theme : Theme
        Visual theme.
    generated : datetime.date, optional
        "Generated" stamp; pass a fixed date for reproducible output.

    Raises:
    ------
    ValueError
        If a section name is unknown, a metrics or cashflow dictionary is invalid,
        or a cashflow Money currency differs from its bucket currency.
    TypeError
        If a contract argument is neither typed nor a dictionary.

    Returns:
    -------
    TearSheet
        Portfolio report with headline value, position counts, and selected sections.

    Examples:
    --------
    >>> from finstack_quant.reporting.portfolio import portfolio_tearsheet
    >>> valuation = {"total_base_currency": {"amount": "0", "currency": "USD"}}
    >>> portfolio_tearsheet(valuation, sections=[]).title
    'Portfolio'
    """
    wanted = _resolve_sections(sections, ALL_SECTIONS)

    val: dict[str, Any]
    if _is_native_result(valuation, "finstack_quant.portfolio", "PortfolioValuation"):
        val = {
            "total_base_currency": valuation.total_base_currency,
            "position_values": {
                position_id: {
                    "value_base": position.value_base,
                    "value_native": position.value_native,
                    "entity_id": position.entity_id,
                }
                for position_id, position in valuation.position_values.items()
            },
            "degraded_positions": valuation.degraded_positions,
            "by_entity": valuation.by_entity,
            "as_of": _native_as_of(valuation),
            "fx_collapse_policy": valuation.fx_collapse_policy,
        }
    else:
        val = json_or_dict(valuation, noun="valuation")
    if metrics is not None or cashflows is not None:
        from finstack_quant.portfolio import PortfolioCashflows, PortfolioMetrics

        if isinstance(metrics, dict):
            metrics = PortfolioMetrics.from_json(json.dumps(metrics))
        elif metrics is not None and not isinstance(metrics, PortfolioMetrics):
            raise TypeError("metrics must be PortfolioMetrics or its parsed dictionary")

        if isinstance(cashflows, dict):
            cashflows = PortfolioCashflows.from_json(json.dumps(cashflows))
        elif cashflows is not None and not isinstance(cashflows, PortfolioCashflows):
            raise TypeError("cashflows must be PortfolioCashflows or its parsed dictionary")

    base_amt, base_currency = fmt._money_parts(val.get("total_base_currency"))
    builders = {
        "holdings": lambda: _section_holdings(val),
        "exposure": lambda: _section_exposure(val, theme),
        "sensitivities": lambda: _section_sensitivities(metrics),
        "buckets": lambda: _section_buckets(metrics, theme),
        "cashflows": lambda: _section_cashflows(cashflows, theme),
    }
    secs = _render_sections(wanted, builders)

    pvs = val.get("position_values") or {}
    by_ent = val.get("by_entity") or {}
    if by_ent:
        top_ent, top_m = max(by_ent.items(), key=lambda kv: _abs_key(fmt._money_parts(kv[1])[0]))
        top_kpi = f"{top_ent}: {fmt.money(fmt._money_parts(top_m)[0])}"
    else:
        top_kpi = "·"
    kpis = [
        KPI("Total Value", fmt.money(base_amt, base_currency), fmt.sign_class(base_amt)),
        KPI("Positions", str(len(pvs)), ""),
        KPI("Entities", str(len(by_ent)), ""),
        KPI("Top Entity", top_kpi, ""),
    ]

    fx = val.get("fx_collapse_policy")
    meta = " · ".join(
        filter(
            None,
            [
                f"Base {base_currency}" if base_currency else None,
                f"FX: {fx}" if fx is not None else None,
            ],
        )
    )
    return TearSheet(
        theme=theme,
        eyebrow="Portfolio Summary",
        title=title or "Portfolio",
        subtitle=subtitle if subtitle is not None else (f"As of {val.get('as_of')}" if val.get("as_of") else None),
        meta_lines=[meta] if meta else [],
        kpis=kpis,
        sections=secs,
        generated=generated,
        footer_left=title or "Portfolio",
    )
