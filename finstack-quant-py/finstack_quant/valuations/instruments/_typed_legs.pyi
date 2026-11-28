"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/typed_legs.rs``."""

from __future__ import annotations

import datetime
from decimal import Decimal
from typing import Any, Literal

from finstack_quant.core.dates import DayCount, StubKind, Tenor
from finstack_quant.core.types import Bps, Rate

class FixedLegSpec:
    """
    Fixed leg of an interest-rate swap.

    Thin typed wrapper for the canonical Rust ``FixedLegSpec``. Used to build
    :class:`InterestRateSwap` and :class:`Swaption` instruments. Immutable:
    every constructor argument is readable back through a property of the
    same name; ``to_json`` / ``from_json`` (and therefore ``pickle``) round-trip
    the wire form.

    Examples
    --------
    >>> from finstack_quant.core.dates import DayCount, Tenor
    >>> from finstack_quant.valuations.instruments import FixedLegSpec
    >>> leg = FixedLegSpec(
    ...     discount_curve_id="USD-OIS",
    ...     rate="0.04",
    ...     frequency=Tenor.semi_annual(),
    ...     day_count=DayCount.THIRTY_360,
    ...     start="2024-01-15",
    ...     end="2029-01-15",
    ... )
    >>> leg.rate
    0.04
    """

    def __init__(
        self,
        *,
        discount_curve_id: str,
        rate: Decimal | Rate | Bps | float | str,
        frequency: Tenor,
        day_count: DayCount | str,
        start: datetime.date | str,
        end: datetime.date | str,
        business_day_convention: Literal[
            "unadjusted", "following", "modified_following", "preceding", "modified_preceding", "nearest"
        ] = "modified_following",
        calendar_id: str | None = None,
        stub: StubKind | Literal["none", "short_front", "long_front", "short_back", "long_back"] = "short_front",
        payment_lag_days: int = 0,
        end_of_month: bool = False,
    ) -> None:
        """
        Create a fixed leg.

        Every field is keyword-only: Rust reads the keywords as the
        ``FixedLegSpec`` wire struct, supplies the defaults shown and rejects an
        unknown keyword.

        Parameters
        ----------
        discount_curve_id : str
            Discount curve identifier for pricing this leg.
        rate : Decimal | Rate | Bps | float | str
            Fixed rate as a decimal fraction (``"0.04"`` = 4%). A ``Bps``
            quantity is scaled by 10,000.
        frequency : Tenor
            Payment frequency.
        day_count : DayCount | str
            Day count convention for accrual.
        start : datetime.date | str
            Start date of the fixed leg (a date or an ISO 8601 string).
        end : datetime.date | str
            End date of the fixed leg.
        business_day_convention : str, default "modified_following"
            Business day convention for payment dates.
        calendar_id : str, optional
            Calendar used for business day adjustments.
        stub : StubKind | str, default "short_front"
            Stub period handling rule.
        payment_lag_days : int, default 0
            Payment lag in business days after period end.
        end_of_month : bool, default False
            End-of-month roll convention.

        Raises
        ------
        ValueError
            If a required field is missing, a keyword is unknown, an enum
            value or date string is invalid, ``rate`` is not an exact-decimal
            string, or the accrual period is malformed (``start >= end``).
        TypeError
            If a positional argument is passed, or a value is not
            JSON-encodable (neither a wire value nor a typed wrapper).

        Examples
        --------
        >>> from finstack_quant.core.dates import DayCount, Tenor
        >>> from finstack_quant.valuations.instruments import FixedLegSpec
        >>> leg = FixedLegSpec(
        ...     discount_curve_id="USD-OIS",
        ...     rate="0.04",
        ...     frequency=Tenor.semi_annual(),
        ...     day_count=DayCount.THIRTY_360,
        ...     start="2024-01-15",
        ...     end="2029-01-15",
        ... )
        >>> leg.end_of_month
        False
        """
        ...

    @classmethod
    def from_json(cls, json: str) -> FixedLegSpec:
        """
        Deserialize a fixed-leg spec from its serde JSON object.

        Parameters
        ----------
        json : str
            JSON object with the same fields as the Rust ``FixedLegSpec`` (the value
            ``FixedLegSpec.to_json`` returns).

        Returns
        -------
        FixedLegSpec
            The validated leg.

        Raises
        ------
        ValueError
            If the JSON is malformed, has unknown fields, or fails validation.

        Examples
        --------
        >>> from finstack_quant.core.dates import DayCount, Tenor
        >>> from finstack_quant.valuations.instruments import FixedLegSpec
        >>> leg = FixedLegSpec(
        ...     discount_curve_id="USD-OIS",
        ...     rate="0.04",
        ...     frequency=Tenor.semi_annual(),
        ...     day_count=DayCount.THIRTY_360,
        ...     start="2024-01-15",
        ...     end="2029-01-15",
        ... )
        >>> FixedLegSpec.from_json(leg.to_json()).rate
        0.04
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to the serde JSON object accepted by :meth:`FixedLegSpec.from_json`.

        Returns
        -------
        str
            JSON object (a leg is not an instrument envelope).

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def to_dict(self) -> dict[str, object]:
        """
        Serde form of the fixed-leg spec as a plain Python ``dict``.

        Returns
        -------
        dict[str, object]
            JSON-compatible dict with one key per Rust field.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style rendering of every field, e.g.
        ``FixedLegSpec(discount_curve_id='USD-OIS', ...)``.

        Returns
        -------
        str
            ``FixedLegSpec(<field>=<value>, ...)``.

        Notes
        -----
        This method does not raise.
        """
        ...
    @property
    def discount_curve_id(self) -> str:
        """
        Discount curve identifier.

        Returns
        -------
        str
            Curve id used to discount this leg.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def frequency(self) -> Tenor:
        """
        Payment frequency.

        Returns
        -------
        Tenor
            The payment tenor.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def day_count(self) -> DayCount:
        """
        Accrual day-count convention.

        Returns
        -------
        DayCount
            The day count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def business_day_convention(self) -> str:
        """
        Business day convention (serde string).

        Returns
        -------
        str
            ``"modified_following"`` unless overridden.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def calendar_id(self) -> str | None:
        """
        Payment calendar identifier.

        Returns
        -------
        str | None
            Calendar id, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def stub(self) -> StubKind:
        """
        Stub-period handling rule for the schedule.

        Returns
        -------
        StubKind
            The ``StubKind`` variant (``NONE``, ``SHORT_FRONT``, ...).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def start(self) -> datetime.date:
        """
        Accrual start date.

        Returns
        -------
        datetime.date
            The start date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def end(self) -> datetime.date:
        """
        Accrual end date.

        Returns
        -------
        datetime.date
            The end date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def rate(self) -> float:
        """
        Fixed rate as a decimal.

        Returns
        -------
        float
            ``0.04`` for 4%.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def payment_lag_days(self) -> int:
        """
        Payment lag in business days after period end.

        Returns
        -------
        int
            Number of business days between accrual end and payment (``0`` = pay on period end).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def end_of_month(self) -> bool:
        """
        End-of-month roll convention flag.

        Returns
        -------
        bool
            ``True`` when roll dates stick to month ends, ``False`` otherwise.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...

class FloatLegSpec:
    """
    Floating leg of an interest-rate swap.

    Thin typed wrapper for the canonical Rust ``FloatLegSpec``. Used to build
    :class:`InterestRateSwap` and :class:`Swaption` instruments. Immutable:
    every constructor argument is readable back through a property of the
    same name; ``to_json`` / ``from_json`` (and therefore ``pickle``) round-trip
    the wire form. ``reset_lag_days`` defaults to ``0`` (fixing on the accrual
    start), so a swap whose first period starts on or after the valuation date
    prices off the forward curve without historical fixings.

    Examples
    --------
    >>> from finstack_quant.core.dates import DayCount, Tenor
    >>> from finstack_quant.valuations.instruments import FloatLegSpec
    >>> leg = FloatLegSpec(
    ...     discount_curve_id="USD-OIS",
    ...     index_id="USD-SOFR-3M",
    ...     forward_curve_id="USD-SOFR-3M",
    ...     spread_bp="0",
    ...     frequency=Tenor.quarterly(),
    ...     day_count=DayCount.ACT_360,
    ...     start="2024-01-15",
    ...     end="2029-01-15",
    ... )
    >>> (leg.reset_lag_days, leg.compounding)
    (0, 'simple')
    """

    def __init__(
        self,
        *,
        discount_curve_id: str,
        index_id: str,
        forward_curve_id: str,
        spread_bp: Decimal | Rate | Bps | float | str,
        frequency: Tenor,
        day_count: DayCount | str,
        start: datetime.date | str,
        end: datetime.date | str,
        business_day_convention: Literal[
            "unadjusted", "following", "modified_following", "preceding", "modified_preceding", "nearest"
        ] = "modified_following",
        calendar_id: str | None = None,
        stub: StubKind | Literal["none", "short_front", "long_front", "short_back", "long_back"] = "short_front",
        reset_lag_days: int = 0,
        fixing_calendar_id: str | None = None,
        compounding: Literal["simple"] | dict[str, dict[str, int]] = "simple",
        payment_lag_days: int = 0,
        end_of_month: bool = False,
    ) -> None:
        """
        Create a floating leg.

        Every field is keyword-only: Rust reads the keywords as the
        ``FloatLegSpec`` wire struct, supplies the defaults shown and rejects an
        unknown keyword.

        Parameters
        ----------
        discount_curve_id : str
            Discount curve identifier for pricing this leg.
        index_id : str
            Contractual index identifying historical rate publications.
        forward_curve_id : str
            Forward curve identifier for rate projections.
        spread_bp : Decimal | Rate | Bps | float | str
            Spread over the index in basis points (``"25.125"`` = 25.125 bp).
            A ``Rate`` is converted from its decimal fraction.
        frequency : Tenor
            Payment frequency.
        day_count : DayCount | str
            Day count convention for accrual.
        start : datetime.date | str
            Start date of the floating leg (a date or an ISO 8601 string).
        end : datetime.date | str
            End date of the floating leg.
        business_day_convention : str, default "modified_following"
            Business day convention for payment dates.
        calendar_id : str, optional
            Calendar used for business day adjustments.
        stub : StubKind | str, default "short_front"
            Stub period handling rule.
        reset_lag_days : int, default 0
            Reset lag in business days before each accrual start. ``0``
            (the Rust default) fixes on the accrual start date; use ``2``
            for a T-2 term index. :meth:`InterestRateSwap.from_conventions`
            applies the registered market default for an index. A fixing
            date before the valuation date requires a
            ``ScalarTimeSeries("FIXING:<forward_curve_id>", ...)`` in the
            market context.
        fixing_calendar_id : str, optional
            Calendar used for rate fixing (reset lag).
        compounding : str | dict, default "simple"
            Coupon compounding; ``"simple"`` for term indices.
            Overnight RFR legs pass a struct variant such as
            ``{"compounded_in_arrears": {"lookback_days": 0}}``,
            ``{"compounded_with_observation_shift": {"shift_days": 0}}`` or
            ``{"compounded_with_rate_cutoff": {"cutoff_days": 0}}``.
        payment_lag_days : int, default 0
            Payment lag in business days after period end.
        end_of_month : bool, default False
            End-of-month roll convention.

        Raises
        ------
        ValueError
            If a required field is missing, a keyword is unknown, an enum
            value or date string is invalid, ``compounding`` does not name a
            variant, ``spread_bp`` cannot be represented as a decimal, or the
            accrual period is malformed (``start >= end``).
        TypeError
            If a positional argument is passed, or a value is not
            JSON-encodable (neither a wire value nor a typed wrapper).

        Examples
        --------
        >>> from finstack_quant.core.dates import DayCount, Tenor
        >>> from finstack_quant.valuations.instruments import FloatLegSpec
        >>> ois = FloatLegSpec(
        ...     discount_curve_id="USD-OIS",
        ...     index_id="USD-SOFR",
        ...     forward_curve_id="USD-SOFR",
        ...     spread_bp="0",
        ...     frequency=Tenor.annual(),
        ...     day_count=DayCount.ACT_360,
        ...     start="2024-01-15",
        ...     end="2029-01-15",
        ...     compounding={"compounded_in_arrears": {"lookback_days": 0}},
        ... )
        >>> ois.compounding
        {'compounded_in_arrears': {'lookback_days': 0}}
        """
        ...

    @classmethod
    def from_json(cls, json: str) -> FloatLegSpec:
        """
        Deserialize a floating-leg spec from its serde JSON object.

        Parameters
        ----------
        json : str
            JSON object with the same fields as the Rust ``FloatLegSpec`` (the value
            ``FloatLegSpec.to_json`` returns).

        Returns
        -------
        FloatLegSpec
            The validated leg.

        Raises
        ------
        ValueError
            If the JSON is malformed, has unknown fields, or fails validation.

        Examples
        --------
        >>> from finstack_quant.core.dates import DayCount, Tenor
        >>> from finstack_quant.valuations.instruments import FloatLegSpec
        >>> leg = FloatLegSpec(
        ...     discount_curve_id="USD-OIS",
        ...     index_id="USD-SOFR-3M",
        ...     forward_curve_id="USD-SOFR-3M",
        ...     spread_bp="0",
        ...     frequency=Tenor.quarterly(),
        ...     day_count=DayCount.ACT_360,
        ...     start="2024-01-15",
        ...     end="2029-01-15",
        ... )
        >>> FloatLegSpec.from_json(leg.to_json()).forward_curve_id
        'USD-SOFR-3M'
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to the serde JSON object accepted by :meth:`FloatLegSpec.from_json`.

        Returns
        -------
        str
            JSON object (a leg is not an instrument envelope).

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def to_dict(self) -> dict[str, object]:
        """
        Serde form of the floating-leg spec as a plain Python ``dict``.

        Returns
        -------
        dict[str, object]
            JSON-compatible dict with one key per Rust field.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style rendering of every field, e.g.
        ``FloatLegSpec(discount_curve_id='USD-OIS', ...)``.

        Returns
        -------
        str
            ``FloatLegSpec(<field>=<value>, ...)``.

        Notes
        -----
        This method does not raise.
        """
        ...
    @property
    def discount_curve_id(self) -> str:
        """
        Discount curve identifier.

        Returns
        -------
        str
            Curve id used to discount this leg.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def frequency(self) -> Tenor:
        """
        Payment frequency.

        Returns
        -------
        Tenor
            The payment tenor.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def day_count(self) -> DayCount:
        """
        Accrual day-count convention.

        Returns
        -------
        DayCount
            The day count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def business_day_convention(self) -> str:
        """
        Business day convention (serde string).

        Returns
        -------
        str
            ``"modified_following"`` unless overridden.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def calendar_id(self) -> str | None:
        """
        Payment calendar identifier.

        Returns
        -------
        str | None
            Calendar id, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def stub(self) -> StubKind:
        """
        Stub-period handling rule for the schedule.

        Returns
        -------
        StubKind
            The ``StubKind`` variant (``NONE``, ``SHORT_FRONT``, ...).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def start(self) -> datetime.date:
        """
        Accrual start date.

        Returns
        -------
        datetime.date
            The start date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def end(self) -> datetime.date:
        """
        Accrual end date.

        Returns
        -------
        datetime.date
            The end date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def index_id(self) -> str:
        """Return the contractual fixing index for this floating leg.

        Returns
        -------
        str
            Historical benchmark identifier without its FIXING prefix. Access does not raise domain errors.
        """
        ...

    @property
    def forward_curve_id(self) -> str:
        """
        Forward (projection) curve identifier.

        Returns
        -------
        str
            Curve id used to project the index.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def spread_bp(self) -> float:
        """
        Spread over the index in basis points.

        Returns
        -------
        float
            ``25.0`` for 25bp.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def reset_lag_days(self) -> int:
        """
        Reset lag in business days before each accrual start.

        Returns
        -------
        int
            ``0`` fixes on the accrual start.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def fixing_calendar_id(self) -> str | None:
        """
        Fixing calendar identifier.

        Returns
        -------
        str | None
            Calendar id, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def compounding(self) -> str | dict[str, dict[str, int]]:
        """
        Coupon compounding in serde form.

        Returns
        -------
        str | dict[str, dict[str, int]]
            ``"simple"`` or a one-key dict for the compounded variants.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def payment_lag_days(self) -> int:
        """
        Payment lag in business days after period end.

        Returns
        -------
        int
            Number of business days between accrual end and payment (``0`` = pay on period end).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def end_of_month(self) -> bool:
        """
        End-of-month roll convention flag.

        Returns
        -------
        bool
            ``True`` when roll dates stick to month ends, ``False`` otherwise.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...

class PremiumLegSpec:
    """
    Premium (fixed coupon) leg of a CDS or CDS index.

    Thin typed wrapper for the canonical Rust ``PremiumLegSpec``. Used by
    :class:`CreditDefaultSwap` and :class:`CdsIndex` builders. Immutable;
    fields are readable through properties and ``to_json`` / ``from_json``
    (and therefore ``pickle``) round-trip the wire form.

    Examples
    --------
    >>> from finstack_quant.core.dates import DayCount, Tenor
    >>> from finstack_quant.valuations.instruments import PremiumLegSpec
    >>> leg = PremiumLegSpec(
    ...     start="2024-03-20",
    ...     end="2029-06-20",
    ...     frequency=Tenor.quarterly(),
    ...     day_count=DayCount.ACT_360,
    ...     coupon_bp="100",
    ...     discount_curve_id="USD-OIS",
    ...     date_regime="standard",
    ... )
    >>> leg.coupon_bp
    100.0
    """

    def __init__(
        self,
        *,
        start: datetime.date | str,
        end: datetime.date | str,
        frequency: Tenor,
        day_count: DayCount | str,
        coupon_bp: Decimal | Rate | Bps | float | str,
        discount_curve_id: str,
        date_regime: Literal["standard", "bespoke"],
        stub: StubKind | Literal["none", "short_front", "long_front", "short_back", "long_back"] = "short_front",
        business_day_convention: Literal[
            "unadjusted", "following", "modified_following", "preceding", "modified_preceding", "nearest"
        ] = "modified_following",
        calendar_id: str | None = None,
    ) -> None:
        """
        Create a premium leg.

        Every field is keyword-only: Rust reads the keywords as the
        ``PremiumLegSpec`` wire struct, supplies the defaults shown and rejects an
        unknown keyword.

        Parameters
        ----------
        start : datetime.date | str
            Start date of protection / premium accrual (a date or an ISO
            8601 string).
        end : datetime.date | str
            End date of protection / premium accrual.
        frequency : Tenor
            Payment frequency.
        day_count : DayCount | str
            Day count convention for accrual.
        coupon_bp : Decimal | Rate | Bps | float | str
            Contractual running coupon in basis points (``"100"`` = 1%).
            A ``Rate`` is converted from its decimal fraction.
        discount_curve_id : str
            Discount curve identifier for pricing this leg.
        date_regime : str
            ``"standard"`` for the quarterly CDS 20th dates from the roll on
            or before ``start`` (requires quarterly frequency; the regime owns
            the stub), or ``"bespoke"`` for a schedule from ``frequency`` and
            ``stub``. Required; there is no default regime.
        stub : StubKind | str, default "short_front"
            Stub period handling rule.
        business_day_convention : str, default "modified_following"
            Business day convention for payment dates.
        calendar_id : str, optional
            Calendar used for business day adjustments.

        Raises
        ------
        ValueError
            If a required field is missing, a keyword is unknown, an enum
            value or date string is invalid, or ``coupon_bp`` cannot be represented as a decimal.
        TypeError
            If a positional argument is passed, or a value is not
            JSON-encodable (neither a wire value nor a typed wrapper).

        Examples
        --------
            >>> from finstack_quant.core.dates import DayCount, Tenor
        >>> from finstack_quant.valuations.instruments import PremiumLegSpec
        >>> leg = PremiumLegSpec(
        ...     start="2024-03-20",
        ...     end="2029-06-20",
        ...     frequency=Tenor.quarterly(),
        ...     day_count=DayCount.ACT_360,
        ...     coupon_bp="100",
        ...     discount_curve_id="USD-OIS",
        ...     date_regime="standard",
        ... )
        >>> leg.discount_curve_id
        'USD-OIS'
        """
        ...

    @classmethod
    def from_json(cls, json: str) -> PremiumLegSpec:
        """
        Deserialize a premium-leg spec from its serde JSON object.

        Parameters
        ----------
        json : str
            JSON object with the same fields as the Rust ``PremiumLegSpec`` (the value
            ``PremiumLegSpec.to_json`` returns).

        Returns
        -------
        PremiumLegSpec
            The validated leg.

        Raises
        ------
        ValueError
            If the JSON is malformed, has unknown fields, or fails validation.

        Examples
        --------
            >>> from finstack_quant.core.dates import DayCount, Tenor
        >>> from finstack_quant.valuations.instruments import PremiumLegSpec
        >>> leg = PremiumLegSpec(
        ...     start="2024-03-20",
        ...     end="2029-06-20",
        ...     frequency=Tenor.quarterly(),
        ...     day_count=DayCount.ACT_360,
        ...     coupon_bp="100",
        ...     discount_curve_id="USD-OIS",
        ...     date_regime="standard",
        ... )
        >>> PremiumLegSpec.from_json(leg.to_json()).coupon_bp
        100.0
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to the serde JSON object accepted by :meth:`PremiumLegSpec.from_json`.

        Returns
        -------
        str
            JSON object (a leg is not an instrument envelope).

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def to_dict(self) -> dict[str, object]:
        """
        Serde form of the premium-leg spec as a plain Python ``dict``.

        Returns
        -------
        dict[str, object]
            JSON-compatible dict with one key per Rust field.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style rendering of every field, e.g.
        ``PremiumLegSpec(discount_curve_id='USD-OIS', ...)``.

        Returns
        -------
        str
            ``PremiumLegSpec(<field>=<value>, ...)``.

        Notes
        -----
        This method does not raise.
        """
        ...
    @property
    def date_regime(self) -> str:
        """Contractual date regime of the premium schedule.

        Returns
        -------
        str
            ``"standard"`` for the quarterly CDS roll dates (20th of
            Mar/Jun/Sep/Dec) or ``"bespoke"`` for a schedule from
            ``frequency`` and ``stub``.

        Notes
        -----
        This accessor does not raise; it returns the stored regime.
        """
        ...

    @property
    def discount_curve_id(self) -> str:
        """
        Discount curve identifier.

        Returns
        -------
        str
            Curve id used to discount this leg.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def frequency(self) -> Tenor:
        """
        Payment frequency.

        Returns
        -------
        Tenor
            The payment tenor.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def day_count(self) -> DayCount:
        """
        Accrual day-count convention.

        Returns
        -------
        DayCount
            The day count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def business_day_convention(self) -> str:
        """
        Business day convention (serde string).

        Returns
        -------
        str
            ``"modified_following"`` unless overridden.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def calendar_id(self) -> str | None:
        """
        Payment calendar identifier.

        Returns
        -------
        str | None
            Calendar id, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def stub(self) -> StubKind:
        """
        Stub-period handling rule for the schedule.

        Returns
        -------
        StubKind
            The ``StubKind`` variant (``NONE``, ``SHORT_FRONT``, ...).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def start(self) -> datetime.date:
        """
        Accrual start date.

        Returns
        -------
        datetime.date
            The start date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def end(self) -> datetime.date:
        """
        Accrual end date.

        Returns
        -------
        datetime.date
            The end date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def coupon_bp(self) -> float:
        """
        Contractual running coupon in basis points.

        Returns
        -------
        float
            ``100.0`` for 100bp.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...

class ProtectionLegSpec:
    """
    Protection (default-contingent) leg of a CDS or CDS index.

    Thin typed wrapper for the canonical Rust ``ProtectionLegSpec``. Used by
    :class:`CreditDefaultSwap` and :class:`CdsIndex` builders. Immutable;
    fields are readable through properties and ``to_json`` / ``from_json``
    (and therefore ``pickle``) round-trip the wire form.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import ProtectionLegSpec
    >>> leg = ProtectionLegSpec("ACME-CDS", 0.4, 3)
    >>> leg.recovery_rate
    0.4
    """

    def __init__(self, credit_curve_id: str, recovery_rate: float, settlement_delay: int) -> None:
        """
        Create a protection leg.

        Parameters
        ----------
        credit_curve_id : str
            Hazard/credit curve identifier for default probabilities.
        recovery_rate : float
            Recovery rate in ``[0.0, 1.0)`` (e.g. 0.4 = 40%).
        settlement_delay : int
            Settlement delay in business days between the credit event and the
            protection payment. Required: the lag is a contract term (ISDA North
            America uses 3, ISDA Europe uses 1); read it from
            ``ConventionRegistry().resolve_cds(...).settlement_days`` when the
            contract follows a standard convention.

        Raises
        ------
        ValueError
            If ``recovery_rate`` is outside ``[0.0, 1.0)``.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import ProtectionLegSpec
        >>> leg = ProtectionLegSpec("ACME-CDS", 0.4, 3)
        >>> leg.settlement_delay
        3
        """
        ...

    @classmethod
    def from_json(cls, json: str) -> ProtectionLegSpec:
        """
        Deserialize a protection-leg spec from its serde JSON object.

        Parameters
        ----------
        json : str
            JSON object with the same fields as the Rust ``ProtectionLegSpec`` (the value
            ``ProtectionLegSpec.to_json`` returns).

        Returns
        -------
        ProtectionLegSpec
            The validated leg.

        Raises
        ------
        ValueError
            If the JSON is malformed, has unknown fields, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import ProtectionLegSpec
        >>> leg = ProtectionLegSpec("ACME-CDS", 0.4, 3)
        >>> ProtectionLegSpec.from_json(leg.to_json()).credit_curve_id
        'ACME-CDS'
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to the serde JSON object accepted by :meth:`ProtectionLegSpec.from_json`.

        Returns
        -------
        str
            JSON object (a leg is not an instrument envelope).

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def to_dict(self) -> dict[str, object]:
        """
        Serde form of the protection-leg spec as a plain Python ``dict``.

        Returns
        -------
        dict[str, object]
            JSON-compatible dict with one key per Rust field.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style rendering of every field, e.g.
        ``ProtectionLegSpec(discount_curve_id='USD-OIS', ...)``.

        Returns
        -------
        str
            ``ProtectionLegSpec(<field>=<value>, ...)``.

        Notes
        -----
        This method does not raise.
        """
        ...
    @property
    def credit_curve_id(self) -> str:
        """
        Hazard / credit curve identifier.

        Returns
        -------
        str
            Curve id used for survival probabilities.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def recovery_rate(self) -> float:
        """
        Recovery rate as a decimal.

        Returns
        -------
        float
            Value in ``[0.0, 1.0)``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def settlement_delay(self) -> int:
        """
        Settlement delay in business days after a credit event.

        Returns
        -------
        int
            Number of business days between default and protection settlement.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...
