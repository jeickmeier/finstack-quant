"""Stub declarations mirroring ``finstack-quant-py/src/bindings/cashflows/builder/specs/coupon.rs``."""

from __future__ import annotations

import datetime
from decimal import Decimal
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.types import Bps, Rate
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.table import ArrowTable
from finstack_quant.cashflows.builder._specs.schedule import ScheduleParams

class CouponType(_FactoryOnly):
    """
    Coupon settlement type: cash, PIK, or an explicit cash/PIK split.

    Immutable, hashable enum-style type. Class attributes ``CASH`` and
    ``PIK`` are singletons for the fieldless variants; :meth:`split`
    constructs the data-carrying ``Split`` variant.

    Capitalized interest is rounded once, half-even, to 12 decimal places. A
    split pays the exact remainder of the coupon in cash.

    Examples
    --------
    >>> from finstack_quant.cashflows.builder import CouponType
    >>> CouponType.CASH != CouponType.PIK
    True
    """

    CASH: CouponType
    """100% paid in cash."""
    PIK: CouponType
    """100% capitalized into principal."""

    @staticmethod
    def split(cash_fraction: Decimal | float | str) -> CouponType:
        """
        Split settlement with one exact cash fraction.

        Parameters
        ----------
        cash_fraction : decimal.Decimal | float | str
            Fraction of the coupon paid in cash, in ``[0, 1]``.
            PIK receives the complement before capitalization rounding.

        Returns
        -------
        CouponType
            A ``Split`` coupon type with the validated cash fraction.

        Raises
        ------
        TypeError
            If the cash fraction is not a ``Decimal``, ``float``, ``int`` or
            numeric ``str``.
        ValueError
            If the cash fraction cannot be represented as a finite
            ``Decimal`` or lies outside ``[0, 1]``.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.cashflows.builder import CouponType
        >>> CouponType.split(Decimal("0.5")) is not None
        True
        """
        ...

    @property
    def cash_fraction(self) -> Decimal:
        """
        Cash fraction: ``1`` for CASH, ``0`` for PIK, the split value otherwise.

        Returns
        -------
        Decimal
            Cash fraction: ``1`` for CASH, ``0`` for PIK, the split value otherwise.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def pik_fraction(self) -> Decimal:
        """
        The exact complement of the cash share before rounding.

        Returns
        -------
        Decimal
            The exact complement of the cash share before rounding.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """Encode how coupon settlement is divided between cash and PIK.

        Returns
        -------
        str
            Compact JSON with the unit settlement label or a split variant
            whose cash share is an exact decimal string.

        Notes
        -----
        This method does not raise for a constructed value.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CouponType:
        """Restore the coupon settlement type from the canonical JSON variant.

        Parameters
        ----------
        json : str
            A cash or PIK label, or a wire variant giving the cash share
            as an exact decimal string.

        Returns
        -------
        CouponType
            The validated settlement election.

        Raises
        ------
        ValueError
            If JSON is malformed or the settlement type or decimal fractions cannot be decoded.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import CouponType
        >>> CouponType.from_json(CouponType.CASH.to_json()) == CouponType.CASH
        True
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the pickle reconstruction callable and its wire input.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's ``from_json`` function and a tuple holding the serialized value.

        Notes
        -----
        This method does not raise for a constructed value.
        """
        ...

class FixedCouponSpec:
    """
    Fixed-rate coupon specification.

    Combines the coupon quote, settlement behavior, and schedule
    conventions required to emit a fixed-rate leg.

    Examples
    --------
    >>> from decimal import Decimal
    >>> from finstack_quant.cashflows.builder import FixedCouponSpec, ScheduleParams
    >>> from finstack_quant.core.dates import Tenor
    >>> params = ScheduleParams(
    ...     stub="short_front",
    ...     grid="natural",
    ...     adjust_accrual_dates=False,
    ...     frequency=Tenor.parse("6M"),
    ...     day_count="30_360",
    ...     calendar_id="weekends_only",
    ...     business_day_convention="modified_following",
    ... )
    >>> from finstack_quant.cashflows.builder import CouponType
    >>> spec = FixedCouponSpec(rate=Decimal("0.05"), schedule=params, coupon_type=CouponType.CASH)
    >>> spec.rate
    Decimal('0.05')
    """

    def __init__(
        self,
        rate: Decimal | float,
        schedule: ScheduleParams,
        coupon_type: CouponType,
    ) -> None:
        """
        Construct a fixed-rate coupon specification.

        Parameters
        ----------
        rate : decimal.Decimal | float
            Annual coupon rate as a decimal (``0.05`` for 5%).
        schedule : ScheduleParams
            Accrual and payment schedule conventions.
        coupon_type : CouponType
            Explicit cash, PIK or split settlement.

        Raises
        ------
        ValueError
            If *rate* is not representable as a finite decimal value.
        """
        ...

    @property
    def rate(self) -> Decimal:
        """
        Annual coupon rate in decimal terms (``0.05`` is 5%).

        Returns
        -------
        decimal.Decimal
            The coupon rate as an exact decimal (e.g. ``Decimal("0.05")``).

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def schedule(self) -> ScheduleParams:
        """
        Accrual and payment schedule conventions.

        Returns
        -------
        ScheduleParams
            The schedule-generation parameters for this coupon.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def coupon_type(self) -> CouponType:
        """
        Cash / PIK / split settlement.

        Returns
        -------
        CouponType
            Cash / PIK / split settlement.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON wire form.

        Returns
        -------
        str
            Strict-serde JSON document; round-trips through :meth:`from_json`.

        Raises
        ------
        ValueError
            If a field cannot be represented in JSON (non-finite float).

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import FixedCouponSpec, ScheduleParams
        >>> from finstack_quant.core.dates import Tenor
        >>> params = ScheduleParams(
        ...     stub="short_front",
        ...     grid="natural",
        ...     adjust_accrual_dates=False,
        ...     frequency=Tenor.parse("3M"),
        ...     day_count="act_360",
        ...     calendar_id="weekends_only",
        ...     business_day_convention="modified_following",
        ... )
        >>> from finstack_quant.cashflows.builder import CouponType
        >>> isinstance(FixedCouponSpec(0.05, params, coupon_type=CouponType.CASH).to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> FixedCouponSpec:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        FixedCouponSpec
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import FixedCouponSpec, ScheduleParams
        >>> from finstack_quant.core.dates import Tenor
        >>> params = ScheduleParams(
        ...     stub="short_front",
        ...     grid="natural",
        ...     adjust_accrual_dates=False,
        ...     frequency=Tenor.parse("3M"),
        ...     day_count="act_360",
        ...     calendar_id="weekends_only",
        ...     business_day_convention="modified_following",
        ... )
        >>> from finstack_quant.cashflows.builder import CouponType
        >>> value = FixedCouponSpec(0.05, params, coupon_type=CouponType.CASH)
        >>> FixedCouponSpec.from_json(value.to_json()).to_json() == value.to_json()
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Pickle support via the JSON wire form (``from_json``, ``(to_json(),)``).

        Returns
        -------
        tuple
            ``(from_json, (json,))`` reconstructor pair.

        Raises
        ------
        ValueError
            If the value holds a non-finite float that JSON cannot carry.
        """
        ...

class FloatingCouponSpec:
    """
    Floating coupon specification composing a :class:`FloatingRateSpec`.

    Combines a floating-rate index specification with coupon settlement
    behavior and schedule conventions.

    Examples
    --------
    >>> from decimal import Decimal
    >>> from finstack_quant.cashflows.builder import (
    ...     FloatingCouponSpec,
    ...     FloatingRateSpec,
    ...     ScheduleParams,
    ... )
    >>> from finstack_quant.core.dates import Tenor
    >>> rate_spec = FloatingRateSpec(
    ...     index_id="USD-SOFR-3M",
    ...     forward_curve_id="USD-SOFR-3M",
    ...     spread_bp=Decimal("200"),
    ...     gearing="1",
    ...     gearing_includes_spread=True,
    ...     reset_lag_days=2,
    ...     compounding="simple",
    ... )
    >>> params = ScheduleParams(
    ...     stub="short_front",
    ...     grid="natural",
    ...     adjust_accrual_dates=False,
    ...     frequency=Tenor.parse("3M"),
    ...     day_count="act_360",
    ...     calendar_id="weekends_only",
    ...     business_day_convention="modified_following",
    ... )
    >>> from finstack_quant.cashflows.builder import CouponType
    >>> spec = FloatingCouponSpec(rate_spec, params, coupon_type=CouponType.CASH)
    >>> spec.rate_spec.forward_curve_id
    'USD-SOFR-3M'
    """

    def __init__(
        self,
        rate_spec: FloatingRateSpec,
        schedule: ScheduleParams,
        coupon_type: CouponType,
    ) -> None:
        """
        Construct a floating-rate coupon specification.

        Parameters
        ----------
        rate_spec : FloatingRateSpec
            Floating rate specification (index, spread, floors/caps, etc.).
        schedule : ScheduleParams
            Accrual and payment schedule conventions.
        coupon_type : CouponType
            Explicit cash, PIK or split settlement.

        Notes
        -----
        Construction does not raise; arguments are stored as supplied.
        """
        ...

    @property
    def rate_spec(self) -> FloatingRateSpec:
        """
        Floating rate specification.

        Returns
        -------
        FloatingRateSpec
            The index, spread, floor/cap, and reset configuration.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def schedule(self) -> ScheduleParams:
        """
        Schedule conventions.

        Returns
        -------
        ScheduleParams
            Schedule conventions.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def coupon_type(self) -> CouponType:
        """
        Cash / PIK / split settlement.

        Returns
        -------
        CouponType
            Cash / PIK / split settlement.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON wire form.

        Returns
        -------
        str
            Strict-serde JSON document; round-trips through :meth:`from_json`.

        Raises
        ------
        ValueError
            If a field cannot be represented in JSON (non-finite float).

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import FloatingCouponSpec, FloatingRateSpec, ScheduleParams
        >>> from finstack_quant.core.dates import Tenor
        >>> params = ScheduleParams(
        ...     stub="short_front",
        ...     grid="natural",
        ...     adjust_accrual_dates=False,
        ...     frequency=Tenor.parse("3M"),
        ...     day_count="act_360",
        ...     calendar_id="weekends_only",
        ...     business_day_convention="modified_following",
        ... )
        >>> rate_spec = FloatingRateSpec(
        ...     index_id="USD-SOFR-3M",
        ...     forward_curve_id="USD-SOFR-3M",
        ...     spread_bp=50,
        ...     gearing="1",
        ...     gearing_includes_spread=True,
        ...     reset_lag_days=2,
        ...     compounding="simple",
        ... )
        >>> from finstack_quant.cashflows.builder import CouponType
        >>> isinstance(FloatingCouponSpec(rate_spec, params, coupon_type=CouponType.CASH).to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> FloatingCouponSpec:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        FloatingCouponSpec
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import FloatingCouponSpec, FloatingRateSpec, ScheduleParams
        >>> from finstack_quant.core.dates import Tenor
        >>> params = ScheduleParams(
        ...     stub="short_front",
        ...     grid="natural",
        ...     adjust_accrual_dates=False,
        ...     frequency=Tenor.parse("3M"),
        ...     day_count="act_360",
        ...     calendar_id="weekends_only",
        ...     business_day_convention="modified_following",
        ... )
        >>> rate_spec = FloatingRateSpec(
        ...     index_id="USD-SOFR-3M",
        ...     forward_curve_id="USD-SOFR-3M",
        ...     spread_bp=50,
        ...     gearing="1",
        ...     gearing_includes_spread=True,
        ...     reset_lag_days=2,
        ...     compounding="simple",
        ... )
        >>> from finstack_quant.cashflows.builder import CouponType
        >>> value = FloatingCouponSpec(rate_spec, params, coupon_type=CouponType.CASH)
        >>> FloatingCouponSpec.from_json(value.to_json()).to_json() == value.to_json()
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Pickle support via the JSON wire form (``from_json``, ``(to_json(),)``).

        Returns
        -------
        tuple
            ``(from_json, (json,))`` reconstructor pair.

        Raises
        ------
        ValueError
            If the value holds a non-finite float that JSON cannot carry.
        """
        ...

class FloatingRateSpec:
    """
    Canonical floating rate specification for all instruments.

    Used by bonds, swaps, credit facilities, and structured products;
    mirrors ``finstack_quant_cashflows::builder::FloatingRateSpec``
    field-for-field. Construction validates reset lag and floor/cap ordering
    through the canonical Rust validator.

    Examples
    --------
    >>> from decimal import Decimal
    >>> from finstack_quant.cashflows.builder import FloatingRateSpec
    >>> from finstack_quant.core.dates import Tenor
    >>> spec = FloatingRateSpec(
    ...     index_id="USD-SOFR-3M",
    ...     forward_curve_id="USD-SOFR-3M",
    ...     spread_bp=Decimal("200"),
    ...     gearing="1",
    ...     gearing_includes_spread=True,
    ...     reset_lag_days=2,
    ...     compounding="simple",
    ... )
    >>> spec.forward_curve_id
    'USD-SOFR-3M'
    """

    def __init__(
        self,
        *,
        index_id: str,
        spread_bp: Decimal | Rate | Bps | float | str,
        gearing: Decimal | float | str,
        gearing_includes_spread: bool,
        reset_lag_days: int,
        compounding: FloatingLegCompounding | str | dict[str, Any],
        forward_curve_id: str | None = None,
        index_floor_bp: Decimal | Rate | Bps | float | str | None = None,
        all_in_floor_bp: Decimal | Rate | Bps | float | str | None = None,
        all_in_cap_bp: Decimal | Rate | Bps | float | str | None = None,
        index_cap_bp: Decimal | Rate | Bps | float | str | None = None,
        overnight_index_constraints: OvernightIndexConstraintApplication | str | None = None,
        fixing_calendar_id: str | None = None,
        overnight_basis: DayCount | str | None = None,
        index_day_count: DayCount | str | None = None,
    ) -> None:
        """
        Construct a floating rate specification from keyword-only fields.

        Rust reads the keywords as the ``FloatingRateSpec`` wire struct: it
        requires explicit controls and rejects an unknown keyword. All
        basis-point fields accept numbers and numeric strings expressed in
        basis points, a ``Bps`` value, or a ``Rate`` converted from decimal
        rate units. Use ``Decimal`` or a numeric string for exact precision.

        Parameters
        ----------
        index_id : str
            Contractual fixing series identifier without the FIXING prefix.
        forward_curve_id : str, optional
            Selected factor curve, required only for projections.
        spread_bp : Decimal | Rate | Bps | float | str
            Spread/margin over the index in basis points.
        gearing : decimal.Decimal | float | str
            Leverage multiplier, applied before the all-in
            floor and cap; ``gearing_includes_spread`` sets whether it also
            scales the spread. Stored as an exact decimal.
        gearing_includes_spread : bool
            Whether gearing multiplies ``(index + spread)`` (``True``) or only the index component (``False``).
        index_floor_bp : decimal.Decimal | Rate | Bps | float | str, optional
            Floor applied to the index component, in basis points.
        all_in_floor_bp : decimal.Decimal | Rate | Bps | float | str, optional
            Floor applied to the final all-in rate, in basis points.
        all_in_cap_bp : decimal.Decimal | Rate | Bps | float | str, optional
            Cap applied to the final all-in rate, in basis points.
        index_cap_bp : decimal.Decimal | Rate | Bps | float | str, optional
            Cap applied to the index component, in basis points.
        overnight_index_constraints : OvernightIndexConstraintApplication | str, optional
            Where index floors/caps are applied for overnight-compounded
            coupons (required only for overnight): daily bounds apply per observation;
            period index bounds and all-in bounds apply once to the completed
            coupon. With changing principal, any final annual-rate adjustment
            is allocated uniformly over contractual accrual time, preserving
            raw daily compound increments.
        reset_lag_days : int
            Nonnegative business-day offset before the actual accrual start. Overnight methods require zero.
        fixing_calendar_id : str, optional
            Calendar on which the reset lag is counted and overnight rates are
            observed. When omitted, a registered index uses its own fixing
            calendar (``"sofr"`` for ``USD-SOFR``) and any other index uses
            weekends only.
        compounding : FloatingLegCompounding | str | dict
            Explicit simple term method or overnight aggregation convention.
        overnight_basis : DayCount | str, optional
            Day-count basis on which the overnight index is quoted: Act/360 for
            SOFR and €STR, Act/365F for SONIA and TONA. The coupon's own day
            count never supplies it. When omitted for an overnight
            ``compounding`` method, a registered index uses its own day count.
            Construction raises ``ValueError`` if an
            unregistered index has no basis, or if the basis contradicts a
            registered index. Forbidden for term compounding.
        index_day_count : DayCount | str, optional
            Annualization basis for the term benchmark. A registered index requires
            its published basis. A custom variable-term index requires its own basis.

        Raises
        ------
        TypeError
            If a positional argument is passed, a decimal field receives a
            boolean, or a value is neither a wire value nor a typed wrapper.
        ValueError
            If a required field is missing, a keyword is unknown, a decimal
            quote cannot be represented as a decimal, the reset lag is negative or
            outside the signed 32-bit range, an observation method conflicts with its
            benchmark or controls, gearing is nonpositive, or a floor exceeds its cap.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.cashflows.builder import FloatingRateSpec
        >>> from finstack_quant.core.dates import Tenor
        >>> spec = FloatingRateSpec(
        ...     index_id="USD-SOFR-3M",
        ...     forward_curve_id="USD-SOFR-3M",
        ...     spread_bp=Decimal("200"),
        ...     gearing="1",
        ...     gearing_includes_spread=True,
        ...     reset_lag_days=2,
        ...     compounding="simple",
        ... )
        >>> (spec.gearing, spec.reset_lag_days)
        (Decimal('1'), 2)
        """
        ...

    @property
    def index_id(self) -> str:
        """Return the observed index used to resolve historical fixings.

        Returns
        -------
        str
            Contractual index name without the FIXING prefix. Access does not raise domain errors.
        """
        ...

    @property
    def forward_curve_id(self) -> str | None:
        """
        Forward curve identifier.

        Returns
        -------
        str | None
            Selected projection curve identifier, omitted for a fixing-only contract.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def spread_bp(self) -> Decimal:
        """
        Spread over the index in basis points.

        Returns
        -------
        decimal.Decimal
            The spread quote, preserved at full precision.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def validate(self) -> None:
        """
        Validate reset lag and floor/cap ordering.

        Raises
        ------
        ValueError
            If the reset lag is negative or a floor exceeds its
            corresponding cap.
        """
        ...

    def overnight_fixings(
        self,
        accrual_start: datetime.date | str,
        accrual_end: datetime.date | str,
        market: MarketContext,
        as_of: datetime.date | str,
    ) -> ArrowTable:
        """
        List the overnight fixings behind one accrual period and how they compound.

        Uses the observation calendar, lookback, observation shift, lockout and
        daily index bounds that the cashflow builder applies.

        Parameters
        ----------
        accrual_start : datetime.date | str
            Inclusive start of the coupon accrual period.
        accrual_end : datetime.date | str
            Exclusive end of a strictly positive accrual period.
        market : MarketContext
            Supplies ``FIXING:{index_id}`` for published dates and the spec's
            forward curve for later ones.
        as_of : datetime.date | str
            Valuation date separating published from projected fixings.

        Returns
        -------
        ArrowTable
            One row per fixing with ``observation_date``, ``observation_end``,
            ``raw_rate``, ``raw_growth``, ``materialized``, ``weight_start``,
            ``weight_end``, ``weight_days`` (three for a normal Friday), ``rate``
            (annual decimal after daily index bounds), ``published``,
            ``growth_factor`` and ``accrued_return``. The last ``accrued_return``
            measures index growth before spread, gearing, all-in and period
            bounds. The raw columns precede daily bounds. A materialized model
            fixing has ``materialized=True`` and ``published=False``. The actual
            benchmark interval ends at ``observation_end`` even if the coupon
            clips its weight. Shifted weights cover whole business-day blocks.

        Raises
        ------
        TypeError
            If a date or the market has the wrong type.
        ValueError
            If the spec does not compound an overnight rate, names an unknown
            ``fixing_calendar_id``, gives an ``overnight_basis`` that contradicts a
            registered index or omits it for an unregistered one, the period
            or observation window is empty or reversed, or history is missing.
        KeyError
            If a later fixing needs a forward curve the market does not hold.
        RuntimeError
            If the growth calculation loses a required nonzero increment.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import FloatingLegCompounding, FloatingRateSpec
        >>> from finstack_quant.core.market_data import ForwardCurve, MarketContext
        >>> market = MarketContext().insert(ForwardCurve.flat("USD-SOFR", "2025-01-06", 0.05, "act_360"))
        >>> rate_spec = FloatingRateSpec(
        ...     index_id="USD-SOFR",
        ...     forward_curve_id="USD-SOFR",
        ...     spread_bp=0,
        ...     gearing="1",
        ...     gearing_includes_spread=True,
        ...     overnight_index_constraints="daily",
        ...     reset_lag_days=0,
        ...     fixing_calendar_id="sofr",
        ...     compounding=FloatingLegCompounding.compounded_in_arrears(0),
        ... )
        >>> table = rate_spec.overnight_fixings("2025-01-06", "2025-01-13", market, "2025-01-06")
        >>> table.to_pandas()["weight_days"].tolist()
        [1, 1, 1, 1, 3]
        """
        ...

    @property
    def gearing(self) -> Decimal:
        """
        Gearing multiplier applied to the index.

        Returns
        -------
        Decimal
            Gearing multiplier applied to the index.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def gearing_includes_spread(self) -> bool:
        """
        Whether gearing also scales the spread.

        Returns
        -------
        bool
            Whether gearing also scales the spread.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def index_floor_bp(self) -> Decimal | None:
        """
        Index floor in basis points, if any.

        Returns
        -------
        Decimal | None
            Index floor in basis points, if any.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def all_in_floor_bp(self) -> Decimal | None:
        """
        All-in floor in basis points, if any.

        Returns
        -------
        Decimal | None
            All-in floor in basis points, if any.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def all_in_cap_bp(self) -> Decimal | None:
        """
        All-in cap in basis points, if any.

        Returns
        -------
        Decimal | None
            All-in cap in basis points, if any.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def index_cap_bp(self) -> Decimal | None:
        """
        Index cap in basis points, if any.

        Returns
        -------
        Decimal | None
            Index cap in basis points, if any.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def overnight_index_constraints(self) -> OvernightIndexConstraintApplication | None:
        """
        Where index floors/caps apply on overnight legs.

        Returns
        -------
        OvernightIndexConstraintApplication | None
            Absent for term methods. Daily applies index bounds per observation; period applies them
            once to the completed coupon. All-in bounds also apply once at
            completion. With changing principal, final rate adjustments are
            allocated uniformly over contractual accrual time while preserving
            raw daily compound increments.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def reset_lag_days(self) -> int:
        """
        Fixing lag in business days.

        Returns
        -------
        int
            Fixing lag in business days.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def fixing_calendar_id(self) -> str | None:
        """
        Fixing calendar identifier, if set.

        Returns
        -------
        str | None
            Fixing calendar identifier, or ``None`` when the index's own calendar
            applies (weekends only for an unregistered index).

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def compounding(self) -> FloatingLegCompounding:
        """
        Explicit period-rate compounding convention.

        Returns
        -------
        FloatingLegCompounding
            The contractual observation method.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def overnight_basis(self) -> DayCount | None:
        """
        Overnight compounding day count, if set.

        Returns
        -------
        DayCount | None
            Overnight compounding day count, or ``None`` to use the registered
            index's own day count.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def index_day_count(self) -> DayCount | None:
        """
        Return the explicit term benchmark day count.

        Returns
        -------
        DayCount | None
            Basis used to annualize the projected index rate, or ``None`` to
            use the index convention.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON wire form.

        Returns
        -------
        str
            Strict-serde JSON document; round-trips through :meth:`from_json`.

        Raises
        ------
        ValueError
            If a field cannot be represented in JSON (non-finite float).

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import FloatingRateSpec
        >>> from finstack_quant.core.dates import Tenor
        >>> rate_spec = FloatingRateSpec(
        ...     index_id="USD-SOFR-3M",
        ...     forward_curve_id="USD-SOFR-3M",
        ...     spread_bp=50,
        ...     gearing="1",
        ...     gearing_includes_spread=True,
        ...     reset_lag_days=2,
        ...     compounding="simple",
        ... )
        >>> isinstance(rate_spec.to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> FloatingRateSpec:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        FloatingRateSpec
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import FloatingRateSpec
        >>> from finstack_quant.core.dates import Tenor
        >>> rate_spec = FloatingRateSpec(
        ...     index_id="USD-SOFR-3M",
        ...     forward_curve_id="USD-SOFR-3M",
        ...     spread_bp=50,
        ...     gearing="1",
        ...     gearing_includes_spread=True,
        ...     reset_lag_days=2,
        ...     compounding="simple",
        ... )
        >>> FloatingRateSpec.from_json(rate_spec.to_json()).to_json() == rate_spec.to_json()
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Pickle support via the JSON wire form (``from_json``, ``(to_json(),)``).

        Returns
        -------
        tuple
            ``(from_json, (json,))`` reconstructor pair.

        Raises
        ------
        ValueError
            If the value holds a non-finite float that JSON cannot carry.
        """
        ...

class FloatingLegCompounding(_FactoryOnly):
    """
    How the fixings of one accrual period combine into the period rate.

    ``SIMPLE`` (one term forward per period) and ``SIMPLE_AVERAGE``
    (accrual-weighted arithmetic average of daily overnight fixings) are
    class-attribute singletons; the compounded variants carry a business-day
    parameter and are built via their named factories. The JSON wire form is
    ``"simple"``, ``"simple_average"`` or e.g.
    ``{"compounded_in_arrears": {"lookback_days": 0}}``.

    Examples
    --------
    >>> from finstack_quant.cashflows.builder import FloatingLegCompounding
    >>> FloatingLegCompounding.compounded_in_arrears(0).is_overnight()
    True
    >>> FloatingLegCompounding.SIMPLE.is_overnight()
    False
    """

    SIMPLE: FloatingLegCompounding
    """Simple term-rate projection (one observation per coupon)."""
    SIMPLE_AVERAGE: FloatingLegCompounding
    """Arithmetic average of daily fixings weighted by accrual days."""

    @staticmethod
    def compounded_in_arrears(lookback_days: int) -> FloatingLegCompounding:
        """
        Compounded in arrears with an observation lookback.

        Parameters
        ----------
        lookback_days : int
            Business days by which observation dates move back while the day-count weights stay on the accrual dates; ``0`` is plain in-arrears (cleared OIS, also named by the ``sofr()`` / ``sonia()`` / ... presets).

        Returns
        -------
        FloatingLegCompounding
            A compounded-in-arrears convention with the given lookback.

        Raises
        ------
        OverflowError
            If *lookback_days* is outside the unsigned 32-bit integer range.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import FloatingLegCompounding
        >>> FloatingLegCompounding.compounded_in_arrears(2) is not None
        True
        """
        ...

    @staticmethod
    def compounded_with_observation_shift(shift_days: int) -> FloatingLegCompounding:
        """
        Compounded in arrears with both dates and weights shifted back.

        Parameters
        ----------
        shift_days : int
            Business days to count back from each end of the accrual period (ISDA
            2021). The window's calendar days annualize the rate, which pays on the
            accrual period's own day-count fraction.

        Returns
        -------
        FloatingLegCompounding
            An observation-shift compounding convention with the given window.

        Raises
        ------
        OverflowError
            If *shift_days* is outside the unsigned 32-bit integer range.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import FloatingLegCompounding
        >>> FloatingLegCompounding.compounded_with_observation_shift(2) is not None
        True
        """
        ...

    @staticmethod
    def rate_cutoff(cutoff_days: int) -> FloatingLegCompounding:
        """
        Compounded RFR with an end-of-period rate cut-off.

        Mirrors Rust ``FloatingLegCompounding::rate_cutoff``.

        Parameters
        ----------
        cutoff_days : int
            Business days before period end over which the overnight rate is frozen.

        Returns
        -------
        FloatingLegCompounding
            Compounded overnight convention that freezes the final ``cutoff_days``
            business days at the last observation before the cutoff.

        Raises
        ------
        OverflowError
            If *cutoff_days* is outside the unsigned 32-bit integer range.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import FloatingLegCompounding
        >>> FloatingLegCompounding.rate_cutoff(2).is_overnight()
        True
        """
        ...

    def is_overnight(self) -> bool:
        """
        Whether the period rate is built from daily overnight fixings.

        Mirrors Rust ``FloatingLegCompounding::is_overnight``: true for every
        convention except ``SIMPLE``.

        Returns
        -------
        bool
            ``False`` for ``SIMPLE``, ``True`` otherwise.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import FloatingLegCompounding
        >>> FloatingLegCompounding.compounded_in_arrears(0).is_overnight(), FloatingLegCompounding.SIMPLE.is_overnight()
        (True, False)
        """
        ...

    def to_json(self) -> str:
        """Encode the term-rate or overnight observation convention.

        Returns
        -------
        str
            Compact JSON carrying the compounding tag and, for an adjusted
            overnight variant, its lookback, shift or cutoff in business days.

        Notes
        -----
        This method does not raise for a constructed value.
        """
        ...

    @staticmethod
    def from_json(json: str) -> FloatingLegCompounding:
        """Reconstruct the observation convention from its wire variant.

        Parameters
        ----------
        json : str
            JSON describing the compounding tag and, when required, its
            unsigned business-day adjustment.

        Returns
        -------
        FloatingLegCompounding
            The convention used when building floating coupon schedules.

        Raises
        ------
        ValueError
            If the JSON form, variant or business-day count is invalid.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import FloatingLegCompounding
        >>> convention = FloatingLegCompounding.compounded_in_arrears(2)
        >>> FloatingLegCompounding.from_json(convention.to_json()) == convention
        True
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the pickle reconstruction callable and its wire input.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's ``from_json`` function and a tuple holding the serialized value.

        Notes
        -----
        This method does not raise for a constructed value.
        """
        ...

class OvernightIndexConstraintApplication(_FactoryOnly):
    """
    Where overnight index floors/caps are applied for compounded rates.

    Immutable, hashable enum-style type with one class attribute per
    Rust variant.

    Examples
    --------
    >>> from finstack_quant.cashflows.builder import OvernightIndexConstraintApplication
    >>> OvernightIndexConstraintApplication.DAILY != OvernightIndexConstraintApplication.PERIOD
    True
    """

    DAILY: OvernightIndexConstraintApplication
    """Apply index floors/caps to each daily fixing before compounding."""
    PERIOD: OvernightIndexConstraintApplication
    """Apply index floors/caps once to the compounded period index rate."""

    def __reduce__(self) -> tuple[object, tuple[type[OvernightIndexConstraintApplication], str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[type[OvernightIndexConstraintApplication], str]]
            ``getattr``, followed by ``OvernightIndexConstraintApplication`` and the name of this variant's class constant.
        """
        ...

class StepUpCouponSpec:
    """
    Step-up/step-down coupon specification.

    A fixed-style coupon whose rate changes at scheduled effective dates,
    used for step-up bonds and covenant-linked pricing grids.

    Examples
    --------
    >>> import datetime
    >>> from decimal import Decimal
    >>> from finstack_quant.cashflows.builder import ScheduleParams, StepUpCouponSpec
    >>> from finstack_quant.core.dates import Tenor
    >>> params = ScheduleParams(
    ...     stub="short_front",
    ...     grid="natural",
    ...     adjust_accrual_dates=False,
    ...     frequency=Tenor.parse("6M"),
    ...     day_count="30_360",
    ...     calendar_id="weekends_only",
    ...     business_day_convention="modified_following",
    ... )
    >>> from finstack_quant.cashflows.builder import CouponType
    >>> spec = StepUpCouponSpec(
    ...     initial_rate=Decimal("0.04"),
    ...     step_schedule=[(datetime.date(2027, 1, 1), Decimal("0.045"))],
    ...     schedule=params,
    ...     coupon_type=CouponType.CASH,
    ... )
    >>> spec is not None
    True
    """

    def __init__(
        self,
        initial_rate: Decimal | float,
        step_schedule: list[tuple[datetime.date, Decimal | float]],
        schedule: ScheduleParams,
        coupon_type: CouponType,
    ) -> None:
        """
        Construct a step-up/step-down coupon specification.

        Parameters
        ----------
        initial_rate : decimal.Decimal | float
            Rate in effect until the first step date.
        step_schedule : list[tuple[datetime.date, decimal.Decimal | float]]
            ``(effective_date, new_rate)`` pairs, strictly increasing by
            date; each rate is applied at its unadjusted accrual-period
            start.
        schedule : ScheduleParams
            Accrual and payment schedule conventions.
        coupon_type : CouponType
            Explicit cash, PIK or split settlement.

        Raises
        ------
        TypeError
            If a rate is not a ``Decimal``, ``float``, or ``int``, or a
            step date is not date-like.
        ValueError
            If a rate is not representable as a finite ``Decimal`` or a
            step date is invalid, out of order or repeated.
        """
        ...

    @property
    def initial_rate(self) -> Decimal:
        """
        Rate until the first step date (decimal).

        Returns
        -------
        Decimal
            Rate until the first step date (decimal).

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def step_schedule(self) -> list[tuple[datetime.date, Decimal]]:
        """
        ``(effective_date, new_rate)`` pairs.

        Returns
        -------
        list[tuple[datetime.date, Decimal]]
            ``(effective_date, new_rate)`` pairs.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def schedule(self) -> ScheduleParams:
        """
        Schedule conventions.

        Returns
        -------
        ScheduleParams
            Schedule conventions.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def coupon_type(self) -> CouponType:
        """
        Cash / PIK / split settlement.

        Returns
        -------
        CouponType
            Cash / PIK / split settlement.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON wire form.

        Returns
        -------
        str
            Strict-serde JSON document; round-trips through :meth:`from_json`.

        Raises
        ------
        ValueError
            If a field cannot be represented in JSON (non-finite float).

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import ScheduleParams, StepUpCouponSpec
        >>> from finstack_quant.core.dates import Tenor
        >>> params = ScheduleParams(
        ...     stub="short_front",
        ...     grid="natural",
        ...     adjust_accrual_dates=False,
        ...     frequency=Tenor.parse("3M"),
        ...     day_count="act_360",
        ...     calendar_id="weekends_only",
        ...     business_day_convention="modified_following",
        ... )
        >>> from finstack_quant.cashflows.builder import CouponType
        >>> isinstance(StepUpCouponSpec(0.05, [], params, coupon_type=CouponType.CASH).to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> StepUpCouponSpec:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        StepUpCouponSpec
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import ScheduleParams, StepUpCouponSpec
        >>> from finstack_quant.core.dates import Tenor
        >>> params = ScheduleParams(
        ...     stub="short_front",
        ...     grid="natural",
        ...     adjust_accrual_dates=False,
        ...     frequency=Tenor.parse("3M"),
        ...     day_count="act_360",
        ...     calendar_id="weekends_only",
        ...     business_day_convention="modified_following",
        ... )
        >>> from finstack_quant.cashflows.builder import CouponType
        >>> value = StepUpCouponSpec(0.05, [], params, coupon_type=CouponType.CASH)
        >>> StepUpCouponSpec.from_json(value.to_json()).to_json() == value.to_json()
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Pickle support via the JSON wire form (``from_json``, ``(to_json(),)``).

        Returns
        -------
        tuple
            ``(from_json, (json,))`` reconstructor pair.

        Raises
        ------
        ValueError
            If the value holds a non-finite float that JSON cannot carry.
        """
        ...
