"""Corporate valuation (DCF) tear sheet.

EV→equity bridge, UFCF projection, sensitivity tornado, and a forecast summary.

Reads the DCF result, statement nodes, and the Rust report of repriced discount
rate and terminal assumptions. The bridge steps (enterprise value, net
debt, valuation discount) and its equity-value total are the Rust result's own
figures; the only value transform is negating the downward steps (a
display-direction sign).

Examples:
--------
>>> from finstack_quant.reporting.dcf import dcf_tearsheet
>>> dcf_tearsheet({}, sections=[]).title
'DCF Valuation'
"""

from __future__ import annotations

import datetime as dt
from html import escape
from typing import TYPE_CHECKING, Any

from . import charts, format as fmt
from .document import KPI, Section, TearSheet, _render_sections, _resolve_sections
from .statements_common import StatementView, _is_native_result, _section_pl, json_or_dict, parse_statement
from .theme import INSTITUTIONAL, Theme

if TYPE_CHECKING:
    from finstack_quant.statements_analytics import DcfShockReport

__all__ = [
    "ALL_SECTIONS",
    "dcf_tearsheet",
]

ALL_SECTIONS = ["bridge", "ufcf", "sensitivity", "pl"]

_PL_ROWS: list[tuple[str, str, Any]] = [
    ("Revenue", "revenue", fmt.money),
    ("EBITDA", "ebitda", fmt.money),
    ("EBIT", "ebit", fmt.money),
    ("Unlevered FCF", "ufcf", fmt.money),
    ("Net Income", "net_income", fmt.money),
]


def _section_bridge(val: dict[str, Any], theme: Theme) -> Section | None:
    ev, _ = fmt._money_parts(val.get("enterprise_value"))
    nd, _ = fmt._money_parts(val.get("net_debt"))
    eq, _ = fmt._money_parts(val.get("equity_value"))
    if ev is None or nd is None:
        return None
    claims, _ = fmt._money_parts(val.get("other_equity_claims"))
    discount, _ = fmt._money_parts(val.get("valuation_discount"))
    labels, deltas = ["Enterprise Value", "− Net Debt"], [ev, -nd]  # noqa: RUF001
    if claims:
        labels.append("− Other Equity Claims")  # noqa: RUF001
        deltas.append(-claims)
    if discount:
        labels.append("− Valuation Discounts")  # noqa: RUF001
        deltas.append(-discount)
    return Section(
        "EV → Equity Bridge",
        charts.waterfall_chart(labels, deltas, theme=theme, total_label="Equity Value", total=eq),
    )


def _section_ufcf(view: StatementView | None, ufcf_node: str, theme: Theme) -> Section | None:
    if view is None:
        return None
    periods = view.periods()
    vals = [view.get(ufcf_node, p) for p in periods]
    if all(fmt._missing(v) for v in vals):
        return None
    return Section("Unlevered Free Cash Flow", charts.bar_chart(periods, vals, theme=theme))


def _section_sensitivity(report: DcfShockReport | None, theme: Theme) -> Section | None:
    if report is None:
        return None
    from finstack_quant.statements_analytics import DcfShockReport

    if not isinstance(report, DcfShockReport):
        raise TypeError("sensitivity must be a DcfShockReport")
    pairs = report.pairs
    if not pairs:
        return None
    currency = str(report.baseline_enterprise_value.currency)
    entries = []
    incomplete = []
    for pair in pairs:
        low, high = pair.low.change, pair.high.change
        if low is not None and high is not None:
            entries.append((pair.parameter_id, low.amount, high.amount))
            continue
        for direction, endpoint in (("low", pair.low), ("high", pair.high)):
            change = endpoint.change
            detail = fmt.money(change.amount, currency) if change is not None else endpoint.reason or "Unavailable"
            incomplete.append(
                f"<li>{escape(pair.parameter_id)} {direction} ({endpoint.level:g}): {escape(detail)}</li>"
            )
    body = charts.tornado_chart(entries, theme=theme) if entries else ""
    if incomplete:
        body += "<ul>" + "".join(incomplete) + "</ul>"
    return Section(
        "Enterprise Value Sensitivity",
        body,
        subtitle=f"Change in enterprise value ({currency}) at each requested parameter level.",
    )


def dcf_tearsheet(
    valuation: Any,
    *,
    results: Any = None,
    sensitivity: DcfShockReport | None = None,
    ufcf_node: str = "ufcf",
    title: str | None = None,
    subtitle: str | None = None,
    sections: list[str] | None = None,
    theme: Theme = INSTITUTIONAL,
    generated: dt.date | None = None,
) -> TearSheet:
    """Build a corporate-valuation (DCF) :class:`TearSheet`.

    Parameters
    ----------
    valuation : CorporateValuationResult | dict
        An ``evaluate_dcf`` result (typed or dict). ``enterprise_value``,
        ``equity_value`` and ``net_debt`` are ``Money`` wire objects
        (``{"amount": "<decimal string>", "currency": "USD"}``);
        ``equity_value_per_share`` is a plain float.
    results : StatementResult | dict, optional
        Statement results for the UFCF and forecast-summary sections.
    sensitivity : DcfShockReport, optional
        Rust's priced enterprise-value differences in their supplied ranking
        order. An unavailable endpoint is shown with its requested level and
        reason.
    ufcf_node : str, default "ufcf"
        Node id holding unlevered free cash flow.
    title : str, optional
        Optional main report heading for the DCF valuation summary.
    subtitle : str, optional
        Optional secondary heading shown below ``title``.
    sections : list[str], optional
        Subset of :data:`ALL_SECTIONS` (default: all), in rendering order.
    theme : Theme
        Visual theme.
    generated : datetime.date, optional
        "Generated" stamp; pass a fixed date for reproducible output.

    Raises:
    ------
    ValueError
        If ``sections`` contains an unknown section name.
    TypeError
        If ``valuation`` is neither a typed result nor a dict, or
        ``sensitivity`` is supplied and is not a ``DcfShockReport``.

    Returns:
    -------
    TearSheet
        DCF report with headline valuation KPIs and the selected available sections.

    Examples:
    --------
    >>> from finstack_quant.reporting.dcf import dcf_tearsheet
    >>> dcf_tearsheet({}, sections=[]).title
    'DCF Valuation'
    """
    wanted = _resolve_sections(sections, ALL_SECTIONS)

    if _is_native_result(valuation, "finstack_quant.statements_analytics", "CorporateValuationResult"):
        val = {
            "enterprise_value": valuation.enterprise_value,
            "equity_value": valuation.equity_value,
            "net_debt": valuation.net_debt,
            "equity_value_per_share": valuation.equity_value_per_share,
            "other_equity_claims": valuation.other_equity_claims,
            "valuation_discount": valuation.valuation_discount,
        }
    else:
        val = json_or_dict(valuation, noun="valuation")
    view = parse_statement(results) if results is not None else None

    secs = _render_sections(
        wanted,
        {
            "bridge": lambda: _section_bridge(val, theme),
            "ufcf": lambda: _section_ufcf(view, ufcf_node, theme),
            "sensitivity": lambda: _section_sensitivity(sensitivity, theme),
            "pl": lambda: _section_pl(view, _PL_ROWS, "Forecast Summary"),
        },
    )

    ev, ccy = fmt._money_parts(val.get("enterprise_value"))
    eq, equity_currency = fmt._money_parts(val.get("equity_value"))
    nd, _ = fmt._money_parts(val.get("net_debt"))
    ccy = ccy or equity_currency
    per_share = val.get("equity_value_per_share")
    kpis = [
        KPI("Enterprise Value", fmt.money(ev, ccy), ""),
        KPI("Equity Value", fmt.money(eq, ccy), fmt.sign_class(eq)),
        KPI("Equity / Share", fmt.money(per_share, ccy), ""),
        KPI("Net Debt", fmt.money(nd, ccy), ""),
    ]

    return TearSheet(
        theme=theme,
        eyebrow="Corporate Valuation",
        title=title or "DCF Valuation",
        subtitle=subtitle,
        meta_lines=view.meta_lines() if view is not None else [],
        kpis=kpis,
        sections=secs,
        generated=generated,
        footer_left=title or "DCF Valuation",
    )
