"""Typed cliquet option and its builder."""

from __future__ import annotations

from datetime import date
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.dates import DayCount
from finstack_quant.core.money import Money
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import InstrumentPricingOverrides, ScenarioPricingOverrides

class CliquetOption(_FactoryOnly):
    """Option that accumulates local returns over specified reset periods.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import CliquetOption
    >>> isinstance(CliquetOption.example(), CliquetOption)
    True
    """

    @staticmethod
    def builder() -> CliquetOptionBuilder:
        """Start authoring a cliquet option.

        Returns
        -------
        CliquetOptionBuilder
            Empty builder for the exact contractual terms.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CliquetOption
        >>> _ = CliquetOption.builder().id("example-cliquet-option")
        """
        ...

    def to_builder(self) -> CliquetOptionBuilder:
        """Copy the current terms into an editable builder.

        Returns
        -------
        CliquetOptionBuilder
            Builder retaining contractual terms, market identifiers and pricing overrides.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def example() -> CliquetOption:
        """Construct the built-in cliquet option example.

        Returns
        -------
        CliquetOption
            Validated contract with its lifecycle and market dependencies.

        Raises
        ------
        ValueError
            If the built-in instrument fixture is invalid.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CliquetOption
        >>> CliquetOption.example().id != ""
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> CliquetOption:
        """
        Deserialize a validated CliquetOption from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"cliquet_option"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        CliquetOption
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CliquetOption
        >>> future = CliquetOption.example()
        >>> CliquetOption.from_json(future.to_json()).id == future.id != ""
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
            and :meth:`CliquetOption.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def to_dict(self) -> dict[str, object]:
        """
        Canonical Rust terms for this cliquet option as a plain Python ``dict``.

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
    def underlying_ticker(self) -> str:
        """Read the contract's underlying ticker.

        Returns
        -------
        str
            Underlying asset ticker symbol

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def reset_dates(self) -> list[date]:
        """Read the contract's reset dates.

        Returns
        -------
        list[date]
            Reset dates for periodic return locking

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def expiry(self) -> date:
        """Read the contract's expiry.

        Returns
        -------
        date
            Explicit terminal expiry date for the structure.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def local_cap(self) -> float:
        """Read the contract's local cap.

        Returns
        -------
        float
            Local cap on individual period returns

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def local_floor(self) -> float:
        """Read the contract's local floor.

        Returns
        -------
        float
            Local floor on individual period returns (default 0.0)

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def global_cap(self) -> float:
        """Read the contract's global cap.

        Returns
        -------
        float
            Global cap on sum of all period returns

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def global_floor(self) -> float:
        """Read the contract's global floor.

        Returns
        -------
        float
            Global floor on sum of all period returns (default 0.0)

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def notional(self) -> Money:
        """Read the contract's notional.

        Returns
        -------
        Money
            Notional amount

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
            Day count convention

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
            Discount curve ID for present value calculations

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def spot_id(self) -> str:
        """Read the contract's spot id.

        Returns
        -------
        str
            Spot price identifier

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def vol_surface_id(self) -> str:
        """Read the contract's vol surface id.

        Returns
        -------
        str
            Volatility surface ID

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def div_yield_id(self) -> str | None:
        """Read the contract's div yield id.

        Returns
        -------
        str | None
            Optional dividend-yield scalar ID. Some(id): lookup MUST succeed (a missing or non-unitless scalar returns an error). None: no implicit default; treated as zero continuous dividend yield. Set explicitly for index underlyings.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def strike_setting_date(self) -> date | None:
        """Read the inception fixing date, excluded from period returns.

        Returns
        -------
        date | None
            Date before every period end, or None for an already fixed level.

        Raises
        ------
        ValueError
            If the date cannot be represented in Python.
        """
        ...

    @property
    def initial_level(self) -> float | None:
        """Read the contract's initial level.

        Returns
        -------
        float | None
            Positive initial level in spot units. Omit only on the explicit strike-setting date to use the live spot.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def past_fixings(self) -> list[tuple[date, float]]:
        """Read the contract's past fixings.

        Returns
        -------
        list[tuple[date, float]]
            Observed underlying fixings for seasoned trades (date, level pairs). Every period end on or before the valuation date must have a matching fixing here; pricing errors otherwise. Locked-in period returns are computed deterministically from these fixings (with local cap/floor applied) and only the remaining future periods are simulated.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def payoff_type(self) -> dict[str, object] | str:
        """Read the contract's payoff type.

        Returns
        -------
        dict[str, object] | str
            Required aggregation mode, additive or multiplicative

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def payment_status(self) -> str | None:
        """Read settlement evidence for the cliquet payment.

        Returns
        -------
        str | None
            Use pending for money owed today or discharged for a settled claim. Omit only before the due date.

        Raises
        ------
        ValueError
            If serialization of the recorded evidence fails.
        """
        ...

class CliquetOptionBuilder(_FactoryOnly):
    """Fluent builder for contracts with explicit lifecycle terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import CliquetOption
    >>> builder = CliquetOption.example().to_builder()
    >>> builder.id("RISK-TIPS").build().id
    'RISK-TIPS'
    """

    def build(self) -> CliquetOption:
        """Validate the contractual terms and consume the builder.

        Returns
        -------
        CliquetOption
            Native instrument ready for pricing against the selected market.

        Raises
        ------
        ValueError
            If a required field is missing, the terms are inconsistent, or the
            builder has already been consumed.
        """
        ...

    def id(self, value: str) -> CliquetOptionBuilder:
        """Set the cliquet option identifier.

        Parameters
        ----------
        value : str
            Stable contract identifier used for pricing and metric keys.

        Returns
        -------
        CliquetOptionBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def underlying_ticker(self, value: str) -> CliquetOptionBuilder:
        """Set the contract's underlying ticker.

        Parameters
        ----------
        value : str
            Underlying asset ticker symbol

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def reset_dates(self, value: list[date | str]) -> CliquetOptionBuilder:
        """Set the contract's reset dates.

        Parameters
        ----------
        value : list[date | str]
            Reset dates for periodic return locking

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def expiry(self, value: date | str) -> CliquetOptionBuilder:
        """Set the contract's expiry.

        Parameters
        ----------
        value : date | str
            Explicit terminal expiry date for the structure.

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def local_cap(self, value: float) -> CliquetOptionBuilder:
        """Set the contract's local cap.

        Parameters
        ----------
        value : float
            Local cap on individual period returns

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def local_floor(self, value: float) -> CliquetOptionBuilder:
        """Set the contract's local floor.

        Parameters
        ----------
        value : float
            Local floor on individual period returns (default 0.0)

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def global_cap(self, value: float) -> CliquetOptionBuilder:
        """Set the contract's global cap.

        Parameters
        ----------
        value : float
            Global cap on sum of all period returns

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def global_floor(self, value: float) -> CliquetOptionBuilder:
        """Set the contract's global floor.

        Parameters
        ----------
        value : float
            Global floor on sum of all period returns (default 0.0)

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def notional(self, value: Money) -> CliquetOptionBuilder:
        """Set the contract's notional.

        Parameters
        ----------
        value : Money
            Notional amount

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def day_count(self, value: DayCount | str) -> CliquetOptionBuilder:
        """Set the contract's day count.

        Parameters
        ----------
        value : DayCount | str
            Day count convention

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def discount_curve_id(self, value: str) -> CliquetOptionBuilder:
        """Set the contract's discount curve id.

        Parameters
        ----------
        value : str
            Discount curve ID for present value calculations

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def spot_id(self, value: str) -> CliquetOptionBuilder:
        """Set the contract's spot id.

        Parameters
        ----------
        value : str
            Spot price identifier

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def vol_surface_id(self, value: str) -> CliquetOptionBuilder:
        """Set the contract's vol surface id.

        Parameters
        ----------
        value : str
            Volatility surface ID

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def div_yield_id(self, value: str | None) -> CliquetOptionBuilder:
        """Set the contract's div yield id.

        Parameters
        ----------
        value : str | None
            Optional dividend-yield scalar ID. Some(id): lookup MUST succeed (a missing or non-unitless scalar returns an error). None: no implicit default; treated as zero continuous dividend yield. Set explicitly for index underlyings.

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def strike_setting_date(self, value: date | str | None) -> CliquetOptionBuilder:
        """Set the inception fixing date, excluded from period returns.

        Parameters
        ----------
        value : date | str | None
            Date or ISO date before every period end. Only an already fixed level permits None.

        Returns
        -------
        CliquetOptionBuilder
            Builder with the contractual date recorded.

        Raises
        ------
        ValueError
            If the date is invalid.
        RuntimeError
            If the builder has already been consumed.
        """
        ...

    def initial_level(self, value: float | None) -> CliquetOptionBuilder:
        """Set the contract's initial level.

        Parameters
        ----------
        value : float | None
            Positive initial level in spot units. Omit only on the explicit strike-setting date to use the live spot.

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def past_fixings(self, value: list[tuple[date | str, float]]) -> CliquetOptionBuilder:
        """Set the contract's past fixings.

        Parameters
        ----------
        value : list[tuple[date | str, float]]
            Observed underlying fixings for seasoned trades (date, level pairs). Every period end on or before the valuation date must have a matching fixing here; pricing errors otherwise. Locked-in period returns are computed deterministically from these fixings (with local cap/floor applied) and only the remaining future periods are simulated.

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def payoff_type(self, value: dict[str, object] | str) -> CliquetOptionBuilder:
        """Set the contract's payoff type.

        Parameters
        ----------
        value : dict[str, object] | str
            Required aggregation mode, additive or multiplicative

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def payment_status(self, value: str | None) -> CliquetOptionBuilder:
        """Set settlement evidence for the cliquet payment.

        Parameters
        ----------
        value : str | None
            Use pending for money owed today or discharged for a settled claim. Omit only before the due date.

        Returns
        -------
        CliquetOptionBuilder
            Active builder carrying the settlement evidence.

        Raises
        ------
        ValueError
            If a status is unknown or the builder has already been consumed.
        """
        ...

    def attributes(self, value: Attributes | dict[str, Any]) -> CliquetOptionBuilder:
        """Set the cliquet option grouping and filter attributes.

        Parameters
        ----------
        value : Attributes | dict[str, Any]
            Tags and literal metadata carried with the contract.

        Returns
        -------
        CliquetOptionBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> CliquetOptionBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        CliquetOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> CliquetOptionBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        CliquetOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> CliquetOptionBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        CliquetOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
