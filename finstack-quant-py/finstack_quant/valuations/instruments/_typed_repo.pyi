"""Typed repurchase agreement and its builder."""

from __future__ import annotations

import datetime
from datetime import date
from typing import Any
from decimal import Decimal
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.dates import DayCount
from finstack_quant.core.money import Money
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import (
    CollateralSpec,
    InstrumentPricingOverrides,
    RepoMarginSpec,
    RepoType,
    ScenarioPricingOverrides,
)

class Repo(_FactoryOnly):
    """Secured financing contract with purchase, repurchase and collateral terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import Repo
    >>> isinstance(Repo.example(), Repo)
    True
    """

    @staticmethod
    def builder() -> RepoBuilder:
        """Start authoring a repurchase agreement.

        Returns
        -------
        RepoBuilder
            Empty builder for the exact contractual terms.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Repo
        >>> _ = Repo.builder().id("example-repo")
        """
        ...

    def to_builder(self) -> RepoBuilder:
        """Copy the current terms into an editable builder.

        Returns
        -------
        RepoBuilder
            Builder retaining contractual terms, market identifiers and pricing overrides.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def example() -> Repo:
        """Construct the built-in repurchase agreement example.

        Returns
        -------
        Repo
            Validated contract with its lifecycle and market dependencies.

        Raises
        ------
        ValueError
            If the built-in instrument fixture is invalid.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Repo
        >>> Repo.example().id != ""
        True
        """
        ...

    @staticmethod
    def overnight(
        id: str,
        cash_amount: Money,
        collateral: CollateralSpec,
        repo_rate: float,
        start_date: date | str,
        calendar_id: str,
        discount_curve_id: str,
    ) -> Repo:
        """
        Build a standard overnight repo (mirrors Rust ``Repo::overnight``):
        the start date is rolled Following on ``calendar_id`` and the maturity
        is the next business day after it. Haircut, tri-party flag, day count
        and business-day convention are the market defaults of the cash
        currency.

        Parameters
        ----------
        id : str
            Unique instrument identifier.
        cash_amount : Money
            Cash lent or borrowed; its currency selects the market defaults.
        collateral : CollateralSpec
            ``CollateralSpec`` as a dict, every key required:
            ``collateral_type`` (``"general"``, or the special-collateral
            form), ``instrument_id``, ``quantity`` and ``market_value_id`` (the
            price identifier in the market context).
        repo_rate : float
            Annual repo rate as a decimal (``0.0525`` is 5.25%).
        start_date : datetime.date | str
            Start date, ISO 8601; rolled to the next business day when it is
            not one.
        calendar_id : str
            Holiday calendar for the start-date roll and the one-day maturity
            (``"usny"``, ``"target2"``).
        discount_curve_id : str
            Discount curve identifier for valuation.

        Returns
        -------
        Repo
            Validated repo of type ``"overnight"``.

        Raises
        ------
        ValueError
            If ``collateral`` is malformed, the cash currency has no repo
            defaults, the rate is not finite, or the repo fails validation.
        KeyError
            If ``calendar_id`` is unknown.
        TypeError
            If ``start_date`` is not date-like.

        Examples
        --------
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations.instruments import Repo
        >>> collateral = {
        ...     "collateral_type": "general",
        ...     "instrument_id": "UST-10Y",
        ...     "quantity": 10000.0,
        ...     "market_value_id": "UST_10Y_PRICE",
        ... }
        >>> repo = Repo.overnight(
        ...     "REPO-ON", Money(10_000_000, "USD"), collateral, 0.0525, "2024-01-05", "usny", "USD-OIS"
        ... )
        >>> (repo.start_date, repo.maturity, repo.repo_type)
        (datetime.date(2024, 1, 5), datetime.date(2024, 1, 8), 'overnight')
        """
        ...

    @staticmethod
    def term(
        id: str,
        cash_amount: Money,
        collateral: CollateralSpec,
        repo_rate: float,
        start_date: date | str,
        maturity: date | str,
        discount_curve_id: str,
    ) -> Repo:
        """
        Build a term repo with a stated maturity (mirrors Rust ``Repo::term``).
        Haircut, tri-party flag, day count, business-day convention and
        calendar are the market defaults of the cash currency; the dates are
        taken as given.

        Parameters
        ----------
        id : str
            Unique instrument identifier.
        cash_amount : Money
            Cash lent or borrowed; its currency selects the market defaults.
        collateral : CollateralSpec
            ``CollateralSpec`` as a dict, every key required:
            ``collateral_type`` (``"general"``, or the special-collateral
            form), ``instrument_id``, ``quantity`` and ``market_value_id`` (the
            price identifier in the market context).
        repo_rate : float
            Annual repo rate as a decimal (``0.0525`` is 5.25%).
        start_date : datetime.date | str
            Start date, ISO 8601.
        maturity : datetime.date | str
            Maturity date, ISO 8601; after ``start_date``.
        discount_curve_id : str
            Discount curve identifier for valuation.

        Returns
        -------
        Repo
            Validated repo of type ``"term"``.

        Raises
        ------
        ValueError
            If ``collateral`` is malformed, the cash currency has no repo
            defaults, the rate is not finite, or the repo fails validation
            (for example a maturity that is not after the start date).
        TypeError
            If ``start_date`` or ``maturity`` is not date-like.

        Examples
        --------
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations.instruments import Repo
        >>> collateral = {
        ...     "collateral_type": "general",
        ...     "instrument_id": "UST-10Y",
        ...     "quantity": 10000.0,
        ...     "market_value_id": "UST_10Y_PRICE",
        ... }
        >>> repo = Repo.term(
        ...     "REPO-GC-7D", Money(10_000_000, "USD"), collateral, 0.0525, "2024-01-02", "2024-01-09", "USD-OIS"
        ... )
        >>> (repo.maturity, repo.repo_type)
        (datetime.date(2024, 1, 9), 'term')
        """
        ...

    @staticmethod
    def open(
        id: str,
        cash_amount: Money,
        collateral: CollateralSpec,
        repo_rate: float,
        start_date: date | str,
        initial_maturity: date | str,
        discount_curve_id: str,
    ) -> Repo:
        """
        Build an open repo with an initial maturity that can be rolled or
        terminated later (mirrors Rust ``Repo::open``). Haircut, tri-party
        flag, day count, business-day convention and calendar are the market
        defaults of the cash currency; the dates are taken as given.

        Parameters
        ----------
        id : str
            Unique instrument identifier.
        cash_amount : Money
            Cash lent or borrowed; its currency selects the market defaults.
        collateral : CollateralSpec
            ``CollateralSpec`` as a dict, every key required:
            ``collateral_type`` (``"general"``, or the special-collateral
            form), ``instrument_id``, ``quantity`` and ``market_value_id`` (the
            price identifier in the market context).
        repo_rate : float
            Annual repo rate as a decimal (``0.0525`` is 5.25%).
        start_date : datetime.date | str
            Start date, ISO 8601.
        initial_maturity : datetime.date | str
            First maturity date, ISO 8601; after ``start_date``.
        discount_curve_id : str
            Discount curve identifier for valuation.

        Returns
        -------
        Repo
            Validated repo of type ``"open"``.

        Raises
        ------
        ValueError
            If ``collateral`` is malformed, the cash currency has no repo
            defaults, the rate is not finite, or the repo fails validation
            (for example a maturity that is not after the start date).
        TypeError
            If ``start_date`` or ``initial_maturity`` is not date-like.

        Examples
        --------
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations.instruments import Repo
        >>> collateral = {
        ...     "collateral_type": "general",
        ...     "instrument_id": "UST-10Y",
        ...     "quantity": 10000.0,
        ...     "market_value_id": "UST_10Y_PRICE",
        ... }
        >>> repo = Repo.open(
        ...     "REPO-OPEN", Money(10_000_000, "USD"), collateral, 0.0525, "2024-01-02", "2024-01-03", "USD-OIS"
        ... )
        >>> (repo.maturity, repo.repo_type)
        (datetime.date(2024, 1, 3), 'open')
        """
        ...

    @staticmethod
    def from_json(json: str) -> Repo:
        """
        Deserialize a validated Repo from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"repo"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        Repo
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Repo
        >>> contract = Repo.example()
        >>> Repo.from_json(contract.to_json()).id == contract.id != ""
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to a canonical ``finstack_quant.instrument/1`` envelope.

        Returns
        -------
        str
            Canonical instrument envelope accepted by :func:`price_instrument`
            and :meth:`Repo.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def to_dict(self) -> dict[str, object]:
        """
        Canonical Rust terms for this repurchase agreement as a plain Python ``dict``.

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
            The registered pricing model key selected for these contract terms.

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

    @property
    def expiry(self) -> datetime.date | None:
        """Return the contractual expiry reported by the native instrument.

        Returns
        -------
        datetime.date or None
            Contract expiry where the instrument defines an expiry date.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct the exact contract through its canonical instrument JSON.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and the serialized contract argument.

        Raises
        ------
        ValueError
            If serialization of the contract fails.
        """
        ...

    @property
    def cash_amount(self) -> Money:
        """Read the contract's cash amount.

        Returns
        -------
        Money
            Cash amount being lent/borrowed

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def collateral(self) -> object:
        """Read the contract's collateral.

        Returns
        -------
        object
            Collateral specification

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def repo_rate(self) -> Decimal:
        """Read the contract's repo rate.

        Returns
        -------
        Decimal
            Repo rate (annual, as decimal)

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def start_date(self) -> date:
        """Read the contract's start date.

        Returns
        -------
        date
            Start date of the repo

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def maturity(self) -> date:
        """Read the contract's maturity.

        Returns
        -------
        date
            Maturity date of the repo

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def haircut(self) -> float:
        """Read the contract's haircut.

        Returns
        -------
        float
            Haircut percentage (as decimal, e.g., 0.02 = 2%)

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def repo_type(self) -> object:
        """Read the contract's repo type.

        Returns
        -------
        object
            Type of repo

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def triparty(self) -> bool:
        """Read the contract's triparty.

        Returns
        -------
        bool
            Whether this is a tri-party repo

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def day_count(self) -> DayCount:
        """Read the contract's day count.

        Returns
        -------
        DayCount
            Day count convention for interest calculations

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def business_day_convention(self) -> str:
        """Read the contract's business day convention.

        Returns
        -------
        str
            Business day convention

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def calendar_id(self) -> str | None:
        """Read the contract's calendar id.

        Returns
        -------
        str | None
            Optional calendar for business day adjustments

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def discount_curve_id(self) -> str:
        """Read the contract's discount curve id.

        Returns
        -------
        str
            Discount curve identifier for valuation

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def margin_spec(self) -> object | None:
        """Read the contract's margin spec.

        Returns
        -------
        object | None
            Optional margin specification for mark-to-market margining. When present, enables margin call generation, collateral valuation, and margin interest calculations. See RepoMarginSpec for details.

        Notes
        -----
        This property does not raise.
        """
        ...

class RepoBuilder(_FactoryOnly):
    """Fluent builder for contracts with explicit lifecycle terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import Repo
    >>> builder = Repo.example().to_builder()
    >>> builder.id("RISK-TIPS").build().id
    'RISK-TIPS'
    """

    def build(self) -> Repo:
        """Validate the contractual terms and consume the builder.

        Returns
        -------
        Repo
            Native instrument ready for pricing against the selected market.

        Raises
        ------
        ValueError
            If a required field is missing, the terms are inconsistent, or the
            builder has already been consumed.
        """
        ...

    def id(self, value: str) -> RepoBuilder:
        """Set the repurchase agreement identifier.

        Parameters
        ----------
        value : str
            Stable contract identifier used for pricing and metric keys.

        Returns
        -------
        RepoBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def cash_amount(self, value: Money) -> RepoBuilder:
        """Set the contract's cash amount.

        Parameters
        ----------
        value : Money
            Cash amount being lent/borrowed

        Returns
        -------
        RepoBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def collateral(self, value: CollateralSpec) -> RepoBuilder:
        """Set the contract's collateral.

        Parameters
        ----------
        value : CollateralSpec
            Collateral specification

        Returns
        -------
        RepoBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def repo_rate(self, value: Decimal | str | int) -> RepoBuilder:
        """Set the contract's repo rate.

        Parameters
        ----------
        value : Decimal | str | int
            Repo rate (annual, as decimal)

        Returns
        -------
        RepoBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def start_date(self, value: date | str) -> RepoBuilder:
        """Set the contract's start date.

        Parameters
        ----------
        value : date | str
            Start date of the repo

        Returns
        -------
        RepoBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def maturity(self, value: date | str) -> RepoBuilder:
        """Set the contract's maturity.

        Parameters
        ----------
        value : date | str
            Maturity date of the repo

        Returns
        -------
        RepoBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def haircut(self, value: float) -> RepoBuilder:
        """Set the contract's haircut.

        Parameters
        ----------
        value : float
            Haircut percentage (as decimal, e.g., 0.02 = 2%)

        Returns
        -------
        RepoBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def repo_type(self, value: RepoType) -> RepoBuilder:
        """Set the contract's repo type.

        Parameters
        ----------
        value : RepoType
            Type of repo

        Returns
        -------
        RepoBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def triparty(self, value: bool) -> RepoBuilder:
        """Set the contract's triparty.

        Parameters
        ----------
        value : bool
            Whether this is a tri-party repo

        Returns
        -------
        RepoBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def day_count(self, value: DayCount | str) -> RepoBuilder:
        """Set the contract's day count.

        Parameters
        ----------
        value : DayCount | str
            Day count convention for interest calculations

        Returns
        -------
        RepoBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def business_day_convention(self, value: str) -> RepoBuilder:
        """Set the contract's business day convention.

        Parameters
        ----------
        value : str
            Business day convention

        Returns
        -------
        RepoBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def calendar_id(self, value: str | None) -> RepoBuilder:
        """Set the contract's calendar id.

        Parameters
        ----------
        value : str | None
            Optional calendar for business day adjustments

        Returns
        -------
        RepoBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def discount_curve_id(self, value: str) -> RepoBuilder:
        """Set the contract's discount curve id.

        Parameters
        ----------
        value : str
            Discount curve identifier for valuation

        Returns
        -------
        RepoBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def margin_spec(self, value: RepoMarginSpec | None) -> RepoBuilder:
        """Set the contract's margin spec.

        Parameters
        ----------
        value : RepoMarginSpec | None
            Optional margin specification for mark-to-market margining. When present, enables margin call generation, collateral valuation, and margin interest calculations. See RepoMarginSpec for details.

        Returns
        -------
        RepoBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def attributes(self, value: Attributes | dict[str, Any]) -> RepoBuilder:
        """Set the repurchase agreement grouping and filter attributes.

        Parameters
        ----------
        value : Attributes | dict[str, Any]
            Tags and literal metadata carried with the contract.

        Returns
        -------
        RepoBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> RepoBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        RepoBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> RepoBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        RepoBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> RepoBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        RepoBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
