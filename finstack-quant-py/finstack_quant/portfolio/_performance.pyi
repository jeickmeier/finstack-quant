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
    Result of geometrically linking TWRR sub-period returns over a valuation-date grid.

    Returned by :func:`twrr_linked`. For horizons before the first calendar
    anniversary of ``start``, :attr:`annualised` is ``None`` and
    :attr:`is_annualised` is ``False`` (GIPS 2020 reports such horizons
    cumulatively).

    Examples
    --------
    >>> from finstack_quant.portfolio import twrr_linked
    >>> result = twrr_linked([0.05, 0.03], ["2024-01-01", "2024-07-01", "2025-01-01"])
    >>> (round(result.cumulative, 4), result.is_annualised, result.num_periods)
    (0.0815, True, 2)
    """

    @property
    def start(self) -> datetime.date:
        """
        Opening valuation date of the linked return sequence.

        Returns
        -------
        datetime.date
            The stored start date from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def end(self) -> datetime.date:
        """
        Closing valuation date of the linked return sequence.

        Returns
        -------
        datetime.date
            The stored end date from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def cumulative(self) -> float:
        """
        Cumulative return over ``[start, end]``.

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
    def annualised(self) -> float | None:
        """
        Annualised return under ACT/365F, or ``None`` before the first calendar anniversary.

        Returns
        -------
        float | None
            Annualised decimal return when :attr:`is_annualised` is ``True``, else ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def is_annualised(self) -> bool:
        """
        Whether :attr:`annualised` is populated over ``[start, end]``.

        Returns
        -------
        bool
            ``True`` when ``end`` reaches or passes the first calendar
            anniversary of ``start``; ``False`` for shorter horizons (where
            :attr:`annualised` is ``None``).

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def terminal_loss(self) -> bool:
        """
        Whether the return sequence ended with a terminal ``-100%`` sub-period.

        Returns
        -------
        bool
            ``True`` when the final sub-period return was exactly ``-1.0``.
            Positive remaining wealth can also yield a displayed cumulative
            or annualised return of ``-1.0``, with this flag still ``False``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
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

        Columns: ``start``, ``end``, ``cumulative``, ``annualised``,
        ``is_annualised``, ``terminal_loss``, ``num_periods``. The schema is
        pinned, so an empty result keeps the same dtypes as a populated one.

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
        >>> doc = '{"start":"2024-01-01","end":"2025-01-01","cumulative":0.0815,"annualised":0.081268,"is_annualised":true,"terminal_loss":false,"num_periods":2}'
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
        ``TwrrPeriod`` as a dict: ``start`` and ``end`` dates,
        ``beginning_market_value``, ``ending_market_value`` and optional
        ``cashflows: [{date, amount}]`` (omitted means no flows). A positive
        ``amount`` is a contribution into the portfolio. Each flow, dated
        within ``(start, end]`` (the opening value already includes start-date activity), is weighted by the calendar days from its
        date to ``end`` over the days of the period.
        Unknown keys are rejected. The same input the WASM
        ``twrrModifiedDietz`` takes.

    Returns
    -------
    float
        Sub-period time-weighted return as a decimal.

    Raises
    ------
    PortfolioError
        A ``ValueError`` subclass raised if ``end`` is not after ``start``, a
        cashflow is dated outside the period, the Dietz denominator is
        non-positive, the return is below ``-1``, or an exact loss has nonzero
        closing value.
    ValueError
        If the period is malformed or has unknown keys.
    RuntimeError
        If a partial loss rounds to ``-1`` or a nonzero return cannot be
        represented as a finite nonzero scalar.

    Examples
    --------
    >>> from finstack_quant.portfolio import twrr_modified_dietz
    >>> twrr_modified_dietz({
    ...     "start": "2024-01-01",
    ...     "end": "2024-01-11",
    ...     "beginning_market_value": 100.0,
    ...     "ending_market_value": 110.0,
    ... })
    0.1
    >>> twrr_modified_dietz({
    ...     "start": "2024-01-01",
    ...     "end": "2024-01-11",
    ...     "beginning_market_value": 100.0,
    ...     "ending_market_value": 110.0,
    ...     "cashflows": [{"date": "2024-01-06", "amount": 5.0}],
    ... }) == 5.0 / 102.5
    True
    """
    ...

def twrr_linked(
    returns: Sequence[float] | npt.NDArray[np.float64] | pd.Series | pl.Series | pd.DataFrame | pl.DataFrame | Any,
    valuation_dates: Sequence[datetime.date | str] | Any,
) -> LinkedReturn:
    """
    Geometrically link TWRR sub-period returns over a contiguous valuation-date grid.

    Parameters
    ----------
    returns : Sequence[float] | numpy.ndarray | pandas.Series | polars.Series | pandas.DataFrame | polars.DataFrame | Any
        Nonempty sub-period decimal returns supplied as a sequence, 1-D NumPy
        array, ``pandas.Series``, ``polars.Series``, or single-column DataFrame
        / Arrow table (``r > -1``, with exact ``-1.0`` admitted only in the
        final sub-period).
    valuation_dates : Sequence[datetime.date | str] | Any
        Strictly increasing sequence of boundary dates spanning ``returns``
        (``len(valuation_dates) == len(returns) + 1``). Annualised ACT/365F
        return is populated only from the first calendar anniversary of the
        start date.

    Returns
    -------
    LinkedReturn
        Typed result with ``start``, ``end``, ``cumulative``, ``annualised``,
        ``is_annualised``, ``terminal_loss``, and ``num_periods``; call
        ``to_json()`` for the canonical wire string.

    Raises
    ------
    PortfolioError
        A ``ValueError`` subclass raised if ``returns`` is empty or
        ``valuation_dates`` has the wrong length or is not strictly increasing.
    ValueError
        If ``returns`` is malformed, or any sub-period return is invalid or
        non-final ``-1.0``.
    RuntimeError
        If compounded or annualised growth overflows, or a nonzero
        annualised return underflows to zero.
    TypeError
        If ``valuation_dates`` is not a sequence of date-like objects or ISO strings.

    Examples
    --------
    >>> from finstack_quant.portfolio import twrr_linked
    >>> result = twrr_linked([0.05, 0.03], ["2021-01-01", "2022-01-01", "2023-01-01"])
    >>> round(result.cumulative, 4)
    0.0815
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
        remaining nonzero flows need both signs and may change sign any number
        of times (for example a withdrawal followed by a subscription).

    Returns
    -------
    float
        Internal rate of return as a finite decimal annualized rate greater
        than -1, using Act/365F year fractions: the unique root, or the root
        closest to zero (smallest absolute rate) when the flows have several.

    Raises
    ------
    ValueError
        If the flows are malformed, have fewer than two nonzero net dates,
        have net flows of one sign only, no rate solves them (the net present
        value never changes sign for returns above -1), or no sufficiently
        accurate finite return greater than -1 can be found.
    TypeError
        If an item in a sequence of cashflow pairs is not a tuple or its
        amount is not numeric.
    RuntimeError
        If the numerical solver fails to converge within the valid return bracket.

    Examples
    --------
    >>> import datetime as dt
    >>> from finstack_quant.portfolio import mwr_xirr
    >>> round(mwr_xirr([(dt.date(2025, 1, 1), -100.0), (dt.date(2026, 1, 1), 110.0)]), 6)
    0.1
    >>> round(mwr_xirr([{"date": "2025-01-01", "amount": -100.0}, {"date": "2026-01-01", "amount": 110.0}]), 6)
    0.1
    """
    ...

def mwr_xirr_from_period(period: TwrrPeriod) -> float:
    """
    Compute the investors' money-weighted return (XIRR, Act/365F) of one period
    written from the portfolio's books.

    Binds Rust ``mwr_xirr_from_period``. Takes the same period as
    :func:`twrr_modified_dietz`: the beginning market value is paid in at
    ``start``, each external flow is paid in (contribution) or taken out
    (withdrawal) on its date, and the ending market value is taken out at
    ``end`` as if the investors cashed out. The signs are flipped here, so the
    period's ``cashflows`` keep the Dietz convention.

    Parameters
    ----------
    period : TwrrPeriod
        ``start`` and ``end`` dates, ``beginning_market_value`` and
        ``ending_market_value`` (same currency, major units) and optional
        ``cashflows``: ``{"date", "amount"}`` records dated within
        ``(start, end]``, positive for a contribution into the portfolio and
        negative for a withdrawal.

    Returns
    -------
    float
        Annualized internal rate of return as a decimal greater than -1,
        using Act/365F year fractions; the root closest to zero when the flows
        have several.

    Raises
    ------
    PortfolioError
        A ``ValueError`` subclass raised if ``end`` is not after ``start`` or a
        flow is dated outside ``(start, end]``.
    ValueError
        If the period is malformed or no rate solves the investor flows.
    RuntimeError
        If the numerical solver fails to converge within the valid return bracket.

    Examples
    --------
    >>> from finstack_quant.portfolio import mwr_xirr_from_period
    >>> period = {
    ...     "start": "2023-01-01",
    ...     "end": "2024-01-01",
    ...     "beginning_market_value": 100.0,
    ...     "ending_market_value": 110.0,
    ... }
    >>> round(mwr_xirr_from_period(period), 6)
    0.1
    """
    ...
