"""Instrument tear sheet: render a priced valuations.ValuationResult as HTML.

Pure formatter — reads the already-priced ``result`` (scalar metrics incl.
``bucketed_*::curve::tenor`` composite keys, covenants), reads native metadata,
and renders the optional ``cashflows`` DataFrame and
``definition`` dict. It never prices.

Examples:
--------
>>> from finstack_quant.reporting.instrument import instrument_tearsheet
>>> instrument_tearsheet({"schema": "finstack_quant.instrument/1"})
Traceback (most recent call last):
...
TypeError: instrument_tearsheet requires a precomputed ValuationResult
"""

from __future__ import annotations

import datetime as dt
import html
import json
from typing import TYPE_CHECKING, Any

from . import charts, format as fmt, tables
from .document import KPI, Section, TearSheet, _resolve_sections
from .statements_common import _is_native_result, _native_as_of
from .theme import INSTITUTIONAL, Theme

if TYPE_CHECKING:
    from finstack_quant.valuations.instruments import InstrumentCashflowEnvelope

__all__ = [
    "ALL_SECTIONS",
    "instrument_tearsheet",
]


def _parse_result(result: Any) -> dict[str, Any]:
    """Read native provenance or a provider's wire metadata and covenant rows."""
    doc: dict[str, Any]
    if _is_native_result(result, "finstack_quant.valuations", "ValuationResult"):
        doc = {"as_of": _native_as_of(result), "meta": result.meta}
    else:
        doc = json.loads(result.to_json())
    meta = doc.get("meta") or {}
    return {
        "as_of": doc.get("as_of"),
        "numeric_mode": meta.get("numeric_mode"),
        "fx_policy": meta.get("fx_policy_applied"),
        "covenants": doc.get("covenants"),
    }


def _bucketed_series(result: Any, prefix: str) -> tuple[list[str], list[float], str]:
    """Buckets of a composite metric exactly as Rust reports them.

    Reads ``result.metric_series(prefix)``: Rust decodes the composite keys, so
    nothing is re-parsed, summed or filtered here. When every bucket ends in a
    tenor (key-rate DV01/CS01), bars are ordered by the Rust ``Tenor`` year
    fraction, as the portfolio tear sheet does; otherwise (an expiry-by-strike
    vega grid) the Rust order is kept. When every bucket shares its first
    coordinate (one curve or surface), that coordinate becomes the caption and
    bars are labelled by the remaining coordinates.
    """
    series = [(list(components), float(value)) for components, value in result.metric_series(prefix) if components]
    if not series:
        return [], [], ""
    years = [fmt._tenor_years(components[-1]) for components, _ in series]
    if all(y is not None for y in years):
        series = [item for _, item in sorted(zip(years, series, strict=True), key=lambda pair: pair[0])]
    firsts = {components[0] for components, _ in series}
    if len(firsts) == 1 and all(len(components) > 1 for components, _ in series):
        caption = next(iter(firsts))
        labels = [" · ".join(components[1:]) for components, _ in series]
    else:
        caption = ""
        labels = [" · ".join(components) for components, _ in series]
    return labels, [value for _, value in series], caption


def _money_str(value: Any) -> str:
    """Format a wire Money amount or an unlabelled numeric term."""
    if isinstance(value, dict):
        amount, currency = fmt._money_parts(value)
        return fmt.money(amount, currency, dp=0)
    return fmt.money(value, dp=0)


# metric_id -> display label. Only the label text lives here: each value is
# formatted from the unit family Rust reports for it
# (``ValuationResult.metric_units()``); ids without a label are humanized.
_METRIC_LABELS: dict[str, str] = {
    "dirty_price": "Dirty Price",
    "clean_price": "Clean Price",
    "accrued": "Accrued",
    "ytm": "Yield to Maturity",
    "ytw": "Yield to Worst",
    "z_spread": "Z-Spread",
    "oas": "OAS",
    "i_spread": "I-Spread",
    "asw_par": "ASW (par)",
    "discount_margin": "Discount Margin",
    "duration_mod": "Mod. Duration",
    "duration_mac": "Mac. Duration",
    "convexity": "Convexity",
    "spread_duration": "Spread Duration",
    "dv01": "DV01",
    "pv01": "PV01",
    "par_rate": "Par Rate",
    "annuity": "Annuity",
    "pv_fixed": "Fixed Leg PV",
    "pv_float": "Float Leg PV",
    "par_spread": "Par Spread",
    "risky_pv01": "Risky PV01",
    "risky_annuity": "Risky Annuity",
    "protection_leg_pv": "Protection Leg PV",
    "premium_leg_pv": "Premium Leg PV",
    "cs01": "CS01",
    "jump_to_default": "Jump-to-Default",
    "expected_loss": "Expected Loss",
    "default01": "Default01",
    "recovery01": "Recovery01",
    "delta": "Delta",
    "gamma": "Gamma",
    "vega": "Vega",
    "theta": "Theta",
    "rho": "Rho",
    "implied_vol": "Implied Vol",
    "vanna": "Vanna",
    "volga": "Volga",
    "charm": "Charm",
}


# Desk display convention: spreads that Rust reports as ``decimal`` are shown
# in basis points. This only rescales a value whose unit Rust already
# classified as decimal; any other unit is formatted by its own family.
_DECIMAL_AS_BP = frozenset({"z_spread", "oas", "i_spread", "asw_par", "asw_market", "discount_margin"})


def _humanize(metric_id: str) -> str:
    return metric_id.replace("_", " ").title()


def _fmt_value(metric_id: str, unit: str, v: float) -> str:
    """Format one value by its Rust ``MetricUnit`` wire name."""
    if unit == "currency":
        return fmt.money(v, dp=0)
    if unit == "decimal" and metric_id in _DECIMAL_AS_BP:
        return f"{v * 10000.0:,.0f} bp"
    if unit == "decimal":
        return fmt._decimal_pct(v, dp=2)
    if unit == "percent":
        return fmt.pct(v, dp=2)
    if unit == "basis_points":
        return f"{v:,.0f} bp"
    # years, dimensionless and unknown (custom) values are plain numbers.
    return fmt.ratio(v, dp=2)


def _metric_cell(metric_id: str, v: float | None, units: dict[str, str]) -> tuple[str, str, str]:
    """Return (label, formatted_value, css_class) for one metric.

    ``units`` is ``result.metric_units()``: the Rust unit family per key.
    Currency amounts carry the P&L sign class.
    """
    label = _METRIC_LABELS.get(metric_id, _humanize(metric_id))
    if v is None:
        return (label, "·", "")
    unit = units.get(metric_id, "unknown")
    return (label, _fmt_value(metric_id, unit, float(v)), fmt.sign_class(v) if unit == "currency" else "")


def _frequency_str(frequency: dict[str, Any]) -> str:
    if not frequency:
        return ""
    count, unit = frequency.get("count"), frequency.get("unit", "")
    mapping = {
        ("6", "months"): "Semi-annual",
        ("3", "months"): "Quarterly",
        ("12", "months"): "Annual",
        ("1", "months"): "Monthly",
    }
    return mapping.get((str(count), unit), f"{count} {unit}")


# Per-type definition extraction: (column label not shown; just grouped kv rows).
def _definition_terms(definition: dict[str, Any]) -> list[list[tuple[str, str]]]:
    """Return up to three columns of (label, value) rows describing the instrument."""
    spec = definition.get("spec", {})
    itype = definition.get("type", "")
    if itype == "bond":
        cf = spec.get("cashflow_spec") or {}
        fixed = cf.get("fixed") or {}
        floating = (cf.get("floating") or {}).get("rate") or {}
        coupon = fmt._PLACEHOLDER
        if fixed:
            rate = fixed.get("rate")
            if rate is not None and not fmt._missing(rate):
                coupon = f"{fmt._decimal_pct(float(rate), dp=3)} Fixed"
            frequency = fixed.get("frequency", {})
            day_count = fixed.get("day_count", "")
        else:
            spread = floating.get("spread_bp")
            forward_curve = floating.get("forward_curve_id")
            if forward_curve is not None and not fmt._missing(spread):
                coupon = f"{forward_curve} + {spread}bp"
            frequency = floating.get("reset_frequency", {})
            day_count = floating.get("day_count", "")
        return [
            [("Notional", _money_str(spec.get("notional"))), ("Coupon", coupon), ("Issuer", spec.get("id", ""))],
            [
                ("Issue Date", spec.get("issue_date", "")),
                ("Maturity", spec.get("maturity", "")),
                ("Frequency", _frequency_str(frequency)),
                ("Day Count", day_count),
            ],
            [
                ("Discount Curve", spec.get("discount_curve_id", "")),
                ("Credit Curve", spec.get("credit_curve_id") or "—"),
                ("Callable", "Yes" if spec.get("call_put") else "No"),
            ],
        ]
    if itype == "credit_default_swap":
        prem, prot = spec.get("premium_leg", {}), spec.get("protection_leg", {})
        coupon_bp = prem.get("coupon_bp")
        recovery = prot.get("recovery_rate")
        return [
            [
                ("Reference", spec.get("id", "")),
                ("Notional", _money_str(spec.get("notional"))),
                ("Side", str(spec.get("side", ""))),
            ],
            [
                ("Running Coupon", fmt._PLACEHOLDER if fmt._missing(coupon_bp) else f"{coupon_bp} bp"),
                ("Effective", prem.get("start", "")),
                ("Maturity", prem.get("end", "")),
                ("Frequency", _frequency_str(prem.get("frequency", {}))),
            ],
            [
                ("Recovery", fmt._PLACEHOLDER if fmt._missing(recovery) else fmt._decimal_pct(float(recovery), dp=0)),
                ("Credit Curve", prot.get("credit_curve_id", "")),
                ("Doc Clause", str(spec.get("doc_clause") or "—")),
            ],
        ]
    if itype == "equity_option":
        strike = spec.get("strike")
        quantity = spec.get("quantity")
        return [
            [
                ("Underlying", spec.get("underlying_ticker", "")),
                ("Option Type", str(spec.get("option_type", ""))),
                ("Exercise", str(spec.get("exercise_style", ""))),
            ],
            [
                ("Strike", fmt.money(None if fmt._missing(strike) else float(strike))),
                ("Expiry", spec.get("expiry", "")),
                ("Settlement", str(spec.get("settlement", ""))),
            ],
            [
                ("Vol Surface", spec.get("vol_surface_id", "")),
                ("Discount Curve", spec.get("discount_curve_id", "")),
                (
                    "Quantity",
                    fmt.money(None if fmt._missing(quantity) else float(quantity), spec.get("currency"), dp=0),
                ),
            ],
        ]
    # generic: flatten scalar spec fields into up to three columns
    rows: list[tuple[str, str]] = []
    for k, v in spec.items():
        if isinstance(v, dict) and "amount" in v:
            rows.append((_humanize(k), _money_str(v)))
        elif isinstance(v, (str, int, float)) and not isinstance(v, bool):
            rows.append((_humanize(k), str(v)))
    cols: list[list[tuple[str, str]]] = [[], [], []]
    for i, kv in enumerate(rows[:18]):
        cols[i % 3].append(kv)
    return cols


def _cashflow_blocks(
    df: Any,
    envelope: InstrumentCashflowEnvelope | None = None,
    *,
    include_ladder: bool = True,
) -> tuple[dict[str, list[tuple[str, float, float, float]]], list[dict[str, Any]]]:
    """Read the schedule and, when requested, Rust annual totals."""
    schedule: list[dict[str, Any]] = []
    grouped: dict[str, tuple[list[Any], list[str], list[float], list[float]]] = {}
    for _, r in df.iterrows():
        currency = r.get("currency")
        if not isinstance(currency, str) or not currency:
            raise ValueError("cashflow rows require an explicit currency")
        d = r["date"]
        kind = str(r.get("kind", ""))
        amount = r.get("amount")
        native_pv = r.get("native_pv", r.get("pv"))
        amt = None if fmt._missing(amount) else float(amount)
        pv = None if fmt._missing(native_pv) else float(native_pv)
        if include_ladder and envelope is None:
            if amt is None or pv is None:
                raise ValueError(f"cashflow ladder requires an amount and native PV for {currency} on {d}")
            dates, kinds, amounts, pvs = grouped.setdefault(currency, ([], [], [], []))
            dates.append(d)
            kinds.append(kind)
            amounts.append(amt)
            pvs.append(pv)
        rate = r.get("rate")
        discount_factor = r.get("discount_factor")
        schedule.append({
            "Date": fmt.fmt_date(d),
            "Currency": currency,
            "Kind": kind,
            "Amount": fmt.money(amt, currency, dp=0),
            "Rate": "—" if fmt._missing(rate) else fmt._decimal_pct(float(rate), dp=3),
            "DF": "—" if fmt._missing(discount_factor) else fmt.ratio(float(discount_factor), dp=4),
            "PV": fmt.money(pv, currency, dp=0),
        })
    if not include_ladder:
        return {}, schedule
    if envelope is None:
        from finstack_quant.cashflows.aggregation import calendar_year_ladder

        ladders = {
            currency: [
                (str(year), coupon / 1e6, principal / 1e6, pv / 1e6)
                for year, coupon, principal, pv in calendar_year_ladder(*columns)
            ]
            for currency, columns in grouped.items()
        }
    else:
        ladders = {
            ladder["currency"]: [
                (str(row["year"]), row["non_principal"] / 1e6, row["principal"] / 1e6, row["pv"] / 1e6)
                for row in ladder["rows"]
            ]
            for ladder in envelope.calendar_year_ladder_by_currency()
        }
    return ladders, schedule


# Task 6: Assembly — instrument_tearsheet public API

ALL_SECTIONS = ["definition", "valuation", "survival", "keyrate", "payoff", "cashflows", "schedule", "covenants"]

# Headline KPI metric ids per type (label comes from _metric_cell).
# Reconciliation: "default_probability" replaced with "default01" for CDS.
_KPI_METRICS: dict[str, list[str]] = {
    "bond": ["dirty_price", "ytm", "duration_mod", "dv01"],
    "credit_default_swap": ["par_spread", "cs01", "jump_to_default", "default01"],
    "equity_option": ["delta", "vega", "gamma", "theta"],
}

# Analytics column groupings per type: list of groups of metric_ids.
# Reconciliation: "default_probability" replaced with "default01" for CDS;
#                 "g_spread" left out of bond: it errors unless the bond names a
#                 government curve.
_ANALYTICS_GROUPS: dict[str, list[list[str]]] = {
    "bond": [
        ["clean_price", "dirty_price", "accrued"],
        ["ytm", "ytw", "z_spread", "oas", "i_spread", "asw_par"],
        ["dv01", "duration_mod", "duration_mac", "convexity", "spread_duration"],
    ],
    "credit_default_swap": [
        ["protection_leg_pv", "premium_leg_pv", "risky_annuity"],
        ["par_spread", "risky_pv01", "default01"],
        ["cs01", "expected_loss", "jump_to_default", "recovery01"],
    ],
    "equity_option": [
        ["implied_vol"],
        ["delta", "gamma", "vega", "theta"],
        ["rho", "vanna", "volga", "charm"],
    ],
}


def _kpis(result: Any, itype: str) -> list[KPI]:
    units = result.metric_units()
    ids = _KPI_METRICS.get(itype)
    if not ids:
        # generic: PV + first three present non-composite metrics
        cells: list[tuple[str, str, str]] = [("PV", fmt.money(result.price, result.currency, dp=0), "")]
        count = 0
        for mid in result.metrics:
            if "::" in mid:
                continue
            cells.append(_metric_cell(mid, result.get_metric(mid), units))
            count += 1
            if count == 3:
                break
        return [KPI(lbl, val, cls) for lbl, val, cls in cells]
    out = []
    for mid in ids:
        lbl, val, cls = _metric_cell(mid, result.get_metric(mid), units)
        out.append(KPI(lbl, val, cls))
    return out


def _analytics_section(result: Any, itype: str) -> Section:
    units = result.metric_units()
    groups = _ANALYTICS_GROUPS.get(itype)
    if not groups:
        # generic: one column of every present non-composite metric
        present = [(m, result.get_metric(m)) for m in result.metrics if "::" not in m]
        rows = [_metric_cell(m, v, units) for m, v in present]
        cols_html = "".join(tables.kv_table([(lbl, val, cls) for lbl, val, cls in rows[i::3]]) for i in range(3))
        return Section("Valuation & Analytics", f'<div class="statgrid">{cols_html}</div>')
    cols_html = ""
    for group in groups:
        rows = [_metric_cell(m, result.get_metric(m), units) for m in group if result.get_metric(m) is not None]
        cols_html += tables.kv_table([(lbl, val, cls) for lbl, val, cls in rows])
    return Section("Valuation & Analytics", f'<div class="statgrid">{cols_html}</div>')


def _definition_section(definition: Any) -> Section | None:
    if definition is None:
        return None
    cols = _definition_terms(definition)
    cols_html = "".join(tables.kv_table([(k, v, "") for k, v in col]) for col in cols if col)
    return Section("Definition", f'<div class="statgrid">{cols_html}</div>')


def _keyrate_section(result: Any, itype: str, theme: Theme) -> Section | None:
    if itype == "credit_default_swap":
        prefix = "bucketed_cs01"
    elif itype == "equity_option":
        prefix = "bucketed_vega"
    else:
        prefix = "bucketed_dv01"
    labels, vals, caption = _bucketed_series(result, prefix)
    if not labels:
        return None
    title_map = {"bucketed_cs01": "Bucketed CS01", "bucketed_vega": "Bucketed Vega"}
    title = title_map.get(prefix, "Key-Rate (Bucketed) DV01")
    chart = charts.bar_chart(labels, vals, theme=theme, y_pct=False, height=175)
    sub = f'<p class="sub">{html.escape(caption)}</p>' if caption else ""
    return Section(title, sub + chart)


def _cashflow_sections(
    frame: Any, envelope: InstrumentCashflowEnvelope | None, theme: Theme, wanted: list[str]
) -> dict[str, list[Section]]:
    if frame is None:
        return {}
    by_currency, schedule = _cashflow_blocks(frame, envelope, include_ladder="cashflows" in wanted)
    ladders = []
    for currency, ladder in by_currency.items():
        periods = [p for p, _, _, _ in ladder]
        coupon = [c for _, c, _, _ in ladder]
        principal = [pr for _, _, pr, _ in ladder]
        pv = [p for _, _, _, p in ladder]
        ladders.append(
            Section(
                f"Cashflow Ladder · {currency}",
                charts.cashflow_ladder(periods, coupon, principal, theme=theme, pv=pv),
                subtitle=f"Amounts in {currency} millions.",
            )
        )
    sections = {"cashflows": ladders}
    if schedule and "schedule" in wanted:
        columns = ["Date", "Currency", "Kind", "Amount", "Rate", "DF", "PV"]
        sections["schedule"] = [
            Section("Cashflow Schedule", tables.scroll(tables.data_table(schedule, columns=columns)))
        ]
    return sections


def _payoff_section(definition: Any, theme: Theme) -> Section | None:
    if definition is None:
        return None
    if definition.get("type") != "equity_option":
        return None
    spec = definition.get("spec", {})
    strike_term = spec.get("strike")
    option_type = spec.get("option_type")
    if fmt._missing(strike_term) or option_type is None:
        return None
    strike = float(strike_term)
    kind = str(option_type).lower()
    if kind not in {"call", "put"}:
        raise ValueError("expiry payoff requires an option type of call or put")

    from finstack_quant.models import vanilla_expiry_payoff

    spots = [strike * (0.6 + 0.04 * i) for i in range(21)]  # 0.6K .. 1.4K
    payoff = [vanilla_expiry_payoff(s, strike, kind == "call") for s in spots]
    return Section(
        "Payoff at Expiry",
        charts.line_chart(
            spots,
            payoff,
            theme=theme,
            x_numeric=True,
            zero=True,
            color=theme.ink,
            fill=charts.rgba(theme.accent, 0.12),
            area=True,
        ),
    )


def _survival_section(df: Any, theme: Theme) -> Section | None:
    if df is None or "survival_probability" not in getattr(df, "columns", []):
        return None
    points = [
        (date, float(value) * 100)
        for date, value in zip(df["date"], df["survival_probability"], strict=True)
        if not fmt._missing(value)
    ]
    if not points:
        return None
    dates, probabilities = zip(*points, strict=True)
    return Section(
        "Survival Probability",
        charts.line_chart(
            list(dates),
            list(probabilities),
            theme=theme,
            y_pct=True,
            ymin=min(probabilities) - 2,
            ymax=100,
            color=theme.ink,
            area=True,
        ),
    )


def _covenants_section(parsed: dict[str, Any]) -> Section | None:
    cov = parsed.get("covenants")
    if not cov:
        return None
    rows = []
    for cid, c in cov.items():
        rows.append({
            "Covenant": cid,
            "Type": c.get("covenant_type", ""),
            "Actual": fmt.ratio(c.get("actual_value"), dp=2) if c.get("actual_value") is not None else "·",
            "Threshold": fmt.ratio(c.get("threshold"), dp=2) if c.get("threshold") is not None else "·",
            "Headroom": fmt.ratio(c.get("headroom"), dp=2) if c.get("headroom") is not None else "·",
            "Status": "PASS" if c.get("passed") else "BREACH",
        })
    cols = ["Covenant", "Type", "Actual", "Threshold", "Headroom", "Status"]
    return Section("Covenants", tables.data_table(rows, columns=cols))


def _build_sections(
    result: Any,
    cashflow_frame: Any,
    cashflow_envelope: InstrumentCashflowEnvelope | None,
    definition: Any,
    parsed: dict[str, Any],
    itype: str,
    wanted: list[str],
    theme: Theme,
) -> list[Section]:
    """Dispatch section builders and collect the ordered list of Section objects."""
    builders = {
        "definition": lambda: _definition_section(definition),
        "valuation": lambda: _analytics_section(result, itype),
        "survival": lambda: _survival_section(cashflow_frame, theme),
        "keyrate": lambda: _keyrate_section(result, itype, theme),
        "payoff": lambda: _payoff_section(definition, theme),
        "covenants": lambda: _covenants_section(parsed),
    }
    cashflow_sections: dict[str, list[Section]] | None = None
    sections: list[Section] = []
    for name in dict.fromkeys(wanted):
        if name in {"cashflows", "schedule"}:
            if cashflow_sections is None:
                cashflow_sections = _cashflow_sections(cashflow_frame, cashflow_envelope, theme, wanted)
            sections.extend(cashflow_sections.get(name, []))
        elif (section := builders[name]()) is not None:
            sections.append(section)
    return sections


def instrument_tearsheet(
    result: Any,
    *,
    cashflows: Any = None,
    definition: Any = None,
    title: str | None = None,
    subtitle: str | None = None,
    sections: list[str] | None = None,
    theme: Theme = INSTITUTIONAL,
    generated: dt.date | None = None,
) -> TearSheet:
    """Render an instrument tear sheet.

    ``result`` must be an already-priced ``valuations.ValuationResult``. Pricing,
    metric selection, and cashflow generation belong to the valuations layer;
    this function only renders their outputs.

    Parameters
    ----------
    result : Any
        Precomputed valuation result to render.
    cashflows : Any
        Optional InstrumentCashflowEnvelope, cashflow DataFrame, or ladder and
        frame pair. Each row must give its currency. The ladder and schedule
        show PV in the row currency, using ``native_pv`` when supplied. A frame
        with only ``pv`` must provide that value in the row currency. A chart
        built from tabular cashflows requires an amount and native PV on every
        row. The schedule can display placeholders for unavailable values.
    definition : dict or None
        Optional instrument definition (the ``instrument`` object of an
        envelope: ``{"type": ..., "spec": {...}}``) used to enrich the
        rendered sheet. Load JSON text with ``json.loads`` first.
    title : str or None
        Optional main report heading; ``None`` uses the instrument identifier.
    subtitle : str or None
        Optional secondary heading; ``None`` derives type, currency, and date.
    sections : list[str] or None
        Optional subset in the desired display order; ``None`` uses the default order.
    theme : Theme
        Report palette and typography used for the rendered tear sheet.
    generated : datetime.date or None
        Optional generated date; supply a fixed date for reproducible output.

    Returns:
    -------
    TearSheet
        Instrument report with headline value, requested sections, and available metrics.

    Raises:
    ------
    ValueError
        If a section name is unknown, a cashflow row lacks an explicit currency,
        tabular data lacks an amount or native PV required for the cashflow
        chart, or an equity option payoff has invalid terms.
    TypeError
        If ``result`` is a string or mapping instead of a precomputed
        valuation result, or cashflows cannot supply a DataFrame.
    AttributeError
        If a requested definition or payoff section receives a definition that
        is not a mapping (a string included: it is not read as JSON text).

    Examples:
    --------
    >>> import json
    >>> from finstack_quant.reporting.instrument import instrument_tearsheet
    >>> from finstack_quant.valuations import ValuationResult
    >>> rounding = {
    ...     "mode": "bankers",
    ...     "ingest_scale_by_currency": {},
    ...     "output_scale_by_currency": {},
    ...     "tolerances": {"generic_epsilon": 1e-10},
    ...     "version": 1,
    ... }
    >>> payload = {
    ...     "schema_version": 1,
    ...     "instrument_id": "TEST",
    ...     "as_of": "2026-06-19",
    ...     "value": {"amount": "100", "currency": "USD"},
    ...     "measures": {},
    ...     "meta": {
    ...         "numeric_mode": "f64",
    ...         "rounding": rounding,
    ...         "fx_policy_applied": None,
    ...         "timestamp": "2026-06-20T12:19:44Z",
    ...         "version": "0.11.0",
    ...     },
    ... }
    >>> result = ValuationResult.from_json(json.dumps(payload))
    >>> instrument_tearsheet(result, sections=[]).title
    'TEST'
    """
    if isinstance(result, (str, dict)):
        raise TypeError("instrument_tearsheet requires a precomputed ValuationResult")
    wanted = _resolve_sections(sections, ALL_SECTIONS, valid_label="valid")

    parsed = _parse_result(result)
    itype = definition.get("type", "") if isinstance(definition, dict) else ""

    frame = cashflows[1] if isinstance(cashflows, tuple) and len(cashflows) == 2 else cashflows
    envelope = None
    if frame is not None:
        from finstack_quant.valuations.instruments import InstrumentCashflowEnvelope

        envelope = frame if isinstance(frame, InstrumentCashflowEnvelope) else None
        frame = fmt._as_pandas(frame)
    if frame is not None and not hasattr(frame, "iterrows"):
        raise TypeError("cashflows must supply a DataFrame")

    secs = _build_sections(result, frame, envelope, definition, parsed, itype, wanted, theme)

    as_of = parsed.get("as_of") or ""
    type_label = itype.replace("_", " ").title() if itype else "Instrument"
    meta_lines = [f"Numeric: {parsed.get('numeric_mode') or '—'}"]
    if parsed.get("fx_policy"):
        meta_lines.append(f"FX: {parsed['fx_policy']}")
    return TearSheet(
        theme=theme,
        eyebrow="Instrument Valuation",
        title=title or result.instrument_id,
        subtitle=subtitle if subtitle is not None else f"{type_label} · {result.currency} · As of {as_of}",
        meta_lines=meta_lines,
        kpis=_kpis(result, itype),
        sections=secs,
        generated=generated,
        footer_left=result.instrument_id,
    )
