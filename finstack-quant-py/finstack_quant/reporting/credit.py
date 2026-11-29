"""Credit profile tear sheet.

Renders leverage/coverage trend, per-instrument coverage, covenant compliance,
and an EBITDA build.

Pure presentation — reads the structured ``credit_assessment`` result, its
per-period series, caller-supplied coverage/covenant rows, and statement nodes.
No financial calculation.

Examples:
--------
>>> from finstack_quant.reporting.credit import credit_tearsheet
>>> credit_tearsheet({}, sections=[]).title
'Credit Assessment'
"""

from __future__ import annotations

from collections.abc import Mapping
import datetime as dt
from typing import TYPE_CHECKING, Any

from . import charts, format as fmt, tables
from .document import KPI, Section, TearSheet, _render_sections, _resolve_sections
from .statements_common import _is_native_result, _section_pl, json_or_dict, parse_statement
from .theme import INSTITUTIONAL, Theme

if TYPE_CHECKING:
    from finstack_quant.statements_analytics import CreditContextReport

__all__ = [
    "ALL_SECTIONS",
    "credit_tearsheet",
]

ALL_SECTIONS = ["ratios", "coverage", "covenants", "pl"]

# EBITDA-build rows (label, node_id, formatter) for the P&L section.
_EBITDA_BUILD: list[tuple[str, str, Any]] = [
    ("Revenue", "revenue", fmt.money),
    ("COGS", "cogs", fmt.money),
    ("Gross Profit", "gross_profit", fmt.money),
    ("Operating Expenses", "opex", fmt.money),
    ("EBITDA", "ebitda", fmt.money),
    ("Interest Expense", "interest_expense", fmt.money),
]


def _section_ratios(assessment: dict[str, Any], theme: Theme) -> Section | None:
    series = [pt for pt in (assessment.get("series") or []) if isinstance(pt, dict)]
    if not series:
        return None
    periods = [pt.get("period") for pt in series]
    lev = [pt.get("leverage_ratio") for pt in series]
    cov = [pt.get("interest_coverage") for pt in series]
    lev_svg = charts.line_chart(periods, lev, theme=theme, color=theme.ink)
    cov_svg = charts.line_chart(periods, cov, theme=theme, color=theme.secondary)
    return Section(
        "Leverage & Coverage",
        f'<div class="grid2"><div>{lev_svg}</div><div>{cov_svg}</div></div>',
        subtitle="Net Debt / TTM EBITDA (left); TTM EBITDA / TTM Interest (right).",
    )


_CREDIT_MEASURE_LABELS = {
    "cash_dscr": "Cash DSCR",
    "cash_and_pik_dscr": "Cash and PIK DSCR",
    "cash_dscr_with_fees": "Cash DSCR with Fees",
    "interest_coverage": "Interest Coverage",
    "loan_to_value": "LTV",
    "debt_to_enterprise_value": "Debt to Enterprise Value",
}


def _section_coverage(coverage: Mapping[str, CreditContextReport] | None, period: str | None) -> Section | None:
    if not coverage:
        return None
    rows = []
    for borrowing_id, report in coverage.items():
        if borrowing_id != report.borrowing_id:
            raise ValueError(f"coverage report ID {report.borrowing_id!r} does not match {borrowing_id!r}")
        for row in report.rows:
            if row.period != period:
                continue
            value = row.ratio
            if value is None:
                formatted = row.reason or "Inapplicable"
            elif row.measure in {"loan_to_value", "debt_to_enterprise_value"}:
                formatted = fmt._decimal_pct(value)
            else:
                formatted = f"{fmt.ratio(value)}x"
            rows.append({
                "Instrument": borrowing_id,
                "Measure": _CREDIT_MEASURE_LABELS[row.measure],
                "Value": formatted,
            })
    if not rows:
        return None
    return Section("Per-Instrument Coverage", tables.data_table(rows, columns=["Instrument", "Measure", "Value"]))


def _section_covenants(covenants: Any) -> Section | None:
    covenants = fmt._as_pandas(covenants)
    if hasattr(covenants, "columns") and hasattr(covenants, "to_dict"):
        covenants = covenants.to_dict("records")
    if not covenants:
        return None
    records = [row for row in covenants if isinstance(row, dict)]
    if not records:
        return None
    dated = any("date" in record or "as_of" in record for record in records)
    dates = [record.get("date", record.get("as_of")) for record in records]
    if dated and (any(fmt._missing(date) for date in dates) or len({str(date) for date in dates}) != 1):
        raise ValueError("covenant rows must describe one as-of date when dates are supplied")
    rows = []
    for record, date in zip(records, dates, strict=True):
        state = record.get("state")
        passed = record.get("passed")
        if isinstance(state, str) and state != "assessed":
            status = state.replace("_", " ").capitalize()
        elif not fmt._missing(passed):
            status = "Pass" if passed else "Breach"
        else:
            status = record.get("status", "Assessed" if isinstance(state, str) else None)
        missing_metric = record.get("missing_metric")
        rows.append({
            "Date": date,
            "Covenant": record.get("covenant_id", record.get("covenant")),
            "Threshold": record.get("threshold"),
            "Current": record.get("actual_value", record.get("current")),
            "Headroom": record.get("headroom_raw", record.get("headroom")),
            "Status": status,
            "Missing metric": None if fmt._missing(missing_metric) else missing_metric,
        })
    columns = ["Covenant", "Threshold", "Current", "Headroom", "Status"]
    if dated:
        columns.insert(0, "Date")
    if any(row["Missing metric"] is not None for row in rows):
        columns.append("Missing metric")
    return Section(
        "Covenant Compliance",
        tables.data_table(
            rows,
            columns=columns,
            formats={"Threshold": fmt.ratio, "Current": fmt.ratio, "Headroom": fmt.ratio},
            neg_columns={"Headroom"},
        ),
    )


def credit_tearsheet(
    assessment: Any,
    *,
    results: Any = None,
    coverage: Mapping[str, CreditContextReport] | None = None,
    covenants: Any = None,
    title: str | None = None,
    subtitle: str | None = None,
    sections: list[str] | None = None,
    theme: Theme = INSTITUTIONAL,
    generated: dt.date | None = None,
) -> TearSheet:
    """Build a credit-profile :class:`TearSheet`.

    Parameters
    ----------
    assessment : CreditAssessment | dict
        A structured ``credit_assessment`` result (typed or dict) with
        ``leverage_ratio``, ``interest_coverage``, ``free_cash_flow``, ``period``,
        and a ``series`` of per-period points.
    results : StatementResult | str | dict, optional
        Statement results for the EBITDA-build section.
    coverage : Mapping[str, CreditContextReport] | None, optional
        Verified reports keyed by borrowing. Shows elected measures at the
        assessment period, with unavailable reasons and ratio units.
    covenants : StatementCovenantAssessment | ArrowTable | pandas.DataFrame | polars.DataFrame | list[dict], optional
        Verified assessment or tabular covenant results, including the assessment's
        native table, ``reports_table``, ``CovenantEngine.evaluate_series``,
        ``pyarrow.Table``, and other objects exposing ``to_pandas()``. Verified
        assessments display covenant IDs, applicability and missing evidence.
        Plain rows accept ``covenant``, ``threshold``, ``current``, ``headroom``
        and ``status``. If ``date`` or ``as_of`` is supplied, every row must
        identify the same nonmissing date.
    title : str, optional
        Optional main report heading; defaults derive from the assessment.
    subtitle : str, optional
        Optional secondary heading shown below ``title``.
    sections : list[str], optional
        Subset of :data:`ALL_SECTIONS` (default: all).
    theme : Theme
        Visual theme.
    generated : datetime.date, optional
        "Generated" stamp; pass a fixed date for reproducible output.

    Raises:
    ------
    ValueError
        If ``sections`` contains an unknown name, dated covenant rows span
        multiple snapshots or lack dates, or a report ID disagrees with its key.
    TypeError
        If ``assessment`` is neither a typed result nor a dict.

    Returns:
    -------
    TearSheet
        Credit report with KPI values and the selected available sections.

    Examples:
    --------
    >>> from finstack_quant.reporting.credit import credit_tearsheet
    >>> credit_tearsheet({}, sections=[]).title
    'Credit Assessment'
    """
    wanted = _resolve_sections(sections, ALL_SECTIONS)

    asmt: dict[str, Any]
    if _is_native_result(assessment, "finstack_quant.statements_analytics", "CreditAssessment"):
        asmt = {
            "period": assessment.period,
            "leverage_ratio": assessment.leverage_ratio,
            "interest_coverage": assessment.interest_coverage,
            "free_cash_flow": assessment.free_cash_flow,
            "series": [
                {
                    "period": point.period,
                    "leverage_ratio": point.leverage_ratio,
                    "interest_coverage": point.interest_coverage,
                }
                for point in assessment.series
            ],
        }
    else:
        asmt = json_or_dict(assessment, noun="assessment")
    as_of = asmt.get("period")
    view = parse_statement(results) if results is not None else None

    secs = _render_sections(
        wanted,
        {
            "ratios": lambda: _section_ratios(asmt, theme),
            "coverage": lambda: _section_coverage(coverage, as_of),
            "covenants": lambda: _section_covenants(covenants),
            "pl": lambda: _section_pl(view, _EBITDA_BUILD, "EBITDA Build"),
        },
    )

    lev = asmt.get("leverage_ratio")
    cov = asmt.get("interest_coverage")
    fcf = asmt.get("free_cash_flow")
    kpis = [
        KPI("Leverage", f"{fmt.ratio(lev)}x" if lev is not None else "·", ""),
        KPI("Interest Coverage", f"{fmt.ratio(cov)}x" if cov is not None else "·", ""),
        KPI("Free Cash Flow", fmt.money(fcf), fmt.sign_class(fcf)),
        KPI("As Of", str(as_of) if as_of is not None else "·", ""),
    ]

    return TearSheet(
        theme=theme,
        eyebrow="Credit Profile",
        title=title or "Credit Assessment",
        subtitle=subtitle if subtitle is not None else (f"As of {as_of}" if as_of else None),
        meta_lines=view.meta_lines() if view is not None else [],
        kpis=kpis,
        sections=secs,
        generated=generated,
        footer_left=title or "Credit Assessment",
    )
