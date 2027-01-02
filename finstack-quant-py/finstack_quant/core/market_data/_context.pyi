"""Stub declarations mirroring ``finstack-quant-py/src/bindings/core/market_data/context.rs``."""

from __future__ import annotations

from decimal import Decimal
from typing import Any, Optional, SupportsIndex, Union
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.core import MarketDataHierarchy, StochasticVolModel, OvernightProjection
from finstack_quant.core.currency import Currency
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.core.market_data import DateLike
from finstack_quant.core.market_data._curves.credit import BaseCorrelationCurve, CreditIndexData, CreditIndexState
from finstack_quant.core.market_data._curves.discount import DiscountCurve
from finstack_quant.core.market_data._curves.forward import ForwardCurve
from finstack_quant.core.market_data._curves.hazard import HazardCurve
from finstack_quant.core.market_data._curves.inflation import InflationCurve
from finstack_quant.core.market_data._curves.price import PriceCurve
from finstack_quant.core.market_data._curves.fx_vol_surface import FxDeltaVolSurface
from finstack_quant.core.market_data._curves.vol_cube import VolCube
from finstack_quant.core.market_data._curves.vol_surface import VolSurface
from finstack_quant.core.market_data._fx import FxConversionPolicy, FxMatrix, FxRateResult
from finstack_quant.core.market_data._scalars import InflationIndex, ScalarTimeSeries

class Discounting(_FactoryOnly):
    """Read discount factors from the stored curve that owns the discounting role.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.market_data import MarketContext, DiscountCurve
    >>> base = datetime.date(2026, 1, 2)
    >>> source = (
    ...     MarketContext().insert(DiscountCurve.flat("USD-OIS", base, 0.04, "act_365f")).get_discounting("USD-OIS")
    ... )
    >>> source.df_on_date(base)
    1.0
    """

    def df(self, t: float) -> float:
        """Discount one unit of currency from a curve time to the base date.

        Parameters
        ----------
        t : float
            Finite year fraction measured on the curve clock.

        Returns
        -------
        float
            Positive discount factor.

        Raises
        ------
        TypeError
            Boolean values, including NumPy booleans, are invalid for real numeric inputs.
        ValueError
            If the coordinate lies outside the source domain.
        """
        ...

    def df_on_date(self, date: DateLike) -> float:
        """Discount one unit of currency from a dated payment to the base date.

        Parameters
        ----------
        date : DateLike
            Payment date evaluated using the source day count and calendar.

        Returns
        -------
        float
            Positive discount factor.

        Raises
        ------
        ValueError
            If the date is invalid or outside the source domain.
        """
        ...

    def __repr__(self) -> str: ...

class ConvertedMoney(_FactoryOnly):
    """
    Result of :meth:`MarketContext.convert_money`.

    Immutable value type holding the converted amount and the FX rate lookup
    it used. ``rate`` is ``None`` when the input was already in the target
    currency; otherwise its ``triangulated`` flag records whether the rate was
    derived through a pivot currency, so the applied FX policy can be stamped
    on downstream results.

    Examples
    --------
    >>> from finstack_quant.core.market_data import FxMatrix, MarketContext
    >>> from finstack_quant.core.money import Money
    >>> fx = FxMatrix(None)
    >>> fx.set_quotes([("EUR", "USD", 1.1)])
    >>> converted = (
    ...     MarketContext().insert_fx(fx).convert_money(Money(10.0, "EUR"), "USD", "2025-01-02", "cashflow_date")
    ... )
    >>> (str(converted.amount.currency), converted.rate.rate)
    ('USD', 1.1)

    """

    @staticmethod
    def from_json(json: str) -> ConvertedMoney:
        """
        Deserialize a conversion result from canonical JSON.

        Parameters
        ----------
        json : str
            JSON produced by :meth:`to_json` (strict field names ``amount`` and
            ``rate``).

        Returns
        -------
        ConvertedMoney
            The reconstructed amount and rate lookup.

        Raises
        ------
        ValueError
            If the JSON is malformed or has unknown or missing fields.

        Examples
        --------
        >>> from finstack_quant.core.market_data import ConvertedMoney
        >>> payload = '{"amount": {"amount": "5", "currency": "USD"}, "rate": null}'
        >>> ConvertedMoney.from_json(payload).rate is None
        True

        """
        ...

    def to_json(self) -> str:
        """
        Serialize this result to compact canonical JSON.

        Returns
        -------
        str
            ``{"amount": {...}, "rate": {...} | null}``.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def amount(self) -> Money:
        """
        Amount in the target currency.

        Returns
        -------
        Money
            The converted amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def rate(self) -> Optional[FxRateResult]:
        """
        FX rate lookup behind the conversion.

        Returns
        -------
        Optional[FxRateResult]
            The applied rate and its ``triangulated`` flag, or ``None`` for a
            same-currency input.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``amount`` (float), ``currency`` (ISO code), nullable
            ``rate`` and nullable ``triangulated``.

        Raises
        ------
        ValueError
            If the underlying Arrow record batch cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export as a single-row pandas DataFrame.

        Returns
        -------
        pd.DataFrame
            Columns ``amount`` (float), ``currency`` (ISO code), ``rate`` and
            ``triangulated`` (``None`` for a same-currency input).

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export as a single-row ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            Single-row Polars DataFrame constructed via the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Zero-copy table built through the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
    def __repr__(self) -> str: ...
    def _repr_html_(self) -> Optional[str]: ...

# Context

class MarketContext:
    """
    Unified market data container for curves, surfaces, scalars and FX.

    Curves are stored behind shared handles, so getters are cheap. Every
    ``insert_*`` method returns ``self`` for fluent chaining; ``id in ctx``
    and ``len(ctx)`` are supported; ``pickle`` and ``to_json`` round-trip the
    full state.

    Examples
    --------
    >>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
    >>> ctx = (
    ...     MarketContext()
    ...     .insert(DiscountCurve.flat("USD-OIS", "2025-01-01", 0.05, "act_365f"))
    ...     .insert(HazardCurve.flat("ACME", "2025-01-01", 0.02, 0.4, "act_365f"))
    ... )
    >>> ("USD-OIS" in ctx, len(ctx), ctx.curve_ids())
    (True, 2, ['ACME', 'USD-OIS'])
    >>> ctx.stats()["curve_counts"]
    {'Discount': 1, 'Hazard': 1}

    """

    def __init__(self) -> None:
        """
        Create an empty market context.

        Notes
        -----
        This constructor does not raise; populate the context with the fluent
        ``insert_*`` methods after construction.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> bool(MarketContext())
        False

        """
        ...

    @staticmethod
    def from_json(json: str) -> MarketContext:
        """
        Strictly load a persisted market context from its canonical state JSON.

        Uses the Rust ``MarketContext::from_state_slice`` contract loader with
        the default load limits (64 MiB of input, 96 nested JSON containers),
        exactly as WASM ``core.MarketContext.fromJson`` does.

        Parameters
        ----------
        json : str
            Canonical JSON produced by :meth:`to_json` or by the calibration
            pipeline. It must carry ``schema_version: 1``; unknown fields are
            rejected.

        Returns
        -------
        MarketContext
            The reconstructed context, holding every curve, surface, scalar and
            mapping present in the payload.

        Raises
        ------
        finstack_quant.portfolio.ContractValidationError
            If the JSON is malformed, ``schema_version`` is missing or
            unsupported, or the state has unknown fields, invalid market
            objects, duplicate ids or unresolved curve references; its
            ``report`` dictionary includes ``diagnostics`` and ``has_errors``. A subclass of
            ``ValueError``.
        finstack_quant.portfolio.ContractLimitExceededError
            If the JSON exceeds the input-size or nesting-depth limit.

        Examples
        --------
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> ctx = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2025-01-01", 0.05, "act_365f"))
        >>> MarketContext.from_json(ctx.to_json()).get_discount("USD-OIS").id
        'USD-OIS'

        """
        ...

    def to_json(self) -> str:
        """
        Serialize this market context to compact JSON (round-trips with pricers).

        Returns
        -------
        str
            Canonical ``MarketContextState`` JSON.

        Raises
        ------
        ValueError
            If the FX provider cannot supply a coherent snapshot or serialization fails.
        """
        ...

    def insert(
        self,
        curve: Union[
            DiscountCurve,
            ForwardCurve,
            HazardCurve,
            InflationCurve,
            PriceCurve,
            BaseCorrelationCurve,
            VolSurface,
            FxDeltaVolSurface,
            VolCube,
        ],
    ) -> MarketContext:
        """
        Insert a curve or surface under its own id (fluent).

        Parameters
        ----------
        curve : DiscountCurve, ForwardCurve, HazardCurve, InflationCurve, PriceCurve, BaseCorrelationCurve, VolSurface, FxDeltaVolSurface or VolCube
            Object to store. A ``PriceCurve`` with ``kind="vol_index"`` is
            stored as a vol-index curve. A ``DiscountCurve`` without a
            calibration recipe keeps the overnight projection already
            registered for its id; use ``insert_discount_with_projection`` to
            set or clear it.

        Returns
        -------
        MarketContext
            ``self``.

        Raises
        ------
        TypeError
            If ``curve`` is not one of the supported types.
        ValueError
            If a curve or surface ``id`` is empty or blank, replacing a curve
            changes its curve family, or replacing a curve invalidates a bound
            credit index.
        """
        ...

    def insert_discount_with_projection(
        self,
        curve: DiscountCurve,
        projection: Optional[OvernightProjection],
    ) -> MarketContext:
        """
        Insert a discount curve and set or clear its overnight projection (fluent).

        ``insert`` keeps a discount curve's existing overnight projection when
        the new curve carries no calibration recipe. Use this method to choose
        the projection explicitly, including to remove it.

        Parameters
        ----------
        curve : DiscountCurve
            Discount curve stored under its own id, replacing any discount
            curve with that id.
        projection : OvernightProjection or None
            ``{"index_id": ..., "projection_curve_id": ...}``: the exact
            overnight fixing benchmark (for example ``"USD-SOFR-OIS"``, without
            the ``FIXING:`` prefix) and the forward-curve id under which the
            projection derived from ``curve`` is published. ``None`` removes
            the curve's projection and its derived forward curve. Unknown keys
            are rejected.

        Returns
        -------
        MarketContext
            ``self``.

        Raises
        ------
        ValueError
            If ``projection`` is malformed, its ``index_id`` is empty or
            carries the ``FIXING:`` prefix, its ``projection_curve_id`` names
            another existing curve, it disagrees with the overnight role in
            ``curve``'s calibration recipe, or inserting the curve invalidates
            a bound credit index. The context is unchanged on error.

        Examples
        --------
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> curve = DiscountCurve.flat("OIS", "2025-01-01", 0.04, "act_365f")
        >>> market = MarketContext().insert_discount_with_projection(
        ...     curve, {"index_id": "USD-SOFR-OIS", "projection_curve_id": "SOFR"}
        ... )
        >>> sorted(market.curve_ids())
        ['OIS', 'SOFR']
        >>> sorted(market.insert_discount_with_projection(curve, None).curve_ids())
        ['OIS']
        """
        ...

    def insert_fx(self, fx: FxMatrix) -> MarketContext:
        """
        Attach an FX matrix (fluent).

        Parameters
        ----------
        fx : FxMatrix
            Matrix shared by reference; later quote updates are visible here.

        Returns
        -------
        MarketContext
            ``self``, so inserts can be chained fluently.

        Notes
        -----
        This method does not raise; any previously attached matrix is replaced.
        """
        ...

    def insert_equity_quote(self, id: str, value: float, currency: Currency | str) -> MarketContext:
        """
        Store a numeric equity spot with its per-share currency basis.

        Parameters
        ----------
        id : str
            Exact security, listing and share-class key. Replaces the prior scalar at this key.
        value : float
            Finite nonnegative spot per share, retained as a binary64 number.
        currency : Currency or str
            ISO 4217 quotation currency for one share.

        Returns
        -------
        MarketContext
            This updated context for chaining.

        Raises
        ------
        ValueError
            If the key is blank, padded or a fixing, the currency code is invalid or the spot is negative or nonfinite.
        TypeError
            If the value is boolean or non-real or the key or currency has an unsupported type.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> market = MarketContext().insert_equity_quote(id="AAPL-SPOT", value=100.0, currency="USD")
        >>> market.get_price("AAPL-SPOT")
        100.0
        """
        ...

    def insert_price(
        self,
        id: str,
        value: Union[float, SupportsIndex, str, Decimal, Money],
        currency: Optional[Union[Currency, str]] = None,
    ) -> MarketContext:
        """
        Insert a scalar market price (fluent).

        Parameters
        ----------
        id : str
            Identifier for the scalar.
        value : float, int, str, Decimal or Money
            Price or unitless value. A ``Money`` value carries its own currency
            and exact ``Decimal`` amount; monetary ``int``, ``str`` and
            ``Decimal`` values keep full precision. Integer-like monetary inputs
            implementing ``__index__`` (including NumPy signed and unsigned
            integers) are also converted exactly, without a float round-trip.
            Unitless scalars convert to ``float``. Both forms reject boolean
            and complex inputs, including NumPy scalars.
        currency : Currency or str, optional
            When given, the scalar is a monetary price in this currency (if
            ``value`` is ``Money``, ``currency`` must match its currency);
            otherwise a numeric ``value`` is stored as unitless.

        Returns
        -------
        MarketContext
            ``self``.

        Raises
        ------
        ValueError
            If ``value`` is non-finite, cannot be parsed as a decimal price, or
            ``currency`` conflicts with a ``Money`` ``value``.
        TypeError
            If ``value`` is boolean, complex or an unsupported type.
        """
        ...

    def insert_credit_index_state(self, state: CreditIndexState) -> MarketContext:
        """
        Resolve and validate the entire credit pool before replacing the stored index.

        Parameters
        ----------
        state : CreditIndexState
            Index ID, registered curve IDs and explicit anonymous or named composition.

        Returns
        -------
        MarketContext
            This market updated in place under the specified index ID.

        Raises
        ------
        KeyError
            If a referenced curve is missing.
        ValueError
            If the composition, curve types or correlation bindings are inconsistent.
        """
        ...

    def insert_credit_index(self, id: str, data: CreditIndexData) -> MarketContext:
        """
        Insert credit index data under ``id`` (fluent).

        Parameters
        ----------
        id : str
            Identifier for the bundle (e.g. ``"CDX-IG"``); the bundle carries
            no id of its own.
        data : CreditIndexData
            Bundle whose hazard, base-correlation, and issuer curve IDs must
            already resolve in this context. Canonical context curves replace
            the bundle's embedded curve references; insert replacement curves
            first when changing their values.

        Returns
        -------
        MarketContext
            ``self``, so inserts can be chained fluently.

        Raises
        ------
        KeyError
            If a referenced curve is absent. The context remains unchanged.
        ValueError
            If constituent count, recovery, or issuer data is invalid, or a
            referenced ID resolves to the wrong curve type.
        """
        ...

    def insert_series(self, series: ScalarTimeSeries) -> MarketContext:
        """
        Insert a scalar time series under its own id (fluent).

        Parameters
        ----------
        series : ScalarTimeSeries
            Series to store.

        Returns
        -------
        MarketContext
            ``self``, so inserts can be chained fluently.

        Notes
        -----
        This method does not raise; an existing series with the same id is
        replaced.
        """
        ...

    def insert_stochastic_vol_model(self, model: StochasticVolModel) -> MarketContext:
        """
        Install a complete stochastic-volatility parameter block atomically (fluent).

        Parameters
        ----------
        model : dict[str, Any]
            Serialized ``StochasticVolModel`` dictionary with ``underlying``,
            ``base_date``, ``day_count``, and tagged ``parameters``
            (``"heston"``, ``"rough_heston"``, or ``"rough_bergomi"``).

        Returns
        -------
        MarketContext
            ``self``, so inserts can be chained fluently.

        Raises
        ------
        ValueError
            If ``model`` is malformed, ``underlying`` is blank, or model
            parameters lie outside their admissible domain.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> block = {
        ...     "underlying": "SPX",
        ...     "base_date": "2025-01-15",
        ...     "day_count": "act_365f",
        ...     "parameters": {
        ...         "type": "heston",
        ...         "v0": 0.04,
        ...         "kappa": 2.0,
        ...         "theta": 0.04,
        ...         "vol_of_vol": 0.3,
        ...         "rho": -0.7,
        ...     },
        ... }
        >>> ctx = MarketContext().insert_stochastic_vol_model(block)
        >>> ctx.get_stochastic_vol_model("heston", "SPX")["underlying"]
        'SPX'
        """
        ...

    def get_stochastic_vol_model(self, model: str, underlying: str) -> dict[str, Any]:
        """
        Read a stored stochastic-volatility parameter block for ``(model, underlying)``.

        Parameters
        ----------
        model : str
            Stochastic-volatility model family: ``"heston"``, ``"rough_heston"``,
            or ``"rough_bergomi"``.
        underlying : str
            Underlying identifier scoping the parameter block (for example ``"SPX"``).

        Returns
        -------
        dict[str, Any]
            Serialized ``StochasticVolModel`` dictionary.

        Raises
        ------
        ValueError
            If ``model`` is not a recognized model family.
        KeyError
            If no block is installed for ``(model, underlying)``.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> try:
        ...     MarketContext().get_stochastic_vol_model("heston", "SPX")
        ... except KeyError:
        ...     print("missing")
        missing
        """
        ...

    def insert_fixing(self, index_id: str, series: ScalarTimeSeries) -> MarketContext:
        """Store historical observations under the contractual benchmark key.

        Parameters
        ----------
        index_id : str
            Trimmed index identifier such as ``"USD-SOFR"`` without the
            ``FIXING:`` prefix.
        series : ScalarTimeSeries
            Dated fixing observations. Values for rate indices use decimal
            rates. The stored copy takes the canonical ``FIXING:{index_id}`` key.

        Returns
        -------
        MarketContext
            This market context, for fluent construction.

        Raises
        ------
        ValueError
            If the index identifier is empty, untrimmed, or prefixed.
        """
        ...

    def with_published_fixings(self, as_of: DateLike, index_ids: list[str]) -> MarketContext:
        """
        Create a market snapshot with a same-day fixing publication cutoff.

        Parameters
        ----------
        as_of : DateLike
            Calendar release date as a date or ISO YYYY-MM-DD string.
        index_ids : list[str]
            Exact contractual benchmark IDs whose scheduled releases have
            occurred. These replace the snapshot's publication markers. An
            empty list selects the pre-release cutoff.

        Returns
        -------
        MarketContext
            A new context with the listed same-day releases marked. Supply
            the published observations separately with ``insert_fixing``.

        Raises
        ------
        ValueError
            If the date is invalid or an ID is empty, untrimmed or prefixed
            with ``FIXING:``.
        TypeError
            If the date is not date-like or the IDs are not strings.
        """
        ...

    def get_fixing_published(self, index_id: str, as_of: DateLike) -> bool:
        """
        Check the snapshot's publication marker for a benchmark and release date.

        Parameters
        ----------
        index_id : str
            Exact contractual benchmark identifier, such as ``USD-SOFR``.
        as_of : DateLike
            Calendar release date as a date or ISO YYYY-MM-DD string.

        Returns
        -------
        bool
            True if the release was marked as published on this date,
            independently of whether the observation is present.

        Raises
        ------
        ValueError
            If the date is invalid.
        TypeError
            If the date is not date-like or the ID is not a string.
        """
        ...

    def insert_inflation_index(self, index: InflationIndex) -> MarketContext:
        """
        Insert an inflation index under its own id (fluent).

        Parameters
        ----------
        index : InflationIndex
            Index to store.

        Returns
        -------
        MarketContext
            ``self``, so inserts can be chained fluently.

        Notes
        -----
        This method does not raise; an existing index with the same id is
        replaced.
        """
        ...

    @property
    def hierarchy(self) -> Optional[MarketDataHierarchy]:
        """
        Tags attached to this market's curves, surfaces and prices.

        Returns
        -------
        Optional[MarketDataHierarchy]
            A new ``{"roots": [...]}`` dict in the form :meth:`set_hierarchy`
            accepts, or ``None`` when no hierarchy is attached. Changing the
            dict does not change the market; pass it back to
            :meth:`set_hierarchy`.

        Notes
        -----
        This accessor does not raise; it returns a copy of the stored value.
        """
        ...

    def set_hierarchy(self, hierarchy: MarketDataHierarchy) -> MarketContext:
        """
        Attach a tagged tree of market data, so scenarios can select by tag (fluent).

        A scenario operation with a ``HierarchyTarget`` finds its curves,
        surfaces or prices in this tree instead of naming them, for example
        every curve tagged ``currency = "USD"``. The market data itself does
        not change, and inserting or replacing a curve later keeps the tags.

        Parameters
        ----------
        hierarchy : MarketDataHierarchy
            ``{"roots": [{"name": ..., "node": {...}}]}``, replacing any
            hierarchy already attached. Each node may hold ``tags`` (names and
            text values, matched exactly), ``children`` (a list of further
            ``{"name", "node"}`` entries) and ``targets`` (a list of
            ``{"kind": ..., "id": ...}``, with a ``kind`` such as
            ``"discount_curve"``, ``"forward_curve"``, ``"hazard_curve"`` or
            ``"vol_surface"``). Target ids are not checked against this market
            here; a scenario that selects an absent id fails when applied.

        Returns
        -------
        MarketContext
            ``self``.

        Raises
        ------
        ValueError
            If the tree is malformed: an unknown key or target ``kind``, a
            blank node name or one containing ``/``, a repeated sibling name, a
            blank tag name, or a target listed more than once. The context is
            unchanged on error.
        TypeError
            If ``hierarchy`` holds an object with no JSON form.

        Examples
        --------
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> curve = DiscountCurve.flat("USD-OIS", "2025-01-02", 0.04, "act_365f")
        >>> node = {
        ...     "tags": {"currency": "USD"},
        ...     "targets": [{"kind": "discount_curve", "id": "USD-OIS"}],
        ... }
        >>> market = MarketContext().insert(curve)
        >>> market = market.set_hierarchy({"roots": [{"name": "Rates", "node": node}]})
        >>> market.hierarchy["roots"][0]["node"]["tags"]
        {'currency': 'USD'}
        """
        ...

    def get_discounting(self, id: str) -> Discounting:
        """Resolve the stored source used to discount cash flows.

        Parameters
        ----------
        id : str
            Identifier of the discount curve or parametric yield curve in this market.

        Returns
        -------
        Discounting
            Shared, read-only view of the calibrated source.

        Raises
        ------
        KeyError
            If the identifier does not resolve to a curve.
        ValueError
            If the stored curve cannot supply discount factors.
        """
        ...

    def get_discount(self, id: str) -> DiscountCurve:
        """
        Retrieve a discount curve by identifier.

        Parameters
        ----------
        id : str
            Curve identifier.

        Returns
        -------
        DiscountCurve
            The constructed discount curve, ready for ``df`` and zero-rate queries.

        Raises
        ------
        KeyError
            If no curve is stored under ``id``.
        ValueError
            If the stored curve is not a discount curve.
        """
        ...

    def get_forward(self, id: str) -> ForwardCurve:
        """
        Retrieve a forward curve by identifier.

        Parameters
        ----------
        id : str
            Curve identifier.

        Returns
        -------
        ForwardCurve
            The constructed forward curve, ready for index projection.

        Raises
        ------
        KeyError
            If no curve is stored under ``id``.
        ValueError
            If the stored curve is not a forward curve.
        """
        ...

    def get_hazard(self, id: str) -> HazardCurve:
        """
        Retrieve a hazard curve by identifier.

        Parameters
        ----------
        id : str
            Curve identifier.

        Returns
        -------
        HazardCurve
            The constructed hazard curve, ready for survival-probability queries.

        Raises
        ------
        KeyError
            If no curve is stored under ``id``.
        ValueError
            If the stored curve is not a hazard curve.
        """
        ...

    def get_base_correlation(self, id: str) -> BaseCorrelationCurve:
        """
        Retrieve a base-correlation curve by identifier.

        Parameters
        ----------
        id : str
            Curve identifier.

        Returns
        -------
        BaseCorrelationCurve

        Raises
        ------
        KeyError
            If no curve is stored under ``id``.
        ValueError
            If the stored curve is not a base-correlation curve.
        """
        ...

    def get_inflation_curve(self, id: str) -> InflationCurve:
        """
        Retrieve an inflation curve by identifier.

        Parameters
        ----------
        id : str
            Curve identifier.

        Returns
        -------
        InflationCurve
            The constructed inflation curve, ready for CPI and uplift queries.

        Raises
        ------
        KeyError
            If no curve is stored under ``id``.
        ValueError
            If the stored curve is not an inflation curve.
        """
        ...

    def get_price_curve(self, id: str) -> PriceCurve:
        """
        Retrieve a price curve (``kind="price"``) by identifier.

        Parameters
        ----------
        id : str
            Curve identifier.

        Returns
        -------
        PriceCurve
            The constructed price curve, ready for forward-price queries.

        Raises
        ------
        KeyError
            If no curve is stored under ``id``.
        ValueError
            If the stored curve is not a price curve.
        """
        ...

    def get_vol_index_curve(self, id: str) -> PriceCurve:
        """
        Retrieve a volatility-index curve (``PriceCurve`` with ``kind="vol_index"``).

        Parameters
        ----------
        id : str
            Curve identifier.

        Returns
        -------
        PriceCurve
            Curve whose ``kind`` is ``"vol_index"``.

        Raises
        ------
        KeyError
            If no curve is stored under ``id``.
        ValueError
            If the stored curve is not a vol-index curve.
        """
        ...

    def copy(self) -> MarketContext:
        """Copy this market context for independent mutation.

        Returns
        -------
        MarketContext
            Context with the same market state and an independent snapshot of any
            attached FX matrix. Quote updates in either context affect only that context.

        Raises
        ------
        ValueError
            If the FX provider cannot supply a coherent quote snapshot.
        """
        ...

    def prices(self) -> dict[str, Money | float]:
        """Return stored scalar inputs keyed by lookup identifier.

        Returns
        -------
        dict[str, Money | float]
            Exact Money values for monetary prices and floats for numeric
            equity quotes and unitless observations. Use the market JSON
            for the per-share currency of a numeric equity quote.

        Notes
        -----
        This method does not raise for a valid context.
        """
        ...

    def get_price(self, id: str) -> Money | float:
        """
        Retrieve a stored monetary price or numeric market scalar.

        Parameters
        ----------
        id : str
            Scalar identifier.

        Returns
        -------
        Money | float
            Monetary prices return exact ``Money`` values. Unitless scalars
            and numeric equity quotes return floats. The latter retain their
            per-share currency in the market and its JSON representation.

        Raises
        ------
        KeyError
            If no scalar is stored under ``id``.
        """
        ...

    def get_series(self, id: str) -> ScalarTimeSeries:
        """
        Retrieve a scalar time series by identifier.

        Parameters
        ----------
        id : str
            Series identifier.

        Returns
        -------
        ScalarTimeSeries

        Raises
        ------
        KeyError
            If no series is stored under ``id``.
        """
        ...

    def get_inflation_index(self, id: str) -> InflationIndex:
        """
        Retrieve an inflation index by identifier.

        Parameters
        ----------
        id : str
            Index identifier.

        Returns
        -------
        InflationIndex
            The stored inflation index registered under that identifier.

        Raises
        ------
        KeyError
            If no index is stored under ``id``.
        """
        ...

    def get_surface(self, id: str) -> VolSurface:
        """
        Retrieve a vol surface by identifier.

        Parameters
        ----------
        id : str
            Surface identifier.

        Returns
        -------
        VolSurface
            The constructed volatility surface, ready for interpolated vol queries.

        Raises
        ------
        KeyError
            If no surface is stored under ``id``.
        """
        ...

    def get_fx_delta_vol_surface(self, id: str) -> FxDeltaVolSurface:
        """
        Retrieve a delta-quoted FX vol surface by identifier.

        Parameters
        ----------
        id : str
            Surface identifier.

        Returns
        -------
        FxDeltaVolSurface

        Raises
        ------
        KeyError
            If no surface is stored under ``id``.
        """
        ...

    def get_vol_cube(self, id: str) -> VolCube:
        """
        Retrieve a vol cube by identifier.

        Parameters
        ----------
        id : str
            Cube identifier.

        Returns
        -------
        VolCube
            The constructed volatility cube, ready for node and SABR queries.

        Raises
        ------
        KeyError
            If no cube is stored under ``id``.
        """
        ...

    def get_credit_index(self, id: str) -> CreditIndexData:
        """
        Retrieve credit-index data by identifier.

        Parameters
        ----------
        id : str
            Bundle identifier.

        Returns
        -------
        CreditIndexData
            The stored credit-index bundle for that identifier.

        Raises
        ------
        KeyError
            If no bundle is stored under ``id``.
        """
        ...

    @property
    def fx(self) -> Optional[FxMatrix]:
        """
        FX quotes available for currency conversion.

        Returns
        -------
        Optional[FxMatrix]
            The attached :class:`FxMatrix`, or ``None`` when the container holds no FX data and cross-currency conversion is unavailable.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def fx_required(self) -> FxMatrix:
        """
        Attached FX matrix, raising if none is present.

        Returns
        -------
        FxMatrix
            The constructed FX matrix holding the supplied quotes.

        Raises
        ------
        KeyError
            If no FX matrix has been inserted.
        """
        ...

    def convert_money(
        self,
        amount: Money,
        target_currency: Union[Currency, str],
        as_of: DateLike,
        policy: Union[FxConversionPolicy, str],
    ) -> ConvertedMoney:
        """
        Convert a monetary amount into another currency with the attached FX matrix.

        Same-currency amounts are returned unchanged without consulting FX.

        Parameters
        ----------
        amount : Money
            Amount to convert.
        target_currency : Currency or str
            Destination currency.
        as_of : datetime.date or str
            Date used for the FX rate lookup.
        policy : FxConversionPolicy or str
            Required FX conversion policy (e.g. ``"cashflow_date"`` or
            ``FxConversionPolicy.CASHFLOW_DATE``; no default).

        Returns
        -------
        ConvertedMoney
            The converted ``amount`` in ``target_currency`` and the applied FX
            ``rate`` lookup (``None`` for a same-currency input), so the caller
            can record whether the rate was triangulated.

        Raises
        ------
        KeyError
            If no FX matrix is attached or the pair cannot be resolved.

        Examples
        --------
        >>> from finstack_quant.core.market_data import FxMatrix, MarketContext
        >>> from finstack_quant.core.money import Money
        >>> fx = FxMatrix(None)
        >>> fx.set_quotes([("EUR", "USD", 1.1)])
        >>> ctx = MarketContext().insert_fx(fx)
        >>> converted = ctx.convert_money(Money(100.0, "EUR"), "USD", "2025-01-02", "cashflow_date")
        >>> assert abs(converted.amount.amount - 110.0) < 1e-12
        >>> assert converted.rate.triangulated == False
        >>> ctx.convert_money(Money(5.0, "USD"), "USD", "2025-01-02", "cashflow_date").rate is None
        True
        """
        ...

    def curve_ids(self) -> list[str]:
        """
        Identifiers of all stored term-structure curves.

        Returns
        -------
        list[str]
            Sorted identifiers (surfaces, scalars and series are excluded).

        Notes
        -----
        This method does not raise; an empty context returns an empty list.
        """
        ...

    def stats(self) -> dict[str, Any]:
        """
        Counts of stored objects by category.

        Returns
        -------
        dict[str, Any]
            Keys ``curve_counts`` (dict of curve type to count),
            ``total_curves``, ``has_fx``, ``surface_count``,
            ``vol_cube_count``, ``cap_floor_hw1f_model_count``, ``swaption_hw1f_model_count``, ``stochastic_vol_model_count``, ``student_t_fit_count``, ``price_count``, ``series_count``,
            ``inflation_index_count``, ``credit_index_count``,
            ``dividend_schedule_count`` and ``fx_delta_vol_surface_count``.

        Raises
        ------
        RuntimeError
            If the statistics dictionary cannot be constructed.
        """
        ...

    def condition(self, reference_date: DateLike) -> MarketContext:
        """
        Condition dated term structures in this context to ``reference_date``.

        Parameters
        ----------
        reference_date : datetime.date or str
            Target valuation anchor date for conditioned curves.

        Returns
        -------
        MarketContext
            New context; ``self`` is unchanged.

        Raises
        ------
        ValueError
            If ``reference_date`` cannot be parsed, a curve rejects the anchor
            or cannot normalize under its extrapolation policy, or a bound
            credit index fails to rebind.
        """
        ...

    def __contains__(self, id: str) -> bool: ...
    def __len__(self) -> int:
        """
        Number of stored market-data objects (Rust ``MarketContext::len``).

        Counts curves, surfaces, cubes, scalars, series, inflation and credit
        indices, dividend schedules, FX delta-vol surfaces, plus one for an attached FX matrix.

        Returns
        -------
        int
            Stored object count; ``0`` when the context is empty.
        """
        ...

    def __bool__(self) -> bool:
        """
        ``True`` when anything has been inserted (``len(self) > 0``).

        An FX-only context is truthy.

        Returns
        -------
        bool
            ``True`` when the context contains at least one object.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
    def __repr__(self) -> str: ...
