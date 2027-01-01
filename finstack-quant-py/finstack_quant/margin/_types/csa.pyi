"""Stub declarations mirroring ``finstack-quant-py/src/bindings/margin/types/csa.rs``."""

from __future__ import annotations

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.currency import Currency
from typing import Any, Literal
import pandas as pd
import polars as pl
from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.margin._types.enums import (
    ClearingStatus,
    CollateralAssetClass,
    ImCollateralResult,
    ImMethodology,
    MarginTenor,
)
from finstack_quant._wire.margin import ImParameters, VmParameters

class CsaSpec(_FactoryOnly):
    """
    Credit Support Annex specification (ISDA standard).

    Build from a registry preset (``usd_regulatory``, ``eur_regulatory``,
    ``regulatory(currency, id, collateral_curve_id)``) then adjust
    bilateral terms with :meth:`to_builder`. Every commercial
    term is readable through typed getters; monetary terms are exact
    :class:`~finstack_quant.core.money.Money` values in ``base_currency``.

    Parameters
    ----------
    (Use regulatory factories, :meth:`builder` / :meth:`to_builder`, or :meth:`from_json`.)

    Returns
    -------
    CsaSpec
        CSA terms for margin calculation.

    Examples
    --------
    >>> CsaSpec.usd_regulatory("USD-OIS").base_currency
    'USD'
    """

    @staticmethod
    def builder(id: str, base_currency: Currency | str, collateral_curve_id: str) -> CsaSpecBuilder:
        """Start authoring an agreement with an explicit reporting currency.

        Parameters
        ----------
        id : str
            Stable agreement identifier for trade and collateral-account joins.
        base_currency : Currency or str
            Contractual currency of margin balances, thresholds and transfers.
        collateral_curve_id : str
            Market identifier of the curve used to discount cash collateral.

        Returns
        -------
        CsaSpecBuilder
            Builder requiring explicit variation-margin, eligibility, call timing and calendar.

        Raises
        ------
        ValueError
            If the currency code is unrecognized.

        Examples
        --------
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.margin import CsaSpec, EligibleCollateralSchedule
        >>> csa = (
        ...     CsaSpec
        ...     .builder("CSA-A", "USD", "USD-OIS")
        ...     .calendar_id("usny")
        ...     .vm_params({
        ...         "threshold": Money(0, "USD"),
        ...         "mta": Money(500_000, "USD"),
        ...         "rounding": Money(10_000, "USD"),
        ...         "independent_amount": Money(0, "USD"),
        ...         "frequency": "daily",
        ...         "settlement_lag": 1,
        ...     })
        ...     .eligible_collateral(EligibleCollateralSchedule.cash_only())
        ...     .build()
        ... )
        >>> (csa.id, csa.base_currency)
        ('CSA-A', 'USD')
        """
        ...

    def to_builder(self) -> CsaSpecBuilder:
        """Copy the agreement's complete terms into an independent builder.

        Returns
        -------
        CsaSpecBuilder
            Builder carrying the currency, market references and agreement terms.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def usd_regulatory(collateral_curve_id: str) -> CsaSpec:
        """
        Standard regulatory CSA for USD derivatives, id ``"USD-REGULATORY-CSA"``.

        Parameters
        ----------
        collateral_curve_id : str
            Exact id of the discount curve that values USD collateral (the
            CSA's OIS/RFR curve, e.g. ``"USD-OIS"``). No curve id is inferred
            from the currency code.

        Returns
        -------
        CsaSpec
            USD regulatory CSA.

        Raises
        ------
        ValueError
            If the embedded margin registry cannot be loaded or
            ``collateral_curve_id`` is empty.

        Examples
        --------
        >>> csa = CsaSpec.usd_regulatory("USD-OIS")
        >>> (csa.id, csa.base_currency)
        ('USD-REGULATORY-CSA', 'USD')
        """
        ...

    @staticmethod
    def eur_regulatory(collateral_curve_id: str) -> CsaSpec:
        """
        Standard regulatory CSA for EUR derivatives, id ``"EUR-REGULATORY-CSA"``.

        Parameters
        ----------
        collateral_curve_id : str
            Exact id of the discount curve that values EUR collateral (the
            CSA's OIS/RFR curve, e.g. ``"EUR-ESTR"``). No curve id is inferred
            from the currency code.

        Returns
        -------
        CsaSpec
            EUR regulatory CSA.

        Raises
        ------
        ValueError
            If the embedded margin registry cannot be loaded or
            ``collateral_curve_id`` is empty.

        Examples
        --------
        >>> CsaSpec.eur_regulatory("EUR-ESTR").base_currency
        'EUR'
        """
        ...

    @staticmethod
    def regulatory(
        currency: Currency | str,
        id: str,
        collateral_curve_id: str,
        config: FinstackConfig | None = None,
    ) -> CsaSpec:
        """
        Standard regulatory CSA for any currency (zero VM threshold, daily
        exchange, SIMM IM, BCBS-IOSCO collateral, the currency's default
        margin calendar, and JFSA JPY regulatory scale for ``"JPY"``:
        ¥7B IM threshold, ¥70M VM MTA, ¥1M VM rounding).

        When ``config`` is supplied, any ``"margin.registry.v1"`` extension in
        ``config`` overlays the embedded margin registry (a deep object merge;
        see the margin crate README).

        Parameters
        ----------
        currency : Currency | str
            Base currency or ISO-4217 code for thresholds, MTA and collateral values.
        id : str
            CSA identifier used in margin lookups; must be non-empty.
        collateral_curve_id : str
            Discount-curve id for collateral valuation, typically the
            currency's OIS/RFR curve (e.g. ``"GBP-SONIA"``).
        config : FinstackConfig | None, optional
            Config whose ``"margin.registry.v1"`` extension (if any) overlays
            the embedded margin registry; when ``None``, embedded defaults are
            used.

        Returns
        -------
        CsaSpec
            Validated regulatory CSA in ``currency``.

        Raises
        ------
        ValueError
            If ``currency`` is unknown, ``id`` is empty or whitespace-only,
            ``collateral_curve_id`` is empty, or the registry/overlay cannot be
            loaded or fails validation.

        Examples
        --------
        >>> csa = CsaSpec.regulatory("GBP", "GBP-CSA", "GBP-SONIA")
        >>> (csa.base_currency, csa.vm_threshold.amount, csa.collateral_curve_id)
        ('GBP', 0.0, 'GBP-SONIA')
        >>> from finstack_quant.core.config import FinstackConfig
        >>> config = FinstackConfig()
        >>> config.set_extension("margin.registry.v1", {"defaults": {"defaults": {"vm": {"mta": 250_000.0}}}})
        >>> CsaSpec.regulatory("USD", "CSA-1", "USD-OIS", config).vm_mta.amount
        250000.0
        """
        ...

    def apply_im_terms(self, gross_initial_margin: float, current_collateral: float) -> ImCollateralResult:
        """Apply the allocated CSA threshold and MTA once to its one-way IM account.

        Parameters
        ----------
        gross_initial_margin : float
            Nonnegative gross IM summed over all this CSA's netting sets in
            base_currency major units, already calculated for the elected MPOR.
        current_collateral : float
            Nonnegative existing IM balance in base_currency, excluding VM and
            the opposite party's separately collateralized IM account.

        Returns
        -------
        ImCollateralResult
            Gross IM, target balance, signed transfer and segregation requirement.
            MTA equality triggers a transfer; smaller absolute transfers are zero.

        Raises
        ------
        ValueError
            If amounts are negative or non-finite, CSA terms are invalid or IM is absent.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CsaSpec:
        """
        Deserialize from a JSON string.

        Parameters
        ----------
        json : str
            JSON representation.

        Returns
        -------
        CsaSpec
            Parsed CSA.

        Raises
        ------
        ValueError
            If JSON is invalid.

        Examples
        --------
        >>> csa = CsaSpec.from_json(CsaSpec.usd_regulatory("USD-OIS").to_json())
        >>> csa.base_currency
        'USD'
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` via the ``to_json`` / ``from_json`` round-trip."""
        ...

    def to_json(self) -> str:
        """
        Serialize to a JSON string.

        Returns
        -------
        str
            Compact JSON string accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.

        Examples
        --------
        >>> isinstance(CsaSpec.usd_regulatory("USD-OIS").to_json(), str)
        True
        """
        ...

    @property
    def id(self) -> str:
        """
        Stable CSA identifier used in margin lookups.

        Returns
        -------
        str
            Identifier of this CSA specification.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> isinstance(CsaSpec.usd_regulatory("USD-OIS").id, str)
        True
        """
        ...

    @property
    def base_currency(self) -> str:
        """
        ISO currency code in which CSA amounts are expressed.

        Returns
        -------
        str
            ISO currency code.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").base_currency
        'USD'
        """
        ...

    @property
    def calendar_id(self) -> str:
        """
        Contractual business-day calendar identifier.

        Returns
        -------
        str
            Contractual business-day calendar identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def collateral_curve_id(self) -> str:
        """
        Discount-curve id used to value collateral.

        Returns
        -------
        str
            Curve identifier (e.g. ``'USD-OIS'``).

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").collateral_curve_id
        'USD-OIS'
        """
        ...

    @property
    def vm_threshold(self) -> Money:
        """
        VM threshold in ``base_currency`` below which no margin is exchanged.

        Returns
        -------
        Money
            Exact threshold amount (zero for regulatory CSAs).

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").vm_threshold.amount
        0.0
        """
        ...

    @property
    def vm_mta(self) -> Money:
        """
        VM minimum transfer amount in ``base_currency``.

        Returns
        -------
        Money
            Exact MTA amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").vm_mta.amount == 500_000.0
        True
        """
        ...

    @property
    def vm_rounding(self) -> Money:
        """
        VM transfer rounding increment in ``base_currency``.

        Returns
        -------
        Money
            Exact rounding increment.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").vm_rounding.amount == 10_000.0
        True
        """
        ...

    @property
    def vm_independent_amount(self) -> Money:
        """
        VM independent amount in ``base_currency``.

        Returns
        -------
        Money
            Exact independent amount (zero for regulatory CSAs).

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").vm_independent_amount.amount
        0.0
        """
        ...

    @property
    def vm_frequency(self) -> MarginTenor:
        """
        VM call frequency.

        Returns
        -------
        MarginTenor
            Call frequency (daily for regulatory CSAs).

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").vm_frequency
        MarginTenor.DAILY
        """
        ...

    @property
    def vm_settlement_lag(self) -> int:
        """
        VM settlement lag in business days (T+n).

        Returns
        -------
        int
            Settlement lag in business days.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").vm_settlement_lag
        1
        """
        ...

    @property
    def im_methodology(self) -> ImMethodology | None:
        """
        IM methodology, or ``None`` when no IM is exchanged.

        Returns
        -------
        ImMethodology | None
            Methodology, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").im_methodology
        ImMethodology.SIMM
        """
        ...

    @property
    def im_mpor_days(self) -> int | None:
        """
        IM margin period of risk in business days, or ``None`` without IM.

        Returns
        -------
        int | None
            MPOR in business days, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").im_mpor_days
        10
        """
        ...

    @property
    def im_threshold(self) -> Money | None:
        """
        IM threshold in ``base_currency``, or ``None`` without IM.

        Returns
        -------
        Money | None
            Exact IM threshold, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").im_threshold is not None
        True
        """
        ...

    @property
    def im_mta(self) -> Money | None:
        """
        IM minimum transfer amount in ``base_currency``, or ``None`` without IM.

        Returns
        -------
        Money | None
            Exact IM MTA, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").im_mta is not None
        True
        """
        ...

    @property
    def im_segregated(self) -> bool | None:
        """
        Whether IM must be segregated, or ``None`` without IM.

        Returns
        -------
        bool | None
            Segregation flag, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").im_segregated
        True
        """
        ...

    @property
    def eligible_collateral(self) -> EligibleCollateralSchedule:
        """
        Eligible-collateral schedule governing what can be posted.

        Returns
        -------
        EligibleCollateralSchedule
            Schedule with haircuts.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> CsaSpec.usd_regulatory("USD-OIS").eligible_collateral.eligible_count > 0
        True
        """
        ...

    @property
    def requires_im(self) -> bool:
        """
        Whether this CSA requires initial margin.

        Returns
        -------
        bool
            True if IM required.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> isinstance(CsaSpec.usd_regulatory("USD-OIS").requires_im, bool)
        True
        """
        ...

    def validate(self) -> None:
        """
        Validate CSA identifiers, monetary elections, eligible collateral, and the contractual holiday calendar.

        Runs the same Rust-side validation that ``from_json`` applies on
        ingest, so an already-constructed spec can be re-checked in place.

        Returns
        -------
        None
            Returns ``None`` when the spec is valid.

        Raises
        ------
        ValueError
            If an identifier is empty, VM/IM terms are invalid, any eligible
            collateral entry fails validation (for example,
            ``haircut + fx_haircut_addon > 1.0`` or out-of-range ratios), or
            the calendar id is unknown.

        Examples
        --------
        >>> from finstack_quant.margin import CsaSpec
        >>> CsaSpec.usd_regulatory("USD-OIS").validate() is None
        True
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the commercial terms as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``id``, ``base_currency``, ``calendar_id``,
        ``collateral_curve_id``, ``vm_threshold``, ``vm_mta``, ``vm_rounding``,
        ``vm_independent_amount``, ``vm_frequency``, ``vm_settlement_lag``,
        ``requires_im``, ``im_methodology``, ``im_mpor_days``, ``im_threshold``,
        ``im_mta``, ``im_segregated``. Amount columns are floats in
        ``base_currency``; the ``im_*`` columns are null when no IM applies.

        Returns
        -------
        ArrowTable
            One row describing the CSA.

        Raises
        ------
        ValueError
            If the spec cannot be serialized into an Arrow table.

        Examples
        --------
        >>> float(CsaSpec.usd_regulatory("USD-OIS").to_arrow().to_dict()["vm_threshold"][0])
        0.0
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the commercial terms as a single-row pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row describing the CSA.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.

        Examples
        --------
        >>> float(CsaSpec.usd_regulatory("USD-OIS").to_pandas().iloc[0]["vm_threshold"])
        0.0
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the commercial terms as a single-row Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row describing the CSA.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the commercial terms as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row describing the CSA.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str: ...

class CsaSpecBuilder(_FactoryOnly):
    """Author and validate the negotiated terms of a Credit Support Annex.

    Every setter mutates the builder in place and returns the same
    ``CsaSpecBuilder`` instance (not a copy) for fluent chaining. Calling
    :meth:`build` consumes the builder; any subsequent setter or ``build``
    call raises ``ValueError``.

    Examples
    --------
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.margin import CsaSpec
    >>> base = CsaSpec.usd_regulatory("USD-OIS")
    >>> agreement = base.to_builder().vm_threshold(Money(250_000, "USD"), Money(50_000, "USD")).build()
    >>> agreement.base_currency
    'USD'
    """

    def build(self) -> CsaSpec:
        """Consume the builder and validate the agreement.

        Returns
        -------
        CsaSpec
            Validated terms with explicit market references and margin currency.

        Raises
        ------
        ValueError
            If the builder was consumed, required terms are absent or a term violates the CSA contract.
        """
        ...

    def im_simm(self) -> CsaSpecBuilder:
        """Elect the registry's SIMM initial-margin terms in the agreement currency.

        Mutates the builder in place and returns the same instance. A failed
        registry lookup leaves the builder unconsumed.

        Returns
        -------
        CsaSpecBuilder
            The same builder instance (mutated in place, not a copy) carrying
            the elected SIMM terms.

        Raises
        ------
        ValueError
            If the builder was consumed, the registry is unavailable or it has no eligible terms.
        """
        ...

    def vm_threshold(self, threshold: Money, mta: Money) -> CsaSpecBuilder:
        """Set the variation-margin allowance and transfer minimum.

        Parameters
        ----------
        threshold : Money
            Uncollateralized allowance in the CSA currency.
        mta : Money
            Minimum transfer in the same currency.

        Returns
        -------
        CsaSpecBuilder
            The same builder instance (mutated in place, not a copy) retaining
            previously elected VM rounding, independent amount, call frequency
            and settlement lag.

        Raises
        ------
        ValueError
            If the builder was consumed. Invalid money terms fail at build.
        """
        ...

    def vm_rounding(self, rounding: Money) -> CsaSpecBuilder:
        """Set the variation-margin rounding increment.

        Parameters
        ----------
        rounding : Money
            Nonnegative increment in the CSA currency applied to each
            delivery and return amount; zero transfers exact amounts. It
            replaces the rounding of whichever VM terms are elected, before
            or after this call, when the builder is built.

        Returns
        -------
        CsaSpecBuilder
            The same builder instance (mutated in place, not a copy) retaining
            the other elected VM terms.

        Raises
        ------
        ValueError
            If the builder was consumed. A negative or other-currency
            increment, or a builder without VM terms, fails at build.

        Examples
        --------
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.margin import CsaSpec
        >>> csa = CsaSpec.usd_regulatory("USD-OIS").to_builder().vm_rounding(Money(0, "USD")).build()
        >>> csa.vm_rounding.amount
        0.0
        """
        ...

    def calendar_id(self, value: str) -> CsaSpecBuilder:
        """Set the agreement's calendar id.

        Parameters
        ----------
        value : str
            Registered business-day calendar for calls and settlements.

        Returns
        -------
        CsaSpecBuilder
            The same builder instance (mutated in place, not a copy) carrying
            the specified calendar id.

        Raises
        ------
        ValueError
            If the supplied term is malformed or the builder was consumed.
        """
        ...

    def vm_params(self, value: VmParameters) -> CsaSpecBuilder:
        """Set the agreement's vm params.

        Parameters
        ----------
        value : VmParameters
            Threshold, minimum transfer, rounding and frequency under the canonical variation-margin contract.

        Returns
        -------
        CsaSpecBuilder
            The same builder instance (mutated in place, not a copy) carrying
            the specified VM terms. Malformed payloads raise before mutating or
            consuming the builder.

        Raises
        ------
        ValueError
            If the supplied term is malformed or the builder was consumed.
        """
        ...

    def im_params(self, value: ImParameters | None) -> CsaSpecBuilder:
        """Set the agreement's im params.

        Parameters
        ----------
        value : ImParameters | None
            Method, MPOR, threshold, transfer minimum and segregation terms. None explicitly clears IM.

        Returns
        -------
        CsaSpecBuilder
            The same builder instance (mutated in place, not a copy) carrying
            the specified IM terms. Malformed payloads raise before mutating or
            consuming the builder.

        Raises
        ------
        ValueError
            If the supplied term is malformed or the builder was consumed.
        """
        ...

    def eligible_collateral(self, value: EligibleCollateralSchedule) -> CsaSpecBuilder:
        """Set the agreement's eligible collateral.

        Parameters
        ----------
        value : EligibleCollateralSchedule
            Schedule of eligible instruments and applied collateral valuation haircuts.

        Returns
        -------
        CsaSpecBuilder
            The same builder instance (mutated in place, not a copy) carrying
            the specified collateral schedule.

        Raises
        ------
        ValueError
            If the supplied term is malformed or the builder was consumed.
        """
        ...

class EligibleCollateralSchedule(_FactoryOnly):
    """
    Eligible collateral schedule with haircuts.

    Answers "what can I post and at what haircut": ``to_arrow`` / ``to_pandas``
    lists every eligible asset class with its haircut and constraints,
    ``haircut_for_maturity`` resolves the maturity-bucketed haircut for a
    bond, and ``check_concentration_limits`` flags a proposed collateral mix
    that breaches a concentration limit. Haircuts are decimal fractions
    (``0.02`` = 2%).

    Parameters
    ----------
    (Use factories or ``from_json``.)

    Returns
    -------
    EligibleCollateralSchedule
        Schedule of eligible assets and haircuts.

    Examples
    --------
    >>> EligibleCollateralSchedule.cash_only().eligible_count >= 1
    True
    """

    @staticmethod
    def cash_only() -> EligibleCollateralSchedule:
        """
        Eligible-collateral schedule that accepts cash only.

        Returns
        -------
        EligibleCollateralSchedule
            Schedule with cash only.

        Raises
        ------
        ValueError
            If the embedded margin registry cannot be loaded.

        Examples
        --------
        >>> schedule = EligibleCollateralSchedule.cash_only()
        >>> schedule.eligible_count
        1
        """
        ...

    @staticmethod
    def bcbs_standard() -> EligibleCollateralSchedule:
        """
        Standard BCBS-IOSCO compliant schedule.

        Returns
        -------
        EligibleCollateralSchedule
            BCBS schedule.

        Raises
        ------
        ValueError
            If the embedded margin registry cannot be loaded.

        Examples
        --------
        >>> EligibleCollateralSchedule.bcbs_standard().eligible_count > 0
        True
        """
        ...

    @staticmethod
    def us_treasuries() -> EligibleCollateralSchedule:
        """
        US Treasuries repo schedule.

        Returns
        -------
        EligibleCollateralSchedule
            Treasury-focused schedule.

        Raises
        ------
        ValueError
            If the embedded margin registry cannot be loaded.

        Examples
        --------
        >>> EligibleCollateralSchedule.us_treasuries().eligible_count > 0
        True
        """
        ...

    @staticmethod
    def from_finstack_config(config: FinstackConfig, schedule_id: str) -> EligibleCollateralSchedule:
        """
        Load a named schedule from a config's margin-registry overlay.

        Parameters
        ----------
        config : FinstackConfig
            Config whose ``"margin.registry.v1"`` extension (if any) overlays
            the embedded margin registry; configured schedules take
            precedence.
        schedule_id : str
            Registry id of the schedule, e.g. ``"bcbs_standard"``,
            ``"cash_only"``, ``"us_treasuries"`` or an id the overlay adds.

        Returns
        -------
        EligibleCollateralSchedule
            A copy of the merged registry's schedule.

        Raises
        ------
        ValueError
            If the overlay is malformed or ``schedule_id`` names no schedule.

        Examples
        --------
        >>> from finstack_quant.core.config import FinstackConfig
        >>> schedule = EligibleCollateralSchedule.from_finstack_config(FinstackConfig(), "bcbs_standard")
        >>> schedule.eligible_count == EligibleCollateralSchedule.bcbs_standard().eligible_count
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> EligibleCollateralSchedule:
        """
        Deserialize from the compact JSON string produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            Compact JSON string representation.

        Returns
        -------
        EligibleCollateralSchedule
            Parsed schedule.

        Raises
        ------
        ValueError
            If JSON is invalid, contains unknown fields, or violates
            collateral ratio bounds (including
            ``haircut + fx_haircut_addon <= 1.0``, ``concentration_limit``,
            and ``default_haircut`` in ``[0, 1]``).

        Examples
        --------
        >>> original = EligibleCollateralSchedule.cash_only()
        >>> restored = EligibleCollateralSchedule.from_json(original.to_json())
        >>> restored.eligible_count
        1
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` via the ``to_json`` / ``from_json`` round-trip."""
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical compact JSON string accepted by :meth:`from_json`.

        Returns
        -------
        str
            Compact JSON string.

        Raises
        ------
        ValueError
            If serialization fails.

        Examples
        --------
        >>> isinstance(EligibleCollateralSchedule.cash_only().to_json(), str)
        True
        """
        ...

    @property
    def eligible_count(self) -> int:
        """
        Number of eligible collateral types.

        Returns
        -------
        int
            Count of eligible entries.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> EligibleCollateralSchedule.cash_only().eligible_count >= 1
        True
        """
        ...

    @property
    def default_haircut(self) -> float | None:
        """
        Haircut (decimal) for collateral types not listed explicitly.

        Returns
        -------
        float | None
            Default haircut, or ``None`` when only listed types are accepted.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> EligibleCollateralSchedule.cash_only().default_haircut is None
        True
        """
        ...

    def is_eligible(self, asset_class: CollateralAssetClass | str) -> bool:
        """
        Check if an asset class is eligible.

        Parameters
        ----------
        asset_class : CollateralAssetClass | str
            Asset class to test, or its lower-case wire label.

        Returns
        -------
        bool
            True if eligible under this schedule.

        Raises
        ------
        ValueError
            If a string label is not a collateral asset class.

        Examples
        --------
        >>> s = EligibleCollateralSchedule.cash_only()
        >>> s.is_eligible(CollateralAssetClass.CASH)
        True
        """
        ...

    def haircut_for(self, asset_class: CollateralAssetClass | str) -> float | None:
        """
        Get the haircut (decimal) for an asset class, ignoring maturity
        constraints.

        Parameters
        ----------
        asset_class : CollateralAssetClass | str
            Asset class or its lower-case wire label.

        Returns
        -------
        float or None
            First matching entry's haircut, else ``default_haircut``, else
            ``None``.

        Raises
        ------
        ValueError
            If a string label is not a collateral asset class.

        Examples
        --------
        >>> s = EligibleCollateralSchedule.cash_only()
        >>> s.haircut_for(CollateralAssetClass.CASH) is not None
        True
        """
        ...

    def haircut_for_maturity(self, asset_class: CollateralAssetClass | str, remaining_years: float) -> float | None:
        """
        Get the haircut (decimal) for an asset class at a remaining maturity.

        Parameters
        ----------
        asset_class : CollateralAssetClass | str
            Asset class or its lower-case wire label.
        remaining_years : float
            Remaining maturity in years, matched against each entry's
            maturity constraints.

        Returns
        -------
        float or None
            Haircut of the first entry whose constraints admit
            ``remaining_years``, else ``default_haircut``, else ``None``.

        Raises
        ------
        ValueError
            If a string label is not a collateral asset class.

        Examples
        --------
        >>> s = EligibleCollateralSchedule.bcbs_standard()
        >>> s.haircut_for_maturity("government_bonds", 0.5)
        0.005
        """
        ...

    def check_concentration_limits(self, allocations: list[tuple[CollateralAssetClass | str, float]]) -> ArrowTable:
        """
        Check a proposed collateral mix against the concentration limits.

        Duplicate asset classes in ``allocations`` are summed before computing
        portfolio fractions, and every matching eligibility entry that carries a
        concentration limit is evaluated in agreement order.

        Parameters
        ----------
        allocations : list[tuple[CollateralAssetClass | str, float]]
            ``(asset_class, amount)`` pairs in one common currency; amounts must
            be finite and non-negative and are summed per asset class before
            computing fractions of the grand total.

        Returns
        -------
        ArrowTable
            Columns ``asset_class``, ``fraction``, ``limit``, ``excess`` (all
            decimal fractions), one row per breached schedule entry; an empty
            table means the mix is within limits (or total collateral is zero).

        Raises
        ------
        ValueError
            If a string label is not a collateral asset class, any allocation
            amount is negative or non-finite, a schedule concentration limit is
            outside ``[0, 1]``, or allocation summation overflows finite range.

        Examples
        --------
        >>> s = EligibleCollateralSchedule.bcbs_standard()
        >>> len(s.check_concentration_limits([("cash", 100.0)])) == 0
        True
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the eligibility rows as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``asset_class``, ``min_rating``, ``min_remaining_years``,
        ``max_remaining_years``, ``haircut``, ``fx_haircut_addon``,
        ``concentration_limit``. Haircuts and limits are decimal fractions;
        optional constraints are null when absent. One row per eligible
        entry, in schedule order (the order ``haircut_for`` searches).

        Returns
        -------
        ArrowTable
            One row per eligible collateral entry.

        Raises
        ------
        ValueError
            If the schedule cannot be serialized into an Arrow table.

        Examples
        --------
        >>> EligibleCollateralSchedule.cash_only().to_arrow().to_dict()["asset_class"]
        ['cash']
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the eligibility rows as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row per eligible collateral entry.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.

        Examples
        --------
        >>> EligibleCollateralSchedule.cash_only().to_pandas()["asset_class"].tolist()
        ['cash']
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the eligibility rows as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per eligible collateral entry.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the eligibility rows as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per eligible collateral entry.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str: ...

class SimmCreditClassification(_FactoryOnly):
    """Select the qualifying or non-qualifying native SIMM credit risk class.

    Examples
    --------
    >>> from finstack_quant.margin import SimmCreditClassification
    >>> classification = SimmCreditClassification.qualifying("financial")
    >>> (classification.risk_class, classification.sector)
    ('qualifying', 'financial')
    """

    @property
    def risk_class(self) -> Literal["qualifying", "non_qualifying"]:
        """SIMM credit risk-class discriminator for this classification.

        Returns
        -------
        Literal["qualifying", "non_qualifying"]
            ``"qualifying"`` for corporate, sovereign, and index credit exposures
            assigned to a SIMM sector bucket, or ``"non_qualifying"`` for
            securitizations and non-qualifying exposures.

        Notes
        -----
        This accessor does not raise; it returns the stored classification tag.
        """
        ...

    @property
    def sector(self) -> str | None:
        """ISDA SIMM credit-qualifying sector bucket label, if qualifying.

        Returns
        -------
        str | None
            Canonical snake-case SIMM credit sector label (for example
            ``"financial"`` or ``"sovereign"``) when ``risk_class == "qualifying"``,
            or ``None`` for a non-qualifying classification.

        Notes
        -----
        This accessor does not raise; it returns the stored sector or ``None``.
        """
        ...

    @staticmethod
    def from_json(json: str) -> SimmCreditClassification:
        """Restore a SIMM credit risk classification from canonical JSON.

        A qualifying classification carries a sector. A non-qualifying one has no sector.

        Parameters
        ----------
        json : str
            Compact JSON produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        SimmCreditClassification
            Restored SIMM credit risk classification with its original risk class and sector.

        Raises
        ------
        ValueError
            If the JSON is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.margin import SimmCreditClassification
        >>> classification = SimmCreditClassification.qualifying("financial")
        >>> SimmCreditClassification.from_json(classification.to_json()).risk_class
        'qualifying'
        """
        ...

    def to_json(self) -> str:
        """Serialize a SIMM credit risk classification using the canonical wire representation.

        Returns
        -------
        str
            Compact JSON read by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Provide the reconstruction recipe for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's JSON loader and its single encoded argument.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    @staticmethod
    def qualifying(sector: str) -> SimmCreditClassification:
        """Classify a credit-qualifying position by its SIMM sector.

        Parameters
        ----------
        sector : str
            Native SIMM sector label, such as ``"financial"`` or ``"sovereign"``.

        Returns
        -------
        SimmCreditClassification
            Qualifying classification with explicit sector.

        Raises
        ------
        ValueError
            If the native sector label is unrecognized.

        Examples
        --------
        >>> from finstack_quant.margin import SimmCreditClassification
        >>> SimmCreditClassification.qualifying("financial").sector
        'financial'
        """
        ...

    @staticmethod
    def non_qualifying() -> SimmCreditClassification:
        """Classify an applicable exposure as credit non-qualifying.

        Returns
        -------
        SimmCreditClassification
            Non-qualifying classification without a sector assignment.

        Notes
        -----
        This constructor does not raise.

        Examples
        --------
        >>> from finstack_quant.margin import SimmCreditClassification
        >>> classification = SimmCreditClassification.non_qualifying()
        >>> (classification.risk_class, classification.sector)
        ('non_qualifying', None)
        """
        ...

class OtcMarginSpec(_FactoryOnly):
    """Explicit clearing status and CSA terms for a marginable OTC trade.

    Examples
    --------
    >>> from finstack_quant.margin import CsaSpec, OtcMarginSpec
    >>> spec = OtcMarginSpec.bilateral_simm(CsaSpec.usd_regulatory("USD-OIS"))
    >>> (spec.base_currency, spec.is_bilateral, spec.get_im_methodology())
    ('USD', True, ImMethodology.SIMM)
    """

    @property
    def csa(self) -> CsaSpec:
        """Underlying CSA specification governing variation and initial margin terms.

        Returns
        -------
        CsaSpec
            Copy of the contractual CSA terms (for cleared trades, the CCP terms).

        Notes
        -----
        This accessor does not raise; it returns the stored specification.
        """
        ...

    @property
    def clearing_status(self) -> ClearingStatus:
        """Bilateral or central-counterparty clearing status of the trade.

        Returns
        -------
        ClearingStatus
            Bilateral status or cleared status carrying the CCP identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored clearing status.
        """
        ...

    @property
    def simm_credit_classification(self) -> SimmCreditClassification | None:
        """Explicit SIMM credit risk-class and sector assignment, if configured.

        Returns
        -------
        SimmCreditClassification | None
            Qualifying-sector or non-qualifying assignment for credit-sensitive
            SIMM products, or ``None`` when unset.

        Notes
        -----
        This accessor does not raise; it returns the stored classification or ``None``.
        """
        ...

    @property
    def is_cleared(self) -> bool:
        """Whether this OTC margin specification represents a centrally cleared trade.

        Returns
        -------
        bool
            ``True`` when ``clearing_status`` is cleared through a CCP, otherwise ``False``.

        Notes
        -----
        This accessor does not raise; it inspects the stored clearing status.
        """
        ...

    @property
    def is_bilateral(self) -> bool:
        """Whether this OTC margin specification represents an uncleared bilateral trade.

        Returns
        -------
        bool
            ``True`` when ``clearing_status`` is bilateral, otherwise ``False``.

        Notes
        -----
        This accessor does not raise; it inspects the stored clearing status.
        """
        ...

    @property
    def ccp(self) -> str | None:
        """Central counterparty identifier when cleared, otherwise ``None``.

        Returns
        -------
        str | None
            Clearinghouse identifier (for example ``"LCH"`` or ``"CME"``) for a
            cleared trade, or ``None`` for a bilateral trade.

        Notes
        -----
        This accessor does not raise; it reads the stored clearing status.
        """
        ...

    @property
    def counterparty_id(self) -> str | None:
        """Explicit counterparty identifier assigned to this bilateral trade, if any.

        Returns
        -------
        str | None
            Counterparty identifier set via :meth:`with_counterparty_id`, or
            ``None`` when not explicitly assigned.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def base_currency(self) -> str:
        """ISO-4217 base currency of the underlying CSA specification.

        Returns
        -------
        str
            Three-letter ISO-4217 currency code (for example ``"USD"`` or ``"EUR"``)
            used for variation and initial margin amounts.

        Notes
        -----
        This accessor does not raise; it reads ``csa.base_currency``.
        """
        ...

    @staticmethod
    def from_json(json: str) -> OtcMarginSpec:
        """Restore contractual OTC margin terms from canonical JSON.

        The loader validates CSA terms and their clearing-methodology compatibility.

        Parameters
        ----------
        json : str
            Compact JSON produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        OtcMarginSpec
            Restored contractual OTC margin terms with its original units and conventions.

        Raises
        ------
        ValueError
            If the JSON is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.margin import CsaSpec, OtcMarginSpec
        >>> spec = OtcMarginSpec.bilateral_simm(CsaSpec.usd_regulatory("USD-OIS"))
        >>> OtcMarginSpec.from_json(spec.to_json()).base_currency
        'USD'
        """
        ...

    def to_json(self) -> str:
        """Serialize contractual OTC margin terms using the canonical wire representation.

        Returns
        -------
        str
            Compact JSON read by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Provide the reconstruction recipe for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's JSON loader and its single encoded argument.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    @staticmethod
    def bilateral_simm(csa: CsaSpec) -> OtcMarginSpec:
        """Use ISDA SIMM for the supplied bilateral CSA.

        Parameters
        ----------
        csa : CsaSpec
            Existing agreement. Its collateral, VM and timing terms are copied.
            An agreement with no IM retains that explicit election.

        Returns
        -------
        OtcMarginSpec
            Bilateral terms with the elected initial margin convention.

        Notes
        -----
        This constructor does not raise.

        Examples
        --------
        >>> from finstack_quant.margin import CsaSpec, OtcMarginSpec
        >>> OtcMarginSpec.bilateral_simm(CsaSpec.usd_regulatory("USD-OIS")).base_currency
        'USD'
        """
        ...

    @staticmethod
    def bilateral_schedule(csa: CsaSpec) -> OtcMarginSpec:
        """Use schedule-based IM for the supplied bilateral CSA.

        Parameters
        ----------
        csa : CsaSpec
            Existing agreement. Its collateral, VM and timing terms are copied.
            An agreement with no IM retains that explicit election.

        Returns
        -------
        OtcMarginSpec
            Bilateral terms with the elected initial margin convention.

        Notes
        -----
        This constructor does not raise.

        Examples
        --------
        >>> from finstack_quant.margin import CsaSpec, OtcMarginSpec
        >>> OtcMarginSpec.bilateral_schedule(CsaSpec.usd_regulatory("USD-OIS")).get_im_methodology()
        ImMethodology.SCHEDULE
        """
        ...

    @staticmethod
    def cleared(ccp: str, currency: Currency | str, collateral_curve_id: str) -> OtcMarginSpec:
        """Apply the native cleared-margin defaults for an identified CCP.

        Parameters
        ----------
        ccp : str
            Clearinghouse identifier, such as ``"LCH"``.
        currency : Currency | str
            Settlement and collateral reporting currency or ISO-4217 code.
        collateral_curve_id : str
            Exact identifier of the discount curve that values collateral in
            ``currency`` (the CCP's price-alignment curve, e.g. ``"USD-OIS"``).
            No curve id is inferred from the currency code.

        Returns
        -------
        OtcMarginSpec
            Cleared terms with zero VM MTA, whole-unit VM rounding, T+0
            settlement, and the embedded collateral schedule.

        Raises
        ------
        ValueError
            If ``ccp`` or ``collateral_curve_id`` is empty or whitespace-only,
            the currency is invalid, or the native registry cannot be resolved.

        Examples
        --------
        >>> from finstack_quant.margin import OtcMarginSpec
        >>> spec = OtcMarginSpec.cleared("LCH", "USD", "USD-OIS")
        >>> (spec.ccp, spec.base_currency)
        ('LCH', 'USD')
        """
        ...

    @staticmethod
    def usd_bilateral(collateral_curve_id: str) -> OtcMarginSpec:
        """Create a USD bilateral SIMM spec on the standard regulatory CSA.

        Parameters
        ----------
        collateral_curve_id : str
            Exact identifier of the discount curve that values USD collateral
            (for example ``"USD-OIS"``). No curve id is inferred from the currency code.

        Returns
        -------
        OtcMarginSpec
            Bilateral USD regulatory CSA specification with ISDA SIMM initial margin.

        Raises
        ------
        ValueError
            If ``collateral_curve_id`` is empty or whitespace-only, or the
            embedded margin registry cannot be loaded.

        Examples
        --------
        >>> from finstack_quant.margin import OtcMarginSpec
        >>> spec = OtcMarginSpec.usd_bilateral(collateral_curve_id="USD-OIS")
        >>> (spec.base_currency, spec.is_bilateral)
        ('USD', True)
        """
        ...

    def with_simm_credit_classification(self, classification: SimmCreditClassification) -> OtcMarginSpec:
        """Copy the trade's terms with a selected SIMM credit classification.

        Parameters
        ----------
        classification : SimmCreditClassification
            Explicit qualifying sector or non-qualifying election for the trade.

        Returns
        -------
        OtcMarginSpec
            Independent copy with the elected credit class.

        Notes
        -----
        This method does not raise.
        """
        ...

    def with_counterparty_id(self, counterparty_id: str) -> OtcMarginSpec:
        """Copy the trade's terms with an explicit counterparty identifier.

        Parameters
        ----------
        counterparty_id : str
            Non-empty counterparty identifier distinct from the CSA agreement ID.

        Returns
        -------
        OtcMarginSpec
            Independent copy with the assigned counterparty identifier.

        Notes
        -----
        This method does not raise; blank identifiers are rejected by
        ``validate``.
        """
        ...

    def validate(self) -> None:
        """Validate CSA terms and their compatibility with clearing status.

        Raises
        ------
        ValueError
            If the underlying CSA fails validation, a cleared spec has a blank
            CCP identifier, or clearing status conflicts with the IM methodology.
        """
        ...

    def validate_for_credit(self) -> None:
        """Validate OTC margin terms required by credit-sensitive instruments.

        Raises
        ------
        ValueError
            If general OTC margin validation fails or ISDA SIMM is selected
            without an explicit ``simm_credit_classification``.
        """
        ...

    def get_im_methodology(self) -> ImMethodology | None:
        """Return the initial-margin methodology elected on the CSA, if any.

        Returns
        -------
        ImMethodology | None
            Elected initial-margin methodology (``SIMM``, ``SCHEDULE``,
            ``HAIRCUT``, or ``CLEARING_HOUSE``), or ``None`` when no IM is required.

        Notes
        -----
        This method does not raise; it inspects ``csa.im_methodology``.
        """
        ...
