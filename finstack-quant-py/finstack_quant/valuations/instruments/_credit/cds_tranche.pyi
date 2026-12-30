"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/credit/cds_tranche.rs``."""

from __future__ import annotations

import datetime
from typing import Any, Literal
import pandas as pd
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.valuations import PoolLossParams, TrancheCreditEvent, TrancheCopula
from finstack_quant.core.dates import BusinessDayConvention, DayCount, StubKind, Tenor
from finstack_quant.core.money import Money
from finstack_quant.core.types import Attributes, Bps
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import InstrumentPricingOverrides, ScenarioPricingOverrides

class CdsTranche(_FactoryOnly):
    """
    Synthetic CDO / index tranche (typed wrapper for the canonical Rust
    ``CdsTranche``): protection on portfolio losses between ``attach_pct``
    and ``detach_pct`` (percent points), paying ``coupon_bp`` on the
    surviving tranche notional. The selected copula and dated pool events
    determine the loss distribution for ``credit_index_id``.

    Construct via :meth:`CdsTranche.standard` (standard quarterly ACT/360
    schedule), :meth:`CdsTranche.builder`, :meth:`CdsTranche.example` or
    :meth:`CdsTranche.from_json`. Every public Rust field is readable as a
    property. Price it and compute metrics such as ``expected_loss`` and
    ``jump_to_default`` with :func:`price_instrument`.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import CdsTranche
    >>> tranche = CdsTranche.example()
    >>> (tranche.attach_pct, tranche.detach_pct, tranche.side)
    (0.0, 3.0, 'pay')
    """

    @staticmethod
    def builder() -> CdsTrancheBuilder:
        """
        Create a fluent builder (mirrors Rust ``CdsTranche::builder()``).

        Returns
        -------
        CdsTrancheBuilder
            A builder with fluent, consuming setter methods.

        Notes
        -----
        This factory does not raise; it returns an empty builder.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CdsTranche
        >>> builder = CdsTranche.builder()
        >>> builder.id("EXAMPLE") is builder
        True
        """
        ...

    def to_builder(self) -> CdsTrancheBuilder:
        """Copy this CDS tranche into an independent editable builder.

        Returns
        -------
        CdsTrancheBuilder
            Builder seeded with the attachment and detachment points, index conventions and pricing overrides.

        Notes
        -----
        This method does not raise or change the original instrument.
        """
        ...
    @staticmethod
    def from_json(json: str) -> CdsTranche:
        """
        Deserialize a validated CdsTranche from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"cds_tranche"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        CdsTranche
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CdsTranche
        >>> CdsTranche.from_json(CdsTranche.example().to_json()).id
        'CDXIG-42-0X3'
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to a canonical ``finstack_quant.instrument/1`` envelope.

        Returns
        -------
        str
            Canonical instrument envelope accepted by :func:`price_instrument`
            and :meth:`CdsTranche.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def to_dict(self) -> dict[str, object]:
        """
        Serde form of the instrument spec as a plain Python ``dict``.

        Returns
        -------
        dict[str, object]
            The ``spec`` object of the instrument envelope (JSON-compatible
            values: ``str``, ``float``, ``dict``, ``list``, ``None``).

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def market_dependencies(self) -> dict[str, object]:
        """
        Market-data dependencies declared by the Rust ``Instrument`` trait.

        Returns
        -------
        dict[str, object]
            Serde form of ``MarketDependencies`` (``curves`` grouped by role,
            ``credit_index_ids``, ``market_scalar_ids``,
            ``volatility_dependencies``, ``fx_pairs``, ``series_ids``).

        Raises
        ------
        ValueError
            If the instrument cannot enumerate its dependencies.
        """
        ...
    @property
    def id(self) -> str:
        """
        Stable instrument identifier used in market lookup and results.

        Returns
        -------
        str
            The unique instrument identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def default_model(self) -> str:
        """
        Canonical model key used when ``model="default"`` is passed to ``price_instrument``.

        Returns
        -------
        str
            Registered model key such as ``"hazard_rate"`` or ``"black76"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def instrument_pricing_overrides(self) -> dict[str, object]:
        """
        Instrument-owned pricing inputs (``InstrumentPricingOverrides``) in serde form.

        Returns
        -------
        dict[str, object]
            ``market_quotes`` (quoted clean price, yield, spreads, implied
            volatility, premium) and ``model_config`` (tree model and steps, Monte
            Carlo and Hull-White parameters). Empty sections are omitted; ``{}``
            when none is set.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def metric_pricing_overrides(self) -> dict[str, object]:
        """
        Metric-time pricing configuration (``MetricPricingOverrides``) in serde form.

        Returns
        -------
        dict[str, object]
            Bump sizes, theta period and the other metric settings stored on
            the instrument; unset fields are ``None`` or omitted. A
            ``price(..., extras={"metric_pricing_overrides": ...})`` patch is
            merged over it per call.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def scenario_pricing_overrides(self) -> dict[str, object]:
        """
        Scenario-only pricing adjustments (``ScenarioPricingOverrides``) in serde form.

        Returns
        -------
        dict[str, object]
            ``scenario_price_shock_decimal`` and ``scenario_spread_shock_bp``;
            ``{}`` when none is set.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def attributes(self) -> Attributes:
        """
        Instrument attributes (tags and metadata) used for scenario selection.

        Returns
        -------
        Attributes
            The attribute bag; empty when none were set.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @staticmethod
    def example() -> CdsTranche:
        """
        Canonical CDX.NA.IG 42 equity (0–3%) tranche, USD 10,000,000 (mirrors
        Rust ``CdsTranche::example``): buy protection, 100bp running, maturity
        2029-12-20, curves ``USD-OIS`` / ``CDX.NA.IG.HAZARD``.

        Returns
        -------
        CdsTranche
            The example tranche.

        Raises
        ------
        ValueError
            If the example instrument fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CdsTranche
        >>> CdsTranche.example().credit_index_id
        'CDX.NA.IG.HAZARD'
        """
        ...
    @staticmethod
    def standard(
        id: str,
        params: CdsTrancheParams,
        discount_curve_id: str,
        credit_index_id: str,
        side: Literal["pay", "receive"],
    ) -> CdsTranche:
        """
        Build a tranche on the standard schedule (mirrors Rust
        ``CdsTranche::standard``): quarterly, ACT/360, Following, weekends-only
        calendar, short-front stub.

        Parameters
        ----------
        id : str
            Unique instrument identifier.
        params : CdsTrancheParams
            Economic terms (attach/detach, notional, maturity, coupon).
        discount_curve_id : str
            Discount curve identifier.
        credit_index_id : str
            Credit index identifier for the loss distribution.
        side : {"pay", "receive"}
            Tranche side: ``"pay"`` buys protection, ``"receive"`` sells it.

        Returns
        -------
        CdsTranche
            The validated tranche.

        Raises
        ------
        ValueError
            If ``side`` is unknown or the parameters fail validation
            (``attach_pct >= detach_pct``, strikes outside ``[0, 100]``, or an unrepresentable width).

        Examples
        --------
        >>> from finstack_quant.core.currency import Currency
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations.instruments import CdsTranche, CdsTrancheParams
        >>> params = CdsTrancheParams.gaussian_mezzanine_tranche(
        ...     "CDX.NA.IG", 42, Money(1e7, Currency("USD")), "2029-12-20", 100.0
        ... )
        >>> tranche = CdsTranche.standard("CDX-42-3X7", params, "USD-OIS", "CDX.NA.IG.HAZARD", "pay")
        >>> (tranche.day_count, tranche.business_day_convention)
        (DayCount.ACT_360, 'following')
        """
        ...

    @property
    def index_name(self) -> str:
        """
        Underlying index name.

        Returns
        -------
        str
            The index name.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def series(self) -> int:
        """
        Index series number.

        Returns
        -------
        int
            The series number.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def attach_pct(self) -> float:
        """
        Attachment point in percent.

        Returns
        -------
        float
            Attachment (``3.0`` = 3%).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def detach_pct(self) -> float:
        """
        Detachment point in percent.

        Returns
        -------
        float
            Detachment (``7.0`` = 7%).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def notional(self) -> Money:
        """
        Tranche notional.

        Returns
        -------
        Money
            Currency-tagged notional.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def maturity(self) -> datetime.date:
        """
        Scheduled maturity.

        Returns
        -------
        datetime.date
            The maturity date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def coupon_bp(self) -> float:
        """
        Contractual running coupon (bp) paid on the tranche premium leg.

        Returns
        -------
        float
            Coupon quoted in basis points per annum on the outstanding
            tranche notional (for example ``100.0`` for a 100 bp coupon),
            not as a decimal rate. Accrues on the premium-leg day count.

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
            The coupon tenor (typically quarterly).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def day_count(self) -> DayCount:
        """
        Day count convention.

        Returns
        -------
        DayCount
            ``DayCount.ACT_360`` for standard tranches.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def business_day_convention(self) -> str:
        """
        Business day convention (serde name).

        Returns
        -------
        str
            ``"modified_following"`` unless set otherwise.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def calendar_id(self) -> str | None:
        """
        Holiday calendar identifier.

        Returns
        -------
        str | None
            The calendar id, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def discount_curve_id(self) -> str:
        """
        Discount curve identifier.

        Returns
        -------
        str
            The curve id.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def credit_index_id(self) -> str:
        """
        Credit index identifier for the loss distribution.

        Returns
        -------
        str
            The credit index id.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def side(self) -> str:
        """
        Direction of the tranche position from the holder's perspective.

        Returns
        -------
        str
            Serde string, either ``"pay"`` (buys protection: pays the running
            coupon and receives tranche loss payments) or
            ``"receive"`` (sells protection: receives the coupon and pays
            losses), matching the CDS and CDS index ``side``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def start_date(self) -> datetime.date | None:
        """
        Explicit contract start (effective) date for schedule anchoring.

        Returns
        -------
        datetime.date | None
            The date, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def index_version(self) -> int:
        """Identify the published index version within the series.

        Returns
        -------
        int
            Positive version number, starting at one.

        This property does not raise.
        """
        ...
    @property
    def credit_events(self) -> list[TrancheCreditEvent]:
        """Read the recognized loss and recovery history.

        Returns
        -------
        list[TrancheCreditEvent]
            Dated incremental loss and recovery fractions of original pool principal.

        This property does not raise.
        """
        ...
    @property
    def copula(self) -> TrancheCopula:
        """Identify the dependence model used for tranche valuation.

        Returns
        -------
        TrancheCopula
            Explicit copula specification or a fitted Student-t parameter reference.

        This property does not raise.
        """
        ...
    @property
    def date_regime(self) -> str:
        """
        Contractual date regime of the coupon schedule.

        Returns
        -------
        str
            ``"standard"`` for the CDS roll dates (20th of Mar/Jun/Sep/Dec);
            ``"bespoke"`` for a ``frequency``/``stub`` schedule.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def stub(self) -> StubKind:
        """
        Stub convention for a bespoke coupon schedule.

        Returns
        -------
        StubKind
            The stub rule (``short_front`` by default).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def upfront(self) -> tuple[datetime.date, Money] | None:
        """
        Upfront payment as ``(payment_date, amount)``.

        Returns
        -------
        tuple[datetime.date, Money] | None
            The pair, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def expiry(self) -> datetime.date | None:
        """
        Maturity as seen by the pricer.

        Returns
        -------
        datetime.date | None
            The maturity, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    def __repr__(self) -> str:
        """The instrument identifier and a short summary of its fields.

        Returns
        -------
        str
            The type name, instrument identifier, and a bounded summary of its canonical wire fields.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical instrument JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored instrument fails.
        """
        ...

class CdsTrancheBuilder(_FactoryOnly):
    """
    Fluent builder for :class:`CdsTranche`; wraps the Rust
    ``FinancialBuilder`` output one setter for one setter.

    The builder requires the credit event history and copula. ``date_regime`` is
    required, ``stub`` defaults to ``"short_front"`` and
    ``business_day_convention`` to
    ``"modified_following"``. Builders are consumed by ``build()``; create a
    new builder per instrument. Required fields: ``id``, ``index_name``,
    ``series``, ``attach_pct``, ``detach_pct``, ``notional``, ``maturity``,
    ``coupon_bp``, ``frequency``, ``day_count``,
    ``discount_curve_id``, ``credit_index_id``, ``side``, ``date_regime``.

    Examples
    --------
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.dates import DayCount, Tenor
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import CdsTranche
    >>> tranche = (
    ...     CdsTranche
    ...     .builder()
    ...     .id("CDX-IG-42-3-7")
    ...     .index_name("CDX.NA.IG")
    ...     .series(42)
    ...     .index_version(1)
    ...     .credit_events([])
    ...     .copula({"type": "explicit", "spec": {"type": "gaussian"}})
    ...     .attach_pct(3.0)
    ...     .detach_pct(7.0)
    ...     .notional(Money(10_000_000.0, Currency("USD")))
    ...     .maturity("2029-06-20")
    ...     .coupon_bp(100.0)
    ...     .frequency(Tenor.quarterly())
    ...     .day_count(DayCount.ACT_360)
    ...     .discount_curve_id("USD-OIS")
    ...     .credit_index_id("CDX-IG-42-CURVE")
    ...     .side("pay")
    ...     .date_regime("standard")
    ...     .build()
    ... )
    >>> tranche.coupon_bp
    100.0
    """

    def id(self, value: str) -> CdsTrancheBuilder:
        """
        Set the instrument identifier.

        Parameters
        ----------
        value : str
            Unique identifier for the tranche trade.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def index_name(self, value: str) -> CdsTrancheBuilder:
        """
        Set the underlying index name.

        Parameters
        ----------
        value : str
            Index name, e.g. ``"CDX.NA.IG"``, ``"CDX.NA.HY"``, ``"iTraxx EUR"``.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def series(self, value: int) -> CdsTrancheBuilder:
        """
        Set the series number.

        Parameters
        ----------
        value : int
            Series number, e.g. ``42``.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def attach_pct(self, value: float) -> CdsTrancheBuilder:
        """
        Set the attachment point.

        Parameters
        ----------
        value : float
            Attachment point quoted in percent (``0.0`` for equity; ``3.0`` for a tranche attaching at 3%).

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def detach_pct(self, value: float) -> CdsTrancheBuilder:
        """
        Set the detachment point.

        Parameters
        ----------
        value : float
            Detachment in percentage points (``0.5`` for 0.5%, ``3.0`` for 3%).

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def notional(self, value: Money) -> CdsTrancheBuilder:
        """
        Set the notional amount of the tranche.

        Parameters
        ----------
        value : Money
            Notional amount of the tranche.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def maturity(self, value: datetime.date | datetime.datetime | pd.Timestamp | str) -> CdsTrancheBuilder:
        """
        Set the maturity date of the tranche.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str
            Maturity date (ISO 8601 strings accepted).

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or the date cannot be interpreted.
        """
        ...
    def coupon_bp(self, value: float | Bps) -> CdsTrancheBuilder:
        """
        Set the running coupon.

        Parameters
        ----------
        value : float | Bps
            Running coupon in basis points (``100.0`` = 1.00%).

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        TypeError
            If ``value`` is neither a number nor ``Bps``.
        """
        ...
    def frequency(self, value: Tenor | str) -> CdsTrancheBuilder:
        """
        Set the payment frequency.

        Parameters
        ----------
        value : Tenor | str
            Payment frequency (typically quarterly, ``"3M"``).

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or a tenor string cannot be parsed.
        """
        ...
    def day_count(self, value: DayCount | str) -> CdsTrancheBuilder:
        """
        Set the day count convention.

        Parameters
        ----------
        value : DayCount | str
            Day count convention (typically ``DayCount.ACT_360`` / ``"act_360"``).

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or a string name is not a recognized day count.
        """
        ...
    def business_day_convention(self, value: BusinessDayConvention | str) -> CdsTrancheBuilder:
        """
        Set the business day convention for coupon dates.

        Parameters
        ----------
        value : BusinessDayConvention | str
            Roll rule (``"modified_following"`` when never set).

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or a string name is not a recognized convention.
        """
        ...
    def calendar_id(self, value: str) -> CdsTrancheBuilder:
        """
        Set the holiday calendar identifier.

        Parameters
        ----------
        value : str
            Holiday calendar identifier.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def discount_curve_id(self, value: str) -> CdsTrancheBuilder:
        """
        Set the discount curve identifier (by quote currency).

        Parameters
        ----------
        value : str
            Discount curve identifier.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def credit_index_id(self, value: str) -> CdsTrancheBuilder:
        """
        Set the credit index identifier for survival/loss modeling.

        Parameters
        ----------
        value : str
            Credit index identifier.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def side(self, value: Literal["pay", "receive"]) -> CdsTrancheBuilder:
        """
        Set the tranche side (``"pay"`` buys protection, ``"receive"`` sells it).

        Parameters
        ----------
        value : Literal["pay", "receive"]
            Tranche side.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` is not a recognized side.
        """
        ...
    def start_date(self, value: datetime.date | datetime.datetime | pd.Timestamp | str) -> CdsTrancheBuilder:
        """
        Set the contract start (effective) date for schedule anchoring.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str
            Effective date. Required for the bespoke regime; under the standard regime it defaults to the CDS roll date on or before the valuation date and must be a roll date.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or the date cannot be interpreted.
        """
        ...
    def index_version(self, value: int) -> CdsTrancheBuilder:
        """Identify the published index version within the series.

        Parameters
        ----------
        value : int
            Positive version number, starting at one.

        Returns
        -------
        CdsTrancheBuilder
            The builder for further configuration.

        Raises
        ------
        ValueError
            If the value is invalid or the builder was consumed.
        """
        ...
    def credit_events(self, value: list[TrancheCreditEvent]) -> CdsTrancheBuilder:
        """Read the recognized loss and recovery history.

        Parameters
        ----------
        value : list[TrancheCreditEvent]
            Dated incremental loss and recovery fractions of original pool principal.

        Returns
        -------
        CdsTrancheBuilder
            The builder for further configuration.

        Raises
        ------
        ValueError
            If the value is invalid or the builder was consumed.
        """
        ...
    def copula(self, value: TrancheCopula) -> CdsTrancheBuilder:
        """Identify the dependence model used for tranche valuation.

        Parameters
        ----------
        value : TrancheCopula
            Explicit copula specification or a fitted Student-t parameter reference.

        Returns
        -------
        CdsTrancheBuilder
            The builder for further configuration.

        Raises
        ------
        ValueError
            If the value is invalid or the builder was consumed.
        """
        ...
    def date_regime(self, value: Literal["standard", "bespoke"]) -> CdsTrancheBuilder:
        """
        Set the contractual date regime of the coupon schedule.

        Parameters
        ----------
        value : str
            ``"standard"`` for the CDS roll dates (20th of Mar, Jun, Sep, Dec),
            which pay quarterly, or ``"bespoke"`` for a schedule from
            ``frequency`` and ``stub``. Required.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or the regime is unknown.
        """
        ...
    def stub(
        self, value: StubKind | Literal["none", "short_front", "long_front", "short_back", "long_back"]
    ) -> CdsTrancheBuilder:
        """
        Set the stub convention for a bespoke coupon schedule.

        Parameters
        ----------
        value : StubKind | str
            Stub rule of a bespoke schedule; ``"short_front"`` when never set.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or the stub is unknown.
        """
        ...
    def upfront(self, value: tuple[datetime.date | datetime.datetime | pd.Timestamp | str, Money]) -> CdsTrancheBuilder:
        """
        Set the upfront payment.

        Parameters
        ----------
        value : tuple[datetime.date | datetime.datetime | pd.Timestamp | str, Money]
            ``(payment_date, amount)``; the amount currency must match the tranche notional.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        TypeError
            If ``value`` is not a ``(date, Money)`` pair.
        """
        ...
    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> CdsTrancheBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> CdsTrancheBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> CdsTrancheBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def attributes(self, value: Attributes | dict[str, Any] | None) -> CdsTrancheBuilder:
        """
        Set instrument attributes (tags and metadata).

        Parameters
        ----------
        value : Attributes | dict | None
            Attribute bag: an ``Attributes`` or its serde ``dict`` form
            (``{"tags": [...], "meta": {...}}``, as ``to_dict()`` returns it);
            ``None`` clears it.

        Returns
        -------
        CdsTrancheBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        TypeError
            If ``value`` is neither ``Attributes``, a ``dict`` nor ``None``.
        ValueError
            If the ``dict`` has a key other than ``tags`` / ``meta`` or a non-string tag or value.
        """
        ...
    def __repr__(self) -> str:
        """Whether the builder has been consumed.

        Returns
        -------
        str
            ``CdsTrancheBuilder(consumed=False)`` before build and ``consumed=True`` after build.
        """
        ...
    def build(self) -> CdsTranche:
        """
        Build the validated CDS tranche.

        Runs only the Rust ``CdsTrancheBuilder::build`` validation (structural
        invariants); pricing-time checks run in :func:`price_instrument`.

        Returns
        -------
        CdsTranche
            The validated instrument.

        Raises
        ------
        ValueError
            If the builder was already consumed, a required field is missing
            (the message names the builder and every missing field, e.g.
            ``CdsTrancheBuilder: missing required field 'id'``), or the instrument
            fails validation (``attach_pct >= detach_pct``, strikes outside ``[0, 100]``, or invalid loss history).
        """
        ...

class CdsTrancheParams:
    """
    Economic terms of an index tranche (typed wrapper for the Rust
    ``CdsTrancheParams``). Attachment and detachment are quoted in percent
    points (``3.0`` = 3%), the running coupon in basis points. Pass to
    :meth:`CdsTranche.standard` for a tranche on the standard quarterly
    ACT/360 schedule.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import CdsTrancheParams
    >>> params = CdsTrancheParams.gaussian_mezzanine_tranche(
    ...     "CDX.NA.IG", 42, Money(10_000_000.0, Currency("USD")), datetime.date(2029, 12, 20), 100.0
    ... )
    >>> (params.attach_pct, params.detach_pct)
    (3.0, 7.0)
    """

    def __init__(
        self,
        *,
        index_name: str,
        series: int,
        attach_pct: float,
        detach_pct: float,
        notional: Money,
        maturity: datetime.date | str,
        coupon_bp: float,
        index_version: int,
        credit_events: list[TrancheCreditEvent],
        copula: TrancheCopula,
    ) -> None:
        """
        Describe a tranche on a credit index.

        Every field is keyword-only: Rust reads the keywords as the
        ``CdsTrancheParams`` wire struct and rejects unknown keywords.

        Parameters
        ----------
        index_name : str
            Underlying index name, e.g. ``"CDX.NA.IG"``.
        series : int
            Index series number.
        attach_pct : float
            Attachment point in percent (``3.0`` = 3%).
        detach_pct : float
            Detachment point in percent (``7.0`` = 7%); must exceed ``attach_pct``.
        notional : Money
            Tranche notional.
        maturity : datetime.date | str
            Scheduled maturity (an IMM date for standard tranches), a date or
            an ISO 8601 string.
        coupon_bp : float
            Running coupon in basis points (``100.0`` = 1%).
        index_version : int
            Published index version, starting at one.
        credit_events : list[TrancheCreditEvent]
            Dated portfolio losses and recoveries in fractions of the original pool. Supply an empty list for a pristine index.
        copula : TrancheCopula
            Explicit dependence specification or a fitted Student-t reference.

        Raises
        ------
        ValueError
            If a required field is missing, a keyword is unknown,
            the credit event history or copula is invalid or a date string is invalid.
        TypeError
            If a positional argument is passed, or a value is not
            JSON-encodable (neither a wire value nor a typed wrapper).

        Examples
        --------
        >>> from finstack_quant.core.currency import Currency
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations.instruments import CdsTrancheParams
        >>> CdsTrancheParams(
        ...     index_name="CDX.NA.IG",
        ...     series=42,
        ...     index_version=1,
        ...     copula={"type": "explicit", "spec": {"type": "gaussian"}},
        ...     credit_events=[],
        ...     attach_pct=7.0,
        ...     detach_pct=15.0,
        ...     notional=Money(5_000_000.0, Currency("USD")),
        ...     maturity="2029-12-20",
        ...     coupon_bp=100.0,
        ... ).coupon_bp
        100.0
        """
        ...
    @staticmethod
    def gaussian_equity_tranche(
        index_name: str,
        series: int,
        notional: Money,
        maturity: datetime.date | datetime.datetime | pd.Timestamp | str,
        coupon_bp: float | Bps,
    ) -> CdsTrancheParams:
        """
        Standard equity tranche (0%–3%).

        Parameters
        ----------
        index_name : str
            Underlying index name.
        series : int
            Index series number.
        notional : Money
            Positive face amount in the tranche currency.
        maturity : datetime.date | datetime.datetime | pd.Timestamp | str
            Scheduled maturity.
        coupon_bp : float | Bps
            Finite running coupon in basis points.

        Returns
        -------
        CdsTrancheParams
            Tranche terms with ``attach_pct=0.0`` and ``detach_pct=3.0``.

        Raises
        ------
        ValueError
            If ``maturity`` cannot be interpreted, ``notional`` is nonpositive,
            or ``coupon_bp`` is not finite.
        TypeError
            If ``notional`` is not ``Money`` or ``coupon_bp`` is neither a number nor ``Bps``.
        OverflowError
            If ``series`` is outside the unsigned 16-bit range.

        Examples
        --------
        >>> from finstack_quant.core.currency import Currency
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations.instruments import CdsTrancheParams
        >>> CdsTrancheParams.gaussian_equity_tranche(
        ...     "CDX.NA.IG", 42, Money(1e7, Currency("USD")), "2029-12-20", 500.0
        ... ).detach_pct
        3.0
        """
        ...
    @staticmethod
    def gaussian_mezzanine_tranche(
        index_name: str,
        series: int,
        notional: Money,
        maturity: datetime.date | datetime.datetime | pd.Timestamp | str,
        coupon_bp: float | Bps,
    ) -> CdsTrancheParams:
        """
        Standard mezzanine tranche (3%–7%).

        Parameters
        ----------
        index_name : str
            Underlying index name.
        series : int
            Index series number.
        notional : Money
            Positive face amount in the tranche currency.
        maturity : datetime.date | datetime.datetime | pd.Timestamp | str
            Scheduled maturity.
        coupon_bp : float | Bps
            Finite running coupon in basis points.

        Returns
        -------
        CdsTrancheParams
            Tranche terms with ``attach_pct=3.0`` and ``detach_pct=7.0``.

        Raises
        ------
        ValueError
            If ``maturity`` cannot be interpreted, ``notional`` is nonpositive,
            or ``coupon_bp`` is not finite.
        TypeError
            If ``notional`` is not ``Money`` or ``coupon_bp`` is neither a number nor ``Bps``.
        OverflowError
            If ``series`` is outside the unsigned 16-bit range.

        Examples
        --------
        >>> from finstack_quant.core.currency import Currency
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations.instruments import CdsTrancheParams
        >>> CdsTrancheParams.gaussian_mezzanine_tranche(
        ...     "CDX.NA.IG", 42, Money(1e7, Currency("USD")), "2029-12-20", 100.0
        ... ).attach_pct
        3.0
        """
        ...
    @property
    def index_name(self) -> str:
        """
        Underlying index name.

        Returns
        -------
        str
            The index name.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def series(self) -> int:
        """
        Index series number.

        Returns
        -------
        int
            The series number.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def attach_pct(self) -> float:
        """
        Attachment point in percent.

        Returns
        -------
        float
            Attachment (``3.0`` = 3%).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def detach_pct(self) -> float:
        """
        Detachment point in percent.

        Returns
        -------
        float
            Detachment (``7.0`` = 7%).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def notional(self) -> Money:
        """
        Tranche notional.

        Returns
        -------
        Money
            Currency-tagged notional.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def maturity(self) -> datetime.date:
        """
        Scheduled maturity.

        Returns
        -------
        datetime.date
            The maturity date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def coupon_bp(self) -> float:
        """
        Contractual running coupon (bp) paid on the tranche premium leg.

        Returns
        -------
        float
            Coupon quoted in basis points per annum on the outstanding
            tranche notional (for example ``100.0`` for a 100 bp coupon),
            not as a decimal rate. Accrues on the premium-leg day count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def index_version(self) -> int:
        """Identify the published index version within the series.

        Returns
        -------
        int
            Positive version number, starting at one.

        This property does not raise.
        """
        ...
    @property
    def credit_events(self) -> list[TrancheCreditEvent]:
        """Read the recognized loss and recovery history.

        Returns
        -------
        list[TrancheCreditEvent]
            Dated incremental loss and recovery fractions of original pool principal.

        This property does not raise.
        """
        ...
    @property
    def copula(self) -> TrancheCopula:
        """Identify the dependence model used for tranche valuation.

        Returns
        -------
        TrancheCopula
            Explicit copula specification or a fitted Student-t parameter reference.

        This property does not raise.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style rendering of the key economics, e.g. ``CdsTrancheParams(index_name='CDX.NA.IG', series=42, attach_pct=3.0, detach_pct=7.0, ...)``.

        Returns
        -------
        str
            ``CdsTrancheParams(<field>=<value>, ...)``.

        Notes
        -----
        This method does not raise; it renders stored values.
        """
        ...

    def to_json(self) -> str:
        """Serialize the validated CDS tranche terms to canonical JSON.

        Returns
        -------
        str
            Compact JSON accepted by ``CdsTrancheParams.from_json``.

        Raises
        ------
        ValueError
            If the stored value cannot be encoded as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CdsTrancheParams:
        """Read the validated CDS tranche terms from canonical JSON.

        Parameters
        ----------
        json : str
            A term object with attachment and detachment in percentage points, exact Money, ISO maturity, coupon in basis points, and explicit credit history and copula.

        Returns
        -------
        CdsTrancheParams
            The reconstructed value with its native field values preserved.

        Raises
        ------
        ValueError
            If the JSON is malformed or the tranche violates native term validation.

        Examples
        --------
        >>> from datetime import date
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations.instruments import CdsTrancheParams
        >>> params = CdsTrancheParams.gaussian_equity_tranche(
        ...     "CDX.NA.IG", 42, Money(1000000, "USD"), date(2030, 6, 20), 500
        ... )
        >>> CdsTrancheParams.from_json(params.to_json()).detach_pct
        3.0
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the canonical JSON decoder and arguments for pickle."""
        ...

class PoolLossDistribution(_FactoryOnly):
    """
    Loss levels of a finite homogeneous credit pool and their probabilities.

    Returned by :func:`pool_loss_distribution`.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import PoolLossDistribution
    >>> two_names = PoolLossDistribution.from_json('{"losses": [0.0, 0.3, 0.6], "probabilities": [0.81, 0.18, 0.01]}')
    >>> two_names.losses
    [0.0, 0.3, 0.6]
    """

    @property
    def losses(self) -> list[float]:
        """
        Pool loss after 0, 1, ... N defaults.

        Returns
        -------
        list[float]
            Increasing fractions of pool notional, one more than the number of names.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def probabilities(self) -> list[float]:
        """
        Probability of each loss.

        Returns
        -------
        list[float]
            Decimals in the order of ``losses``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def __repr__(self) -> str:
        """
        One-line summary with the number of loss levels.

        Returns
        -------
        str
            ``PoolLossDistribution(levels=<count>)``.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the JSON shape ``from_json`` accepts.

        Returns
        -------
        str
            The distribution as canonical JSON.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PoolLossDistribution:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            JSON-encoded ``PoolLossDistribution`` (the shape ``to_json`` writes).

        Returns
        -------
        PoolLossDistribution
            The decoded value.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import PoolLossDistribution
        >>> PoolLossDistribution.from_json('{"losses": [0.0], "probabilities": [1.0]}').probabilities
        [1.0]
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the canonical JSON decoder and arguments for pickle."""
        ...

def expected_pool_loss(params: PoolLossParams, cap: float) -> float:
    """
    Expected loss of a finite homogeneous credit pool, counted up to a cap.

    Returns ``E[min(L, cap)]``, where ``L`` is the loss on the whole pool:
    each default loses ``1 - recovery_rate`` of one name's equal share. The
    tranche pricer uses the same calculation for an equity tranche. The
    expected loss between two attachment points is the difference of two
    capped losses. To get the expected capped recovered amount instead, pass
    ``1 - recovery_rate`` as the recovery.

    The correlation is used exactly as given. Tranche pricing smooths a
    correlation near ``0.01`` and ``0.99`` first, so its results differ there.

    Parameters
    ----------
    params : PoolLossParams
        The pool as a dict. Every key is required:

        - ``num_constituents`` (int): number of equally weighted names, at least 1.
        - ``default_probability`` (float): default probability of each name over the horizon, a decimal in ``[0, 1]``.
        - ``recovery_rate`` (float): recovery on each defaulted name, a decimal in ``[0, 1]``.
        - ``correlation`` (float): effective pairwise latent correlation, a decimal in ``[0, 1)``.
        - ``copula`` (CopulaSpec | dict): dependence model, such as ``CopulaSpec.gaussian()``. There is no default.
    cap : float
        Largest loss counted, as a finite non-negative fraction of pool
        notional (``0.03`` for a 3% equity tranche). A cap at or above
        ``1 - recovery_rate`` gives the uncapped expected loss.

    Returns
    -------
    float
        Expected capped loss as a fraction of pool notional.

    Raises
    ------
    ValueError
        If ``params`` has a missing, unknown or out-of-range field, or
        ``cap`` is negative or not finite.
    RuntimeError
        If the factor integration cannot meet its absolute error budget of
        ``1e-10`` of pool notional. A Student-t copula with few degrees of
        freedom often cannot: 6 at a 5% default probability fails.

    Examples
    --------
    >>> from finstack_quant.models.correlation import CopulaSpec
    >>> from finstack_quant.valuations.instruments import expected_pool_loss
    >>> pool = {
    ...     "num_constituents": 125,
    ...     "default_probability": 0.01,
    ...     "recovery_rate": 0.4,
    ...     "correlation": 0.3,
    ...     "copula": CopulaSpec.gaussian(),
    ... }
    >>> round(expected_pool_loss(pool, 0.03), 6)
    0.004849
    """
    ...

def pool_loss_distribution(params: PoolLossParams) -> PoolLossDistribution:
    """
    Probability of every possible loss on a finite homogeneous credit pool.

    Entry ``k`` is the loss after ``k`` defaults,
    ``(1 - recovery_rate) * k / N``, and its probability. Probabilities are
    differences of the cumulative default distribution. Each cumulative
    probability has an absolute error budget of ``1e-10``, so an entry can be
    off by ``2e-10`` and a smaller one can be reported as zero.

    The correlation is used exactly as given, as in
    :func:`expected_pool_loss`. The cost is one factor integration per name.
    Random factor loading and two-factor copulas integrate two factors, which
    takes tens of seconds for an index-sized pool.

    Parameters
    ----------
    params : PoolLossParams
        The pool as a dict. Every key is required:

        - ``num_constituents`` (int): number of equally weighted names, at least 1.
        - ``default_probability`` (float): default probability of each name over the horizon, a decimal in ``[0, 1]``.
        - ``recovery_rate`` (float): recovery on each defaulted name, a decimal in ``[0, 1]``.
        - ``correlation`` (float): effective pairwise latent correlation, a decimal in ``[0, 1)``.
        - ``copula`` (CopulaSpec | dict): dependence model, such as ``CopulaSpec.gaussian()``. There is no default.

    Returns
    -------
    PoolLossDistribution
        Loss levels for 0 to N defaults and their probabilities.

    Raises
    ------
    ValueError
        If ``params`` has a missing, unknown or out-of-range field.
    RuntimeError
        If the factor integration cannot meet its absolute error budget. A
        Student-t copula with few degrees of freedom often cannot: 6 at a 5%
        default probability fails.

    Examples
    --------
    >>> from finstack_quant.models.correlation import CopulaSpec
    >>> from finstack_quant.valuations.instruments import pool_loss_distribution
    >>> distribution = pool_loss_distribution({
    ...     "num_constituents": 2,
    ...     "default_probability": 0.1,
    ...     "recovery_rate": 0.4,
    ...     "correlation": 0.0,
    ...     "copula": CopulaSpec.gaussian(),
    ... })
    >>> [(round(loss, 2), round(p, 6)) for loss, p in zip(distribution.losses, distribution.probabilities)]
    [(0.0, 0.81), (0.3, 0.18), (0.6, 0.01)]
    """
    ...
