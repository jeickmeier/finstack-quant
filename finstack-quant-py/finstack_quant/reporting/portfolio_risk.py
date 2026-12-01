"""Portfolio risk tear sheet: Euler VaR/ES contributions and risk budget.

Pure presentation — reads pre-computed ``*_var_decomposition`` /
``*_es_decomposition`` / ``evaluate_risk_budget`` results and lays them out.
Risk shares come from the engine: ``relative_var`` on each
``PositionRiskDecomposition.var_contributions`` row and ``relative_es`` on each
``es_contributions`` row; no calculation here.

Examples:
--------
>>> from finstack_quant.reporting.portfolio_risk import portfolio_risk_tearsheet
>>> portfolio_risk_tearsheet({}, sections=[]).title
'Portfolio Risk'
"""

from __future__ import annotations

import datetime as dt
import math
from typing import Any

from . import charts, format as fmt, tables
from .document import KPI, Section, TearSheet, _render_sections, _resolve_sections
from .statements_common import _is_native_result, json_or_dict
from .theme import INSTITUTIONAL, Theme

__all__ = [
    "ALL_SECTIONS",
    "portfolio_risk_tearsheet",
]

ALL_SECTIONS = ["contributions", "es", "budget"]
_TOP_N = 12


def _section_contributions(decomp: dict[str, Any], theme: Theme) -> Section | None:
    contribs = [c for c in (decomp.get("var_contributions") or []) if isinstance(c, dict)]
    if not contribs:
        return None
    # Loss convention: component VaR follows the P&L sign, so the largest
    # risk contributor is the most negative value — sort ascending.
    contribs = sorted(contribs, key=lambda c: c.get("component_var") or 0.0)
    top = contribs[:_TOP_N]
    chart = charts.bar_chart(
        [(c.get("position_id") or "·") for c in top], [c.get("component_var") for c in top], theme=theme
    )
    rows = [
        {
            "Position": c.get("position_id") or "·",
            "Component VaR": fmt.money(c.get("component_var")),
            "% of Total": fmt._decimal_pct(c.get("relative_var")),
            "Marginal": fmt.money(c.get("marginal_var")),
            "Incremental": fmt.money(c.get("incremental_var")),
        }
        for c in contribs
    ]
    table = tables.data_table(rows, columns=["Position", "Component VaR", "% of Total", "Marginal", "Incremental"])
    sub = (
        f"Chart shows the {len(top)} largest of {len(contribs)} positions by component VaR."
        if len(contribs) > len(top)
        else None
    )
    return Section("VaR Contributions", f"{chart}{table}", subtitle=sub)


def _section_es(es: dict[str, Any] | None) -> Section | None:
    raw_contribs = (es or {}).get("es_contributions") or []
    contribs = [c for c in raw_contribs if isinstance(c, dict)]
    if not contribs:
        return None
    # Loss convention: the largest ES contributor is the most negative value.
    contribs = sorted(contribs, key=lambda c: c.get("component_es") or 0.0)
    rows = [
        {
            "Position": c.get("position_id") or "·",
            "Component ES": fmt.money(c.get("component_es")),
            "% of Total": fmt._decimal_pct(c.get("relative_es")),
        }
        for c in contribs
    ]
    return Section("ES Contributions", tables.data_table(rows, columns=["Position", "Component ES", "% of Total"]))


def _section_budget(budget: dict[str, Any] | None) -> Section | None:
    positions = [p for p in (budget or {}).get("positions") or [] if isinstance(p, dict)]
    if not positions:
        return None
    rows = [
        {
            "Position": p.get("position_id") or "·",
            "Actual": fmt.money(p.get("actual_component_var")),
            "Target": fmt.money(p.get("target_component_var")),
            "Utilization": fmt._decimal_pct(p.get("utilization")),
            "Excess": fmt.money(p.get("excess")),
            "Status": "Breach" if p["breach"] else "OK",
        }
        for p in positions
    ]
    table = tables.data_table(rows, columns=["Position", "Actual", "Target", "Utilization", "Excess", "Status"])
    b = budget or {}
    sub = None
    if b.get("has_breach"):
        over = b.get("total_overbudget")
        sub = f"Breach — total over-budget {fmt.money(over)}." if over is not None else "Breach."
    return Section("Risk Budget", table, subtitle=sub)


def portfolio_risk_tearsheet(
    decomposition: Any,
    *,
    budget: Any = None,
    title: str | None = None,
    subtitle: str | None = None,
    sections: list[str] | None = None,
    theme: Theme = INSTITUTIONAL,
    generated: dt.date | None = None,
) -> TearSheet:
    """Build a portfolio-risk :class:`TearSheet` (Euler VaR/ES + risk budget).

    Parameters
    ----------
    decomposition : PositionRiskDecomposition | dict
        A ``position_risk_report(...).decomposition`` result (typed or
        dict); its ``var_contributions`` and ``es_contributions`` feed the
        VaR and ES sections.
    budget : RiskBudgetResult | dict, optional
        An ``evaluate_risk_budget`` result or its canonical mapping. Each
        position supplies the breach status at the evaluated threshold.
    title : str, optional
        Optional main report heading for the portfolio-risk summary.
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
        If ``sections`` contains an unknown section name.
    TypeError
        If ``decomposition`` or a supplied ``budget`` uses an unsupported input type.
    KeyError
        If a position in a supplied budget dict is missing its ``breach`` field.

    Returns:
    -------
    TearSheet
        Portfolio-risk report with VaR/ES KPIs and the selected available sections.

    Examples:
    --------
    >>> from finstack_quant.reporting.portfolio_risk import portfolio_risk_tearsheet
    >>> portfolio_risk_tearsheet({}, sections=[]).title
    'Portfolio Risk'
    """
    wanted = _resolve_sections(sections, ALL_SECTIONS)

    if _is_native_result(decomposition, "finstack_quant.models.factor.risk", "PositionRiskDecomposition"):
        var_fields = ("position_id", "component_var", "relative_var", "marginal_var", "incremental_var")
        es_fields = ("position_id", "component_es", "relative_es")
        decomp = {
            "portfolio_var": decomposition.portfolio_var,
            "portfolio_es": decomposition.portfolio_es,
            "confidence": decomposition.confidence,
            "method": decomposition.method,
            "n_positions": decomposition.n_positions,
            "var_contributions": [
                {field: getattr(row, field) for field in var_fields} for row in decomposition.var_contributions
            ],
            "es_contributions": [
                {field: getattr(row, field) for field in es_fields} for row in decomposition.es_contributions
            ],
        }
    else:
        decomp = json_or_dict(decomposition, noun="decomposition")
    if _is_native_result(budget, "finstack_quant.models.factor.risk", "RiskBudgetResult"):
        budget = {
            "positions": [
                {
                    "position_id": row.position_id,
                    "actual_component_var": row.actual_component_var,
                    "target_component_var": row.target_component_var,
                    "utilization": row.utilization if math.isfinite(row.utilization) else None,
                    "excess": row.excess,
                    "breach": row.breach,
                }
                for row in budget.positions
            ],
            "has_breach": budget.has_breach,
            "total_overbudget": budget.total_overbudget,
        }
    elif budget is not None and not isinstance(budget, dict):
        raise TypeError("budget must be a RiskBudgetResult or a dict")

    secs = _render_sections(
        wanted,
        {
            "contributions": lambda: _section_contributions(decomp, theme),
            "es": lambda: _section_es(decomp),
            "budget": lambda: _section_budget(budget),
        },
    )

    conf = decomp.get("confidence")
    method = decomp.get("method")
    npos = decomp.get("n_positions")
    kpis = [
        KPI("Portfolio VaR", fmt.money(decomp.get("portfolio_var")), ""),
        KPI("Portfolio ES", fmt.money(decomp.get("portfolio_es")), ""),
        KPI("Confidence", fmt._decimal_pct(conf), ""),
        KPI(
            "Method" if method else "Positions",
            str(method) if method else (str(npos) if npos is not None else "·"),
            "",
        ),
    ]

    return TearSheet(
        theme=theme,
        eyebrow="Portfolio Risk",
        title=title or "Portfolio Risk",
        subtitle=subtitle
        if subtitle is not None
        else (f"{fmt._decimal_pct(conf)} confidence" if isinstance(conf, (int, float)) else None),
        meta_lines=["Euler VaR/ES decomposition"],
        kpis=kpis,
        sections=secs,
        generated=generated,
        footer_left=title or "Portfolio Risk",
    )
