"""Stub declarations mirroring ``finstack-quant-py/src/bindings/scenarios/operation_spec/spec.rs``."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.scenarios import HazardAction, TimeRollPolicy, VolSurfaceFilter
from finstack_quant.cashflows.builder import DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec
from finstack_quant.core.currency import Currency
from finstack_quant.core.money import Money
from finstack_quant.core.market_data import FxConversionPolicy
from finstack_quant.scenarios._operation_spec.hierarchy import HierarchyTarget
from finstack_quant.scenarios._operation_spec.kinds import CurveKind, TenorMatchMode, TimeRollMode
from finstack_quant.scenarios._operation_spec.rate_binding import RateBindingSpec

class OperationSpec(_FactoryOnly):
    """
    One shock, time roll, or binding inside a ``ScenarioSpec``.

    Each classmethod corresponds to one Rust ``OperationSpec`` variant.
    ``to_json()`` validates the pending operation before producing the canonical
    wire form. Constructor names identify the shock units.

    - ``*_pct`` fields are percentage points (``5.0`` = +5%).
    - ``*_bp`` fields are additive rate basis points (1 bp = 1e-4).
    - Vol-index ``*_pts`` are index points (``1.0`` on 18.5 → 19.5).
    - Correlation and base-correlation ``*_pts`` are **decimal correlation**
      (``0.02`` = +0.02, not percentage points).

    Every enum-valued argument accepts the typed wrapper or its snake-case
    label (``CurveKind.DISCOUNT`` or ``"discount"``).

    Examples
    --------
    >>> from finstack_quant.scenarios import OperationSpec, CurveKind
    >>> op = OperationSpec.curve_parallel_bp(CurveKind.DISCOUNT, "USD-OIS", 10.0)
    >>> op.kind
    'curve_parallel_bp'
    >>> op == OperationSpec.curve_parallel_bp("discount", "USD-OIS", 10.0)
    True
    """

    @classmethod
    def market_fx_pct(
        cls, base: Currency | str, quote: Currency | str, pct: float, policy: FxConversionPolicy | str
    ) -> OperationSpec:
        """
        FX rate percent shift (``pct = 5.0`` strengthens ``base`` by 5%).

        Both directions move from their own baseline at all retained dates and
        policies. An affected direct cross out of line with its pivot legs gives an
        ``fx_triangulation_inconsistent`` warning; that includes a pair with no
        quote of its own, which the shift fixes at the shocked level.

        Parameters
        ----------
        base : Currency | str
            Base currency or ISO 4217 code.
        quote : Currency | str
            Quote currency or ISO 4217 code.
        pct : float
            Finite relative shift above -100 percent, with zero validating the frozen baseline.
        policy : FxConversionPolicy | str
            Reference lookup purpose at the effective scenario date, either
            ``cashflow_date`` or ``period_end``.

        Returns
        -------
        OperationSpec
            The ``market_fx_pct`` operation.

        Raises
        ------
        ValueError
            If ``base`` or ``quote`` is not a recognized ISO currency code, or the policy label is unknown.
        TypeError
            If currency or policy arguments have unsupported types or the shift is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.market_fx_pct("USD", "EUR", -5.0, "cashflow_date").kind
        'market_fx_pct'
        """
        ...

    @classmethod
    def equity_price_pct(cls, ids: list[str], pct: float) -> OperationSpec:
        """
        Equity price percent shock applied to all supplied identifiers.

        Parameters
        ----------
        ids : list[str]
            Equity identifier strings, each listed once and with no leading or
            trailing whitespace. Each key identifies the security, listing and
            share class. Execution requires a nonnegative Money price or an
            explicitly qualified numeric quote (insert_equity_quote). Missing
            targets, fixing keys and generic unitless scalars fail atomically.
        pct : float
            Percent shock applied to each price; ``-100`` wipes it to zero.

        Returns
        -------
        OperationSpec
            The ``equity_price_pct`` operation.

        Raises
        ------
        TypeError
            If the shift is a boolean or non-real value.

        Notes
        -----
        The operation is validated when a ``ScenarioSpec`` is built from it (or by ``validate()``).

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.equity_price_pct(["SPY"], -10.0).kind
        'equity_price_pct'
        """
        ...

    @classmethod
    def instrument_price_pct_by_attr(
        cls, attrs: Mapping[str, str] | Sequence[tuple[str, str]], pct: float
    ) -> OperationSpec:
        """
        Instrument price percent shock by exact attribute match.

        Parameters
        ----------
        attrs : Mapping[str, str] | Sequence[tuple[str, str]]
            Nonempty set of case-sensitive metadata predicates. Every key
            must be nonblank and unique. An empty value differs from absence. Must be non-empty (validated when the ``ScenarioSpec`` is built).
        pct : float
            Percent shock applied to matched instruments (``-5.0`` = -5%).

        Returns
        -------
        OperationSpec
            The ``instrument_price_pct_by_attr`` operation.

        Raises
        ------
        ValueError
            If predicate keys repeat or the input cannot be read as pairs.
        TypeError
            If mapping keys or values are not strings or the shift is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.instrument_price_pct_by_attr({"sector": "tech"}, -5.0).kind
        'instrument_price_pct_by_attr'
        """
        ...

    @classmethod
    def curve_parallel_bp(
        cls,
        curve_kind: CurveKind | str,
        curve_id: str,
        bp: float,
        discount_curve_id: str | None = None,
    ) -> OperationSpec:
        """
        Parallel basis-point shift on a single named curve.

        Parameters
        ----------
        curve_kind : CurveKind | str
            Curve family: ``"discount"``, ``"forward"``, ``"par_cds"``,
            ``"hazard_intensity"`` or ``"inflation"``. Native hazard moves
            use annual intensity bp and leave recovery unchanged.
        curve_id : str
            Identifier of the one curve to shock, as registered in the
            market context (for example ``"USD-OIS"``).
        bp : float
            Additive rate shift in basis points applied to every node.
        discount_curve_id : str, optional
            Discount curve used when re-bootstrapping shocked ParCDS
            quotes; required for ``"par_cds"`` and rejected for any other
            family by scenario validation. No discount curve is inferred
            from the market or a currency code.

        Returns
        -------
        OperationSpec
            A single scenario operation describing the parallel shift.

        Raises
        ------
        ValueError
            If ``curve_kind`` is not an accepted label.
        TypeError
            If ``curve_id`` is not a string or ``bp`` is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import CurveKind, OperationSpec
        >>> OperationSpec.curve_parallel_bp(CurveKind.DISCOUNT, "USD-OIS", 10.0).kind
        'curve_parallel_bp'
        """
        ...
    @classmethod
    def hazard_replay(cls, curve_id: str, action: HazardAction) -> OperationSpec:
        """Request an explicit original-quote refit or recovery change.

        Parameters
        ----------
        curve_id : str
            Exact hazard curve in the candidate market.
        action : HazardAction
            Set ``kind`` to ``refit_original`` or ``recovery_replay`` with the
            exact ``discount_curve_id`` for a refit. The latter also requires
            a fractional ``recovery_rate`` in [0, 1). Use ``frozen_recovery``
            with fractional recovery in [0, 1] and no discount dependency
            to leave the intensity evaluator unchanged.

        Returns
        -------
        OperationSpec
            A hazard replay instruction for checked scenario construction.

        Raises
        ------
        ValueError
            If the action does not match a supported wire shape.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> action = {"kind": "frozen_recovery", "recovery_rate": 0.3}
        >>> OperationSpec.hazard_replay("ACME-HZD", action).kind
        'hazard_replay'
        """
        ...
    @classmethod
    def curve_node_bp(
        cls,
        curve_kind: CurveKind | str,
        curve_id: str,
        nodes: list[tuple[str, float]],
        match_mode: TenorMatchMode | str,
        discount_curve_id: str | None = None,
    ) -> OperationSpec:
        """
        Node-level basis-point shifts on a curve.

        Parameters
        ----------
        curve_kind : CurveKind | str
            Curve family, typed or as its wire label.
        curve_id : str
            Curve identifier in ``MarketContext``.
        nodes : list[tuple[str, float]]
            Ordered selector and signed basis-point pairs. Use native
            ``time:0.25``, a literal ISO date, ``YYYY-MM-DD+TENOR`` or a
            positive unadjusted tenor from the selected curve base. Factor
            times use the retained source clock relative to the valuation
            reference. Only discount and forward factors admit negative
            coordinates (such as ``time:-0.25`` for a retained earlier knot).
            CPI times use the original clock. Exact Par CDS nodes must
            identify a contractual maturity by ``quote:<ID>``, zero-based
            ``index:<recipe position>``, literal ISO date or tenor resolved
            under the original quote convention. Numeric credit coordinates
            are eligible for interpolation and direct intensity shocks only.
        match_mode : TenorMatchMode | str
            Tenor alignment strategy (``"exact"`` or ``"interpolate"``).
            With ``"interpolate"`` the nodes form a shock curve,
            linear in time between requested tenors and flat beyond the
            first and last, and every curve pillar moves by its value at
            the pillar's time (one node is a parallel shift). ``"exact"``
            requires a matching pillar and moves only that pillar.
        discount_curve_id : str, optional
            Discount curve used when re-bootstrapping shocked ParCDS quotes;
            required for ``"par_cds"`` and rejected for any other family by
            scenario validation. No discount curve is inferred from the
            market or a currency code.

        Returns
        -------
        OperationSpec
            The ``curve_node_bp`` operation.

        Raises
        ------
        ValueError
            If ``curve_kind`` or ``match_mode`` is not an accepted label.
        TypeError
            If a node label is not a string or a shift is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import CurveKind, OperationSpec
        >>> OperationSpec.curve_node_bp(CurveKind.DISCOUNT, "USD-OIS", [("5Y", 10.0)], "exact").kind
        'curve_node_bp'
        """
        ...

    @classmethod
    def commodity_curve_parallel_pct(cls, curve_id: str, pct: float) -> OperationSpec:
        """
        Shift all commodity forward prices by a relative percentage.

        Parameters
        ----------
        curve_id : str
            Commodity price-curve identifier.
        pct : float
            Relative percentage price change (5.0 is a five percent rise).

        Returns
        -------
        OperationSpec
            The ``commodity_curve_parallel_pct`` operation.

        Raises
        ------
        TypeError
            If ``curve_id`` is not a string or ``pct`` is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.commodity_curve_parallel_pct("WTI", 2.0).kind
        'commodity_curve_parallel_pct'
        """
        ...

    @classmethod
    def commodity_curve_node_pct(
        cls,
        curve_id: str,
        nodes: list[tuple[str, float]],
        match_mode: TenorMatchMode | str,
    ) -> OperationSpec:
        """
        Shift commodity curve prices by relative percentages at selected tenors.

        Parameters
        ----------
        curve_id : str
            Commodity price-curve identifier.
        nodes : list[tuple[str, float]]
            Ordered ``(selector, pct)`` pairs. Select a native coordinate
            (``time:0.25``), an ISO date, an explicit origin plus tenor
            (``YYYY-MM-DD+TENOR``) or a positive unadjusted tenor from the
            curve base. Coordinates must be nonnegative and use the
            original source clock.
        match_mode : TenorMatchMode | str
            Tenor alignment strategy (``"exact"`` or ``"interpolate"``).
            With ``"interpolate"`` the nodes form a shock curve,
            linear in time between requested tenors and flat beyond the
            first and last, and every curve pillar moves by its value at
            the pillar's time (one node is a parallel shift). ``"exact"``
            requires a matching pillar and moves only that pillar.

        Returns
        -------
        OperationSpec
            The ``commodity_curve_node_pct`` operation.

        Raises
        ------
        ValueError
            If ``match_mode`` is not an accepted label.
        TypeError
            If a node label is not a string or a shift is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.commodity_curve_node_pct("WTI", [("1M", 2.0)], "interpolate").kind
        'commodity_curve_node_pct'
        """
        ...

    @classmethod
    def vol_index_parallel_pts(cls, curve_id: str, points: float) -> OperationSpec:
        """
        Parallel shock to a volatility-index curve in absolute index points.

        Parameters
        ----------
        curve_id : str
            Volatility-index curve identifier.
        points : float
            Absolute index-point shift.

        Returns
        -------
        OperationSpec
            The ``vol_index_parallel_pts`` operation.

        Raises
        ------
        TypeError
            If the identifier is not a string or the shift is a boolean or non-real value.

        Notes
        -----
        Call ``validate()`` or construct a ``ScenarioSpec`` to check the identifier
        and numeric bounds.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.vol_index_parallel_pts("VIX", 2.0).kind
        'vol_index_parallel_pts'
        """
        ...

    @classmethod
    def vol_index_node_pts(
        cls,
        curve_id: str,
        nodes: list[tuple[str, float]],
        match_mode: TenorMatchMode | str,
    ) -> OperationSpec:
        """
        Node-level shocks to a volatility-index curve in absolute index points.

        Parameters
        ----------
        curve_id : str
            Volatility-index curve identifier.
        nodes : list[tuple[str, float]]
            Ordered ``(selector, points)`` pairs. Select a native coordinate
            (``time:0.25``), an ISO date, an explicit origin plus tenor
            (``YYYY-MM-DD+TENOR``) or a positive unadjusted tenor from the
            curve base. Coordinates must be nonnegative and use the
            original source clock.
        match_mode : TenorMatchMode | str
            Tenor alignment strategy (``"exact"`` or ``"interpolate"``).
            With ``"interpolate"`` the nodes form a shock curve,
            linear in time between requested tenors and flat beyond the
            first and last, and every curve pillar moves by its value at
            the pillar's time (one node is a parallel shift). ``"exact"``
            requires a matching pillar and moves only that pillar.

        Returns
        -------
        OperationSpec
            The ``vol_index_node_pts`` operation.

        Raises
        ------
        ValueError
            If ``match_mode`` is not an accepted label.
        TypeError
            If a node label is not a string or a shift is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.vol_index_node_pts("VIX", [("1M", 2.0)], "interpolate").kind
        'vol_index_node_pts'
        """
        ...

    @classmethod
    def base_corr_parallel_pts(cls, surface_id: str, points: float) -> OperationSpec:
        """
        Parallel base-correlation shift in decimal correlation.

        Parameters
        ----------
        surface_id : str
            Exact curve ID bound by a credit index to dated contracts and
            their loss models. The binding is required even for a zero shift.
        points : float
            Additive decimal correlation shift. A shift of ``0.02`` adds
            two correlation percentage points.

        Returns
        -------
        OperationSpec
            The ``base_corr_parallel_pts`` operation.

        Raises
        ------
        TypeError
            If the identifier is not a string or the shift is a boolean or non-real value.

        Notes
        -----
        Call ``validate()`` or construct a ``ScenarioSpec`` to check the identifier
        and numeric bounds.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.base_corr_parallel_pts("CDX", 0.01).kind
        'base_corr_parallel_pts'
        """
        ...

    @classmethod
    def base_corr_bucket_pts(
        cls,
        surface_id: str,
        points: float,
        detachment_bp: list[int] | None = None,
    ) -> OperationSpec:
        """
        Bucketed base-correlation shock by detachment.

        Parameters
        ----------
        surface_id : str
            Exact curve ID bound by a credit index to dated contracts and
            their loss models. The binding is required even for a zero shift.
        points : float
            Additive decimal correlation shift (``0.02`` = +0.02).
        detachment_bp : list[int], optional
            Unique whole basis points in [0, 10000]. Each must select an exact
            detachment knot, e.g. 700 targets 7%. ``None`` selects all knots
            and ``[]`` selects none. Boolean values cannot select a knot.

        Returns
        -------
        OperationSpec
            The ``base_corr_bucket_pts`` operation.

        Raises
        ------
        TypeError
            If a selector is a Boolean or another non-integer, the selector
            list is malformed, or ``points`` is Boolean or nonnumeric.
        OverflowError
            If a selector cannot fit in a signed 32-bit integer.

        Notes
        -----
        ``validate()`` and ``ScenarioSpec`` check the range and uniqueness of
        the selectors. Execution checks them against the bound curve.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.base_corr_bucket_pts("CDX", 0.01).kind
        'base_corr_bucket_pts'
        """
        ...

    @classmethod
    def vol_surface_parallel_pct(cls, vol_surface_id: str, pct: float) -> OperationSpec:
        """
        Parallel percent shift to a volatility surface.

        Parameters
        ----------
        vol_surface_id : str
            Volatility-surface identifier.
        pct : float
            Percent shift applied to every vol quote.

        Returns
        -------
        OperationSpec
            The ``vol_surface_parallel_pct`` operation.

        Raises
        ------
        TypeError
            If the identifier is not a string or the shift is a boolean or non-real value.

        Notes
        -----
        Call ``validate()`` or construct a ``ScenarioSpec`` to check the identifier
        and numeric bounds.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.vol_surface_parallel_pct("SPX", 10.0).kind
        'vol_surface_parallel_pct'
        """
        ...

    @classmethod
    def vol_surface_bucket_pct(
        cls,
        vol_surface_id: str,
        pct: float,
        expiries: list[str] | None = None,
        secondary: VolSurfaceFilter | None = None,
    ) -> OperationSpec:
        """
        Scale annual sigma quotes on the Cartesian product of two exact selectors.

        Parameters
        ----------
        vol_surface_id : str
            Exact volatility surface identifier.
        pct : float
            Relative percentage change. The minimum of -100 sets selected quotes to zero.
        expiries : list[str], optional
            Exact source years (``"time:0.25"``), ISO dates, or unadjusted calendar
            tenors from execution (``"3M"``) or a stated origin (``"2025-01-31+3M"``).
            Dates and tenors require an expiry clock. For a bare tenor the clock
            must start at execution. ``None`` selects all rows, ``[]`` selects none.
        secondary : VolSurfaceFilter, optional
            Set ``axis`` to ``"strike"`` or ``"tenor"`` and ``values`` to distinct
            absolute strikes or underlying tenor years. The axis must match the source.
            ``None`` selects all columns, an empty values list selects none.

        Returns
        -------
        OperationSpec
            The ``vol_surface_bucket_pct`` operation. Application checks all
            coordinates for exact grid membership, even for an empty selection.

        Raises
        ------
        ValueError
            If the secondary filter has malformed fields, an unknown axis or nonfinite numbers.
        TypeError
            If ``pct`` is a boolean or non-real value or an argument has an unsupported type.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.vol_surface_bucket_pct("SPX", 10.0).kind
        'vol_surface_bucket_pct'
        >>> OperationSpec.vol_surface_bucket_pct("SWPN", -100.0, ["time:0.25"], {"axis": "tenor", "values": [5.0]}).kind
        'vol_surface_bucket_pct'
        """
        ...

    @classmethod
    def stmt_forecast_percent(cls, node_id: str, pct: float) -> OperationSpec:
        """
        Statement forecast percent change.

        Scale only stored nonactual cells. A missing node raises ``KeyError``
        on application. An empty selection raises ``ValueError``. Actual
        observations, missing inputs and forecast methods are preserved.

        Parameters
        ----------
        node_id : str
            Statement forecast node identifier.
        pct : float
            Percent change applied to the forecast value.

        Returns
        -------
        OperationSpec
            The ``stmt_forecast_percent`` operation.

        Raises
        ------
        TypeError
            If the identifier is not a string or the shift is a boolean or non-real value.

        Notes
        -----
        Call ``validate()`` or construct a ``ScenarioSpec`` to check the identifier
        and numeric bounds.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.stmt_forecast_percent("revenue", 5.0).kind
        'stmt_forecast_percent'
        """
        ...

    @classmethod
    def stmt_forecast_assign(cls, node_id: str, value: float | Money) -> OperationSpec:
        """
        Statement forecast value assignment.

        Update only existing nonactual inputs. A missing node raises
        ``KeyError`` on application. An empty selection or inconsistent units
        raise ``ValueError``.

        Parameters
        ----------
        node_id : str
            Statement forecast node identifier.
        value : float or Money
            Finite scalar or exact monetary amount matching the stored currency.

        Returns
        -------
        OperationSpec
            The ``stmt_forecast_assign`` operation.

        Raises
        ------
        TypeError
            If the input is neither a real number nor Money.
        ValueError
            If scalar conversion fails.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.stmt_forecast_assign("revenue", 100.0).kind
        'stmt_forecast_assign'
        """
        ...

    @classmethod
    def rate_binding(cls, binding: RateBindingSpec) -> OperationSpec:
        """
        Bind a statement rate node to a curve for the lifetime of the scenario.

        Parameters
        ----------
        binding : RateBindingSpec
            Rate binding configuration. Applying a scenario raises
            ``KeyError`` when its node is missing from the model or its curve
            from its elected collection.

        Returns
        -------
        OperationSpec
            The ``rate_binding`` operation.

        Raises
        ------
        TypeError
            If ``binding`` is not a ``RateBindingSpec``.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec, RateBindingSpec
        >>> from finstack_quant.core.dates import DayCount
        >>> source = {"kind": "discount", "curve_id": "USD-OIS"}
        >>> binding = RateBindingSpec("r", source, "2025-01-01", "2030-01-01", "simple", DayCount.ACT_360)
        >>> OperationSpec.rate_binding(binding).kind
        'rate_binding'
        """
        ...

    @classmethod
    def instrument_spread_bp_by_attr(
        cls, attrs: Mapping[str, str] | Sequence[tuple[str, str]], bp: float
    ) -> OperationSpec:
        """
        Instrument spread shock (additive basis points) by exact attribute match.

        Applying this operation requires at least one match. Every match must
        select bond Discounting with an explicit settlement Z-spread and no
        conflicting price driver. An unsupported route raises ``ValueError``
        even when the requested shift is zero.

        Parameters
        ----------
        attrs : Mapping[str, str] | Sequence[tuple[str, str]]
            Nonempty set of case-sensitive metadata predicates. Every key
            must be nonblank and unique. An empty value differs from absence.
        bp : float
            Additive basis-point shift applied to matched instruments.

        Returns
        -------
        OperationSpec
            The ``instrument_spread_bp_by_attr`` operation.

        Raises
        ------
        ValueError
            If predicate keys repeat or the input cannot be read as pairs.
        TypeError
            If mapping keys or values are not strings or the shift is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.instrument_spread_bp_by_attr([("sector", "tech")], 20.0).kind
        'instrument_spread_bp_by_attr'
        """
        ...

    @classmethod
    def instrument_price_pct_by_type(cls, instrument_types: list[str], pct: float) -> OperationSpec:
        """
        Instrument price shock by ``InstrumentType`` (snake_case strings).

        Parameters
        ----------
        instrument_types : list[str]
            Instrument type identifiers in snake_case; at least one.
        pct : float
            Percent shock applied to matched instruments.

        Returns
        -------
        OperationSpec
            The ``instrument_price_pct_by_type`` operation.

        Raises
        ------
        ValueError
            If any entry in ``instrument_types`` is not a recognized instrument type.
        TypeError
            If the instrument types are not strings or the shift is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.instrument_price_pct_by_type(["bond"], -5.0).kind
        'instrument_price_pct_by_type'
        """
        ...

    @classmethod
    def instrument_spread_bp_by_type(cls, instrument_types: list[str], bp: float) -> OperationSpec:
        """
        Instrument spread shock by ``InstrumentType`` (snake_case strings).

        Applying this operation requires at least one match. Every match must
        select bond Discounting with an explicit settlement Z-spread and no
        conflicting price driver. An unsupported route raises ``ValueError``
        even when the requested shift is zero.

        Parameters
        ----------
        instrument_types : list[str]
            Instrument type identifiers in snake_case; at least one.
        bp : float
            Basis-point shift applied to matched instruments.

        Returns
        -------
        OperationSpec
            The ``instrument_spread_bp_by_type`` operation.

        Raises
        ------
        ValueError
            If any entry in ``instrument_types`` is not a recognized instrument type.
        TypeError
            If the instrument types are not strings or the shift is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.instrument_spread_bp_by_type(["bond"], 20.0).kind
        'instrument_spread_bp_by_type'
        """
        ...

    @classmethod
    def asset_correlation_pts(cls, instrument_ids: list[str], delta_pts: float) -> OperationSpec:
        """
        Shift the default copula coefficient on selected stochastic deals.

        Parameters
        ----------
        instrument_ids : list[str]
            Ordered, nonempty list of unique top-level deal IDs. Each deal
            must have an active default copula and explicit pool granularity.
            Discounting-only portfolio revaluation rejects this operation.
        delta_pts : float
            Additive decimal correlation shift (``0.05`` adds 0.05 to the
            correlation). Requires instruments in the execution context.

        Returns
        -------
        OperationSpec
            The ``asset_correlation_pts`` operation.

        Raises
        ------
        TypeError
            If the targets cannot be read as strings or the delta is a boolean or non-real value.

        Notes
        -----
        Scenario validation rejects repeated or blank IDs, an empty selection
        and nonfinite or out-of-range shifts. Each selected deal must consume
        the parameter on its stochastic default route, even for a zero shift.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.asset_correlation_pts(["CLO-EXAMPLE"], 0.05).kind
        'asset_correlation_pts'
        """
        ...

    @classmethod
    def structured_credit_assumptions(
        cls,
        *,
        prepayment_spec: PrepaymentModelSpec | None = None,
        default_spec: DefaultModelSpec | None = None,
        recovery_spec: RecoveryModelSpec | None = None,
    ) -> OperationSpec:
        """
        Replace the collateral prepayment, default and recovery assumptions of
        every structured-credit deal and note in the instrument inventory.

        Each supplied spec replaces the deal's own; an omitted one is left as
        it is. A note is repriced on its deal with the new assumptions and
        keeps its id and tranche. Application requires at least one
        structured-credit deal or note in the execution
        context (``scenario_pnl`` and ``apply_scenario_and_revalue`` supply the
        book's).

        Parameters
        ----------
        prepayment_spec : PrepaymentModelSpec | None, optional
            Replacement prepayment model (annual CPR or PSA curve); ``None``
            keeps each deal's own.
        default_spec : DefaultModelSpec | None, optional
            Replacement default model (annual CDR or SDA curve); ``None`` keeps
            each deal's own.
        recovery_spec : RecoveryModelSpec | None, optional
            Replacement recovery rate and recovery lag in months; ``None``
            keeps each deal's own.

        Returns
        -------
        OperationSpec
            The ``structured_credit_assumptions`` operation.

        Raises
        ------
        ValueError
            If all three models are omitted or a supplied model fails validation.
        TypeError
            If a replacement has the wrong model type.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import DefaultModelSpec, RecoveryModelSpec
        >>> from finstack_quant.scenarios import OperationSpec
        >>> op = OperationSpec.structured_credit_assumptions(
        ...     default_spec=DefaultModelSpec.constant_cdr(0.05), recovery_spec=RecoveryModelSpec.constant(0.25, 6)
        ... )
        >>> (op.kind, op.mutates_instruments())
        ('structured_credit_assumptions', True)
        """
        ...

    @classmethod
    def hierarchy_curve_parallel_bp(
        cls,
        curve_kind: CurveKind | str,
        target: HierarchyTarget,
        bp: float,
        discount_curve_id: str | None = None,
    ) -> OperationSpec:
        """
        Hierarchy-targeted parallel rate shift in basis points.

        Parameters
        ----------
        curve_kind : CurveKind | str
            Curve family, typed or as its wire label.
        target : HierarchyTarget
            Hierarchy subtree to shock. Load JSON text with
            ``HierarchyTarget.from_json``.
        bp : float
            Additive basis-point shift applied to every node of every curve
            in the targeted subtree.
        discount_curve_id : str, optional
            Discount curve used when re-bootstrapping shocked ParCDS quotes;
            required for ``"par_cds"`` and rejected for any other family by
            scenario validation. No discount curve is inferred from the
            market or a currency code.

        Returns
        -------
        OperationSpec
            The ``hierarchy_curve_parallel_bp`` operation.

        Raises
        ------
        ValueError
            If ``curve_kind`` is not an accepted label.
        TypeError
            If ``target`` is not a ``HierarchyTarget`` or the shift is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import CurveKind, HierarchyTarget, OperationSpec
        >>> OperationSpec.hierarchy_curve_parallel_bp(CurveKind.DISCOUNT, HierarchyTarget(["Credit"]), 10.0).kind
        'hierarchy_curve_parallel_bp'
        """
        ...

    @classmethod
    def hierarchy_commodity_curve_parallel_pct(cls, target: HierarchyTarget, pct: float) -> OperationSpec:
        """
        Hierarchy-targeted commodity price-curve percent shift.

        Parameters
        ----------
        target : HierarchyTarget
            Hierarchy subtree to shock. Load JSON text with
            ``HierarchyTarget.from_json``.
        pct : float
            Relative percentage price change for each matched commodity forward curve.

        Returns
        -------
        OperationSpec
            The ``hierarchy_commodity_curve_parallel_pct`` operation.

        Raises
        ------
        TypeError
            If ``target`` is not a ``HierarchyTarget`` or the shift is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import HierarchyTarget, OperationSpec
        >>> OperationSpec.hierarchy_commodity_curve_parallel_pct(HierarchyTarget(["Equity"]), 10.0).kind
        'hierarchy_commodity_curve_parallel_pct'
        """
        ...

    @classmethod
    def hierarchy_vol_surface_parallel_pct(cls, target: HierarchyTarget, pct: float) -> OperationSpec:
        """
        Hierarchy-targeted vol-surface percent shift.

        Parameters
        ----------
        target : HierarchyTarget
            Hierarchy subtree to shock. Load JSON text with
            ``HierarchyTarget.from_json``.
        pct : float
            Percent shift applied to matched vol quotes.

        Returns
        -------
        OperationSpec
            The ``hierarchy_vol_surface_parallel_pct`` operation.

        Raises
        ------
        TypeError
            If ``target`` is not a ``HierarchyTarget`` or the shift is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import HierarchyTarget, OperationSpec
        >>> OperationSpec.hierarchy_vol_surface_parallel_pct(HierarchyTarget(["Equity"]), 10.0).kind
        'hierarchy_vol_surface_parallel_pct'
        """
        ...

    @classmethod
    def hierarchy_equity_price_pct(cls, target: HierarchyTarget, pct: float) -> OperationSpec:
        """
        Hierarchy-targeted equity price percent shift.

        Parameters
        ----------
        target : HierarchyTarget
            Hierarchy subtree to shock. Load JSON text with
            ``HierarchyTarget.from_json``.
        pct : float
            Percent shift applied to matched equity prices.

        Returns
        -------
        OperationSpec
            The ``hierarchy_equity_price_pct`` operation.

        Raises
        ------
        TypeError
            If ``target`` is not a ``HierarchyTarget`` or the shift is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import HierarchyTarget, OperationSpec
        >>> OperationSpec.hierarchy_equity_price_pct(HierarchyTarget(["Equity"]), -5.0).kind
        'hierarchy_equity_price_pct'
        """
        ...

    @classmethod
    def hierarchy_base_corr_parallel_pts(cls, target: HierarchyTarget, points: float) -> OperationSpec:
        """
        Hierarchy-targeted base-correlation parallel shift.

        Parameters
        ----------
        target : HierarchyTarget
            Hierarchy subtree to shock. Load JSON text with
            ``HierarchyTarget.from_json``.
        points : float
            Additive decimal correlation shift (``0.02`` = +0.02).

        Returns
        -------
        OperationSpec
            The ``hierarchy_base_corr_parallel_pts`` operation.

        Raises
        ------
        TypeError
            If ``target`` is not a ``HierarchyTarget`` or the shift is a boolean or non-real value.

        Examples
        --------
        >>> from finstack_quant.scenarios import HierarchyTarget, OperationSpec
        >>> OperationSpec.hierarchy_base_corr_parallel_pts(HierarchyTarget(["Credit"]), 0.01).kind
        'hierarchy_base_corr_parallel_pts'
        """
        ...

    @classmethod
    def time_roll_forward(
        cls,
        period: str,
        apply_shocks: bool,
        roll_mode: TimeRollMode | str,
        policy: TimeRollPolicy,
    ) -> OperationSpec:
        """Roll the valuation horizon with explicit date and information elections.

        Parameters
        ----------
        period : str
            Positive calendar tenor such as ``1M`` or an ISO date for ``exact_date``.
        apply_shocks : bool
            Continue with other shocks after the roll. False requires a sole roll.
        roll_mode : TimeRollMode | str
            Exact date, calendar tenor, weekends-only Modified Following
            or a convention requiring a holiday calendar at application.
        policy : TimeRollPolicy
            Supply ``fixings`` (``preserve`` or ``project``), ``volatility``
            (``preserve`` keeps the original expiry clocks, ``constant_tenor``
            reanchors unchanged quotes at the same remaining tenors), boolean ``carry``
            and ordered ``hazard_rolls``. Each requote requires ``hazard_id``,
            ``discount_curve_id``, ISO ``end_date``, cumulative hazard
            tolerance ``max_abs_error`` and work bound ``max_days``.
            An empty list conditions hazards without a refit.

        Returns
        -------
        OperationSpec
            The ``time_roll_forward`` operation.

        Raises
        ------
        ValueError
            If the roll mode or policy has an invalid wire shape.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> policy = {"fixings": "preserve", "volatility": "preserve", "carry": False, "hazard_rolls": []}
        >>> OperationSpec.time_roll_forward("1M", True, "calendar_days", policy).kind
        'time_roll_forward'
        """
        ...

    def validate(self) -> None:
        """
        Validate this operation with the canonical Rust rules.

        Raises
        ------
        ValueError
            If an identifier is empty, a numeric field is non-finite, a
            variant-specific floor is violated (FX ``pct <= -100``, price
            ``pct < -100``), or a tenor / time-roll period does not parse.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> policy = {"fixings": "preserve", "volatility": "preserve", "carry": False, "hazard_rolls": []}
        >>> OperationSpec.time_roll_forward("3M", True, "calendar_days", policy).validate() is None
        True
        """
        ...

    def requires_instruments(self) -> bool:
        """
        Whether this operation needs instruments in the execution context.

        Returns
        -------
        bool
            ``True`` for instrument-scoped shocks and ``time_roll_forward``.

        Raises
        ------
        None
            This method does not raise.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.market_fx_pct("USD", "EUR", 1.0, "cashflow_date").requires_instruments()
        False
        """
        ...

    def mutates_instruments(self) -> bool:
        """
        Whether this operation can replace or mutate instruments.

        Returns
        -------
        bool
            ``True`` for instrument price, spread, and structured-credit
            correlation shocks; ``False`` otherwise (a time roll only reads).

        Raises
        ------
        None
            This method does not raise.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.asset_correlation_pts(["CLO-EXAMPLE"], 0.05).mutates_instruments()
        True
        """
        ...

    def __eq__(self, other: object) -> bool:
        """
        Structural equality on the variant and every field.

        Parameters
        ----------
        other : object
            Value to compare; non-``OperationSpec`` values compare unequal.

        Returns
        -------
        bool
            ``True`` when both operations serialize identically.

        Raises
        ------
        None
            This method does not raise.
        """
        ...

    def to_json(self) -> str:
        """
        Validate the standalone operation and serialize it to canonical JSON.

        Returns
        -------
        str
            JSON-serialized ``OperationSpec``.

        Raises
        ------
        ValueError
            If the operation fails validation, including nonfinite shock sizes,
            or cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> OperationSpec:
        """
        Load a standalone operation from strict JSON and validate its fields.

        Parameters
        ----------
        json : str
            JSON string produced by ``to_json``.

        Returns
        -------
        OperationSpec
            Parsed operation specification.

        Raises
        ------
        ValueError
            If the JSON is malformed, has duplicate or unknown fields,
            names an unknown operation, or fails operation validation.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec
        >>> OperationSpec.from_json(
        ...     '{"kind":"market_fx_pct","policy":"cashflow_date","base":"USD","quote":"EUR","pct":-5.0}'
        ... ).kind
        'market_fx_pct'
        """
        ...

    @property
    def kind(self) -> str:
        """
        Variant discriminator (the serde ``kind`` tag value).

        Returns
        -------
        str
            Snake-case operation kind string.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.

        Raises
        ------
        ValueError
            If the operation cannot be validated and serialized.
        """
        ...
