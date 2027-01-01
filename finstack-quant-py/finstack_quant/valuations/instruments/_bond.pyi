"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/bond.rs``."""

from __future__ import annotations

from finstack_quant._wire.models import PathRequest

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.cashflows.builder import CashFlowSchedule as _CashFlowSchedule
from finstack_quant.cashflows.builder import FixedCouponSpec, FloatingCouponSpec
import datetime
from typing import Any, Literal
import pandas as pd
from finstack_quant.core.dates import DayCount, StubKind
from finstack_quant.core.math import Compounding
from finstack_quant.core.money import Money
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._convertible import CallPutSchedule
from finstack_quant.valuations.instruments._merton_mc import MertonMcConfig, MertonMcResult
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import (
    BondSettlementConvention,
    CallPutSchedule as CallPutScheduleWire,
    CashflowSpec,
    FloatingBondParams,
    InstrumentPricingOverrides,
    IssuePrice,
    ReturnFloorSpec,
    ScenarioPricingOverrides,
    SettledCashHistory,
    TreeGridPolicy,
    YieldCompounding,
)

class Bond(_FactoryOnly):
    """
    Typed wrapper for the canonical Rust ``Bond`` instrument.

    Construct via :meth:`Bond.builder` (explicit fixed/floating/amortizing
    cashflow specs, callable schedules, credit curve, and settlement
    conventions), :meth:`Bond.floating_with_convention`, :meth:`Bond.zero_coupon`,
    the ``Bond.example*`` presets, or :meth:`Bond.from_json`. Every public Rust
    field is readable as a property. Instances are accepted directly by
    :func:`price_instrument` and :func:`instrument_cashflows`.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import Bond
    >>> bond = Bond.example()
    >>> bond.id
    'US912828XG33'
    >>> bond.notional.amount
    1000000.0
    """

    @staticmethod
    def builder() -> BondBuilder:
        """
        Create a fluent builder (mirrors Rust ``Bond::builder()``).

        Returns
        -------
        BondBuilder
            A builder with fluent, consuming setter methods.

        Notes
        -----
        This factory does not raise; it returns an empty builder.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Bond
        >>> builder = Bond.builder()
        >>> builder.id("EXAMPLE") is builder
        True
        """
        ...
    def with_stub(
        self, stub: StubKind | Literal["none", "short_front", "long_front", "short_back", "long_back"]
    ) -> Bond:
        """
        Return a copy of this bond with a different coupon-schedule stub rule.

        Mirrors Rust ``Bond::with_stub``; the receiver is not modified.

        Parameters
        ----------
        stub : StubKind | str
            Placement and length policy for an irregular coupon period, as a
            ``StubKind`` or its serde name (``"none"``, ``"short_front"``, ...).

        Returns
        -------
        Bond
            A new bond whose coupon schedule uses ``stub``.

        Raises
        ------
        ValueError
            If ``stub`` is not a recognized stub name.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Bond
        >>> bond = Bond.example().with_stub("long_back")
        >>> bond.to_dict()["cashflow_spec"]["fixed"]["schedule"]["stub"]
        'long_back'
        """
        ...
    @staticmethod
    def floating_with_convention(
        params: FloatingBondParams,
        convention: Literal[
            "us_treasury", "us_agency", "german_bund", "uk_gilt", "french_oat", "jgb", "us_corporate", "eur_corporate"
        ],
    ) -> Bond:
        """
        Create a floating-rate bond with an explicit convention preset.

        Mirrors Rust ``Bond::floating_with_convention``: the preset supplies
        settlement lag, business-day convention, payment calendar and settlement calendar.

        Parameters
        ----------
        params : FloatingBondParams
            ``FloatingBondParams`` as a dict. Every key is
            required:

            - ``id`` (str): unique instrument identifier.
            - ``notional`` (Money | dict): principal amount, a ``Money`` or its
              wire dict ``{"amount": "1000000", "currency": "USD"}``; its
              currency is the coupon and redemption currency.
            - ``forward_curve_id`` (str): forward curve and rate index of the
              coupon: a term index (e.g. ``"USD-SOFR-3M"``) or an overnight
              index (e.g. ``"USD-SOFR"``). A registered overnight index is
              compounded in arrears with no lookback, on the registry's day
              count and fixing calendar. For other terms, such as a lookback,
              build the bond from its JSON form.
            - ``spread_bp`` (Decimal | str): spread over the index in basis points
              as an exact decimal, e.g. ``"125.125"`` = 1.25125%.
            - ``issue_date`` / ``maturity`` (datetime.date | str): start of the
              first coupon period and redemption date (ISO 8601 strings).
            - ``frequency`` (Tenor | dict): coupon frequency, a ``Tenor``
              (``Tenor.quarterly()``) or its wire dict
              ``{"count": 3, "unit": "months"}``.
            - ``day_count`` (DayCount | str): coupon accrual day count
              (``DayCount.ACT_360`` or its label ``"act_360"``).
            - ``quote_compounding`` (str | dict): z-spread and OAS quote compounding
              such as ``"continuous"`` or ``{"periodic": 4}``.
            - ``discount_curve_id`` (str): discount curve used for pricing.
        convention : str
            Regional bond convention preset (for example ``"us_corporate"``,
            ``"us_treasury"``, ``"uk_gilt"``, or ``"german_bund"``).

        Returns
        -------
        Bond
            A validated floating-rate note.

        Raises
        ------
        TypeError
            If a field contains a Python object without a JSON representation.
        ValueError
            If ``params`` has a missing, unknown or malformed key,
            ``convention`` is unknown, or validation fails.

        Examples
        --------
        >>> from finstack_quant.core.dates import DayCount, Tenor
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations.instruments import Bond
        >>> frn = Bond.floating_with_convention(
        ...     {
        ...         "id": "FRN-EUR",
        ...         "notional": Money(1000.0, "EUR"),
        ...         "forward_curve_id": "EUR-EURIBOR-3M",
        ...         "spread_bp": "80",
        ...         "issue_date": "2024-01-01",
        ...         "maturity": "2029-01-01",
        ...         "frequency": Tenor.quarterly(),
        ...         "day_count": DayCount.ACT_360,
        ...         "quote_compounding": {"periodic": 4},
        ...         "discount_curve_id": "EUR-OIS",
        ...     },
        ...     "eur_corporate",
        ... )
        >>> frn.settlement_days
        2
        """
        ...
    @staticmethod
    def zero_coupon(
        id: str,
        notional: Money,
        issue_date: datetime.date | datetime.datetime | pd.Timestamp | str,
        maturity: datetime.date | datetime.datetime | pd.Timestamp | str,
        quote_compounding: Compounding | str,
        discount_curve_id: str,
    ) -> Bond:
        """
        Create a zero-coupon bond (single principal redemption at maturity).

        Mirrors Rust ``Bond::zero_coupon``.

        Parameters
        ----------
        id : str
            Unique instrument identifier.
        notional : Money
            Redemption amount; its currency is the bond currency.
        issue_date : datetime.date | datetime.datetime | pd.Timestamp | str
            Issue date.
        maturity : datetime.date | datetime.datetime | pd.Timestamp | str
            Maturity (redemption) date.
        quote_compounding : Compounding | str
            Compounding of the bond's z-spread and OAS quotes as a :class:`Compounding`
            instance or label (``"continuous"``, ``"simple"``, ``"semi_annual"``,
            ``"quarterly"``, ``"monthly"`` or ``"periodic(n)"``). Required; never
            derived from the coupon grid.
        discount_curve_id : str
            Discount curve identifier used for pricing.

        Returns
        -------
        Bond
            A validated zero-coupon bond.

        Raises
        ------
        ValueError
            If ``maturity`` is not after ``issue_date`` or ``quote_compounding``
            is not a known label.
        TypeError
            If ``notional`` is not a ``Money`` or a date cannot be interpreted.

        Examples
        --------
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations.instruments import Bond
        >>> zc = Bond.zero_coupon("ZC", Money(1_000_000.0, "USD"), "2024-01-01", "2029-01-01", "periodic(1)", "USD-OIS")
        >>> zc.has_floating_coupons
        False
        """
        ...
    @staticmethod
    def example() -> Bond:
        """
        Canonical example: 10-year US Treasury-style bond, 4.25% coupon, January 2024 to January 2034, discounted on ``USD-TREASURY`` (mirrors Rust ``Bond::example``).

        Returns
        -------
        Bond
            The example bond.

        Raises
        ------
        ValueError
            If construction fails (should not occur).

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Bond
        >>> Bond.example().discount_curve_id
        'USD-TREASURY'
        """
        ...
    @staticmethod
    def example_floating() -> Bond:
        """
        Canonical example: USD SOFR-linked floating-rate note (mirrors Rust ``Bond::example_floating``).

        Returns
        -------
        Bond
            The example bond.

        Raises
        ------
        ValueError
            If construction fails (should not occur).

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Bond
        >>> Bond.example_floating().has_floating_coupons
        True
        """
        ...
    @staticmethod
    def example_callable() -> Bond:
        """
        Canonical example: fixed-rate bond carrying a call schedule (mirrors Rust ``Bond::example_callable``).

        Returns
        -------
        Bond
            The example bond.

        Raises
        ------
        ValueError
            If construction fails (should not occur).

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Bond
        >>> Bond.example_callable().call_put is not None
        True
        """
        ...
    @staticmethod
    def example_amortizing() -> Bond:
        """
        Canonical example: fixed-rate bond with a principal amortization schedule (mirrors Rust ``Bond::example_amortizing``).

        USD 1,000,000 notional, 4% semi-annual 30/360 coupon, 2024-01-15 to
        2029-01-15, amortizing linearly to a fixed USD 200,000 final balance
        repaid at maturity. The final balance is an absolute amount: changing
        the notional with ``to_builder().notional(...)`` keeps the USD 200,000
        balloon. Replace the ``linear_to`` target, or use a
        ``percent_of_original_per_period`` schedule, for a balloon that scales.

        Returns
        -------
        Bond
            The example bond.

        Raises
        ------
        ValueError
            If construction fails (should not occur).

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Bond
        >>> Bond.example_amortizing().cashflow_spec.keys() >= {"amortizing"}
        True
        """
        ...
    @staticmethod
    def from_json(json: str) -> Bond:
        """
        Deserialize a validated Bond from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"bond"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        Bond
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Bond
        >>> Bond.from_json(Bond.example().to_json()).id == Bond.example().id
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
            and :meth:`Bond.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def to_dict(self) -> dict[str, object]:
        """
        Serde form of the bond spec as a plain Python ``dict``.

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
    def to_builder(self) -> BondBuilder:
        """
        Convert this bond into an editable :class:`BondBuilder`.

        Returns
        -------
        BondBuilder
            Builder pre-populated with this bond's fields for incremental editing.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Bond
        >>> b = Bond.example().to_builder().id("BOND-EDIT").build()
        >>> b.id
        'BOND-EDIT'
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
    def notional(self) -> Money:
        """
        Principal amount of the bond.

        Returns
        -------
        Money
            Currency-tagged principal.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def issue_date(self) -> datetime.date:
        """
        Issue date of the bond.

        Returns
        -------
        datetime.date
            The contractual issue date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def maturity(self) -> datetime.date:
        """
        Maturity (final redemption) date.

        Returns
        -------
        datetime.date
            The contractual maturity date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def cashflow_spec(self) -> dict[str, object]:
        """
        Coupon/cashflow specification in serde form.

        Returns
        -------
        dict[str, object]
            One-key dict: ``{"fixed": {...}}``, ``{"floating": {...}}``,
            ``{"step_up": {...}}``, ``{"amortizing": {...}}``,
            ``{"zero_coupon": {...}}``, or ``{"custom": {...}}``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def quote_compounding(self) -> Compounding:
        """
        Quote compounding of the z-spread and OAS.

        Shared by spread pricing, quote inversion and CS01; stated
        independently of the coupon frequency, never derived from it.

        Returns
        -------
        Compounding
            Typed compounding convention for the bond's spread quotes.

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
            Curve id used for discounting.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def credit_curve_id(self) -> str | None:
        """
        Hazard curve identifier for ``hazard_rate`` and ``rates_credit`` pricing.

        Returns
        -------
        str | None
            Curve id, or ``None`` when no credit-consuming model is configured.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def repo_curve_id(self) -> str | None:
        """
        Repo (financing) discount curve identifier.

        Returns
        -------
        str | None
            Curve id, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def call_put(self) -> CallPutSchedule | None:
        """
        Call/put schedule.

        Returns
        -------
        CallPutSchedule | None
            Typed call/put schedule, or ``None`` for a bullet bond.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def return_floor(self) -> dict[str, object] | None:
        """
        Return-floor specification (minimum MOIC / XIRR) in serde form.

        Returns
        -------
        dict[str, object] | None
            The spec dict, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def issue_price(self) -> IssuePrice | None:
        """
        Explicit original issue investment binding for issue-to-exit return metrics.

        Returns
        -------
        IssuePrice | None
            ``"par"``, ``{"pct_of_par": ...}``, ``{"amount": ...}``, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def settled_history(self) -> dict[str, object] | None:
        """
        Authoritative frozen ledger of covered settled cash receipts through ``through_date``.

        Returns
        -------
        dict[str, object] | None
            The ``SettledCashHistory`` dict, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def yield_risk_compounding(self) -> YieldCompounding | None:
        """
        Explicit quoted-yield compounding basis elected for registered yield-risk metrics and constant-yield carry.

        Returns
        -------
        YieldCompounding | None
            ``"street"``, ``"moosmuller"``, ``{"rate": ...}``, or ``None`` (uses Street basis).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def tree_grid_policy(self) -> TreeGridPolicy | None:
        """
        Rates-only lattice time-grid admission policy.

        Returns
        -------
        TreeGridPolicy | None
            ``"exact_nodes"``, ``"snapped_steps"``, or ``None`` (defaults to ``"exact_nodes"``).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def settlement_convention(self) -> dict[str, object] | None:
        """
        Regular-way settlement and ex-coupon conventions in serde form.

        Returns
        -------
        dict[str, object] | None
            The settlement lag, ex-coupon period, their calendar IDs and the record-date convention, or ``None`` when unset.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def settlement_days(self) -> int | None:
        """
        Settlement lag in business days.

        Returns
        -------
        int | None
            The lag, or ``None`` when no settlement convention is set.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def ex_coupon_days(self) -> int | None:
        """
        Ex-coupon period in business days.

        Returns
        -------
        int | None
            The period, or ``None`` when no settlement convention is set.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def has_floating_coupons(self) -> bool:
        """
        Whether coupons depend on forward-curve projection (FRNs).

        Returns
        -------
        bool
            ``True`` for floating (or amortizing-floating) cashflow specs.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def fixed_coupon(self) -> FixedCouponSpec | None:
        """
        Fixed coupon terms: rate, schedule and cash/PIK type.

        Present for a fixed-coupon bond and for an amortizing bond over a
        fixed base; read the frequency and day count from its ``schedule``.

        Returns
        -------
        FixedCouponSpec | None
            The coupon terms, or ``None`` for floating and step-up coupons.

        Notes
        -----
        This accessor does not raise; it returns a copy of the stored terms.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Bond
        >>> bond = Bond.example()
        >>> coupon = bond.fixed_coupon
        >>> float(coupon.rate), str(coupon.schedule.frequency), str(coupon.schedule.day_count)
        (0.0425, '6M', 'act_act_isma')
        """
        ...
    @property
    def floating_coupon(self) -> FloatingCouponSpec | None:
        """
        Floating coupon terms: index, spread, reset rules and schedule.

        Present for a floating-rate note and for an amortizing bond over a
        floating base.

        Returns
        -------
        FloatingCouponSpec | None
            The coupon terms, or ``None`` for fixed and step-up coupons.

        Notes
        -----
        This accessor does not raise; it returns a copy of the stored terms.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Bond
        >>> Bond.example_floating().floating_coupon is not None
        True
        """
        ...
    @property
    def default_model(self) -> str:
        """
        Canonical model key used when ``model="default"`` is passed to ``price_instrument``.

        Returns
        -------
        str
            Registered model key such as ``"discounting"`` or ``"black76"``.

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
        """
        Expiry date exposed by the Rust ``Instrument`` trait.

        Returns
        -------
        datetime.date | None
            The expiry/maturity date, or ``None`` when the instrument type reports none.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    def price_merton_mc(
        self,
        config: MertonMcConfig,
        discount_rate: float,
        as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
        capture: PathRequest | None = None,
    ) -> MertonMcResult:
        """
        Price this bond with the Merton Monte Carlo structural credit engine.

        Uses geometric Brownian motion asset dynamics only. Floating-rate and
        amortizing cashflow specs raise ``ValueError``. When the config's PIK
        schedule is the default uniform cash mode, the bond's ``CouponType``
        overrides the schedule; otherwise the config schedule takes precedence.
        The independent-estimator count, antithetic flag and seed label come
        from this bond's ``instrument_pricing_overrides.model_config``
        (``mc_paths``, ``mc_antithetic``, ``mc_seed_scenario``), defaulting to
        5,000 antithetic estimators seeded from the bond id. The seed depends
        only on the bond id and seed label, and each path draws its asset
        normals and barrier-bridge uniforms before any coupon election, so two
        runs of the same bond with the same path count, antithetic flag, label
        and time grid simulate the same asset paths, for example under a cash
        and a PIK schedule: the runs share their random numbers and much of
        their sampling error cancels in a difference of prices. Set a different
        ``mc_seed_scenario`` for an independent run.

        Parameters
        ----------
        config : MertonMcConfig
            Structural model, PIK schedule, recovery and time grid.
        discount_rate : float
            Flat continuously compounded risk-free rate as a decimal used to
            discount simulated cashflows (unless term-structure discount factors
            are set on the config).
        as_of : datetime.date | datetime.datetime | pd.Timestamp | str
            Valuation date.
        capture : PathRequest, optional
            Physical paths to observe. Use ``{"mode": "all"}`` or supply ``"mode": "sample"``,
            an exact positive ``count`` and a decimal-string ``seed`` for selection.
            Omit to keep capture disabled. See ``finstack_quant.models.capture``.

        Returns
        -------
        MertonMcResult
            Prices per 100 face, physical path statistics and signed loss
            fractions. Benchmark diagnostics are ``None`` without a positive
            no-default PV or explicit benchmark elections for toggle dates.

        Raises
        ------
        ValueError
            If ``as_of`` is invalid, the bond has floating or amortizing
            cashflows, or simulation parameters fail validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Bond, MertonMcConfig, PikMode, PikSchedule
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
        >>> bond = (
        ...     Bond
        ...     .example()
        ...     .to_builder()
        ...     .id("BOND-MC")
        ...     .issue_date("2024-01-01")
        ...     .maturity("2029-01-01")
        ...     .discount_curve_id("USD-OIS")
        ...     .instrument_pricing_overrides({
        ...         "model_config": {
        ...             "mc_paths": 1000,
        ...             "mc_antithetic": True,
        ...             "mc_seed_scenario": "doctest",
        ...         }
        ...     })
        ...     .build()
        ... )
        >>> merton = MertonModel(
        ...     100.0, 0.25, 80.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
        ... )
        >>> config = MertonMcConfig(merton, 0.40, 12).pik_schedule(PikSchedule.uniform(PikMode.pik()))
        >>> bond.price_merton_mc(config, 0.04, "2024-01-01").num_paths
        1000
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

class BondBuilder(_FactoryOnly):
    """
    Fluent builder for :class:`Bond`; wraps the Rust ``FinancialBuilder``
    output one setter for one setter.

    Builders are consumed by ``build()``; create a new builder per
    instrument. Required fields: ``id``, ``notional``, ``issue_date``, ``maturity``,
    ``cashflow_spec``, ``discount_curve_id``. Nested specs accept a ``dict``
    in the Rust serde shape; ``Bond.example().to_dict()`` shows the exact
    field names.

    Examples
    --------
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import Bond
    >>> base = Bond.example().to_dict()
    >>> callable_bond = (
    ...     Bond
    ...     .builder()
    ...     .id("CALLABLE")
    ...     .notional(Money(1_000_000.0, "USD"))
    ...     .issue_date("2024-01-15")
    ...     .maturity("2034-01-15")
    ...     .cashflow_spec(base["cashflow_spec"])
    ...     .discount_curve_id("USD-OIS")
    ...     .credit_curve_id("ACME-HZD")
    ...     .call_put({
    ...         "calls": [{"start": "2029-01-15", "end": "2034-01-15", "price_pct_of_par": 100.0}],
    ...         "puts": [],
    ...     })
    ...     .quote_compounding("semi_annual")
    ...     .build()
    ... )
    >>> callable_bond.credit_curve_id
    'ACME-HZD'
    """

    def id(self, value: str) -> BondBuilder:
        """
        Set the instrument identifier.

        Parameters
        ----------
        value : str
            Instrument identifier.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def notional(self, value: Money) -> BondBuilder:
        """
        Set the principal amount.

        Parameters
        ----------
        value : Money
            Principal amount; its currency is the bond currency.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        TypeError
            If ``value`` is not a ``finstack_quant.core.money.Money``.
        """
        ...
    def issue_date(self, value: datetime.date | datetime.datetime | pd.Timestamp | str) -> BondBuilder:
        """
        Set the required contractual issue date.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str
            Required contractual issue date (ISO 8601 strings accepted). Omission raises ValueError on build().

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or the date cannot be interpreted.
        """
        ...
    def maturity(self, value: datetime.date | datetime.datetime | pd.Timestamp | str) -> BondBuilder:
        """
        Set the maturity date.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str
            Maturity date (ISO 8601 strings accepted).

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or the date cannot be interpreted.
        """
        ...
    def cashflow_spec(self, value: CashflowSpec) -> BondBuilder:
        """
        Set the coupon/cashflow specification.

        Parameters
        ----------
        value : CashflowSpec
            Rust ``CashflowSpec`` in serde form (a ``dict``), e.g. ``{"fixed": {"coupon_type": "cash", "rate": "0.05", "schedule": {...}}}`` (copy ``Bond.example().cashflow_spec``).

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as a ``CashflowSpec``.
        """
        ...
    def quote_compounding(self, value: Compounding | str) -> BondBuilder:
        """
        Set the quote compounding of the z-spread and OAS (required).

        Parameters
        ----------
        value : Compounding | str
            :class:`Compounding` instance or label (``"continuous"``,
            ``"simple"``, ``"semi_annual"``, ``"quarterly"``, ``"monthly"`` or
            ``"periodic(n)"``); stated independently of the coupon frequency.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the label is unknown or the builder was already consumed by ``build()``.
        """
        ...
    def discount_curve_id(self, value: str) -> BondBuilder:
        """
        Set the discount curve identifier.

        Parameters
        ----------
        value : str
            Discount curve identifier.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def credit_curve_id(self, value: str) -> BondBuilder:
        """
        Set the hazard curve identifier for ``hazard_rate`` and ``rates_credit`` pricing.

        Parameters
        ----------
        value : str
            Hazard curve identifier for scalar or joint rates-credit pricing.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def repo_curve_id(self, value: str) -> BondBuilder:
        """
        Set the repo (financing) discount curve identifier.

        Parameters
        ----------
        value : str
            Repo (financing) discount curve identifier.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def call_put(self, value: CallPutSchedule | CallPutScheduleWire) -> BondBuilder:
        """
        Set the call/put schedule.

        Parameters
        ----------
        value : CallPutSchedule | CallPutScheduleWire
            Typed :class:`CallPutSchedule` or its serde ``dict``, e.g. ``{"calls": [{"start": "2027-01-15", "end": "2029-01-15", "price_pct_of_par": 100.0}], "puts": []}``.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as a ``CallPutSchedule``.
        """
        ...
    def return_floor(self, value: ReturnFloorSpec) -> BondBuilder:
        """
        Set the return-floor specification (minimum MOIC / XIRR on early redemption).

        Parameters
        ----------
        value : ReturnFloorSpec
            Rust ``ReturnFloorSpec`` in serde form (a ``dict``) with explicit
            ``kind``, ``issue_price``, and ``window``.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as a ``ReturnFloorSpec``.
        """
        ...
    def issue_price(self, value: IssuePrice | None) -> BondBuilder:
        """
        Set the explicit original issue investment binding for issue-to-exit return metrics.

        Parameters
        ----------
        value : IssuePrice | None
            Rust ``IssuePrice`` in serde form (``"par"``, ``{"pct_of_par": 98.0}``,
            or ``{"amount": {...}}``), or ``None`` to clear.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as an ``IssuePrice``.
        """
        ...
    def settled_history(self, value: SettledCashHistory | None) -> BondBuilder:
        """
        Set the authoritative frozen ledger of covered settled cash receipts.

        Parameters
        ----------
        value : SettledCashHistory | None
            Rust ``SettledCashHistory`` dict (``{"through_date": "YYYY-MM-DD", "flows": [...]}``),
            or ``None`` to clear.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as a ``SettledCashHistory``.
        """
        ...
    def yield_risk_compounding(self, value: YieldCompounding | None) -> BondBuilder:
        """
        Set the explicit quoted-yield compounding basis for registered yield-risk metrics and constant-yield carry.

        Parameters
        ----------
        value : YieldCompounding | None
            Rust ``YieldCompounding`` wire value (``"street"``, ``"moosmuller"``,
            or ``{"rate": ...}``), or ``None`` to use Street compounding.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as a ``YieldCompounding``.
        """
        ...
    def tree_grid_policy(self, value: TreeGridPolicy | None) -> BondBuilder:
        """
        Set the rates-only lattice time-grid admission policy.

        Parameters
        ----------
        value : TreeGridPolicy | None
            Rust ``TreeGridPolicy`` (``"exact_nodes"`` or ``"snapped_steps"``),
            or ``None`` to use the default ``"exact_nodes"`` policy.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as a ``TreeGridPolicy``.
        """
        ...
    def settlement_convention(self, value: BondSettlementConvention) -> BondBuilder:
        """
        Set the settlement convention (settlement lag and ex-coupon period).

        Parameters
        ----------
        value : BondSettlementConvention
            All keys are optional. For U.S. Treasury secondary settlement use
            ``{"settlement_days": 1, "settlement_calendar_id": "ficc_gsd"}``.
            An omitted settlement calendar uses the payment calendar.
            Set ``ex_coupon_after_record`` when settlement on the record date retains the coupon.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as a ``BondSettlementConvention``.
        """
        ...
    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> BondBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> BondBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> BondBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def attributes(self, value: Attributes | dict[str, Any] | None) -> BondBuilder:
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
        BondBuilder
            ``self``, for chaining.

        Raises
        ------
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
            ``BondBuilder(consumed=False)`` before build and ``consumed=True`` after build.
        """
        ...
    def build(self) -> Bond:
        """
        Build the validated bond.

        Runs the same validation as the Rust ``BondBuilder::build`` (structural
        invariants only); pricing-time checks run in :func:`price_instrument`.

        Returns
        -------
        Bond
            The validated instrument.

        Raises
        ------
        ValueError
            If the builder was already consumed, a required field is missing
            (the message names the builder and every missing field, e.g.
            ``BondBuilder: missing required field 'id'``), or the instrument
            fails validation.
        """
        ...
