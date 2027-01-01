"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/bond_analytics.rs``."""

from __future__ import annotations

import datetime
from typing import Any, Sequence
import pandas as pd
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.dates import BusinessDayConvention, DayCount, StubKind, Tenor
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments._bond import Bond
from finstack_quant._wire.valuations import IssuePrice, YieldCompounding

class AswSwapLegSpec:
    """
    Explicit multi-curve swap discount curve and floating-leg schedule terms for asset swap spreads.

    Used by :func:`asw_par_with_spec` and :func:`asw_market_with_spec` to separate
    swap collateral discounting from forward projection and supply explicit
    floating-leg schedule conventions.

    Parameters
    ----------
    swap_discount_curve_id : str | None, optional
        Distinct swap/collateral discount curve identifier (defaults to
        ``bond.discount_curve_id`` when ``None``).
    float_forward_curve_id : str | None, optional
        Explicit floating-leg forward projection curve identifier.
    float_index_id : str | None, optional
        Explicit floating-leg rate index identifier for term/overnight
        conventions and historical fixings.
    float_spread_bp : float, default 0.0
        Contractual floating-leg spread in basis points added to projected rates.
    float_frequency : Tenor | dict[str, Any] | str | None, optional
        Explicit floating-leg reset/payment frequency.
    float_day_count : DayCount | str | None, optional
        Explicit floating-leg accrual day count.
    float_stub : StubKind | str | None, optional
        Explicit floating-leg stub rule (defaults to ``"short_back"`` when ``None``).
    float_calendar_id : str | None, optional
        Explicit floating-leg holiday calendar identifier.
    float_business_day_convention : BusinessDayConvention | str | None, optional
        Explicit floating-leg business-day convention.
    seasoned_start : datetime.date | datetime.datetime | pd.Timestamp | str | None, optional
        Optional swap effective date preceding settlement for a seasoned ASW.

    Raises
    ------
    TypeError
        If an unknown keyword argument or incompatible value type is supplied.
    ValueError
        If a tenor, day count, stub, business-day convention, or date cannot be parsed.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import AswSwapLegSpec
    >>> spec = AswSwapLegSpec(swap_discount_curve_id="USD-OIS", float_spread_bp=25.0)
    >>> spec.swap_discount_curve_id, spec.float_spread_bp
    ('USD-OIS', 25.0)
    """

    def __init__(
        self,
        *,
        swap_discount_curve_id: str | None = None,
        float_forward_curve_id: str | None = None,
        float_index_id: str | None = None,
        float_spread_bp: float = 0.0,
        float_frequency: Tenor | dict[str, Any] | str | None = None,
        float_day_count: DayCount | str | None = None,
        float_stub: StubKind | str | None = None,
        float_calendar_id: str | None = None,
        float_business_day_convention: BusinessDayConvention | str | None = None,
        seasoned_start: datetime.date | datetime.datetime | pd.Timestamp | str | None = None,
    ) -> None:
        """
        Construct an explicit multi-curve asset-swap floating-leg specification.

        Parameters
        ----------
        swap_discount_curve_id : str | None, optional
            Distinct swap/collateral discount curve identifier (defaults to
            ``bond.discount_curve_id``).
        float_forward_curve_id : str | None, optional
            Explicit floating-leg forward projection curve identifier.
        float_index_id : str | None, optional
            Explicit floating-leg rate index identifier for term/overnight
            conventions and historical fixings.
        float_spread_bp : float, default 0.0
            Contractual floating-leg spread in basis points added to projected rates.
        float_frequency : Tenor | dict[str, Any] | str | None, optional
            Explicit floating-leg reset/payment frequency.
        float_day_count : DayCount | str | None, optional
            Explicit floating-leg accrual day count.
        float_stub : StubKind | str | None, optional
            Explicit floating-leg stub rule (defaults to ``"short_back"``).
        float_calendar_id : str | None, optional
            Explicit floating-leg holiday calendar identifier.
        float_business_day_convention : BusinessDayConvention | str | None, optional
            Explicit floating-leg business-day convention.
        seasoned_start : datetime.date | datetime.datetime | pd.Timestamp | str | None, optional
            Optional swap effective date preceding settlement for a seasoned ASW.

        Raises
        ------
        TypeError
            If an unknown keyword argument or incompatible value type is supplied.
        ValueError
            If a tenor, day count, stub, business-day convention, or date cannot be parsed.
        """
        ...

    @staticmethod
    def from_json(json: str) -> AswSwapLegSpec:
        """
        Deserialize an ``AswSwapLegSpec`` from canonical JSON.

        Parameters
        ----------
        json : str
            JSON-encoded ``AswSwapLegSpec`` document.

        Returns
        -------
        AswSwapLegSpec
            The decoded specification.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries invalid field values.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import AswSwapLegSpec
        >>> AswSwapLegSpec.from_json('{"float_spread_bp": 15.0}').float_spread_bp
        15.0
        """
        ...

    def to_json(self) -> str:
        """
        Serialize the specification to canonical JSON.

        Returns
        -------
        str
            Compact JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            :meth:`from_json` and the ``to_json`` text.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def swap_discount_curve_id(self) -> str | None:
        """
        Distinct swap/collateral discount curve identifier, or ``None``.

        Returns
        -------
        str | None
            Swap discount curve identifier, or ``None`` to use ``bond.discount_curve_id``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def float_forward_curve_id(self) -> str | None:
        """
        Explicit floating-leg forward projection curve identifier, or ``None``.

        Returns
        -------
        str | None
            Forward curve identifier, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def float_index_id(self) -> str | None:
        """
        Explicit floating-leg rate index identifier, or ``None``.

        Returns
        -------
        str | None
            Rate index identifier, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def float_spread_bp(self) -> float:
        """
        Contractual floating-leg spread in basis points added to projected rates.

        Returns
        -------
        float
            Spread in basis points.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def float_frequency(self) -> Tenor | None:
        """
        Explicit floating-leg reset/payment frequency, or ``None``.

        Returns
        -------
        Tenor | None
            Floating-leg payment tenor, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def float_day_count(self) -> DayCount | None:
        """
        Explicit floating-leg accrual day count, or ``None``.

        Returns
        -------
        DayCount | None
            Floating-leg day-count convention, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def float_stub(self) -> str | None:
        """
        Explicit floating-leg stub rule label, or ``None``.

        Returns
        -------
        str | None
            Serde stub label (for example ``"short_back"``), or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def float_calendar_id(self) -> str | None:
        """
        Explicit floating-leg holiday calendar identifier, or ``None``.

        Returns
        -------
        str | None
            Holiday calendar identifier, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def float_business_day_convention(self) -> str | None:
        """
        Explicit floating-leg business-day convention label, or ``None``.

        Returns
        -------
        str | None
            Serde business-day convention label, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def seasoned_start(self) -> datetime.date | None:
        """
        Optional swap effective date preceding settlement for a seasoned ASW.

        Returns
        -------
        datetime.date | None
            Seasoned effective date, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

class BondYieldRisk(_FactoryOnly):
    """
    Complete quoted-yield risk bundle on an explicitly elected compounding basis.

    Returned by :func:`bond_yield_risk` with exact derivatives consistent with
    the elected :class:`YieldCompounding` law.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import BondYieldRisk
    >>> risk = BondYieldRisk.from_json(
    ...     '{"yield_rate": 0.05, "price": 1000000.0, "duration_mac": 4.5,'
    ...     ' "duration_mod": 4.39, "convexity": 24.0, "yield_dv01": -439.0}'
    ... )
    >>> risk.yield_rate, risk.duration_mod
    (0.05, 4.39)
    """

    @staticmethod
    def from_json(json: str) -> BondYieldRisk:
        """
        Deserialize a ``BondYieldRisk`` bundle from canonical JSON.

        Parameters
        ----------
        json : str
            JSON-encoded ``BondYieldRisk`` document produced by :meth:`to_json`.

        Returns
        -------
        BondYieldRisk
            The decoded yield-risk bundle.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries unknown or missing fields.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import BondYieldRisk
        >>> try:
        ...     BondYieldRisk.from_json("{}")
        ... except ValueError:
        ...     print("rejected")
        rejected
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this yield-risk bundle to canonical JSON.

        Returns
        -------
        str
            Compact JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            :meth:`from_json` and the ``to_json`` text.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def yield_rate(self) -> float:
        """
        Quoted yield solving the settlement dirty price under the elected law (decimal).

        Returns
        -------
        float
            Annualized yield as a decimal rate (``0.05`` = 5%).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def price(self) -> float:
        """
        Repriced settlement dirty price at :attr:`yield_rate` (whole-position native currency).

        Returns
        -------
        float
            Whole-position dirty settlement price in native currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def duration_mac(self) -> float:
        """
        Macaulay duration in quote years.

        Returns
        -------
        float
            Macaulay duration in years.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def duration_mod(self) -> float:
        """
        Modified duration (``-(1/P) dP/dy``) in years.

        Returns
        -------
        float
            Modified duration in years.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def convexity(self) -> float:
        """
        Unscaled convexity (``(1/P) d²P/dy²``) in years squared.

        Returns
        -------
        float
            Unscaled convexity in years².

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def yield_dv01(self) -> float:
        """
        Signed yield DV01 (``1e-4 * dP/dy``) per +1 bp yield move.

        Returns
        -------
        float
            Whole-position native currency change per +1 bp yield increase.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

def asw_par_with_spec(
    bond: Bond,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    dirty_price_currency: float,
    spec: AswSwapLegSpec | dict[str, Any],
) -> float:
    """
    Compute buyer-side Par ASW using an explicit multi-curve :class:`AswSwapLegSpec`.

    Mirrors Rust ``asw_par_with_spec``: separates swap collateral discounting
    from floating-leg forward projection and schedule conventions.

    Parameters
    ----------
    bond : Bond
        Bond whose entitled fixed coupons and principal repayments define the asset swap.
    market : MarketContext
        Market context containing the swap discount curve and any configured
        forward projection curve or historical fixings.
    as_of : datetime.date | datetime.datetime | pd.Timestamp | str
        Valuation date used to derive settlement and select entitled cashflows.
    dirty_price_currency : float
        Whole-position dirty settlement price in bond currency; must be finite and strictly positive.
    spec : AswSwapLegSpec | dict[str, Any]
        Explicit swap discount curve and floating-leg schedule specification.

    Returns
    -------
    float
        Buyer-side Par ASW spread as a decimal (``0.01`` = 100 bp).

    Raises
    ------
    ValueError
        If the bond pays in kind, ``dirty_price_currency`` is non-positive or
        non-finite, or the floating schedule is invalid.
    KeyError
        If a referenced discount or forward curve is missing from ``market``.

    Examples
    --------
    >>> from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import AswSwapLegSpec, Bond, asw_par_with_spec
    >>> bond = Bond.example()
    >>> mkt = (
    ...     MarketContext()
    ...     .insert(DiscountCurve.flat("USD-OIS", "2024-06-30", 0.04, "act_365f"))
    ...     .insert(ForwardCurve.flat("USD-SOFR-3M", "2024-06-30", 0.041, "act_365f"))
    ... )
    >>> spec = AswSwapLegSpec(
    ...     swap_discount_curve_id="USD-OIS",
    ...     float_forward_curve_id="USD-SOFR-3M",
    ...     float_index_id="USD-SOFR-3M",
    ... )
    >>> isinstance(asw_par_with_spec(bond, mkt, "2024-06-30", 1_000_000.0, spec), float)
    True
    """
    ...

def asw_market_with_spec(
    bond: Bond,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    dirty_price_currency: float,
    spec: AswSwapLegSpec | dict[str, Any],
) -> float:
    """
    Compute buyer-side Market (Proceeds) ASW using an explicit multi-curve :class:`AswSwapLegSpec`.

    Mirrors Rust ``asw_market_with_spec``: scales the floating leg by the dirty
    proceeds ratio ``P / N_0`` with explicit swap discounting and forward projection.

    Parameters
    ----------
    bond : Bond
        Bond whose entitled fixed coupons and principal repayments define the asset swap.
    market : MarketContext
        Market context containing the swap discount curve and any configured
        forward projection curve or historical fixings.
    as_of : datetime.date | datetime.datetime | pd.Timestamp | str
        Valuation date used to derive settlement and select entitled cashflows.
    dirty_price_currency : float
        Whole-position dirty settlement price in bond currency; must be finite and strictly positive.
    spec : AswSwapLegSpec | dict[str, Any]
        Explicit swap discount curve and floating-leg schedule specification.

    Returns
    -------
    float
        Buyer-side Market (Proceeds) ASW spread as a decimal (``0.01`` = 100 bp).

    Raises
    ------
    ValueError
        If the bond pays in kind, ``dirty_price_currency`` is non-positive or
        non-finite, or the floating schedule is invalid.
    KeyError
        If a referenced discount or forward curve is missing from ``market``.

    Examples
    --------
    >>> from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import AswSwapLegSpec, Bond, asw_market_with_spec
    >>> bond = Bond.example()
    >>> mkt = (
    ...     MarketContext()
    ...     .insert(DiscountCurve.flat("USD-OIS", "2024-06-30", 0.04, "act_365f"))
    ...     .insert(ForwardCurve.flat("USD-SOFR-3M", "2024-06-30", 0.041, "act_365f"))
    ... )
    >>> spec = AswSwapLegSpec(
    ...     swap_discount_curve_id="USD-OIS",
    ...     float_forward_curve_id="USD-SOFR-3M",
    ...     float_index_id="USD-SOFR-3M",
    ... )
    >>> isinstance(asw_market_with_spec(bond, mkt, "2024-06-30", 980_000.0, spec), float)
    True
    """
    ...

def asw_par_at_price_with_forward(
    bond: Bond,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    forward_curve_id: str,
    float_spread_bp: float,
    dirty_price_currency: float,
) -> float:
    """
    Compute buyer-side Par ASW at an explicit whole-position dirty settlement price using an explicit forward curve.

    Mirrors Rust ``asw_par_at_price_with_forward``.

    Parameters
    ----------
    bond : Bond
        Bond whose entitled fixed coupons and principal repayments define the asset swap.
    market : MarketContext
        Market context providing the bond's discount curve and ``forward_curve_id``.
    as_of : datetime.date | datetime.datetime | pd.Timestamp | str
        Valuation date used to derive settlement and select entitled cashflows.
    forward_curve_id : str
        Market-context identifier of the floating-leg forward curve.
    float_spread_bp : float
        Floating-leg contractual spread in basis points added to projected forward coupons.
    dirty_price_currency : float
        Whole-position dirty settlement price in bond currency; must be finite and strictly positive.

    Returns
    -------
    float
        Buyer-side Par ASW spread as a decimal (``0.01`` = 100 bp).

    Raises
    ------
    ValueError
        If the bond pays in kind, ``dirty_price_currency`` is non-positive or
        non-finite, or principal/schedule checks fail.
    KeyError
        If the discount or forward curve is missing from ``market``.

    Examples
    --------
    >>> from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, asw_par_at_price_with_forward
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .instrument_pricing_overrides({"model_config": {"asw_index_id": "USD-SOFR-3M"}})
    ...     .build()
    ... )
    >>> mkt = (
    ...     MarketContext()
    ...     .insert(DiscountCurve.flat("USD-TREASURY", "2024-06-30", 0.04, "act_365f"))
    ...     .insert(ForwardCurve.flat("USD-SOFR-3M", "2024-06-30", 0.041, "act_365f"))
    ... )
    >>> isinstance(asw_par_at_price_with_forward(bond, mkt, "2024-06-30", "USD-SOFR-3M", 0.0, 990_000.0), float)
    True
    """
    ...

def asw_par_with_forward(
    bond: Bond,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    forward_curve_id: str,
    float_spread_bp: float,
    dirty_price_currency: float,
    fixed_leg_day_count: DayCount | str | None = None,
) -> float:
    """
    Compute buyer-side Par ASW using an explicit forward curve and whole-position dirty settlement price.

    Mirrors Rust ``asw_par_with_forward``.

    Parameters
    ----------
    bond : Bond
        Bond whose entitled fixed coupons and principal repayments define the asset swap.
    market : MarketContext
        Market context providing the bond's discount curve and ``forward_curve_id``.
    as_of : datetime.date | datetime.datetime | pd.Timestamp | str
        Valuation date used to derive settlement and select entitled cashflows.
    forward_curve_id : str
        Market-context identifier of the floating-leg forward curve.
    float_spread_bp : float
        Floating-leg contractual spread in basis points added to projected forward coupons.
    dirty_price_currency : float
        Whole-position dirty settlement price in bond currency; must be finite and strictly positive.
    fixed_leg_day_count : DayCount | str | None, optional
        Retained for signature compatibility; bond coupon PV uses contractual amounts.

    Returns
    -------
    float
        Buyer-side Par ASW spread as a decimal (``0.01`` = 100 bp).

    Raises
    ------
    ValueError
        If the bond pays in kind, ``dirty_price_currency`` is non-positive or
        non-finite, or ``fixed_leg_day_count`` is unrecognized.
    KeyError
        If the discount or forward curve is missing from ``market``.

    Examples
    --------
    >>> from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, asw_par_with_forward
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .instrument_pricing_overrides({"model_config": {"asw_index_id": "USD-SOFR-3M"}})
    ...     .build()
    ... )
    >>> mkt = (
    ...     MarketContext()
    ...     .insert(DiscountCurve.flat("USD-TREASURY", "2024-06-30", 0.04, "act_365f"))
    ...     .insert(ForwardCurve.flat("USD-SOFR-3M", "2024-06-30", 0.041, "act_365f"))
    ... )
    >>> isinstance(asw_par_with_forward(bond, mkt, "2024-06-30", "USD-SOFR-3M", 0.0, 1_000_000.0), float)
    True
    """
    ...

def bond_yield_risk(
    bond: Bond,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    compounding: YieldCompounding,
) -> BondYieldRisk:
    """
    Compute quoted-yield duration, convexity, and yield DV01 under an explicitly elected ``YieldCompounding`` law.

    Mirrors Rust ``bond_yield_risk``.

    Parameters
    ----------
    bond : Bond
        Bond contract (with optional market quotes for target dirty price).
    market : MarketContext
        Market context used to project cashflows and derive settlement dirty price.
    as_of : datetime.date | datetime.datetime | pd.Timestamp | str
        Trade/valuation date from which settlement is resolved.
    compounding : YieldCompounding
        Explicitly elected quoted-yield compounding law (``"street"``,
        ``"moosmuller"``, or ``{"rate": ...}``).

    Returns
    -------
    BondYieldRisk
        Bundle containing ``yield_rate``, ``price``, ``duration_mac``,
        ``duration_mod``, ``convexity``, and ``yield_dv01``.

    Raises
    ------
    ValueError
        If Moosmüller is requested on an ineligible schedule or option-bearing
        workout bond, or when yield solving or derivatives fail.
    KeyError
        If a required curve is missing from ``market``.

    Examples
    --------
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, bond_yield_risk
    >>> bond = Bond.example()
    >>> mkt = MarketContext().insert(DiscountCurve.flat("USD-TREASURY", "2024-06-30", 0.04, "act_365f"))
    >>> risk = bond_yield_risk(bond, mkt, "2024-06-30", "street")
    >>> risk.duration_mod > 0.0 and risk.yield_dv01 < 0.0
    True
    """
    ...

def horizon_constant_yield_value(
    bond: Bond,
    market: MarketContext,
    rolled_date: datetime.date | datetime.datetime | pd.Timestamp | str,
    ytm: float,
    compounding: YieldCompounding,
) -> float:
    """
    Reprice a bond at a future horizon date holding the opening yield constant under the elected ``YieldCompounding`` law.

    Mirrors Rust ``horizon_constant_yield_value``.

    Parameters
    ----------
    bond : Bond
        Bond whose contractual schedule and settlement conventions govern horizon repricing.
    market : MarketContext
        Market context supplying curves and any required fixings.
    rolled_date : datetime.date | datetime.datetime | pd.Timestamp | str
        Closing horizon valuation date ``H``.
    ytm : float
        Held annual opening yield as a decimal rate (``0.05`` = 5%).
    compounding : YieldCompounding
        Elected yield compounding convention (``"street"``, ``"moosmuller"``, or ``{"rate": ...}``).

    Returns
    -------
    float
        Horizon dirty value at ``rolled_date`` in native bond currency (``0.0``
        at a proved extinguished terminal cut).

    Raises
    ------
    ValueError
        If schedule generation, settlement carry, or yield discounting fails.
    KeyError
        If a required curve is missing from ``market``.

    Examples
    --------
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, horizon_constant_yield_value
    >>> bond = Bond.example()
    >>> mkt = MarketContext().insert(DiscountCurve.flat("USD-TREASURY", "2024-06-30", 0.04, "act_365f"))
    >>> horizon_constant_yield_value(bond, mkt, "2025-06-30", 0.0425, "street") > 0.0
    True
    """
    ...

def moic_with_issue_basis(
    bond: Bond,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    issue_price: IssuePrice,
    settled_history: Sequence[tuple[datetime.date | datetime.datetime | pd.Timestamp | str, Money | dict[str, Any]]]
    | None = None,
) -> float:
    """
    Compute held-to-maturity MOIC with an explicit issue investment binding and optional settled receipt ledger.

    Mirrors Rust ``moic_with_issue_basis``.

    Parameters
    ----------
    bond : Bond
        Bond whose contractual schedule supplies future holder flows.
    market : MarketContext
        Market context for future floating projections.
    as_of : datetime.date | datetime.datetime | pd.Timestamp | str
        Valuation date separating frozen settled history (``<= as_of``) from
        projected future cashflows (``> as_of``).
    issue_price : IssuePrice
        Explicit original issue investment binding (``"par"``,
        ``{"pct_of_par": ...}``, or ``{"amount": ...}``).
    settled_history : Sequence[tuple[date | str, Money | dict]] | None, optional
        Authoritative settled receipts on or before ``as_of``; when supplied,
        past receipts are never reconstructed from live projections.

    Returns
    -------
    float
        Held-to-maturity money multiple (dimensionless ratio).

    Raises
    ------
    ValueError
        If ``issue_price`` is invalid or conflicts with ``bond.return_floor``,
        a currency mismatch occurs, or schedule generation fails.
    TypeError
        If ``settled_history`` is not a sequence of 2-element ``(date, Money)`` pairs.

    Examples
    --------
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, moic_with_issue_basis
    >>> bond = Bond.example()
    >>> mkt = MarketContext().insert(DiscountCurve.flat("USD-TREASURY", "2024-01-15", 0.04, "act_365f"))
    >>> moic_with_issue_basis(bond, mkt, "2024-01-15", "par") > 1.0
    True
    """
    ...

def moic_to_worst_with_issue_basis(
    bond: Bond,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    issue_price: IssuePrice,
    settled_history: Sequence[tuple[datetime.date | datetime.datetime | pd.Timestamp | str, Money | dict[str, Any]]]
    | None = None,
) -> float:
    """
    Compute issuer-controlled worst-exit MOIC with an explicit issue investment binding.

    Mirrors Rust ``moic_to_worst_with_issue_basis``.

    Parameters
    ----------
    bond : Bond
        Bond whose contractual schedule and issuer calls define exits.
    market : MarketContext
        Market context for projections and make-whole references.
    as_of : datetime.date | datetime.datetime | pd.Timestamp | str
        Valuation date separating frozen settled history (``<= as_of``) from
        future cashflows (``> as_of``).
    issue_price : IssuePrice
        Explicit original issue investment binding (``"par"``,
        ``{"pct_of_par": ...}``, or ``{"amount": ...}``).
    settled_history : Sequence[tuple[date | str, Money | dict]] | None, optional
        Authoritative settled receipts on or before ``as_of``.

    Returns
    -------
    float
        Worst-exit money multiple across issuer calls and maturity (dimensionless ratio).

    Raises
    ------
    ValueError
        If ``issue_price`` is invalid or conflicts with ``bond.return_floor``,
        a currency mismatch occurs, or schedule/exit evaluation fails.
    TypeError
        If ``settled_history`` is not a sequence of 2-element ``(date, Money)`` pairs.

    Examples
    --------
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, moic_to_worst_with_issue_basis
    >>> bond = Bond.example()
    >>> mkt = MarketContext().insert(DiscountCurve.flat("USD-TREASURY", "2024-01-15", 0.04, "act_365f"))
    >>> moic_to_worst_with_issue_basis(bond, mkt, "2024-01-15", "par") > 1.0
    True
    """
    ...

def price_from_moosmuller_ytm(
    bond: Bond,
    flows: Sequence[tuple[datetime.date | datetime.datetime | pd.Timestamp | str, Money | dict[str, Any]]],
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    ytm: float,
) -> float:
    """
    Price a bond from a Moosmüller yield anchored to the bond's contractual next-coupon slot.

    Mirrors Rust ``price_from_moosmuller_ytm``.

    Parameters
    ----------
    bond : Bond
        Bond supplying the regular contractual coupon grid and day count.
    flows : Sequence[tuple[date | str, Money | dict]]
        Dated signed bond cashflows to discount; flows on or before ``as_of`` are excluded.
    as_of : datetime.date | datetime.datetime | pd.Timestamp | str
        Yield settlement date from which cashflows discount.
    ytm : float
        Annual Moosmüller yield as a decimal rate (``0.05`` = 5%).

    Returns
    -------
    float
        Whole-position dirty settlement price in native bond currency.

    Raises
    ------
    ValueError
        If the bond schedule is ineligible for Moosmüller discounting or
        discounting encounters a non-positive denominator.
    TypeError
        If ``flows`` is not a sequence of 2-element ``(date, Money)`` pairs.

    Examples
    --------
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import Bond, price_from_moosmuller_ytm
    >>> bond = Bond.example()
    >>> flows = [("2024-07-15", Money(21250.0, "USD")), ("2025-01-15", Money(1021250.0, "USD"))]
    >>> price_from_moosmuller_ytm(bond, flows, "2024-01-15", 0.0425) > 0.0
    True
    """
    ...

def price_from_i_spread_on_path(
    bond: Bond,
    market: MarketContext,
    quote_date: datetime.date | datetime.datetime | pd.Timestamp | str,
    path_flows: Sequence[tuple[datetime.date | datetime.datetime | pd.Timestamp | str, Money | dict[str, Any]]],
    horizon: datetime.date | datetime.datetime | pd.Timestamp | str,
    i_spread: float,
) -> float:
    """
    Convert an I-spread quote on an explicitly identified fixed workout path into settlement dirty price.

    Mirrors Rust ``price_from_i_spread_on_path`` with forward reproduction check.

    Parameters
    ----------
    bond : Bond
        Bond supplying schedule conventions, day count, and discount curve id.
    market : MarketContext
        Market context supplying the discount curve and any forward curve.
    quote_date : datetime.date | datetime.datetime | pd.Timestamp | str
        Settlement date where the quote and swap benchmark begin.
    path_flows : Sequence[tuple[date | str, Money | dict]]
        Entitled dated cashflows of the explicitly selected fixed exit path.
    horizon : datetime.date | datetime.datetime | pd.Timestamp | str
        Terminal redemption date of the selected path.
    i_spread : float
        I-spread as a decimal (``0.015`` = 150 bp).

    Returns
    -------
    float
        Whole-position dirty settlement price in native bond currency.

    Raises
    ------
    ValueError
        If ``i_spread`` is non-finite, the swap benchmark is unavailable, the
        resulting dirty price is non-positive, or forward reproduction fails.
    KeyError
        If a required curve is missing from ``market``.
    TypeError
        If ``path_flows`` is not a sequence of 2-element ``(date, Money)`` pairs.

    Examples
    --------
    >>> from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import Bond, price_from_i_spread_on_path
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .instrument_pricing_overrides({
    ...         "model_config": {
    ...             "asw_forward_curve_id": "USD-SOFR-3M",
    ...             "asw_index_id": "USD-SOFR-3M",
    ...         }
    ...     })
    ...     .build()
    ... )
    >>> mkt = (
    ...     MarketContext()
    ...     .insert(DiscountCurve.flat("USD-TREASURY", "2024-01-15", 0.04, "act_365f"))
    ...     .insert(ForwardCurve.flat("USD-SOFR-3M", "2024-01-15", 0.04, "act_365f"))
    ... )
    >>> flows = [("2024-07-15", Money(21250.0, "USD")), ("2025-01-15", Money(1021250.0, "USD"))]
    >>> price_from_i_spread_on_path(bond, mkt, "2024-01-15", flows, "2025-01-15", 0.01) > 0.0
    True
    """
    ...

def resolve_settlement_date_strict(
    settlement_days: int,
    calendar_id: str,
    business_day_convention: BusinessDayConvention | str,
    issue_date: datetime.date | datetime.datetime | pd.Timestamp | str,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
) -> datetime.date:
    """
    Resolve a bond settlement date strictly without silent calendar substitution or pre-issue clamping.

    Mirrors Rust ``resolve_settlement_date_strict``: applies business-day
    adjustment even when ``settlement_days == 0`` and rejects settlements
    strictly preceding ``issue_date``.

    Parameters
    ----------
    settlement_days : int
        Non-negative settlement lag in business days (``0`` applies BDC adjustment directly).
    calendar_id : str
        Registered settlement holiday calendar identifier (unknown calendars raise).
    business_day_convention : BusinessDayConvention | str
        Business-day adjustment convention applied after advancing.
    issue_date : datetime.date | datetime.datetime | pd.Timestamp | str
        Bond issue date; resolved settlements strictly earlier than ``issue_date`` raise.
    as_of : datetime.date | datetime.datetime | pd.Timestamp | str
        Trade/valuation date from which settlement is advanced.

    Returns
    -------
    datetime.date
        Resolved settlement date.

    Raises
    ------
    KeyError
        If ``calendar_id`` is not a registered calendar.
    ValueError
        If ``settlement_days`` overflows, ``business_day_convention`` is invalid,
        or the adjusted settlement date precedes ``issue_date``.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.valuations.instruments import resolve_settlement_date_strict
    >>> resolve_settlement_date_strict(1, "usny", "following", "2024-01-15", "2024-06-28")
    datetime.date(2024, 7, 1)
    """
    ...
