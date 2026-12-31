"""Stub declarations mirroring ``finstack-quant-py/src/bindings/cashflows/builder/schedule.rs``."""

from __future__ import annotations

import datetime
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire._common import ScalarTimeSeriesDict
from finstack_quant._wire.cashflows import CouponCalculation, Opening, OvernightCoupon
from finstack_quant.cashflows.fixings import ProjectedFixing
from finstack_quant.core.cashflow import CashFlow
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.cashflows.builder._orchestrator import CashFlowBuilder
from finstack_quant.reporting.accessors import CashFlowSchedulePlots

class CashFlowMeta:
    """
    Schedule-level metadata: representation, calendars, facility limit, horizon.

    Examples
    --------
    >>> from finstack_quant.cashflows.builder import CashFlowMeta
    >>> CashFlowMeta(representation="contractual", calendar_ids=["usny"]).calendar_ids
    ['usny']
    """

    def __init__(
        self,
        *,
        representation: str,
        calendar_ids: list[str] = ...,
        commitment: Money | None = None,
        issue_date: datetime.date | str | None = None,
        maturity: datetime.date | str | None = None,
        projected_fixings: list[ProjectedFixing] = ...,
        retained_fixings: ScalarTimeSeriesDict | None = None,
        coupon_calculations: list[CouponCalculation] = ...,
        overnight_coupons: list[OvernightCoupon] = ...,
    ) -> None:
        """
        Construct schedule metadata.

        Parameters
        ----------
        representation : str
            One of ``"contractual"``, ``"projected"`` or ``"no_residual"``.
        calendar_ids : list[str], optional
            Holiday calendar identifiers used by the schedule. Informational:
            no Rust engine reads it.
        commitment : Money, optional
            Facility limit / commitment for revolving structures.
            Informational: no Rust engine reads it.
        issue_date : datetime.date or str, optional
            Instrument issue date. Coupon quotation uses the accrual dates
            carried by each coupon row.
        maturity : datetime.date or str, optional
            Contractual maturity date.
        projected_fixings : list[ProjectedFixing], optional
            Raw rate or FX observations from canonical coupon projection, before
            spread/gearing/caps/floors; defaults to an empty list. Time rolls use
            them to materialize crossed resets while preserving existing fixings.
        retained_fixings : ScalarTimeSeriesDict, optional
            Single-index exact history used for earned interest on a facility,
            including previous model observations. Absent by default.
        overnight_coupons : list[OvernightCoupon], optional
            Original overnight coupon terms, indexed by contractual period and
            settlement date, for replaying the published fixings up to a cutoff.
            Defaults to an empty list.
        coupon_calculations : list[CouponCalculation], optional
            Original parent coupon calculations and balance slices, empty when absent.

        Raises
        ------
        ValueError
            If any supplied field cannot be converted to its canonical wire type,
            including invalid dates, unknown fields, or nonfinite fixing values.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import CashFlowMeta
        >>> CashFlowMeta(representation="projected").representation
        'projected'
        """
        ...

    @property
    def retained_fixings(self) -> ScalarTimeSeriesDict | None:
        """Return the exact fixing history retained for facility interest.

        Returns
        -------
        ScalarTimeSeriesDict or None
            Series with actual and hypothetical observations kept separate,
            or None when there is no facility history.

        Raises
        ------
        ValueError
            If the retained series cannot be serialized.
        """
        ...

    @property
    def overnight_coupons(self) -> list[OvernightCoupon]:
        """Return the original overnight coupons used to replay earned interest.

        Returns
        -------
        list[OvernightCoupon]
            Contractual accrual periods, payment dates, currencies and coupon terms.

        Raises
        ------
        ValueError
            If the underlying contractual terms cannot be serialized.
        """
        ...

    @property
    def coupon_calculations(self) -> list[CouponCalculation]:
        """
        Return parent coupon calculations for audit and replay.

        Returns
        -------
        list[CouponCalculation]
            Original calculation inputs in producer order, empty when absent.

        Raises
        ------
        ValueError
            If the stored data cannot be serialized to the wire format.
        """
        ...

    @property
    def representation(self) -> str:
        """
        Schedule representation label.

        Returns
        -------
        str
            One of ``"contractual"``, ``"projected"``,
            or ``"no_residual"``, describing the schedule's meaning
            relative to waterfall policy.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def calendar_ids(self) -> list[str]:
        """
        Holiday calendar identifiers used by the schedule.

        Returns
        -------
        list[str]
            Calendar ids referenced while generating schedule dates.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def commitment(self) -> Money | None:
        """
        Optional facility limit / commitment.

        Returns
        -------
        Money, optional
            The facility limit for instruments like RCFs, or ``None`` when
            not applicable.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def issue_date(self) -> datetime.date | None:
        """
        Instrument issue date, when known.

        Returns
        -------
        datetime.date, optional
            Contractual issue date, or ``None`` when unset.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def maturity(self) -> datetime.date | None:
        """
        Contractual maturity date, when known.

        Returns
        -------
        datetime.date, optional
            The final maturity date, or ``None`` when unset.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def projected_fixings(self) -> list[ProjectedFixing]:
        """Return the raw observations retained for future market time rolls.

        Returns
        -------
        list[ProjectedFixing]
            Copy of required raw index/FX observations, including unavailable
            projections recorded as ``None``. Existing market fixings take priority.

        Notes
        -----
        This accessor does not raise and does not mutate the schedule.
        """
        ...

    def __repr__(self) -> str: ...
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
        >>> from finstack_quant.cashflows.builder import CashFlowMeta
        >>> isinstance(CashFlowMeta(representation="contractual").to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> CashFlowMeta:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        CashFlowMeta
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import CashFlowMeta
        >>> value = CashFlowMeta(representation="contractual")
        >>> CashFlowMeta.from_json(value.to_json()).to_json() == value.to_json()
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

class CashFlowSchedule(_FactoryOnly):
    """
    Canonical, deterministically ordered cashflow schedule.

    Build one from terms with :meth:`builder`, or from classified rows with
    :meth:`from_flows`.

    Examples
    --------
    >>> import finstack_quant.cashflows.builder as cfb
    >>> import datetime
    >>> from decimal import Decimal
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
    >>> from finstack_quant.core.money import Money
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
    >>> schedule = (
    ...     CashFlowSchedule
    ...     .builder()
    ...     .principal(
    ...         Money(1_000_000.0, "USD"),
    ...         datetime.date(2025, 1, 15),
    ...         datetime.date(2025, 1, 15),
    ...         datetime.date(2026, 1, 15),
    ...     )
    ...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
    ...     .amortization(cfb.AmortizationSpec.NONE)
    ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params, coupon_type=CouponType.CASH))
    ...     .build()
    ... )
    >>> len(schedule.get_flows())
    6
    """

    @property
    def plot(self) -> CashFlowSchedulePlots:
        """
        Charts of this schedule.

        ``schedule.plot()`` draws each payment by date and kind,
        ``schedule.plot.buckets(periods)`` groups them by period, and
        ``schedule.plot.outstanding_balance()`` and ``schedule.plot.coupon_rates()``
        trace principal and rates. Use ``schedule.plot.projected_fixings()`` for
        the raw projections on their contractual observation dates.
        See :class:`~finstack_quant.reporting.accessors.CashFlowSchedulePlots`.

        Returns
        -------
        CashFlowSchedulePlots
            Chart helper bound to this schedule.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @staticmethod
    def builder() -> CashFlowBuilder:
        """
        Create a new fluent cashflow builder (the only builder entry point).

        Returns
        -------
        CashFlowBuilder
            A fresh, empty builder ready for chained configuration.

        Notes
        -----
        This factory does not raise; it returns a new instance with the documented defaults.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import CashFlowSchedule
        >>> CashFlowSchedule.builder() is not None
        True
        """
        ...

    def get_flows(self) -> list[CashFlow]:
        """
        Return the canonical, deterministically ordered cashflows.

        Returns
        -------
        list[CashFlow]
            All cashflows in the schedule (coupons, principal payments,
            fees) sorted into deterministic schedule order.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def coupons(self) -> list[CashFlow]:
        """
        Interest-like coupon cashflows.

        Returns
        -------
        list[CashFlow]
            Flows whose kind is Fixed, Floating, InflationCoupon, or
            Stub, in schedule order.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def dates(self) -> list[datetime.date]:
        """
        Return the list of dates for all flows in schedule order.

        Returns
        -------
        list[datetime.date]
            One date per flow, matching the order of :meth:`get_flows`.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def get_opening(self) -> Opening | None:
        """
        Return the principal balance and coverage supplied by the schedule owner.

        Returns
        -------
        Opening | None
            Opening date, Money balance before movements and inclusive coverage
            end as a wire object, or None for an untracked collection.

        Raises
        ------
        ValueError
            If the stored data cannot be serialized to the wire format.
        """
        ...

    def get_meta(self) -> CashFlowMeta:
        """
        Return schedule-level metadata.

        Returns
        -------
        CashFlowMeta
            The representation label, calendar ids, facility limit, and
            issue/maturity dates recorded on the schedule.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def validate(self) -> None:
        """
        Validate all schedule-level and per-flow invariants.

        Checks the optional opening balance, each flow, nondecreasing flow
        dates, and cross-flow economic invariants reconciling funding,
        outstanding balances, currencies, and recorded metadata.

        Raises
        ------
        ValueError
            If the opening, any flow, the date ordering, or a cross-flow
            economic invariant is violated.
        """
        ...

    def outstanding_by_date(self) -> list[tuple[datetime.date, Money]]:
        """
        Outstanding principal balance path over the schedule's life.

        Returns
        -------
        list[tuple[datetime.date, Money]]
            ``(date, outstanding_balance)`` pairs in economic principal-date
            order, one per distinct balance date of a principal row; rows that
            move no principal (coupons, fees) contribute no entry.

        Raises
        ------
        ValueError
            If the schedule has no tracked balance or principal currencies disagree.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize the canonical schedule to JSON.

        Returns
        -------
        str
            Canonical JSON encoding of the schedule, accepted by
            :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON, including a non-finite
            coupon rate or projected index rate on any cashflow. Invalid rates
            are rejected rather than serialized as absent metadata.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CashFlowSchedule:
        """
        Deserialize a schedule from canonical JSON.

        Parameters
        ----------
        json : str
            JSON-encoded ``CashFlowSchedule`` with strict field names.

        Returns
        -------
        CashFlowSchedule
            The deserialized schedule.

        Raises
        ------
        ValueError
            If *json* is not valid JSON or does not match the canonical
            ``CashFlowSchedule`` schema (unknown fields are rejected).

        Examples
        --------
        >>> import finstack_quant.cashflows.builder as cfb
        >>> import datetime
        >>> from decimal import Decimal
        >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
        >>> from finstack_quant.core.money import Money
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
        >>> schedule = (
        ...     CashFlowSchedule
        ...     .builder()
        ...     .principal(
        ...         Money(1_000_000.0, "USD"),
        ...         datetime.date(2025, 1, 15),
        ...         datetime.date(2025, 1, 15),
        ...         datetime.date(2026, 1, 15),
        ...     )
        ...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
        ...     .amortization(cfb.AmortizationSpec.NONE)
        ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params, coupon_type=CouponType.CASH))
        ...     .build()
        ... )
        >>> round_tripped = CashFlowSchedule.from_json(schedule.to_json())
        >>> len(round_tripped.get_flows())
        6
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
            If the schedule holds a non-finite float that JSON cannot carry.
        """
        ...

    def to_arrow(self, outstanding: bool = False) -> ArrowTable:
        """
        Flows as an :class:`~finstack_quant.core.table.ArrowTable`.

        Parameters
        ----------
        outstanding : bool, default False
            Append ``closing_outstanding`` at each payment date after applying all
            principal movements through that date. Requires tracked coverage.

        Returns
        -------
        ArrowTable
            One row per flow, in schedule order, with columns ``date``
            (``Date32``), ``reset_date`` (nullable ``Date32``), ``kind``,
            ``amount`` (float), ``currency``, ``accrual_factor``, ``rate``
            (nullable float), ``accrual`` (nullable JSON string),
            ``principal_delta`` (nullable JSON string), ``principal_date``
            (nullable ``Date32``), ``settlement_source`` (nullable JSON
            string), and optionally ``closing_outstanding``.

        Raises
        ------
        ValueError
            If balances are requested without tracked coverage for the requested dates.
        """
        ...

    def to_pandas(self, outstanding: bool = False) -> pd.DataFrame:
        """
        Flows as a pandas DataFrame.

        Parameters
        ----------
        outstanding : bool, default False
            Append ``closing_outstanding`` at each payment date after applying all
            principal movements through that date. Requires tracked coverage.

        Returns
        -------
        pandas.DataFrame
            One row per flow, in schedule order, with columns ``date``,
            ``reset_date``, ``kind``, ``amount`` (float), ``currency``,
            ``accrual_factor``, ``rate`` (``NaN`` when absent), ``accrual``
            (canonical JSON metadata string or ``None``), ``principal_delta``
            (canonical JSON money string or ``None``), ``principal_date``,
            ``settlement_source`` (canonical JSON provenance string or
            ``None``), and optionally ``closing_outstanding``.

        Raises
        ------
        ValueError
            If balances are requested without tracked coverage for the requested dates.
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self, outstanding: bool = False) -> pl.DataFrame:
        """
        Flows as a ``polars.DataFrame``.

        Parameters
        ----------
        outstanding : bool, default False
            Append ``closing_outstanding`` at each payment date after applying all
            principal movements through that date. Requires tracked coverage.

        Returns
        -------
        pl.DataFrame
            Flows constructed via the Arrow PyCapsule interface.

        Raises
        ------
        ValueError
            If balances are requested without tracked coverage for the requested dates.
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self, outstanding: bool = False) -> Any:
        """
        Flows as a ``pyarrow.Table``.

        Parameters
        ----------
        outstanding : bool, default False
            Append ``closing_outstanding`` at each payment date after applying all
            principal movements through that date. Requires tracked coverage.

        Returns
        -------
        pyarrow.Table
            Zero-copy table built through the Arrow PyCapsule interface.

        Raises
        ------
        ValueError
            If balances are requested without tracked coverage for the requested dates.
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    def _repr_html_(self) -> str | None: ...
    def get_settlements(self, cutoff: datetime.date | str, include_cutoff: bool) -> list[tuple[datetime.date, Money]]:
        """
        Select settlement cash independently of the source projection date.

        Parameters
        ----------
        cutoff : datetime.date or str
            Calendar date or ISO date string for the cash inclusion boundary.
        include_cutoff : bool
            Include payments on the cutoff when true. Later payments always qualify.

        Returns
        -------
        list[tuple[datetime.date, Money]]
            Ordered payment dates and native amounts including zero cash rows.
            Capitalizations and write-downs are excluded.

        Raises
        ------
        ValueError
            If the cutoff or source schedule is invalid.
        TypeError
            If the date cannot be read from the supplied object.
        """
        ...

    def calendar_year_ladder(self) -> ArrowTable:
        """
        Total this schedule's cash by payment year and currency.

        PIK capitalization and defaulted-notional write-downs are not cash, so
        they are left out.

        Returns
        -------
        ArrowTable
            Columns ``year``, ``currency``, ``principal_cash`` (draws,
            repayments and exchanges) and ``other_cash`` (coupons, fees,
            recoveries and settlements), sorted by year and then currency code.
            Both cash columns contain exact decimal strings in major units.

        Raises
        ------
        ValueError
            If a total cannot be represented.
        """
        ...

    @staticmethod
    def from_flows(
        flows: list[CashFlow],
        opening: Opening | None,
        meta: CashFlowMeta,
    ) -> CashFlowSchedule:
        """
        Assemble and validate a source schedule from classified cashflow rows.

        Parameters
        ----------
        flows : list[CashFlow]
            Native events with explicit principal changes and economic dates.
        opening : Opening | None
            Opening date, pre-movement Money balance and inclusive through date.
            Pass None to retain events without tracking a principal account.
        meta : CashFlowMeta
            Source representation and projection metadata.

        Returns
        -------
        CashFlowSchedule
            Complete validated schedule in canonical order.

        Raises
        ------
        ValueError
            If the rows, metadata or principal coverage are inconsistent.
        TypeError
            If the rows are not CashFlow objects or metadata has the wrong type.

        Examples
        --------
        >>> import datetime
        >>> from finstack_quant.cashflows.builder import CashFlowSchedule, CashFlowMeta
        >>> from finstack_quant.core.cashflow import CashFlow, CFKind
        >>> from finstack_quant.core.money import Money
        >>> flow = CashFlow(datetime.date(2025, 6, 15), Money(100.0, "USD"), CFKind.FIXED, 0.0)
        >>> meta = CashFlowMeta(representation="contractual")
        >>> str(CashFlowSchedule.from_flows([flow], None, meta).get_flows()[0].kind)
        'fixed'
        """
        ...

    def __repr__(self) -> str: ...

def merge_cashflow_schedules(schedules: list[CashFlowSchedule]) -> CashFlowSchedule:
    """
    Merge compatible untracked source schedules without introducing a balance.

    Parameters
    ----------
    schedules : list[CashFlowSchedule]
        Nonempty collection with compatible metadata and a common contractual
        or no-residual representation.

    Returns
    -------
    CashFlowSchedule
        All native events in canonical order without a tracked principal account.

    Raises
    ------
    ValueError
        If schedules are empty, tracked, projected or incompatible.
    TypeError
        If any entry is not a CashFlowSchedule.

    Examples
    --------
    >>> from finstack_quant.cashflows.builder import CashFlowMeta, CashFlowSchedule, merge_cashflow_schedules
    >>> meta = CashFlowMeta(representation="no_residual")
    >>> empty = CashFlowSchedule.from_flows([], None, meta)
    >>> merge_cashflow_schedules([empty, empty]).get_flows()
    []
    """
    ...
