"""Canonical factor definitions and declarative market mappings."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.currency import Currency

class MarketMapping(_FactoryOnly):
    """Describe the market data moved by one factor coordinate.

    Examples
    --------
    >>> from finstack_quant.models.factor import MarketMapping
    >>> isinstance(MarketMapping.curve_parallel(["USD-OIS"], "rate_bp"), MarketMapping)
    True
    """

    @staticmethod
    def curve_parallel(curve_ids: Sequence[str], units: str) -> MarketMapping:
        """Move a set of curves by one parallel shift.

        Parameters
        ----------
        curve_ids : Sequence[str]
            Market curve IDs to move in parallel. For a credit factor this
            shifts hazard rates directly. Use :meth:`credit_spread` for CDS quotes.
        units : str
            Use ``"rate_bp"`` for rate or native hazard shifts in basis points and
            ``"percent"`` for commodity price curves. A commodity shock of
            ``5`` moves ``80`` to ``84``.

        Returns
        -------
        MarketMapping
            Factor-to-market binding embedded in a FactorDefinition.

        Raises
        ------
        TypeError
            If any argument has an incompatible Python type.
        ValueError
            If a currency or units label cannot be decoded where required.

        Examples
        --------
        >>> from finstack_quant.models.factor import MarketMapping
        >>> isinstance(MarketMapping.curve_parallel(["USD-OIS"], "rate_bp"), MarketMapping)
        True
        """
        ...

    @staticmethod
    def curve_bucketed(curve_id: str, tenor_weights: Sequence[tuple[float, float]]) -> MarketMapping:
        """Compose key-rate moves along a single curve.

        Parameters
        ----------
        curve_id : str
            Market curve ID targeted by the factor. A credit factor moves native
            hazard rates at the specified vertices.
        tenor_weights : Sequence[tuple[float, float]]
            Year-fraction vertices and their signed bump weights.

        Returns
        -------
        MarketMapping
            Factor-to-market binding embedded in a FactorDefinition.

        Raises
        ------
        TypeError
            If a tenor or weight is Boolean or nonnumeric, or a row is not a pair.

        Examples
        --------
        >>> from finstack_quant.models.factor import MarketMapping
        >>> isinstance(MarketMapping.curve_bucketed("USD-OIS", [(5.0, 1.0)]), MarketMapping)
        True
        """
        ...

    @staticmethod
    def equity_spot(tickers: Sequence[str]) -> MarketMapping:
        """Map a factor to equity spot moves.

        Parameters
        ----------
        tickers : Sequence[str]
            Market spot IDs receiving the same relative move.

        Returns
        -------
        MarketMapping
            Factor-to-market binding embedded in a FactorDefinition.

        Raises
        ------
        TypeError
            If any argument has an incompatible Python type.
        ValueError
            If a currency or units label cannot be decoded where required.

        Examples
        --------
        >>> from finstack_quant.models.factor import MarketMapping
        >>> isinstance(MarketMapping.equity_spot(["SPX"]), MarketMapping)
        True
        """
        ...

    @staticmethod
    def fx_rate(base: Currency | str, quote: Currency | str) -> MarketMapping:
        """Map a factor to one ordered FX pair.

        Parameters
        ----------
        base : Currency | str
            Base currency quoted in units of quote.
        quote : Currency | str
            Currency per one unit of base.

        Returns
        -------
        MarketMapping
            Factor-to-market binding embedded in a FactorDefinition.

        Raises
        ------
        TypeError
            If any argument has an incompatible Python type.
        ValueError
            If a currency or units label cannot be decoded where required.

        Examples
        --------
        >>> from finstack_quant.models.factor import MarketMapping
        >>> isinstance(MarketMapping.fx_rate("EUR", "USD"), MarketMapping)
        True
        """
        ...

    @staticmethod
    def credit_spread(curve_ids: Sequence[str]) -> MarketMapping:
        """Map a credit factor to a parallel shock of CDS par spreads.

        Parameters
        ----------
        curve_ids : Sequence[str]
            Distinct nonblank identifiers of hazard curves with replayable
            CDS quotes. One basis point adds 0.0001 to each decimal spread
            before recalibration. Use ``credit_bp`` on the covariance axis.

        Returns
        -------
        MarketMapping
            CDS quote mapping to pass to a credit factor definition.

        Raises
        ------
        TypeError
            If an identifier is not a string.

        Examples
        --------
        >>> from finstack_quant.models.factor import MarketMapping
        >>> MarketMapping.credit_spread(["ACME-CDS"]).kind
        'credit_spread'
        """
        ...

    @staticmethod
    def assignment_credit() -> MarketMapping:
        """Map issuer spread exposures through calibrated loadings or authorized proxies.

        Returns
        -------
        MarketMapping
            Credit assignment in spread basis points without a direct market target.

        Notes
        -----
        Construction does not raise. The enclosing factor checks compatibility.

        Examples
        --------
        >>> from finstack_quant.models.factor import MarketMapping
        >>> MarketMapping.assignment_credit().kind
        'assignment_credit'
        """
        ...

    @staticmethod
    def vol_shift(vol_surface_ids: Sequence[str]) -> MarketMapping:
        """Map a factor to volatility surface shifts.

        Parameters
        ----------
        vol_surface_ids : Sequence[str]
            Surface identifiers receiving the volatility shock.
            This additive coordinate is in absolute volatility points.
            A shock of ``1`` moves decimal volatility from ``0.20`` to ``0.21``.

        Returns
        -------
        MarketMapping
            Factor-to-market binding embedded in a FactorDefinition.

        Raises
        ------
        TypeError
            If any argument has an incompatible Python type.

        Examples
        --------
        >>> from finstack_quant.models.factor import MarketMapping
        >>> isinstance(MarketMapping.vol_shift(["SPX-VOL"]), MarketMapping)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> MarketMapping:
        """Load a canonical MarketMapping from JSON.

        Parameters
        ----------
        json : str
            Serde JSON matching the Rust MarketMapping shape.

        Returns
        -------
        MarketMapping
            Decoded factor data.

        Raises
        ------
        ValueError
            If JSON cannot be decoded as the corresponding Rust type.

        Examples
        --------
        >>> from finstack_quant.models.factor import MarketMapping
        >>> isinstance(MarketMapping.from_json('{"equity_spot":{"tickers":["SPX"]}}'), MarketMapping)
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize the canonical factor data for wire interchange.

        Returns
        -------
        str
            Compact JSON preserving the native factor shape.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def kind(self) -> str:
        """Return the canonical mapping-variant discriminator.

        Returns
        -------
        str
            One of ``"curve_parallel"``, ``"curve_bucketed"``,
            ``"equity_spot"``, ``"fx_rate"``, ``"vol_shift"``, ``"credit_spread"``, or ``"assignment_credit"``.

        Notes
        -----
        This accessor does not raise; it returns the stored variant label.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Return the native JSON reconstruction tuple for pickle.

        Returns
        -------
        tuple
            Loader and one JSON argument for this immutable factor value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

class FactorDefinition:
    """Named risk factor with its classical mapping to market perturbations.

    Examples
    --------
    >>> from finstack_quant.models.factor import FactorDefinition, MarketMapping
    >>> factor = FactorDefinition("usd", "rates", MarketMapping.curve_parallel(["USD-OIS"], "rate_bp"))
    >>> isinstance(factor, FactorDefinition)
    True
    """

    def __init__(
        self,
        id: str,
        factor_type: str | Mapping[str, Any],
        market_mapping: MarketMapping,
        description: str | None = None,
    ) -> None:
        """Capture a factor identifier and its native market bump convention.

        Parameters
        ----------
        id : str
            Case-sensitive identifier used in sensitivity and covariance axes.
        factor_type : str or Mapping[str, Any]
            Broad class such as rates, credit, equity, fx or volatility, or a
            custom classification with a name and explicit bump units.
        market_mapping : MarketMapping
            Curves, prices, currency pair or volatility surfaces to shock.
        description : str or None
            Optional literal description for presentation.

        Raises
        ------
        TypeError
            If an argument has an incompatible Python type.
        ValueError
            If the ID is blank, the factor type fails decoding, its mapping or
            units are incompatible, its targets are empty or repeated, or its
            bucket tenors and weights are invalid.
        """
        ...

    @staticmethod
    def from_json(json: str) -> FactorDefinition:
        """Load a canonical FactorDefinition from JSON.

        Parameters
        ----------
        json : str
            Serde JSON matching the Rust FactorDefinition shape.

        Returns
        -------
        FactorDefinition
            Decoded factor data.

        Raises
        ------
        ValueError
            If JSON cannot be decoded as the corresponding Rust type.

        Examples
        --------
        >>> from finstack_quant.models.factor import FactorDefinition
        >>> isinstance(
        ...     FactorDefinition.from_json(
        ...         '{"id":"A","factor_type":"equity","market_mapping":{"equity_spot":{"tickers":["SPX"]}}}'
        ...     ),
        ...     FactorDefinition,
        ... )
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize the canonical factor data for wire interchange.

        Returns
        -------
        str
            Compact JSON preserving the native factor shape.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def id(self) -> str:
        """Return the case-sensitive factor identifier.

        Returns
        -------
        str
            Canonical factor identifier used on sensitivity and covariance axes.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def factor_type(self) -> str | dict[str, Any]:
        """Return the canonical factor-type classification.

        Returns
        -------
        str | dict[str, Any]
            Broad class label (such as ``"rates"`` or ``"equity"``) or a tagged
            custom classification dictionary.

        Raises
        ------
        ValueError
            If the stored classification cannot be converted to Python values.
        """
        ...

    @property
    def market_mapping(self) -> MarketMapping:
        """Return the market-data perturbation mapping bound to this factor.

        Returns
        -------
        MarketMapping
            Typed market mapping specifying the curves, spots, FX pair, or
            volatility surfaces bumped by this factor.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def description(self) -> str | None:
        """Return the optional human-readable description.

        Returns
        -------
        str | None
            Presentation description, or ``None`` when omitted.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Return the native JSON reconstruction tuple for pickle.

        Returns
        -------
        tuple
            Loader and one JSON argument for this immutable factor value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
