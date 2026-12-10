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
from typing import TYPE_CHECKING, Any

from . import charts, format as fmt, tables
from .document import KPI, Section, TearSheet, _render_sections, _resolve_sections
from .instrument import _format_buckets
from .statements_common import _ensure_typed, _native_as_of, _normalize_record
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
    return 0.0 if value is None or fmt._missing(value) else abs(value)


def _section_holdings(val: dict[str, Any]) -> Section | None:
    pvs = val.get("position_values") or {}
    if not pvs:
        return None
    degraded = set(val.get("degraded_positions") or [])
    rows = []
    for pid, p in pvs.items():
        base_amt, _ = fmt._money_parts(p.get("value_base"))
        nat_amt, nat_currency = fmt._money_parts(p.get("value_native"))
        label = f"{pid} (risk withheld)" if pid in degraded else str(pid)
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
    failures = [
        {"Position": pid, "Risk failure": p["risk_error"]}
        for pid, p in pvs.items()
        if pid in degraded and p.get("risk_error")
    ]
    if failures:
        body += tables.data_table(failures, columns=["Position", "Risk failure"])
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
    totals = metrics.aggregated
    subtotals = metrics.subtotals
    groups = [
        (key, group)
        for key in _HEADLINE_METRICS
        for group in ([totals[key]] if key in totals else subtotals.get(key, []))
    ]
    if not groups:
        return None
    entities = sorted({entity for _, group in groups for entity in group["by_entity"]})
    rows = []
    for key, group in groups:
        basis = group["basis"]
        days = group.get("theta_period_days")
        missing = group.get("missing_positions", [])
        coverage = "Full" if key in totals else "Separate basis"
        if missing:
            coverage = "Missing " + ", ".join(missing)
        row = {
            "Metric": key.upper(),
            "Basis": basis["shock"].replace("_", " ") if days is None else f"{days:g} days",
            "Unit": group.get("currency") or basis["aggregation"].replace("_", " "),
            "Coverage": coverage,
            "Amount": fmt.money(group["total"]),
        }
        for entity in entities:
            row[entity] = fmt.money(group["by_entity"].get(entity))
        rows.append(row)
    return Section(
        "Aggregated Sensitivities",
        tables.data_table(rows, columns=["Metric", "Basis", "Unit", "Coverage", "Amount", *entities]),
    )


def _section_buckets(metrics: PortfolioMetrics | None, theme: Theme) -> Section | None:
    if metrics is None:
        return None
    parts = []
    partial = []
    for kind in ("dv01", "cs01"):
        series = metrics.metric_series(f"bucketed_{kind}")
        labels, values, caption = _format_buckets([
            (entry["components"], entry["total"]) for entry in series if entry["complete"]
        ])
        if labels:
            chart = charts.bar_chart(labels, values, theme=theme)
            heading = f"Bucketed {kind.upper()} by tenor"
            if caption:
                heading += f" · {escape(caption)}"
            parts.append(f'<div><p class="sub">{heading}</p>{chart}</div>')
        for entry in series:
            if entry["complete"]:
                continue
            missing = entry["missing_positions"]
            currency = entry.get("currency")
            partial.append({
                "Metric": kind.upper(),
                "Bucket": " · ".join(entry["components"]),
                "Basis": entry["basis"]["shock"].replace("_", " "),
                "Coverage": "Missing " + ", ".join(missing) if missing else "Separate basis",
                "Subtotal": fmt.money(entry["total"], str(currency) if currency else None),
            })
    if not parts and not partial:
        return None
    body = f'<div class="grid2">{"".join(parts)}</div>' if len(parts) == 2 else "".join(parts)
    if partial:
        body += tables.data_table(partial, columns=["Metric", "Bucket", "Basis", "Coverage", "Subtotal"])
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

    val = _normalize_record(
        valuation,
        module="finstack_quant.portfolio",
        cls_name="PortfolioValuation",
        noun="valuation",
        fields=("total_base_currency", "degraded_positions", "by_entity", "fx_collapse_policy"),
        nested={"position_values": ("value_base", "value_native", "entity_id", "risk_error")},
        computed=lambda v: {"as_of": _native_as_of(v)},
    )
    metrics = _ensure_typed(metrics, "finstack_quant.portfolio", "PortfolioMetrics", noun="metrics")
    cashflows = _ensure_typed(cashflows, "finstack_quant.portfolio", "PortfolioCashflows", noun="cashflows")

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
