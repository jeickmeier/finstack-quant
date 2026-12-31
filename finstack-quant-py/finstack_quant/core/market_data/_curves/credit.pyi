"""Stub declarations mirroring ``finstack-quant-py/src/bindings/core/market_data/curves/credit.rs``."""

from __future__ import annotations

from finstack_quant._wire.core import CreditCompositionState, TrancheCorrelationBinding

from typing import Any, Optional, Sequence
import pandas as pd
import polars as pl
from finstack_quant.core.market_data._curves.hazard import HazardCurve
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import BaseCorrelationCurvePlots

class BaseCorrelationCurve:
    """
    Base-correlation curve for synthetic credit index tranche pricing.

    Stores ``(detachment_pct, correlation)`` knots where detachment points are
    in **percent** of index notional (``3.0`` for a 0-3% tranche) and
    correlations are decimals in ``[0, 1]``.

    Examples
    --------
    >>> from finstack_quant.core.market_data import BaseCorrelationCurve
    >>> curve = BaseCorrelationCurve("CDX-IG", [(3.0, 0.25), (7.0, 0.40), (10.0, 0.55)])
    >>> curve.get_correlation(3.0)
    0.25
    >>> curve.detachment_points
    [3.0, 7.0, 10.0]

    """

    def __init__(self, id: str, knots: Sequence[tuple[float, float]]) -> None:
        """
        Construct a base-correlation curve from ``(detachment_pct, correlation)`` knots.

        Parameters
        ----------
        id : str
            Unique curve identifier (typically index name plus maturity).
        knots : Sequence[tuple[float, float]]
            ``(detachment_pct, correlation)`` pairs; detachment in percent of
            notional within ``[0, 100]``, correlation as a decimal in ``[0, 1]``.
            Decreasing correlation shapes are accepted and do not certify arbitrage-free pricing.

        Raises
        ------
        ValueError
            If fewer than two knots are supplied, values are non-finite, correlations
            are outside ``[0, 1]``, or detachments are duplicated or outside ``[0, 100]``.

        Examples
        --------
        >>> from finstack_quant.core.market_data import BaseCorrelationCurve
        >>> BaseCorrelationCurve("CDX-IG", [(3.0, 0.25), (10.0, 0.55)]).correlations
        [0.25, 0.55]

        """
        ...

    @staticmethod
    def from_json(json: str) -> BaseCorrelationCurve:
        """
        Deserialize a curve from its canonical JSON wire form.

        Parameters
        ----------
        json : str
            JSON produced by :meth:`to_json`.

        Returns
        -------
        BaseCorrelationCurve

        Raises
        ------
        ValueError
            If the JSON is malformed or fails validation.

        Examples
        --------
        >>> from finstack_quant.core.market_data import BaseCorrelationCurve
        >>> curve = BaseCorrelationCurve("CDX-IG", [(3.0, 0.25), (10.0, 0.55)])
        >>> BaseCorrelationCurve.from_json(curve.to_json()) == curve
        True

        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON wire form.

        Returns
        -------
        str
            Compact JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the curve cannot be serialized.
        """
        ...

    def get_correlation(self, detachment_pct: float) -> float:
        """
        Interpolated base correlation (decimal) at a detachment point.

        Parameters
        ----------
        detachment_pct : float
            Detachment point in percent of index notional.

        Returns
        -------
        float
            Base correlation as a decimal in ``[0, 1]``. Within the financial domain,
            queries outside the quoted grid return the nearest boundary correlation.

        Raises
        ------
        TypeError
            Boolean values, including NumPy booleans, are invalid for real numeric inputs.
        ValueError
            If the detachment is non-finite or outside ``[0, 100]``.

        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export knots as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``detachment_pct`` and ``correlation``; one row per knot.

        Raises
        ------
        ValueError
            If the underlying Arrow record batch cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export knots as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            Columns ``detachment_pct`` and ``correlation``; one row per knot.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export knots as a ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per knot constructed via the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export knots as a ``pyarrow.Table``.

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
    @property
    def plot(self) -> BaseCorrelationCurvePlots:
        """
        Charts of this curve.

        ``curve.plot()`` draws base correlation by tranche detachment.
        See :class:`~finstack_quant.reporting.accessors.BaseCorrelationCurvePlots`.

        Returns
        -------
        BaseCorrelationCurvePlots
            Chart helper bound to this curve.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def id(self) -> str:
        """
        Identifier this curve is registered and looked up under.

        Returns
        -------
        str
            The curve id supplied at construction (for example ``"USD-OIS"``); market-data containers key on it exactly.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def detachment_points(self) -> list[float]:
        """
        Tranche detachment grid the correlations are quoted on.

        Returns
        -------
        list[float]
            Ascending detachment points in percent of index notional (``7.0`` is the 7% point), not decimals.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def correlations(self) -> list[float]:
        """
        Base correlations quoted at each detachment point.

        Returns
        -------
        list[float]
            One decimal correlation in ``[0, 1]`` per detachment point, in the same order as :attr:`detachment_points`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def interp_style(self) -> str:
        """
        Interpolation scheme used between detachment points.

        Returns
        -------
        str
            Style label such as ``"linear"``, fixing how correlations between quoted detachment points are produced.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def extrapolation(self) -> str:
        """
        Policy applied outside the quoted detachment range.

        Returns
        -------
        str
            Policy label such as ``"flat"``, governing queries below the first or above the last detachment point.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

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

class CreditIndexData:
    """
    Credit index data bundle for synthetic tranche pricing.

    Groups index hazard and base-correlation curves with a homogeneous
    pool or a named roster. Bind each source to the contracts and copulas
    it supports. The bundle shares curve handles. Serialize the enclosing
    :class:`MarketContext` to retain the complete pool and its bindings.

    Examples
    --------
    >>> from finstack_quant.core.market_data import BaseCorrelationCurve, CreditIndexData, HazardCurve
    >>> hazard = HazardCurve.flat("CDX-IG", "2025-01-01", 0.01, 0.4, "act_365f")
    >>> base_corr = BaseCorrelationCurve("CDX-IG-BC", [(3.0, 0.25), (10.0, 0.55)])
    >>> from finstack_quant.models.correlation import CopulaSpec
    >>> source = {
    ...     "series": 43,
    ...     "index_version": 1,
    ...     "maturity": "2029-12-20",
    ...     "market_origin": "2025-01-01",
    ...     "curve_id": "CDX-IG-BC",
    ...     "quote_ids": [],
    ...     "copula_fingerprint": CopulaSpec.gaussian().fingerprint(),
    ... }
    >>> data = CreditIndexData(125, 0.4, hazard, base_corr, [source])
    >>> (data.num_constituents, data.index_credit_curve.id)
    (125, 'CDX-IG')

    """

    def __init__(
        self,
        num_constituents: int,
        recovery_rate: float,
        index_credit_curve: HazardCurve,
        base_correlation_curve: BaseCorrelationCurve,
        correlation_bindings: list[TrancheCorrelationBinding],
    ) -> None:
        """
        Construct a homogeneous credit pool with equal-weight anonymous members.

        Use MarketContext.insert_credit_index_state for a named roster.

        Parameters
        ----------
        num_constituents : int
            Number of names in the index (e.g. ``125`` for CDX IG).
        recovery_rate : float
            Index recovery assumption as a decimal fraction in ``[0, 1]``.
        index_credit_curve : HazardCurve
            Hazard curve for the index as a whole.
        base_correlation_curve : BaseCorrelationCurve
            Base correlations by detachment point.
        correlation_bindings : list[TrancheCorrelationBinding]
            Bind each curve ID to an index series, version, maturity, market origin and
            ``CopulaSpec.fingerprint()``. Supply empty ``quote_ids`` for numeric sources.
            An empty binding list leaves the pool unqualified for tranche pricing.

        Raises
        ------
        ValueError
            If count or recovery is out of range, or a source binding is invalid or repeated.
        TypeError
            If the count is not an integer or recovery is not a real number.

        Examples
        --------
        >>> from finstack_quant.core.market_data import BaseCorrelationCurve, CreditIndexData, HazardCurve
        >>> hazard = HazardCurve.flat("CDX-IG", "2025-01-01", 0.01, 0.4, "act_365f")
        >>> base_corr = BaseCorrelationCurve("CDX-IG-BC", [(3.0, 0.25), (10.0, 0.55)])
        >>> CreditIndexData(125, 0.4, hazard, base_corr, []).recovery_rate
        0.4

        """
        ...

    @property
    def num_constituents(self) -> int:
        """
        Size of the index the bundle describes.

        Returns
        -------
        int
            Original number of names including zero-weight members.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def recovery_rate(self) -> float | None:
        """
        Common future cash recovery for a homogeneous pool.

        Returns
        -------
        float or None
            Decimal recovery fraction for anonymous names or None for a named pool.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def index_credit_curve(self) -> HazardCurve:
        """
        Credit curve describing the index level of risk.

        Returns
        -------
        HazardCurve
            The :class:`HazardCurve` bootstrapped from index quotes, used to price the index and to anchor tranche pricing.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def correlation_bindings(self) -> list[TrancheCorrelationBinding]:
        """Read the qualified numeric and calibrated tranche sources.

        Returns
        -------
        list[TrancheCorrelationBinding]
            Each entry names the stored curve for an index series, version, contractual
            maturity, market origin and copula fingerprint. Numeric sources carry empty quote IDs.

        Raises
        ------
        ValueError
            If the stored records cannot be encoded as wire values.
        """
        ...

    @property
    def base_correlation_curve(self) -> BaseCorrelationCurve:
        """
        Correlation skew used to price index tranches.

        Returns
        -------
        BaseCorrelationCurve
            The :class:`BaseCorrelationCurve` supplying a base correlation per detachment point.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def get_issuer_curve(self, issuer_id: str) -> HazardCurve:
        """
        Hazard curve of a named pool member.

        Parameters
        ----------
        issuer_id : str
            Exact case-sensitive key in the named roster.

        Returns
        -------
        HazardCurve
            The member’s hazard curve.

        Raises
        ------
        KeyError
            If the issuer is absent from a named roster.
        ValueError
            If the pool is homogeneous.

        Examples
        --------
        >>> from finstack_quant.core.market_data import BaseCorrelationCurve, CreditIndexData, HazardCurve
        >>> hazard = HazardCurve.flat("CDX-IG", "2025-01-01", 0.01, 0.4, "act_365f")
        >>> base_corr = BaseCorrelationCurve("CDX-IG-BC", [(3.0, 0.25), (10.0, 0.55)])
        >>> from finstack_quant.core.market_data import CreditIndexState, MarketContext
        >>> market = MarketContext().insert(hazard).insert(base_corr)
        >>> market = market.insert(HazardCurve.flat("A", "2025-01-01", 0.02, 0.3, "act_365f"))
        >>> state = CreditIndexState(
        ...     "CDX",
        ...     {
        ...         "mode": "named",
        ...         "members": [
        ...             {"issuer_id": "A", "credit_curve_id": "A", "recovery_rate": 0.3, "weight": 0.25},
        ...             {"issuer_id": "B", "credit_curve_id": hazard.id, "recovery_rate": 0.4, "weight": 0.75},
        ...         ],
        ...     },
        ...     hazard.id,
        ...     base_corr.id,
        ...     [],
        ... )
        >>> data = market.insert_credit_index_state(state).get_credit_index("CDX")
        >>> data.get_issuer_curve("A").id, data.get_issuer_curve("B").id
        ('A', 'CDX-IG')
        """
        ...

    def has_issuer_curves(self) -> bool:
        """
        Whether issuer-level curves are present (heterogeneous pricing mode).

        Returns
        -------
        bool
            ``True`` when the bundle carries per-issuer hazard curves.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.core.market_data import BaseCorrelationCurve, CreditIndexData, HazardCurve
        >>> hazard = HazardCurve.flat("CDX-IG", "2025-01-01", 0.01, 0.4, "act_365f")
        >>> base_corr = BaseCorrelationCurve("CDX-IG-BC", [(3.0, 0.25), (10.0, 0.55)])
        >>> from finstack_quant.core.market_data import CreditIndexState, MarketContext
        >>> market = MarketContext().insert(hazard).insert(base_corr)
        >>> market = market.insert(HazardCurve.flat("A", "2025-01-01", 0.02, 0.3, "act_365f"))
        >>> state = CreditIndexState(
        ...     "CDX",
        ...     {
        ...         "mode": "named",
        ...         "members": [
        ...             {"issuer_id": "A", "credit_curve_id": "A", "recovery_rate": 0.3, "weight": 0.25},
        ...             {"issuer_id": "B", "credit_curve_id": hazard.id, "recovery_rate": 0.4, "weight": 0.75},
        ...         ],
        ...     },
        ...     hazard.id,
        ...     base_corr.id,
        ...     [],
        ... )
        >>> data = market.insert_credit_index_state(state).get_credit_index("CDX")
        >>> data.has_issuer_curves()
        True
        """
        ...

    def issuer_ids(self) -> list[str]:
        """
        Issuer identifiers with their own curve, sorted.

        Returns
        -------
        list[str]
            Sorted identifiers; empty for a homogeneous bundle.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.core.market_data import BaseCorrelationCurve, CreditIndexData, HazardCurve
        >>> hazard = HazardCurve.flat("CDX-IG", "2025-01-01", 0.01, 0.4, "act_365f")
        >>> base_corr = BaseCorrelationCurve("CDX-IG-BC", [(3.0, 0.25), (10.0, 0.55)])
        >>> from finstack_quant.core.market_data import CreditIndexState, MarketContext
        >>> market = MarketContext().insert(hazard).insert(base_corr)
        >>> market = market.insert(HazardCurve.flat("A", "2025-01-01", 0.02, 0.3, "act_365f"))
        >>> state = CreditIndexState(
        ...     "CDX",
        ...     {
        ...         "mode": "named",
        ...         "members": [
        ...             {"issuer_id": "A", "credit_curve_id": "A", "recovery_rate": 0.3, "weight": 0.25},
        ...             {"issuer_id": "B", "credit_curve_id": hazard.id, "recovery_rate": 0.4, "weight": 0.75},
        ...         ],
        ...     },
        ...     hazard.id,
        ...     base_corr.id,
        ...     [],
        ... )
        >>> data = market.insert_credit_index_state(state).get_credit_index("CDX")
        >>> data.issuer_ids()
        ['A', 'B']
        """
        ...

    def get_issuer_recovery(self, issuer_id: str) -> float:
        """
        Effective future cash recovery of one named issuer.

        Parameters
        ----------
        issuer_id : str
            Issuer identifier.

        Returns
        -------
        float
            The issuer's recovery as a decimal fraction.

        Raises
        ------
        KeyError
            If the issuer is absent from a named roster.
        ValueError
            If the pool is homogeneous.

        Examples
        --------
        >>> from finstack_quant.core.market_data import BaseCorrelationCurve, CreditIndexData, HazardCurve
        >>> hazard = HazardCurve.flat("CDX-IG", "2025-01-01", 0.01, 0.4, "act_365f")
        >>> base_corr = BaseCorrelationCurve("CDX-IG-BC", [(3.0, 0.25), (10.0, 0.55)])
        >>> from finstack_quant.core.market_data import CreditIndexState, MarketContext
        >>> market = MarketContext().insert(hazard).insert(base_corr)
        >>> market = market.insert(HazardCurve.flat("A", "2025-01-01", 0.02, 0.3, "act_365f"))
        >>> state = CreditIndexState(
        ...     "CDX",
        ...     {
        ...         "mode": "named",
        ...         "members": [
        ...             {"issuer_id": "A", "credit_curve_id": "A", "recovery_rate": 0.3, "weight": 0.25},
        ...             {"issuer_id": "B", "credit_curve_id": hazard.id, "recovery_rate": 0.4, "weight": 0.75},
        ...         ],
        ...     },
        ...     hazard.id,
        ...     base_corr.id,
        ...     [],
        ... )
        >>> data = market.insert_credit_index_state(state).get_credit_index("CDX")
        >>> data.get_issuer_recovery("A"), data.get_issuer_recovery("B")
        (0.3, 0.4)
        """
        ...

    def get_issuer_weight(self, issuer_id: str) -> float:
        """
        Notional weight of one named issuer.

        Parameters
        ----------
        issuer_id : str
            Issuer identifier.

        Returns
        -------
        float
            The issuer's fraction of original notional.

        Raises
        ------
        KeyError
            If the issuer is absent from a named roster.
        ValueError
            If the pool is homogeneous.

        Examples
        --------
        >>> from finstack_quant.core.market_data import BaseCorrelationCurve, CreditIndexData, HazardCurve
        >>> hazard = HazardCurve.flat("CDX-IG", "2025-01-01", 0.01, 0.4, "act_365f")
        >>> base_corr = BaseCorrelationCurve("CDX-IG-BC", [(3.0, 0.25), (10.0, 0.55)])
        >>> from finstack_quant.core.market_data import CreditIndexState, MarketContext
        >>> market = MarketContext().insert(hazard).insert(base_corr)
        >>> market = market.insert(HazardCurve.flat("A", "2025-01-01", 0.02, 0.3, "act_365f"))
        >>> state = CreditIndexState(
        ...     "CDX",
        ...     {
        ...         "mode": "named",
        ...         "members": [
        ...             {"issuer_id": "A", "credit_curve_id": "A", "recovery_rate": 0.3, "weight": 0.25},
        ...             {"issuer_id": "B", "credit_curve_id": hazard.id, "recovery_rate": 0.4, "weight": 0.75},
        ...         ],
        ...     },
        ...     hazard.id,
        ...     base_corr.id,
        ...     [],
        ... )
        >>> data = market.insert_credit_index_state(state).get_credit_index("CDX")
        >>> data.get_issuer_weight("A"), data.get_issuer_weight("B")
        (0.25, 0.75)
        """
        ...

    def __repr__(self) -> str: ...

class CreditIndexState:
    """
    A credit index described by the identifiers of the curves it uses.

    :class:`CreditIndexData` holds the curves themselves; this description names
    them, so it can travel in a calibration envelope's ``market_data`` before the
    curves exist. The calibration engine joins it to the index hazard curve and
    base-correlation curve of the same identifiers once those are in its market,
    and the fitted market then holds the index under ``id``.

    Examples
    --------
    >>> from finstack_quant.core.market_data import CreditIndexState
    >>> index = CreditIndexState(
    ...     "CDX-IG",
    ...     {"mode": "homogeneous", "num_constituents": 125, "recovery_rate": 0.4},
    ...     "CDX-HAZ",
    ...     "CDX-BASE-CORR",
    ...     [],
    ... )
    >>> (index.id, index.composition["num_constituents"], index.base_correlation_curve_id)
    ('CDX-IG', 125, 'CDX-BASE-CORR')

    """

    def __init__(
        self,
        id: str,
        composition: CreditCompositionState,
        index_credit_curve_id: str,
        base_correlation_curve_id: str,
        correlation_bindings: list[TrancheCorrelationBinding],
    ) -> None:
        """
        Describe an anonymous or named credit index by its curve identifiers.

        Parameters
        ----------
        id : str
            Identifier the index is stored under in a market, for example
            ``"CDX-INDEX-DATA"``; tranche instruments name it.
        composition : CreditCompositionState
            Homogeneous mode specifies a positive count and cash recovery.
            Named mode supplies one entry per issuer with its hazard ID and
            explicit recovery and weight. Fractions lie in [0, 1]. Weights
            sum to one within 2**-52. Restoration checks all financial inputs.
        index_credit_curve_id : str
            Identifier of the index hazard curve.
        base_correlation_curve_id : str
            Identifier of the base-correlation curve.
        correlation_bindings : list[TrancheCorrelationBinding]
            Bind each curve ID to an index series, version, maturity, market origin and
            ``CopulaSpec.fingerprint()``. Supply empty ``quote_ids`` for numeric sources.
            An empty binding list leaves the pool unqualified for tranche pricing.

        Raises
        ------
        TypeError
            If an identifier is not a string.
        ValueError
            If the composition has an unknown mode, missing or unexpected fields,
            or incompatible wire values.

        Examples
        --------
        >>> from finstack_quant.core.market_data import CreditIndexState
        >>> CreditIndexState(
        ...     "CDX-IG",
        ...     {"mode": "homogeneous", "num_constituents": 125, "recovery_rate": 0.4},
        ...     "CDX-HAZ",
        ...     "CDX-BASE-CORR",
        ...     [],
        ... ).composition["recovery_rate"]
        0.4
        """
        ...

    @property
    def correlation_bindings(self) -> list[TrancheCorrelationBinding]:
        """Read the qualified numeric and calibrated tranche sources.

        Returns
        -------
        list[TrancheCorrelationBinding]
            Each entry names the stored curve for an index series, version, contractual
            maturity, market origin and copula fingerprint. Numeric sources carry empty quote IDs.

        Raises
        ------
        ValueError
            If the stored records cannot be encoded as wire values.
        """
        ...

    @property
    def id(self) -> str:
        """
        Identifier the index is stored under in a market.

        This property does not raise.

        Returns
        -------
        str
            Identifier the index is stored under in a market.
        """
        ...

    @property
    def composition(self) -> CreditCompositionState:
        """
        Declared pool composition and future cash inputs.

        Returns
        -------
        CreditCompositionState
            The homogeneous count and recovery or a complete list of named exposures.

        Raises
        ------
        ValueError
            If the composition cannot be represented as a wire value.
        """
        ...

    @property
    def index_credit_curve_id(self) -> str:
        """
        Identifier of the index hazard curve.

        This property does not raise.

        Returns
        -------
        str
            Identifier of the index hazard curve.
        """
        ...

    @property
    def base_correlation_curve_id(self) -> str:
        """
        Identifier of the base-correlation curve.

        This property does not raise.

        Returns
        -------
        str
            Identifier of the base-correlation curve.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON.

        Returns
        -------
        str
            Compact JSON encoding of this value.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CreditIndexState:
        """
        Rebuild from JSON produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON produced by :meth:`to_json`.

        Returns
        -------
        CreditIndexState
            The decoded value.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.core.market_data import CreditIndexState
        >>> index = CreditIndexState(
        ...     "CDX-IG",
        ...     {"mode": "homogeneous", "num_constituents": 125, "recovery_rate": 0.4},
        ...     "CDX-HAZ",
        ...     "CDX-BASE-CORR",
        ...     [],
        ... )
        >>> CreditIndexState.from_json(index.to_json()).index_credit_curve_id
        'CDX-HAZ'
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
