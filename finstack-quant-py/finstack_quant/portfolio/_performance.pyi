"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/performance.rs``."""

from __future__ import annotations

from collections.abc import Sequence
import datetime
from typing import Any
import numpy as np
import numpy.typing as npt
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant._wire.portfolio import TwrrPeriod

class LinkedReturn(_FactoryOnly):
    """
    Result of geometrically linking TWRR sub-period returns.

    Returned by :func:`twrr_linked`. For horizons below one year
    :attr:`annualised` mirrors :attr:`cumulative` (GIPS 2020 reports such
    horizons cumulatively).

    Examples
    --------
    >>> from finstack_quant.portfolio import twrr_linked
    >>> result = twrr_linked([0.05, 0.03], horizon_years=1.0)
    >>> abs(result.cumulative - 0.0815) < 1e-15, result.num_periods
    (True, 2)
    """

    @property
    def cumulative(self) -> float:
        """
        Cumulative return over the full horizon.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def annualised(self) -> float:
        """
        Annualised return; mirrors ``cumulative`` below one year.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def is_annualised(self) -> bool:
        """
        Whether :attr:`annualised` was annualised over the horizon.

        Returns
        -------
        bool
            ``True`` when ``horizon_years`` was at least one year; ``False``
            for shorter or non-positive horizons, where :attr:`annualised`
            mirrors :attr:`cumulative` (GIPS 2020 reports them cumulatively).

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def num_periods(self) -> int:
        """
        Number of sub-periods that were linked.

        Returns
        -------
        int
            The stored count from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Single-row :class:`~finstack_quant.core.table.ArrowTable` view of the linked return.

        Columns: ``cumulative``, ``annualised``, ``is_annualised``, ``num_periods``. The schema is pinned, so an empty result keeps the
        same dtypes as a populated one.

        Returns
        -------
        ArrowTable
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Single-row pandas ``DataFrame`` view of the linked return.

        Returns
        -------
        pd.DataFrame
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Single-row Polars ``DataFrame`` view of the linked return.

        Returns
        -------
        pl.DataFrame
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Single-row ``pyarrow.Table`` view of the linked return.

        Returns
        -------
        pyarrow.Table
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """
        Serialize this result to canonical JSON.

        Returns
        -------
        str
            Canonical JSON representation, suitable for a matching
            :meth:`from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> LinkedReturn:
        """
        Deserialize a ``LinkedReturn`` from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical payload produced by :meth:`to_json` or the paired
            ``*_json`` wire function.

        Returns
        -------
        LinkedReturn
            Validated instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or does not match the serialized
            ``LinkedReturn`` schema.

        Examples
        --------
        >>> from finstack_quant.portfolio import LinkedReturn
        >>> doc = '{"cumulative": 0.0815, "annualised": 0.0815, "is_annualised": true, "num_periods": 2}'
        >>> LinkedReturn.from_json(doc).num_periods
        2
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

def twrr_modified_dietz(period: TwrrPeriod) -> float:
    """
    Compute a Modified-Dietz TWRR sub-period return.

    Parameters
    ----------
    period : TwrrPeriod
        ``TwrrPeriod`` as a dict: ``beginning_market_value``,
        ``ending_market_value`` and optional ``cashflows: [{amount,
        fraction_of_period_remaining}]`` (omitted means no flows). A positive
        ``amount`` is a contribution into the portfolio; the fraction, in
        ``[0, 1]``, is the share of the period remaining after the flow.
        Unknown keys are rejected. The same input the WASM
        ``twrrModifiedDietz`` takes.

    Returns
    -------
    float
        Sub-period time-weighted return as a decimal.

    Raises
    ------
    ValueError
        If the period is malformed or has unknown keys, a cashflow weight lies
        outside ``[0, 1]``, or the Dietz denominator is non-positive.

    Examples
    --------
    >>> from finstack_quant.portfolio import twrr_modified_dietz
    >>> twrr_modified_dietz({"beginning_market_value": 100.0, "ending_market_value": 110.0})
    0.1
    >>> value = twrr_modified_dietz({
    ...     "beginning_market_value": 100.0,
    ...     "ending_market_value": 110.0,
    ...     "cashflows": [{"amount": 5.0, "fraction_of_period_remaining": 0.5}],
    ... })
    >>> abs(value - 0.04878048780487805) < 1e-15
    True
    """
    ...

def twrr_linked(
    returns: Sequence[float] | npt.NDArray[np.float64] | pd.Series | pl.Series | pd.DataFrame | pl.DataFrame | Any,
    horizon_years: float,
) -> LinkedReturn:
    """
    Geometrically link TWRR sub-period returns over a horizon.

    Parameters
    ----------
    returns : Sequence[float] | numpy.ndarray | pandas.Series | polars.Series | pandas.DataFrame | polars.DataFrame | Any
        Sub-period decimal returns supplied as a sequence, 1-D NumPy array,
        ``pandas.Series``, ``polars.Series``, or single-column DataFrame /
        Arrow table (e.g. from Modified Dietz).
    horizon_years : float
        Full elapsed horizon in 365-day calendar years; must be finite.
        Horizons of at least one year are annualized; shorter ones, including
        zero and negative values, are reported cumulatively.

    Returns
    -------
    LinkedReturn
        Typed result with ``cumulative``, ``annualised``,
        ``is_annualised`` and ``num_periods``; use serialize with ``to_json()`` for the wire string.

    Raises
    ------
    ValueError
        If ``returns`` is malformed, ``horizon_years`` is NaN or
        infinite, any sub-period return is non-finite or at most -1, or the
        compounded growth factor is non-positive.

    Examples
    --------
    >>> from finstack_quant.portfolio import twrr_linked
    >>> result = twrr_linked([0.05, 0.03], horizon_years=1.0)
    >>> abs(result.cumulative - 0.0815) < 1e-12
    True
    """
    ...

def mwr_xirr(
    cashflows: Sequence[tuple[datetime.date | str, float]]
    | Sequence[dict[str, Any]]
    | pd.Series
    | pd.DataFrame
    | pl.DataFrame
    | Any,
) -> float:
    """
    Compute the money-weighted return (XIRR, Act/365F) from dated cashflows.

    Binds Rust ``mwr_xirr``.

    Parameters
    ----------
    cashflows : sequence[tuple[date, float]] | sequence[dict] | pandas.Series | pandas.DataFrame | polars.DataFrame | Any
        Dated flows from the investor's cash account: contributions negative,
        terminal value / distributions positive. Accepts ``(date, amount)``
        pairs (dates as ``datetime.date``, timestamps, ``numpy.datetime64``, or
        ISO strings), dicts with ``date`` and ``amount`` keys, a date-indexed
        ``pandas.Series``, or a DataFrame or Arrow table with ``date`` and
        ``amount`` columns (or a date-indexed pandas DataFrame with an
        ``amount`` column). Dates are sorted and equal-date flows netted;
        remaining nonzero flows must change sign exactly once.

    Returns
    -------
    float
        Unique internal rate of return as a finite decimal annualized rate
        greater than -1, using Act/365F year fractions.

    Raises
    ------
    ValueError
        If the flows are malformed, have fewer than two nonzero net dates,
        do not have exactly one net sign change, or no sufficiently accurate
        finite return greater than -1 can be found. Nonconventional cashflows
        are rejected even if a solver could find one of their possible roots.
    TypeError
        If an item in a sequence of cashflow pairs is not a tuple or its
        amount is not numeric.
    RuntimeError
        If the numerical solver fails to converge within the valid return bracket.

    Examples
    --------
    >>> import datetime as dt
    >>> from finstack_quant.portfolio import mwr_xirr
    >>> abs(mwr_xirr([(dt.date(2025, 1, 1), -100.0), (dt.date(2026, 1, 1), 110.0)]) - 0.1) < 1e-10
    True
    >>> value = mwr_xirr([{"date": "2025-01-01", "amount": -100.0}, {"date": "2026-01-01", "amount": 110.0}])
    >>> abs(value - 0.1) < 1e-10
    True
    """
    ...
