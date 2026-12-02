"""Deterministic value formatters for rendered reports.

All helpers return display strings; non-finite / missing inputs render as the
em-interpunct placeholder ``"·"`` so tables never show ``nan``.

Examples:
--------
>>> from finstack_quant.reporting.format import money, pct
>>> pct(12.34), money(1250, "USD")
('12.3%', '1,250.00 USD')
"""

from __future__ import annotations

from decimal import Decimal
import html
import math
from numbers import Integral, Real
import sys
from typing import Any, TypeGuard

__all__ = [
    "fmt_date",
    "money",
    "pct",
    "ratio",
    "sign_class",
]

_PLACEHOLDER = "·"


def _escape_html(x: Any) -> str:
    return html.escape(str(x))


def _dates_of(df: Any) -> list[Any]:
    return [ix.date() if hasattr(ix, "date") else ix for ix in df.index]


def _as_pandas(value: Any) -> Any:
    """Convert a table to pandas when it exposes a conversion method."""
    if hasattr(value, "to_pandas") and not hasattr(value, "iterrows"):
        return value.to_pandas()
    return value


def _missing(x: Any) -> bool:
    if x is None:
        return True
    if isinstance(x, Decimal):
        return not x.is_finite()
    if isinstance(x, Real) and not isinstance(x, Integral):
        return not math.isfinite(x)
    pandas = sys.modules.get("pandas")
    return pandas is not None and (x is pandas.NA or x is pandas.NaT)


def _is_number(x: Any) -> TypeGuard[int | float | Decimal]:
    return isinstance(x, (Real, Decimal)) and not isinstance(x, bool) and not _missing(x)


def _money_parts(value: Any) -> tuple[float | None, str | None]:
    """Read a typed Money value or its canonical wire object."""
    if isinstance(value, dict):
        amount, currency = value.get("amount"), value.get("currency")
    else:
        amount = getattr(value, "amount_decimal", None)
        if amount is None:
            amount = getattr(value, "amount", None)
        currency = getattr(value, "currency", None)
    if amount is None or isinstance(amount, bool) or _missing(amount):
        parsed = None
    else:
        try:
            parsed = float(amount)
        except (TypeError, ValueError):
            parsed = None
    if _missing(parsed):
        parsed = None
    return parsed, str(currency) if currency else None


def _decimal_pct(value: Any, dp: int = 1, signed: bool = False) -> str:
    """Format a decimal rate or return as a percentage."""
    if not _is_number(value):
        return _PLACEHOLDER
    return pct(value * 100, dp=dp, signed=signed)


def _tenor_years(label: str) -> float | None:
    """Return a tenor's approximate year fraction when the label is recognized."""
    from finstack_quant.core.dates import Tenor

    try:
        return Tenor.parse(label).to_years_approx()
    except ValueError:
        return None


def pct(x: Any, dp: int = 1, signed: bool = False) -> str:
    """Format a value already expressed in percentage points.

    Parameters
    ----------
    x : Any
        Percentage-point value, such as ``13.2`` for ``13.2%``; missing values
        render as the report placeholder.
    dp : int
        Number of digits after the decimal point; defaults to one.
    signed : bool
        Whether non-negative values receive an explicit ``+`` sign.

    Returns:
    -------
    str
        Percentage-point value with the requested precision and sign convention.

    Notes:
    -----
    This helper does not raise; missing or non-finite inputs render as ``·``.

    Examples:
    --------
    >>> from finstack_quant.reporting.format import pct
    >>> pct(13.25, dp=2, signed=True)
    '+13.25%'
    """
    if not _is_number(x):
        return _PLACEHOLDER
    sign = "+" if (signed and x >= 0) else ""
    return f"{sign}{x:.{dp}f}%"


def ratio(x: Any, dp: int = 2) -> str:
    """Format a unitless ratio such as a Sharpe ratio.

    Parameters
    ----------
    x : Any
        Unitless numeric ratio; missing values render as the report placeholder.
    dp : int
        Number of digits after the decimal point; defaults to two.

    Returns:
    -------
    str
        Unitless ratio rounded to the requested decimal precision.

    Notes:
    -----
    This helper does not raise; missing or non-finite inputs render as ``·``.

    Examples:
    --------
    >>> from finstack_quant.reporting.format import ratio
    >>> ratio(1.234)
    '1.23'
    """
    if not _is_number(x):
        return _PLACEHOLDER
    return f"{x:.{dp}f}"


def money(amount: Any, currency: str | None = None, dp: int = 2) -> str:
    """Format a monetary amount with grouping and an optional currency code.

    Parameters
    ----------
    amount : Any
        Monetary amount in the display currency; missing values use the placeholder.
    currency : str or None
        Optional ISO currency code appended after the formatted amount.
    dp : int
        Number of digits after the decimal point; defaults to two.

    Returns:
    -------
    str
        Grouped amount followed by the currency code when one is supplied.

    Notes:
    -----
    This helper does not raise; missing or non-finite inputs render as ``·``.

    Examples:
    --------
    >>> from finstack_quant.reporting.format import money
    >>> money(1250, "USD")
    '1,250.00 USD'
    """
    if not _is_number(amount):
        return _PLACEHOLDER
    body = f"{amount:,.{dp}f}"
    return f"{body} {currency}" if currency else body


def sign_class(x: Any) -> str:
    """Return a sign CSS class for a numeric value.

    Parameters
    ----------
    x : Any
        Numeric value whose sign selects ``"pos"``, ``"neg"``, or no class.

    Returns:
    -------
    str
        ``"pos"`` for positive values, ``"neg"`` for negative values, otherwise ``""``.

    Notes:
    -----
    This helper does not raise; missing or zero values yield an empty class.

    Examples:
    --------
    >>> from finstack_quant.reporting.format import sign_class
    >>> sign_class(-0.5)
    'neg'
    """
    if not _is_number(x) or x == 0:
        return ""
    return "pos" if x > 0 else "neg"


def fmt_date(d: Any) -> str:
    """Format a date-like object as ``"19 Jun 2026"``.

    Parameters
    ----------
    d : Any
        Date-like object with ``strftime`` or a value convertible to string.

    Returns:
    -------
    str
        Human-readable day, abbreviated month, and four-digit year.

    Notes:
    -----
    This helper does not raise; values without ``strftime`` are converted with ``str``.

    Examples:
    --------
    >>> from datetime import date
    >>> from finstack_quant.reporting.format import fmt_date
    >>> fmt_date(date(2026, 6, 19))
    '19 Jun 2026'
    """
    if _missing(d) or type(d).__name__ == "NaTType":
        return _PLACEHOLDER
    if hasattr(d, "strftime"):
        try:
            return d.strftime("%d %b %Y").lstrip("0").replace(" 0", " ")
        except (TypeError, ValueError, OverflowError):
            return _PLACEHOLDER
    return str(d)
