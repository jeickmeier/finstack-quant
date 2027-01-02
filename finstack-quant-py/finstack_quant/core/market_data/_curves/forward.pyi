"""Stub declarations mirroring ``finstack-quant-py/src/bindings/core/market_data/curves/forward.rs``."""

from __future__ import annotations

import datetime
from typing import Any, Literal, Optional, Sequence, Union
import pandas as pd
import polars as pl
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.market_data import DateLike, TimeOrDate
from finstack_quant.core.market_data._curves.discount import DiscountCurve
from finstack_quant.core.math import Compounding
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import ForwardCurvePlots

class ForwardCurve:
    """
    Projection-factor curve for one floating-rate index.

    Stores strictly positive projection factors ``P_x(t)`` at knot times in
    years from ``base_date``, with ``P_x(0) = 1``. The growth
    ``P_x(t1) / P_x(t2)`` over an index period drives its projected fixing;
    :meth:`rate_between` converts it to a simple rate on an explicit
    contractual accrual fraction. :meth:`df` accepts a year fraction or a
    date; dates are converted with the curve day count by Rust. Instances are
    immutable; equality compares the canonical JSON wire form.

    Examples
    --------
    >>> import math
    >>> from finstack_quant.core.market_data import ForwardCurve
    >>> curve = ForwardCurve(
    ...     id="USD-SOFR-3M",
    ...     base_date="2025-01-01",
    ...     knots=[(0.0, 1.0), (1.0, math.exp(-0.04))],
    ...     interp="log_linear",
    ...     extrapolation="extend",
    ...     day_count="act_360",
    ...     index_tenor="3M",
    ... )
    >>> assert abs(curve.rate_between(0.0, 0.25, 0.25) - 0.040200668336672234) < 1e-12
    >>> str(curve.index_tenor)
    '3M'

    """

    def __init__(
        self,
        id: str,
        base_date: DateLike,
        knots: Sequence[tuple[float, float]],
        *,
        interp: Literal["linear", "log_linear", "monotone_convex", "cubic_hermite", "piecewise_quadratic_forward"],
        extrapolation: Literal["flat", "extend", "error"],
        day_count: Union[DayCount, str],
        calendar_id: Optional[str] = None,
        index_tenor: Optional[Union[Tenor, str]] = None,
    ) -> None:
        """
        Construct a projection-factor curve from dated knots and explicit conventions.

        Parameters
        ----------
        id : str
            Stable identifier for the projection curve.
        base_date : datetime.date or str
            Date anchoring ``t = 0``, as a date or an ISO-8601 date.
        knots : Sequence[tuple[float, float]]
            Strictly increasing ``(time_years, projection_factor)`` pairs with
            finite, positive factors. A zero-time factor must be one; the
            anchor ``(0.0, 1.0)`` is prepended when absent.
        interp : str
            Interpolation between the knots. Use ``"log_linear"``, ``"linear"``,
            ``"monotone_convex"``, ``"cubic_hermite"`` or
            ``"piecewise_quadratic_forward"``.
        extrapolation : str
            Tail policy ``"flat"``, ``"extend"`` or ``"error"``.
        day_count : DayCount or str
            Day-count convention for converting calendar dates to curve years.
        calendar_id : str, optional
            Registered calendar ID or ``+``-joined union. Required for ``"bus_252"``.
        index_tenor : Tenor or str, optional
            Index accrual tenor, such as ``"3M"``, for term-rate consumers.

        Raises
        ------
        TypeError
            If a key is missing or unknown, an option has the wrong type,
            or a knot contains a boolean or another nonnumeric value.
        ValueError
            If the knots are invalid, a convention label is unknown, or
            the day count requires an omitted holiday calendar.
        KeyError
            If the calendar ID or any member of a calendar union is unknown.
        """
        ...

    @staticmethod
    def flat(id: str, base_date: DateLike, continuous_rate: float, day_count: Union[DayCount, str]) -> ForwardCurve:
        """
        Construct a flat continuously-compounded projection curve.

        Parameters
        ----------
        id : str
            Unique curve identifier.
        base_date : datetime.date or str
            Valuation date anchoring ``t = 0``.
        continuous_rate : float
            Continuously-compounded projection zero rate as a decimal (``0.04`` is 4%).
        day_count : DayCount or str
            Explicit supported day-count convention label or object.

        Returns
        -------
        ForwardCurve
            Log-linear curve through one at time zero and the rounded one-year factor, with
            ``"extend"`` tails and no :attr:`index_tenor`.

        Raises
        ------
        ValueError
            If the rate is non-finite or the day count is invalid or requires a calendar.
        RuntimeError
            If the one-year factor overflows or underflows to zero.
        TypeError
            If ``continuous_rate`` is a Python or NumPy boolean or another
            non-real value.

        Examples
        --------
        >>> from finstack_quant.core.market_data import ForwardCurve
        >>> assert (
        ...     abs(ForwardCurve.flat("USD-SOFR-3M", "2025-01-01", 0.04, "act_360").df(2.0) - 0.9231163463866358)
        ...     < 1e-12
        ... )

        """
        ...

    @staticmethod
    def from_discount_curve(
        id: str,
        discount: DiscountCurve,
        index_tenor: Optional[Union[Tenor, str]] = None,
    ) -> ForwardCurve:
        """
        Promote a discount curve into a projection curve without refitting.

        The forward curve reuses the discount curve's factors, interpolator,
        day count, calendar, tail policy and any retained shock, so
        :meth:`df` matches ``discount.df`` everywhere. Use it for single-curve
        setups where the index projects off the discount curve.

        Parameters
        ----------
        id : str
            Identifier of the resulting forward curve.
        discount : DiscountCurve
            Source curve whose factor state is copied; its calibration recipe
            is dropped.
        index_tenor : Tenor or str, optional
            Accrual tenor of the projected index (for example ``"3M"``);
            ``None`` leaves the curve without index-period metadata.

        Returns
        -------
        ForwardCurve
            Projection curve sharing ``discount``'s factor function.

        Raises
        ------
        ValueError
            If ``index_tenor`` is not a valid tenor label.
        TypeError
            If ``index_tenor`` is neither a ``Tenor`` nor a string.

        Examples
        --------
        >>> from finstack_quant.core.market_data import DiscountCurve, ForwardCurve
        >>> ois = DiscountCurve.flat("USD-OIS", "2025-01-01", 0.04, "act_365f")
        >>> fwd = ForwardCurve.from_discount_curve("USD-SOFR-3M", ois, "3M")
        >>> fwd.df(2.0) == ois.df(2.0)
        True

        """
        ...

    @staticmethod
    def from_zero_rates(
        id: str,
        base_date: DateLike,
        points: Sequence[tuple[float, float]],
        compounding: Compounding | str,
        day_count: Union[DayCount, str],
        interp: Literal["linear", "log_linear", "monotone_convex", "cubic_hermite", "piecewise_quadratic_forward"],
        extrapolation: Literal["flat", "extend", "error"],
    ) -> ForwardCurve:
        """
        Construct a forward curve from zero-rate pillars.

        Parameters
        ----------
        id : str
            Unique curve identifier.
        base_date : datetime.date or str
            Valuation date anchoring ``t = 0``.
        points : Sequence[tuple[float, float]]
            Strictly ascending ``(time_years, zero_rate)`` pillars with rates
            as decimals. A ``(0, 1.0)`` factor anchor is added when no ``t = 0``
            pillar is given.
        compounding : Compounding | str
            ``Compounding`` instance or label (``"continuous"``, ``"simple"``,
            ``"periodic(1)"``, ``"semi_annual"``, ``"quarterly"`` or
            ``"monthly"``).
        day_count : DayCount or str
            Explicit curve day-count convention.
        interp : str
            Explicit interpolation style.
        extrapolation : str
            Explicit tail extrapolation policy (``"flat"``, ``"extend"``, or
            ``"error"``).

        Returns
        -------
        ForwardCurve
            Curve built with the specified explicit conventions.

        Raises
        ------
        TypeError
            Boolean values, including NumPy booleans, are invalid for real numeric inputs.
        ValueError
            If ``points`` is empty, unsorted or non-finite, a label is
            unknown, or projection-factor construction fails.
        RuntimeError
            If a required factor cannot be represented in binary64.

        Examples
        --------
        >>> from finstack_quant.core.market_data import ForwardCurve
        >>> curve = ForwardCurve.from_zero_rates(
        ...     "USD-SOFR-3M",
        ...     "2025-01-01",
        ...     [(1.0, 0.04), (2.0, 0.04)],
        ...     "periodic(1)",
        ...     "act_360",
        ...     "log_linear",
        ...     "extend",
        ... )
        >>> assert abs(curve.df(2.0) - 0.9245562130177514) < 1e-12

        """
        ...

    @staticmethod
    def from_dates(
        id: str,
        base_date: DateLike,
        points: Sequence[tuple[DateLike, float]],
        *,
        day_count: Union[DayCount, str],
        interp: Literal["linear", "log_linear", "monotone_convex", "cubic_hermite", "piecewise_quadratic_forward"],
        extrapolation: Literal["flat", "extend", "error"],
        calendar_id: Optional[str] = None,
    ) -> ForwardCurve:
        """
        Construct a forward curve from dated projection-factor pillars.

        Parameters
        ----------
        id : str
            Unique curve identifier.
        base_date : datetime.date or str
            Valuation date anchoring ``t = 0``.
        points : Sequence[tuple[datetime.date or str, float]]
            Strictly ascending ``(date, projection_factor)`` pillars on or
            after ``base_date`` with strictly positive finite factors.
        day_count : DayCount or str
            Explicit day count used to convert pillar dates to years.
        interp : str
            Explicit interpolation style.
        extrapolation : str
            Explicit tail extrapolation policy (``"flat"``, ``"extend"``, or
            ``"error"``).
        calendar_id : str, optional
            Registered holiday calendar identifier required when ``day_count``
            depends on business days (for example ``"bus_252"``).

        Returns
        -------
        ForwardCurve
            Curve with one pillar per dated point.

        Raises
        ------
        ValueError
            If ``points`` is empty, a pillar precedes ``base_date``, mapped
            pillar times do not strictly increase, or a label or factor is invalid.

        Examples
        --------
        >>> from finstack_quant.core.market_data import ForwardCurve
        >>> curve = ForwardCurve.from_dates(
        ...     "USD-SOFR-3M",
        ...     "2025-01-01",
        ...     [("2026-01-01", 0.96)],
        ...     day_count="act_360",
        ...     interp="log_linear",
        ...     extrapolation="extend",
        ... )
        >>> assert abs(curve.df("2026-01-01") - 0.96) < 1e-12

        """
        ...

    @staticmethod
    def from_json(json: str) -> ForwardCurve:
        """
        Deserialize a curve from its canonical JSON wire form.

        Parameters
        ----------
        json : str
            JSON produced by :meth:`to_json`.

        Returns
        -------
        ForwardCurve
            The validated forward curve.

        Raises
        ------
        ValueError
            If the JSON is malformed, has unknown fields, or fails validation.

        Examples
        --------
        >>> from finstack_quant.core.market_data import ForwardCurve
        >>> curve = ForwardCurve.flat("USD-SOFR-3M", "2025-01-01", 0.04, "act_360")
        >>> ForwardCurve.from_json(curve.to_json()) == curve
        True

        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON wire form.

        Returns
        -------
        str
            Compact JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the curve cannot be serialized.
        """
        ...

    def df(self, t: TimeOrDate) -> float:
        """
        Projection factor ``P_x(t)`` at a year fraction or date.

        Parameters
        ----------
        t : float, datetime.date or str
            Year fraction from ``base_date``, or a date converted with the
            curve day count; times before the base date follow the tail policy.

        Returns
        -------
        float
            Unitless, strictly positive projection factor (``1.0`` at ``t = 0``).

        Raises
        ------
        ValueError
            If ``t`` is non-finite, outside the knots under ``"error"``
            extrapolation, or the date's day-count fraction cannot be computed.
        """
        ...

    def df_between_dates(self, from_date: DateLike, to_date: DateLike) -> float:
        """
        Relative projection factor between two dates: ``P_x(to_date) / P_x(from_date)``.

        Parameters
        ----------
        from_date : datetime.date or str
            Start date.
        to_date : datetime.date or str
            End date; may precede ``from_date`` (the ratio inverts). Returns
            ``1.0`` when both dates coincide.

        Returns
        -------
        float
            Unitless relative projection factor.

        Raises
        ------
        ValueError
            If either date's projection factor cannot be admitted or the ratio overflows.

        Examples
        --------
        >>> from finstack_quant.core.market_data import ForwardCurve
        >>> curve = ForwardCurve.flat("USD-SOFR-3M", "2025-01-01", 0.04, "act_360")
        >>> assert abs(curve.df_between_dates("2025-01-01", "2025-04-01") - 0.9900498337491681) < 1e-12

        """
        ...

    def rate_between(self, t1: float, t2: float, accrual_year_fraction: float) -> float:
        """
        Simple forward rate (decimal) over ``[t1, t2]`` on a contractual accrual fraction.

        Evaluates ``(P_x(t1) / P_x(t2) - 1) / accrual_year_fraction``. The
        interval endpoints are curve times; the accrual fraction is the
        index's own day-count fraction for the same dated period, which may
        differ from ``t2 - t1`` when the index and curve conventions differ.

        Parameters
        ----------
        t1 : float
            Start year fraction from the curve base date using its day count.
        t2 : float
            End year fraction on the same curve basis; must be finite and greater than ``t1``.
        accrual_year_fraction : float
            Strictly positive accrual year fraction of the index period under
            its contractual day count (for example ``91 / 360``).

        Returns
        -------
        float
            Simple forward rate as a decimal, annualized on ``accrual_year_fraction``.

        Raises
        ------
        TypeError
            Boolean values, including NumPy booleans, are invalid for real numeric inputs.
        ValueError
            If the interval is empty, reversed or non-finite, the accrual
            fraction is not finite and positive, or a factor or the rate cannot
            be computed.

        Examples
        --------
        >>> from finstack_quant.core.market_data import ForwardCurve
        >>> curve = ForwardCurve.flat("USD-SOFR-3M", "2025-01-01", 0.04, "act_360")
        >>> assert abs(curve.rate_between(0.0, 0.25, 0.25277777777777777) - 0.03975890275055496) < 1e-12

        """
        ...

    def rate_between_dates(self, start: DateLike, end: DateLike, accrual_year_fraction: float) -> float:
        """
        Simple forward rate (decimal) over ``[start, end]`` on a contractual accrual fraction.

        Parameters
        ----------
        start : datetime.date or str
            Period start date.
        end : datetime.date or str
            Exclusive period end date strictly after ``start``.
        accrual_year_fraction : float
            Strictly positive accrual year fraction of the index period under
            its contractual day count.

        Returns
        -------
        float
            Simple forward rate as a decimal, annualized on ``accrual_year_fraction``.

        Raises
        ------
        TypeError
            Boolean values, including NumPy booleans, are invalid for real numeric inputs.
        ValueError
            If ``end <= start``, mapped coordinates reverse order, ``accrual_year_fraction``
            is not finite and positive, or a factor or the rate cannot be computed.

        Examples
        --------
        >>> from finstack_quant.core.market_data import ForwardCurve
        >>> curve = ForwardCurve.flat("USD-SOFR-3M", "2025-01-01", 0.04, "act_360")
        >>> assert abs(curve.rate_between_dates("2025-01-01", "2025-04-01", 0.25) - 0.040200668336672234) < 1e-12

        """
        ...

    def rate_change_table(
        self,
        moved: ForwardCurve,
        periods: Sequence[tuple[DateLike, DateLike]],
        day_count: DayCount | str,
    ) -> ArrowTable:
        """
        Tabulate the simple forward rates of this curve and ``moved`` over the same periods.

        Both curves use :meth:`rate_between_dates` with the same accrual year
        fraction, so the change is the basis between the two projections over
        each period, for example an index curve against the rates implied by
        the discount curve.

        Parameters
        ----------
        moved : ForwardCurve
            The curve to compare against this one, for example an index
            projection curve or a refit after a quote change.
        periods : Sequence[tuple[datetime.date | str, datetime.date | str]]
            ``(start, end)`` date pairs with ``end`` after ``start``, in the
            order the rows should appear.
        day_count : DayCount | str
            Contractual accrual convention of the index, such as ``"act_360"``;
            each period's year fraction is computed with it.

        Returns
        -------
        ArrowTable
            One row per period with columns ``start``, ``end``, ``rate`` (this
            curve), ``moved_rate`` (simple annual decimal rates) and
            ``rate_change_bp``: ``moved_rate`` less ``rate`` in basis points.

        Raises
        ------
        TypeError
            If ``moved`` is not a :class:`ForwardCurve` or a period is not a
            pair of dates.
        ValueError
            If a period does not end after it starts, the day count is unknown
            or either curve cannot project a period.

        Examples
        --------
        >>> from finstack_quant.core.market_data import ForwardCurve
        >>> ois = ForwardCurve.flat("OIS", "2025-01-02", 0.04, "act_365f")
        >>> sofr = ForwardCurve.flat("SOFR", "2025-01-02", 0.05, "act_365f")
        >>> table = ois.rate_change_table(sofr, [("2025-01-02", "2026-01-02")], "act_365f").to_pandas()
        >>> round(float(table["rate_change_bp"].iloc[0]), 6)
        104.603222
        """
        ...

    def instantaneous_forward(self, t: float) -> float:
        """
        Instantaneous projection forward ``-P_x'(t) / P_x(t)`` at a year fraction.

        Parameters
        ----------
        t : float
            Curve time in years from ``base_date``; at a knot a one-sided
            derivative of the interpolator is used.

        Returns
        -------
        float
            Continuously-compounded instantaneous forward rate as a decimal.

        Raises
        ------
        TypeError
            Boolean values, including NumPy booleans, are invalid for real numeric inputs.
        ValueError
            If ``t`` is non-finite, the factor at ``t`` cannot be evaluated, or
            the derivative overflows.

        Examples
        --------
        >>> from finstack_quant.core.market_data import ForwardCurve
        >>> curve = ForwardCurve.flat("USD-SOFR-3M", "2025-01-01", 0.04, "act_360")
        >>> assert abs(curve.instantaneous_forward(3.0) - 0.04) < 1e-12

        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export knots as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``t`` (years) and ``factor`` (projection factor); one row
            per knot, ascending.

        Raises
        ------
        ValueError
            If the underlying Arrow record batch cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export knots as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            Columns ``t`` (years) and ``factor`` (projection factor); one row
            per knot, ascending.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export knots as a ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per knot constructed via the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export knots as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Zero-copy table built through the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    @property
    def plot(self) -> ForwardCurvePlots:
        """
        Charts of this curve.

        ``curve.plot()`` draws instantaneous forward rates.
        See :class:`~finstack_quant.reporting.accessors.ForwardCurvePlots`.

        Returns
        -------
        ForwardCurvePlots
            Chart helper bound to this curve.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def id(self) -> str:
        """
        Identifier this curve is registered and looked up under.

        Returns
        -------
        str
            The curve id supplied at construction (for example ``"USD-OIS"``); market-data containers key on it exactly.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def base_date(self) -> datetime.date:
        """
        Valuation date the curve's time axis is measured from.

        Returns
        -------
        datetime.date
            The base date; a year fraction ``t`` on this curve means ``t`` years after this date under :attr:`day_count`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def index_tenor(self) -> Optional[Tenor]:
        """
        Accrual tenor of the projected index.

        Returns
        -------
        Optional[Tenor]
            The index tenor (for example ``3M``), or ``None`` when the curve
            carries no index-period metadata.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def bucket_times(self) -> list[float]:
        """
        Locate zero-rate shock buckets on the complete original source grid.

        Returns
        -------
        list[float]
            Strictly increasing source year fractions minus the conditioning
            reference's source time. Past pillars have negative coordinates.
            A zero coordinate can shape interpolation but cannot receive an
            exact zero-rate shock. A conditioned reporting grid may include a
            synthetic origin or omit expired pillars.

        Raises
        ------
        ValueError
            If the translated source coordinates lose strict ordering.
        """
        ...

    @property
    def knots(self) -> list[float]:
        """
        Pillar times the curve is defined on.

        Returns
        -------
        list[float]
            Strictly ascending year fractions measured from ``base_date``,
            starting at ``0.0``; interpolation happens between neighbouring entries.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def factors(self) -> list[float]:
        """
        Projection factors at the curve pillars.

        Returns
        -------
        list[float]
            One strictly positive factor ``P_x(t)`` per knot, ``1.0`` at ``t = 0``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def day_count(self) -> DayCount:
        """
        Day-count convention converting calendar dates to curve time.

        Returns
        -------
        DayCount
            ISDA day-count convention such as ``DayCount.ACT_360`` or ``DayCount.ACT_365F``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def calendar_id(self) -> Optional[str]:
        """
        Registered holiday calendar of the curve's time axis.

        Returns
        -------
        Optional[str]
            Canonical calendar id (for example ``"brbd"`` on a ``"bus_252"``
            curve), or ``None`` when the day count needs no calendar.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def interp_style(self) -> str:
        """
        Interpolation scheme used between pillars.

        Returns
        -------
        str
            Style label such as ``"log_linear"`` or ``"monotone_convex"``, fixing how values between knots are produced.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def extrapolation(self) -> str:
        """
        Policy applied beyond the first and last pillar.

        Returns
        -------
        str
            Policy label such as ``"extend"``, ``"flat"`` or ``"error"``; it governs queries outside the knot range.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def rate_calibration(self) -> Optional[dict[str, Any]]:
        """
        Historical construction record or explicitly transcribed benchmark list.

        ``execution`` is ``"benchmark"`` for transcribed observations or contains
        ``fit`` for a recorded solve. A fit binds the original output, dependency
        states and signed per-unit-notional PV residuals to the producer version.
        History survives transformations. Replay requalifies the source and its
        dependencies before applying a quote shock.

        The dict is the serde form of the Rust ``RateCalibrationRecipe``, the
        same object found under ``"rate_calibration"`` in :meth:`to_json`:
        ``currency``, ``method`` (bootstrap or global solve), ``curve_day_count``,
        ``ois_compounding``, ``role`` (discount, or projection with its linked
        discount curve id) and ``quotes``, the complete typed quote set with
        rates and spreads as decimals and futures as prices.

        Returns
        -------
        Optional[dict[str, Any]]
            The recipe, or ``None`` for a curve that was built directly rather than
            produced by a calibration step.

        Raises
        ------
        ValueError
            If the recipe cannot be converted to Python objects.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
    def __repr__(self) -> str: ...
    def _repr_html_(self) -> Optional[str]: ...
