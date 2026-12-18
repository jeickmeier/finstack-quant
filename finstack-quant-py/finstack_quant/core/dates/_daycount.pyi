"""Stub declarations mirroring ``finstack-quant-py/src/bindings/core/dates/daycount.rs``."""

from __future__ import annotations

import datetime
from typing import Optional, Union
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.dates._tenor import Tenor

# Day-count conventions

class DayCount(_FactoryOnly):
    """
    Day-count convention for year-fraction calculations.

    Immutable, hashable enum-style type with class attributes for each
    supported convention.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.dates import DayCount
    >>> day_count = DayCount.ACT_360
    >>> day_count.year_fraction(datetime.date(2024, 1, 1), datetime.date(2024, 7, 1))
    0.5055555555555555
    """

    ONE_ONE: DayCount
    """One unit per nonempty accrual period, zero for an empty interval; reversed dates raise ValueError."""
    ACT_360: DayCount
    """Actual/360 (money market)."""
    ACT_365F: DayCount
    """Actual/365 Fixed."""
    ACT_365L: DayCount
    """Actual/365L (ISDA coupon-end-year rule).

    Requires the enclosing ``coupon_period`` in ``DayCountContext``; no
    frequency is used. The denominator is 366 exactly when ``coupon_end``'s
    year is a leap year, otherwise 365, for every coupon frequency. This is
    explicitly not ACT/ACT AFB, which uses a different sub-period-splitting
    algorithm.
    """
    NL_365: DayCount
    """NL/365 (Actual/365 No Leap): actual days excluding every February 29
    in ``(start, end]``, divided by 365."""
    THIRTY_360: DayCount
    """Fixed US 30U/360 EOM (QuantLib ``Thirty360.USA``); not 30/360 PSA."""
    THIRTY_360_ISDA: DayCount
    """30/360 ISDA bond basis, ISDA 2006 section 4.16(f) (QuantLib
    ``Thirty360.BondBasis``); no February rule."""
    THIRTY_E_360: DayCount
    """30E/360 (Eurobond Basis), ISDA 2006 section 4.16(g)."""
    THIRTY_E_360_ISDA: DayCount
    """30E/360 ISDA, ISDA 2006 section 4.16(h). Requires an explicit
    ``end_is_termination_date`` in ``DayCountContext``."""
    ACT_ACT: DayCount
    """Actual/Actual (ISDA)."""
    ACT_ACT_ISMA: DayCount
    """Actual/Actual (ICMA/ISMA)."""
    ACT_ACT_AFB: DayCount
    """Actual/Actual AFB (Actual/Actual Euro).

    Walks whole years backwards from the end date (QuantLib
    ``ActualActual::AFB``). A year-step landing on 28 February of a leap
    year is bumped to 29 February. The residual uses denominator 366 if
    29 February lies in ``[start, residual_end)``, else 365. No context
    is required.
    """
    THIRTY_360_IT: DayCount
    """30/360 Italian.

    Day 31 becomes 30, and any February day after the 27th becomes 30
    (QuantLib ``Thirty360::Italian``). Distinct from US 30U/360 EOM and 30E/360.
    """
    BUS_252: DayCount
    """Business/252 (Brazilian market convention)."""

    @classmethod
    def from_name(cls, name: str) -> DayCount:
        """
        Parse a day-count convention from its string name.

        Parameters
        ----------
        name : str
            Convention identifier (e.g. ``"act_360"``, ``"act_365f"``,
            ``"30_360"``, ``"act_act_afb"``, ``"30_360_it"``, ``"bus_252"``).

        Returns
        -------
        DayCount

            Day-count convention for the canonical name, ignoring surrounding
            whitespace and ASCII case. Other spellings are rejected.

        Raises
        ------
        ValueError
            If *name* is not recognised.

        Examples
        --------
        >>> from finstack_quant.core.dates import DayCount
        >>> DayCount.from_name("act_360") == DayCount.ACT_360
        True
        >>> DayCount.from_name("act_act_afb") == DayCount.ACT_ACT_AFB
        True
        >>> DayCount.from_name("30_360_it") == DayCount.THIRTY_360_IT
        True

        """
        ...

    def year_fraction(
        self,
        start: datetime.date | str,
        end: datetime.date | str,
        ctx: Optional[DayCountContext] = None,
    ) -> float:
        """
        Compute the year fraction between two dates.

        Parameters
        ----------
        start : datetime.date | str
            Accrual start (inclusive); ``datetime.date``, ``pandas.Timestamp``
            or ISO ``YYYY-MM-DD`` string.
        end : datetime.date | str
            Accrual end (exclusive); must not precede *start*.
        ctx : DayCountContext | None
            Context for conventions that need one: ``ACT_ACT_ISMA`` reads
            both ``frequency`` (``1M``, ``2M``, ``3M``, ``4M``, ``6M``,
            ``12M``, ``1Y``) and the enclosing unadjusted nominal
            ``coupon_period``, ``ACT_365L`` reads the enclosing contractual
            ``coupon_period`` (partial accrual retains that coupon's
            denominator), and ``BUS_252`` reads ``calendar_id``.

        Returns
        -------
        float
            Non-negative year fraction (``0.0`` when ``start == end``).

        Raises
        ------
        ValueError
            If *start* > *end* or the convention needs context that was not
            supplied. ACT/365L and ACT/ACT ICMA raise if the enclosing
            ``coupon_period`` is missing or the requested dates (equal dates
            included) lie outside that coupon. ICMA also raises if reference
            endpoints do not share one unadjusted nominal month grid of
            ``frequency``.
        KeyError
            If *ctx* names an unknown calendar.

        Examples
        --------
        >>> from finstack_quant.core.dates import DayCount, DayCountContext
        >>> DayCount.ACT_ACT_ISMA.year_fraction(
        ...     "2025-01-15",
        ...     "2025-07-15",
        ...     DayCountContext(frequency="6M", coupon_period=("2025-01-15", "2025-07-15")),
        ... )
        0.5

        """
        ...

    def signed_year_fraction(
        self,
        start: datetime.date | str,
        end: datetime.date | str,
        ctx: Optional[DayCountContext] = None,
    ) -> float:
        """
        Compute the signed year fraction (negative when start > end).

        Parameters
        ----------
        start : datetime.date | str
            Start date.
        end : datetime.date | str
            End date; may precede *start*.
        ctx : DayCountContext | None
            Context for conventions that need one (see ``year_fraction``).

        Returns
        -------
        float
            Signed year fraction.

        Raises
        ------
        ValueError
            If required context is missing.
        KeyError
            If *ctx* names an unknown calendar.

        Examples
        --------
        >>> from finstack_quant.core.dates import DayCount
        >>> DayCount.ACT_360.signed_year_fraction("2024-07-01", "2024-01-01")
        -0.5055555555555555

        """
        ...

    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object) -> bool: ...
    def __ne__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[type[DayCount], str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[type[DayCount], str]]
            ``getattr``, the ``DayCount`` type, and the name of its class constant.
        """
        ...

class DayCountContext:
    """
    Optional context for day-count calculations.

    Certain conventions require additional information:

    - **Bus/252** requires a holiday calendar (resolved by ``calendar_id``).
    - **Act/Act (ISMA)** requires the coupon ``frequency`` and, for
      irregular or mid-coupon accruals, the unadjusted regular reference
      ``coupon_period``.
    - **Act/365L** requires the full enclosing contractual ``coupon_period``,
      including for partial accrual.
    - **30E/360 ISDA** requires an explicit ``end_is_termination_date``
      (``True`` or ``False``) for its end-of-February rule.

    Equality is structural, and instances round-trip through
    :meth:`to_json` / :meth:`from_json` and ``pickle``.

    Parameters
    ----------
    calendar_id : str | None
        Registered calendar id (e.g. ``"target2"``; ``"nyse+gblo"`` joins
        calendars). Resolved on each use, so an unknown id raises
        ``KeyError`` at calculation time.
    frequency : Tenor | str | None
        Coupon frequency for ISMA (``Tenor`` or ``"6M"``).
    bus_basis : int | None
        Custom positive business-day divisor (defaults to 252 when omitted).
    coupon_period : tuple[datetime.date | str, datetime.date | str] | None
        Unadjusted regular ICMA reference period or ACT/365L enclosing
        contractual coupon ``(start, end)``; ``start`` must precede ``end``.
        ICMA endpoints must share the contractual nominal month grid,
        rather than business-day-adjusted payment dates.
    end_is_termination_date : bool | None
        Whether the chronologically later accrual endpoint is the contractual
        termination date. ``None`` (the default) means unspecified, which
        30E/360 ISDA rejects; other conventions ignore it.

    Examples
    --------
    >>> from finstack_quant.core.dates import DayCountContext
    >>> context = DayCountContext("usny", "3M", 252)
    >>> (context.calendar_id, context.frequency.months, context.bus_basis, context.calendar_id)
    ('usny', 3, 252, 'usny')

    """

    def __init__(
        self,
        calendar_id: Optional[str] = None,
        frequency: Union[Tenor, str, None] = None,
        bus_basis: Optional[int] = None,
        coupon_period: Optional[tuple[datetime.date | str, datetime.date | str]] = None,
        end_is_termination_date: Optional[bool] = None,
    ) -> None:
        """
        Create a day-count context.

        Parameters
        ----------
        calendar_id : str | None
            Registered calendar id; not resolved until a calculation runs.
        frequency : Tenor | str | None
            Coupon frequency (``Tenor`` or tenor string such as ``"6M"``).
        bus_basis : int | None
            Custom positive business-day divisor for Bus/252.
        coupon_period : tuple[datetime.date | str, datetime.date | str] | None
            Unadjusted regular ICMA reference period or ACT/365L enclosing
            contractual coupon ``(start, end)``. ICMA validates that both
            endpoints share one nominal month grid at calculation time.
        end_is_termination_date : bool | None
            Whether the later accrual endpoint is the contractual termination
            date; ``None`` means unspecified (30E/360 ISDA then raises
            ``ValueError`` at calculation time).

        Raises
        ------
        TypeError
            If *bus_basis* is boolean or lacks a valid integer index.
        ValueError
            If *coupon_period* is supplied and its start is not before its
            end (validated in Rust), *frequency* does not parse, or
            *bus_basis* is zero.

        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON wire form (strict field names).

        Returns
        -------
        str
            JSON object with ``calendar_id``, ``frequency``, ``bus_basis``,
            ``coupon_period`` (ISO date pair or ``null``) and
            ``end_is_termination_date`` (``true``, ``false`` or ``null``).

        Raises
        ------
        ValueError
            If the context cannot be serialized.

        Examples
        --------
        >>> from finstack_quant.core.dates import DayCountContext
        >>> DayCountContext.from_json(DayCountContext("usny").to_json()).calendar_id
        'usny'
        """
        ...

    @staticmethod
    def from_json(json: str) -> DayCountContext:
        """
        Deserialize from the canonical JSON wire form.

        Parameters
        ----------
        json : str
            JSON produced by :meth:`to_json`.

        Returns
        -------
        DayCountContext
            The reconstructed context.

        Raises
        ------
        ValueError
            If *json* is malformed, has unknown fields, or carries an
            inverted ``coupon_period`` or a zero ``bus_basis``.
        Examples
        --------
        >>> from finstack_quant.core.dates import DayCountContext
        >>> DayCountContext.from_json(DayCountContext("usny").to_json()).calendar_id
        'usny'

        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __ne__(self, other: object) -> bool: ...
    @property
    def calendar_id(self) -> Optional[str]:
        """
        Optional calendar identifier.

        Returns
        -------
        str | None
            Optional calendar identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def frequency(self) -> Optional[Tenor]:
        """
        Optional coupon frequency.

        Returns
        -------
        Tenor | None
            Optional coupon frequency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def bus_basis(self) -> Optional[int]:
        """
        Optional custom business-day divisor.

        Returns
        -------
        int | None
            Optional custom business-day divisor.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def coupon_period(self) -> Optional[tuple[datetime.date, datetime.date]]:
        """
        Optional unadjusted ICMA reference or ACT/365L enclosing coupon
        as ``(start, end)`` dates.

        Returns
        -------
        tuple[datetime.date, datetime.date] | None

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def end_is_termination_date(self) -> Optional[bool]:
        """
        Whether the later accrual endpoint is the termination date.

        Returns
        -------
        bool | None
            ``True`` or ``False`` when supplied; ``None`` when unspecified.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __repr__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class VolatilityClock:
    """
    Calendar and day-count clock mapping option expiry dates to year fractions.

    Encapsulates an evaluation ``reference_date``, a :class:`DayCount`
    convention, and an optional :class:`DayCountContext` so surfaces (such as
    FX delta volatility surfaces) resolve date-based expiries consistently with
    calibration and pricing.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.dates import DayCount, DayCountContext, VolatilityClock
    >>> clock = VolatilityClock(
    ...     datetime.date(2025, 1, 15),
    ...     DayCount.ACT_365F,
    ...     DayCountContext(),
    ... )
    >>> clock.reference_date
    datetime.date(2025, 1, 15)
    >>> assert abs(clock.expiry_time(datetime.date(2026, 1, 15)) - 1.0) < 1e-12
    """

    def __init__(
        self,
        reference_date: datetime.date,
        day_count: DayCount | str,
        context: DayCountContext | None = None,
    ) -> None:
        """
        Construct a volatility expiry clock.

        Parameters
        ----------
        reference_date : datetime.date
            Valuation / reference date where expiry time equals ``0.0``.
        day_count : DayCount | str
            Day-count convention (or its string label) used to convert dates
            into year fractions.
        context : DayCountContext | None, optional
            Day-count calculation context (calendars, frequency, bus basis).
            Defaults to an empty context when ``None``.

        Raises
        ------
        ValueError
            If ``day_count`` or its required context inputs (for example a
            calendar for ``BUS_252``) are invalid.
        TypeError
            If ``reference_date`` or ``day_count`` has an incompatible type.
        """
        ...

    @property
    def reference_date(self) -> datetime.date:
        """
        Reference date where option time-to-expiry is ``0.0``.

        Returns
        -------
        datetime.date
            Valuation / reference date of the clock.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def day_count(self) -> DayCount:
        """
        Day-count convention used to measure expiry times.

        Returns
        -------
        DayCount
            Configured day-count convention.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def context(self) -> DayCountContext:
        """
        Day-count context attached to the clock.

        Returns
        -------
        DayCountContext
            Configured day-count context.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def expiry_time(self, expiry_date: datetime.date) -> float:
        """
        Compute year fraction from ``reference_date`` to ``expiry_date``.

        Parameters
        ----------
        expiry_date : datetime.date
            Option expiry date on or after ``reference_date``.

        Returns
        -------
        float
            Non-negative year fraction computed under the clock's day-count
            convention and context.

        Raises
        ------
        ValueError
            If ``expiry_date < reference_date`` or the day-count calculation
            fails validation.
        KeyError
            If ``context.calendar_id`` is set to an unknown calendar identifier.
        TypeError
            If ``expiry_date`` cannot be converted to a date.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this clock to a canonical JSON string.

        Returns
        -------
        str
            JSON string representing the clock state.

        Raises
        ------
        ValueError
            If the clock cannot be serialized.
        """
        ...

    @staticmethod
    def from_json(json: str) -> VolatilityClock:
        """
        Deserialize a :class:`VolatilityClock` from JSON.

        Parameters
        ----------
        json : str
            JSON payload previously produced by :meth:`to_json`.

        Returns
        -------
        VolatilityClock
            Validated volatility clock instance.

        Raises
        ------
        ValueError
            If the JSON payload is malformed or fails clock validation.

        Examples
        --------
        >>> import datetime
        >>> from finstack_quant.core.dates import DayCount, VolatilityClock
        >>> clock = VolatilityClock(datetime.date(2025, 1, 15), DayCount.ACT_365F)
        >>> VolatilityClock.from_json(clock.to_json()).reference_date
        datetime.date(2025, 1, 15)
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """
        Return pickle reconstruction tuple via :meth:`from_json`.

        Returns
        -------
        tuple[object, tuple[str]]
            Pickling constructor callable and single JSON argument tuple.
        """
        ...

    def __repr__(self) -> str: ...
