"""Stub declarations mirroring ``finstack-quant-py/src/bindings/core/market_data/curves/hazard.rs``."""

from __future__ import annotations

import datetime
from typing import Any, Optional, Sequence, Union
import pandas as pd
import polars as pl
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount
from finstack_quant.core.market_data import DateLike, TimeOrDate
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import HazardCurvePlots

class HazardCurve:
    """
    Credit hazard-rate curve for default-probability modelling.

    Stores piecewise-constant hazard rates ``(t, lambda)`` at strictly positive
    ending times ``t`` in years from ``base_date`` with ``lambda`` as an annual
    default intensity (decimal). Each ``lambda`` applies to the segment *ending*
    at its knot, so ``sp(t) = exp(-integral of lambda)``. Query methods accept a
    year fraction or a date (converted with the curve day count by Rust).

    Examples
    --------
    >>> from finstack_quant.core.market_data import HazardCurve
    >>> curve = HazardCurve(
    ...     "ACME-HZD", "2025-01-01", [(1.0, 0.02), (5.0, 0.03)], recovery_rate=0.4, day_count="act_365f"
    ... )
    >>> assert abs(curve.sp(1.0) - 0.9801986733067553) < 1e-12
    >>> assert abs(curve.conditional_default_prob("2025-01-01", "2026-01-01") - 0.0198013266932447) < 1e-12
    >>> list(zip(curve.knots, curve.hazard_rates, strict=True))
    [(1.0, 0.02), (5.0, 0.03)]

    """

    @staticmethod
    def from_dates(
        id: str,
        base_date: DateLike,
        points: Sequence[tuple[DateLike, float]],
        *,
        day_count: DayCount | str,
        recovery_rate: float,
        calendar_id: str | None = None,
    ) -> HazardCurve:
        """Construct an annual default-intensity curve from dated segment ends.

        Parameters
        ----------
        id : str
            Identifier used in market-data lookups.
        base_date : DateLike
            Date defining zero years on the source clock.
        points : Sequence[tuple[DateLike, float]]
            Strictly increasing segment end dates after the base date. Each intensity applies to the interval ending at its date.
            Annual default intensities as finite nonnegative decimal rates.
        day_count : DayCount or str
            Calendar-to-year-fraction convention such as act_365f.
        recovery_rate : float
            Recovered fraction of par, between zero and one.
        calendar_id : str or None
            Holiday calendar, required for day counts such as bus_252.

        Returns
        -------
        HazardCurve
            Validated curve with the supplied dated pillars.

        Raises
        ------
        TypeError
            Boolean values, including NumPy booleans, are invalid for real numeric inputs.
            If a date or quote has an incompatible Python type.
        ValueError
            If the dated grid, clock, policies or quotes fail validation.

        Examples
        --------
        >>> from finstack_quant.core.market_data import HazardCurve
        >>> curve = HazardCurve.from_dates(
        ...     "CURVE",
        ...     "2025-01-01",
        ...     [("2026-01-01", 0.02)],
        ...     day_count="act_365f",
        ...     recovery_rate=0.4,
        ... )
        >>> assert abs(curve.sp("2026-01-01") - 0.9801986733067553) < 1e-12
        """
        ...

    def __init__(
        self,
        id: str,
        base_date: DateLike,
        knots: Sequence[tuple[float, float]],
        *,
        recovery_rate: float,
        day_count: Union[DayCount, str],
        calendar_id: Optional[str] = None,
        issuer: Optional[str] = None,
        seniority: Optional[str] = None,
        currency: Optional[Union[Currency, str]] = None,
    ) -> None:
        """
        Construct a hazard curve from ``(time_years, hazard_rate)`` knots.

        Parameters
        ----------
        id : str
            Unique curve identifier (e.g. ``"ACME-HZD"``).
        base_date : datetime.date or str
            Valuation date anchoring ``t = 0``.
        knots : Sequence[tuple[float, float]]
            ``(time_years, hazard_rate)`` pairs with strictly positive
            increasing ending times ``t > 0``; hazard rates are annual default
            intensities as decimals (``0.02`` is 2% per year).
        recovery_rate : float
            Recovery on default as a decimal fraction in ``[0, 1]`` (keyword-only).
        day_count : DayCount | str
            Explicit day-count label or object (keyword-only and required).
        calendar_id : str, optional
            Registered holiday calendar of the curve's time axis (required with
            ``day_count="bus_252"``).
        issuer : str, optional
            Issuer name metadata.
        seniority : str, optional
            ``"senior_secured"``, ``"senior"``, ``"subordinated"`` or ``"junior"``.
        currency : Currency or str, optional
            Currency of the protection leg (metadata).

        Raises
        ------
        ValueError
            If a knot has non-positive/non-increasing time or negative/non-finite
            hazard rate, ``recovery_rate`` is outside ``[0, 1]``, ``day_count``
            is invalid or lacks a required calendar, or a label is unknown.
        TypeError
            If ``recovery_rate`` or ``day_count`` is omitted, or a knot or
            ``recovery_rate`` contains a boolean or another nonnumeric value.

        Examples
        --------
        >>> from finstack_quant.core.market_data import HazardCurve
        >>> curve = HazardCurve(
        ...     "ACME-HZD", "2025-01-01", [(1.0, 0.02)], recovery_rate=0.4, day_count="act_365f", seniority="senior"
        ... )
        >>> curve.seniority
        'senior'

        """
        ...

    @staticmethod
    def flat(
        id: str,
        base_date: DateLike,
        hazard_rate: float,
        recovery_rate: float,
        day_count: Union[DayCount, str],
    ) -> HazardCurve:
        """
        Construct a flat (constant-intensity) hazard curve.

        Parameters
        ----------
        id : str
            Unique curve identifier.
        base_date : datetime.date or str
            Valuation date anchoring ``t = 0``.
        hazard_rate : float
            Constant annual default intensity as a decimal (``0.02`` is 2%).
        recovery_rate : float
            Recovery on default as a decimal fraction in ``[0, 1]``.
        day_count : DayCount | str
            Explicit supported curve day-count convention.

        Returns
        -------
        HazardCurve
            Curve with ``sp(t) == exp(-hazard_rate * t)``.

        Raises
        ------
        TypeError
            Boolean values, including NumPy booleans, are invalid for real numeric inputs.
        ValueError
            If ``hazard_rate`` is non-finite or negative, ``recovery_rate``
            is outside ``[0, 1]``, or ``day_count`` is invalid or requires an
            absent calendar.

        Examples
        --------
        >>> from finstack_quant.core.market_data import HazardCurve
        >>> assert (
        ...     abs(HazardCurve.flat("ACME", "2025-01-01", 0.02, 0.4, "act_365f").sp(5.0) - 0.9048374180359595) < 1e-12
        ... )

        """
        ...

    @staticmethod
    def from_survival_probs(
        id: str,
        base_date: DateLike,
        points: Sequence[tuple[float, float]],
        recovery_rate: float,
        day_count: Union[DayCount, str],
    ) -> HazardCurve:
        """
        Construct a hazard curve from survival-probability pillars.

        Parameters
        ----------
        id : str
            Unique curve identifier.
        base_date : datetime.date or str
            Valuation date anchoring ``t = 0``.
        points : Sequence[tuple[float, float]]
            ``(time_years, survival_probability)`` pillars with probabilities
            in ``(0, 1]`` and non-increasing in time. An optional ``t = 0``
            pillar must be ``1.0``; at least one ``t > 0`` pillar is required.
        recovery_rate : float
            Recovery on default as a decimal fraction in ``[0, 1]``.
        day_count : DayCount | str
            Explicit supported curve day-count convention.

        Returns
        -------
        HazardCurve
            Piecewise-constant hazard curve reproducing every pillar exactly.

        Raises
        ------
        TypeError
            Boolean values, including NumPy booleans, are invalid for real numeric inputs.
        ValueError
            If ``points`` is empty or lacks a positive time, a probability is
            outside ``(0, 1]`` or increases with time, ``recovery_rate`` is
            outside ``[0, 1]``, or ``day_count`` is invalid.

        Examples
        --------
        >>> from finstack_quant.core.market_data import HazardCurve
        >>> curve = HazardCurve.from_survival_probs("ACME", "2025-01-01", [(1.0, 0.98), (5.0, 0.90)], 0.4, "act_365f")
        >>> assert abs(curve.sp(5.0) - 0.9) < 1e-12

        """
        ...

    @staticmethod
    def from_json(json: str) -> HazardCurve:
        """
        Deserialize a curve from its canonical JSON wire form.

        Parameters
        ----------
        json : str
            JSON produced by :meth:`to_json`.

        Returns
        -------
        HazardCurve
            The constructed hazard curve, ready for survival-probability queries.

        Raises
        ------
        ValueError
            If the JSON is malformed, has unknown fields, or fails validation.

        Examples
        --------
        >>> from finstack_quant.core.market_data import HazardCurve
        >>> curve = HazardCurve.flat("ACME", "2025-01-01", 0.02, 0.4, "act_365f")
        >>> HazardCurve.from_json(curve.to_json()) == curve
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

    def sp(self, t: TimeOrDate) -> float:
        """
        Survival probability at a year fraction or date.

        Parameters
        ----------
        t : float, datetime.date or str
            Non-negative year fraction from ``base_date``, or a date on or
            after ``base_date`` converted with the curve day count.

        Returns
        -------
        float
            Probability in ``[0, 1]``; ``1.0`` at ``t = 0``.

        Raises
        ------
        ValueError
            If ``t < 0``, ``t`` is non-finite, or a date precedes ``base_date``.
        """
        ...

    def hazard_rate(self, t: TimeOrDate) -> float:
        """
        Instantaneous hazard rate (decimal per year) at a year fraction or date.

        Parameters
        ----------
        t : float, datetime.date or str
            Non-negative year fraction from ``base_date``, or a date on or
            after ``base_date`` converted with the curve day count.

        Returns
        -------
        float
            Hazard rate of the segment containing ``t``.

        Raises
        ------
        ValueError
            If ``t < 0``, ``t`` is non-finite, or a date precedes ``base_date``.
        """
        ...

    def rate_change_table(self, moved: HazardCurve, times: Sequence[float]) -> ArrowTable:
        """
        Tabulate how far ``moved``'s hazard rates sit from this curve's, in basis points.

        Each time is measured from each curve's own base date. The hazard rate
        is the instantaneous default intensity of :meth:`hazard_rate`; it steps
        at the curve knots, so two curves whose knots differ compare rates on
        either side of a step.

        Parameters
        ----------
        moved : HazardCurve
            The curve to compare against this one, for example a refit after a
            spread change or the next day's curve.
        times : Sequence[float]
            Strictly increasing, non-negative times in years on each curve's
            day count.

        Returns
        -------
        ArrowTable
            One row per time with columns ``t`` and ``hazard_rate_change_bp``:
            ``moved`` less this curve, in basis points of annual intensity.

        Raises
        ------
        TypeError
            If ``moved`` is not a :class:`HazardCurve` or a time is not a real number.
        ValueError
            If a time is not finite, non-negative and later than the one before,
            or either curve cannot be evaluated.

        Examples
        --------
        >>> from finstack_quant.core.market_data import HazardCurve
        >>> before = HazardCurve.flat("ACME", "2025-01-15", 0.02, 0.4, "act_365f")
        >>> after = HazardCurve.flat("ACME", "2025-01-15", 0.021, 0.4, "act_365f")
        >>> table = before.rate_change_table(after, [1.0, 5.0]).to_pandas()
        >>> [round(bp, 6) for bp in table["hazard_rate_change_bp"]]
        [10.0, 10.0]
        """
        ...

    def survival_at_dates(self, dates: Sequence[DateLike]) -> list[float]:
        """
        Survival probabilities on several dates.

        Parameters
        ----------
        dates : Sequence[datetime.date or str]
            Target dates; a date on or before ``base_date`` gives ``1.0``.

        Returns
        -------
        list[float]
            One survival probability per input date, in order.

        Raises
        ------
        ValueError
            If any year fraction cannot be computed.
        """
        ...

    def default_prob(self, start: float | DateLike, end: float | DateLike) -> float:
        """
        Probability, seen from the base date, of default in ``[start, end]``: ``sp(start) - sp(end)``.

        Parameters
        ----------
        start : float or datetime.date or str
            Interval start, as years from ``base_date`` or as a date (converted
            with the curve day count).
        end : float or datetime.date or str
            Interval end in the same form as ``start``; must not precede it.

        Returns
        -------
        float
            Default probability as a decimal fraction in [0, 1].

        Raises
        ------
        TypeError
            If the arguments mix a year fraction and a date, or either is
            neither a real number nor a date; booleans are rejected.
        ValueError
            If ``end`` precedes ``start``, a date precedes ``base_date``, or a
            date is malformed.

        Examples
        --------
        >>> from finstack_quant.core.market_data import HazardCurve
        >>> curve = HazardCurve.flat("FLAT", "2025-01-01", 0.02, 0.4, "act_365f")
        >>> round(curve.default_prob(1.0, 2.0), 6), round(curve.default_prob("2026-01-01", "2027-01-01"), 6)
        (0.019409, 0.019409)
        """
        ...

    def conditional_default_prob(self, start: float | DateLike, end: float | DateLike) -> float:
        """Default probability conditional on survival to the start.

        Integrates the piecewise-constant annual hazard directly, preserving
        small probabilities even when unconditional survival has underflowed.
        This query assumes survival to ``start``; it does not determine whether
        an issuer has actually defaulted.

        Parameters
        ----------
        start : float or datetime.date or str
            Conditioning point, as years from ``base_date`` or as a date on or
            after ``base_date`` (converted with the curve day count).
        end : float or datetime.date or str
            End point in the same form as ``start``, not before it. Equal
            points give zero; the final hazard rate extends beyond the last knot.

        Returns
        -------
        float
            Conditional default probability as a decimal fraction in [0, 1].

        Raises
        ------
        ValueError
            If a date is malformed, ``end`` precedes ``start``, a date precedes
            ``base_date``, or the curve day count cannot compute a year fraction.
        TypeError
            If the arguments mix a year fraction and a date, or either is
            neither a real number nor a supported date.
        """
        ...

    def with_recovery_rate(self, recovery_rate: float) -> HazardCurve:
        """
        Copy of this curve with a different recovery-rate metadata value.

        Survival probabilities are unchanged.

        Parameters
        ----------
        recovery_rate : float
            New recovery as a decimal fraction in ``[0, 1]``.

        Returns
        -------
        HazardCurve
            The constructed hazard curve, ready for survival-probability queries.

        Raises
        ------
        TypeError
            Boolean values, including NumPy booleans, are invalid for real numeric inputs.
        ValueError
            If ``recovery_rate`` is outside ``[0, 1]``.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export knots as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``t`` (years) and ``hazard_rate`` (decimal); one row per knot.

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
            Columns ``t`` (years) and ``hazard_rate`` (decimal); one row per knot.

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
    def plot(self) -> HazardCurvePlots:
        """
        Charts of this curve.

        ``curve.plot()`` draws the default intensity of each interval, and
        ``curve.plot.survival()`` the survival probabilities.
        See :class:`~finstack_quant.reporting.accessors.HazardCurvePlots`.

        Returns
        -------
        HazardCurvePlots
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
    def recovery_rate(self) -> float:
        """
        Assumed recovery on the reference obligation.

        Returns
        -------
        float
            Recovery as a decimal fraction of notional (``0.4`` is 40%); loss given default is ``1 - recovery_rate``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def knots(self) -> list[float]:
        """Return the knot coordinates on the curve time axis.

        Returns
        -------
        list[float]
            Years from the base date, in increasing order.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def hazard_rates(self) -> list[float]:
        """Return the hazard intensities at the knots.

        Returns
        -------
        list[float]
            Continuous decimal intensities per year (0.02 is 2% per year).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def day_count(self) -> DayCount:
        """
        Day-count convention converting calendar dates to curve time.

        Returns
        -------
        DayCount
            ISDA day-count convention such as ``DayCount.ACT_365F`` or ``DayCount.ACT_360``.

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
        str or None
            Canonical calendar id (for example ``"brbd"`` on a ``"bus_252"``
            curve), or ``None`` when the day count needs no calendar.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def currency(self) -> Optional[str]:
        """
        Settlement currency recorded for the credit.

        Returns
        -------
        Optional[str]
            ISO-4217 currency code of the protection leg, or ``None`` when the curve carries no currency metadata.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def issuer(self) -> Optional[str]:
        """
        Reference entity the hazard curve describes.

        Returns
        -------
        Optional[str]
            Free-form issuer label used for reporting and curve selection, or ``None`` when unset.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def seniority(self) -> Optional[str]:
        """
        Capital-structure seniority of the reference obligation.

        Returns
        -------
        Optional[str]
            One of ``"senior_secured"``, ``"senior"``, ``"subordinated"`` or ``"junior"``, or ``None`` when unset; it typically drives the recovery assumption.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def hazard_calibration(self) -> Optional[dict[str, Any]]:
        """
        Historical construction record or explicitly transcribed benchmark list.

        ``execution`` is ``"benchmark"`` for transcribed observations or contains
        ``fit`` for a recorded solve. A fit binds the original output, dependency
        states and signed per-unit-notional PV residuals to the producer version.
        History survives transformations. Replay requalifies the source and its
        dependencies before applying a quote shock.

        The dict is the serde form of the Rust ``HazardCalibrationRecipe``, the
        same object found under ``"hazard_calibration"`` in :meth:`to_json`:
        ``hazard_params`` (the hazard step parameters), ``calibration_inputs``
        and ``spread_risk_inputs`` (each entry holds the typed CDS ``quote``
        with its ``pillar_date`` and year-fraction ``pillar_time``) and
        ``calibration_config`` (solver and validation policy of the original
        solve).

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
