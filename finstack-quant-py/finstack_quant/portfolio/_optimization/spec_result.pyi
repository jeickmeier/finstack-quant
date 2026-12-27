"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/optimization/spec_result.rs``."""

from __future__ import annotations

from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.portfolio import PortfolioSpec
from finstack_quant.core.table import ArrowTable
from finstack_quant.portfolio._container import Portfolio
from finstack_quant.portfolio._optimization.enums import MissingMetricPolicy, WeightingScheme
from finstack_quant.portfolio._optimization.expressions import Constraint, Objective, PositionFilter
from finstack_quant.portfolio._optimization.status_trade import OptimizationStatus, TradeSpec
from finstack_quant.reporting.accessors import PortfolioOptimizationResultPlots

class CandidatePosition:
    """
    Candidate instrument the optimizer may add to the portfolio.

    Starts at weight zero and is bounded by ``min_weight`` / ``max_weight``.
    Attach candidates to a :class:`TradeUniverse` via ``with_candidate``.
    Candidate IDs must be unique among candidates and absent from existing
    portfolio positions; optimization raises ``PortfolioError`` for a collision.

    Examples
    --------
    >>> from finstack_quant.portfolio import CandidatePosition
    >>> try:
    ...     CandidatePosition("C1", "E1", {"schema": "not-an-instrument"})
    ... except ValueError:
    ...     print("invalid instrument payload")
    invalid instrument payload
    """

    def __init__(
        self,
        id: str,
        entity_id: str,
        instrument: Any,
        unit: str | dict[str, Any] | None = None,
        max_weight: float = 1.0,
        min_weight: float = 0.0,
        attributes: dict[str, str | float] | None = None,
    ) -> None:
        """
        Create a candidate.

        Parameters
        ----------
        id : str
            Identifier that becomes the position id if the optimizer trades it.
            Must be unique among candidates and absent from existing positions.
        entity_id : str
            Owning entity for the candidate.
        instrument : Bond | InterestRateSwap | ... | dict
            Typed instrument wrapper or canonical instrument-envelope dict.
            Encoded envelopes are limited to 16 MiB and 96 nested JSON containers.
        unit : str | dict | None
            Position unit: ``"units"`` (default), ``"face_value"``,
            ``"percentage"``, or the mapping ``{"notional": "USD"}`` /
            ``{"notional": None}``. The bare string ``"notional"`` is
            rejected, as in the JSON spec.
        max_weight : float
            Maximum weight (fraction) the candidate may receive.
        min_weight : float
            Hard lower bound on the candidate's weight: a positive value forces
            it into the solution at that weight or more (there is no "zero or at
            least ``min_weight``" bound); ``0.0`` lets the optimizer skip it.
            :func:`optimize_portfolio` raises ``PortfolioError`` unless both
            bounds are finite with ``min_weight <= max_weight``.
        attributes : dict[str, str | float] | None
            Attributes used by filters and exposure constraints.

        Raises
        ------
        TypeError
            If ``instrument`` is not a typed instrument or an envelope dict.
        ValueError
            If the instrument payload is invalid, its envelope exceeds the
            byte or depth limit, or ``unit`` is unknown.

        Examples
        --------
        >>> from finstack_quant.portfolio import CandidatePosition
        >>> try:
        ...     CandidatePosition("C1", "E1", {})
        ... except ValueError:
        ...     print("invalid instrument payload")
        invalid instrument payload
        """
        ...

    @staticmethod
    def from_json(json: str) -> CandidatePosition:
        """
        Parse from JSON (the instrument travels as its canonical tagged payload).

        Parameters
        ----------
        json : str
            JSON produced by :meth:`to_json`.

        Returns
        -------
        CandidatePosition
            Reconstructed candidate.

        Raises
        ------
        ValueError
            If the payload or embedded instrument is invalid.

        Examples
        --------
        >>> from finstack_quant.portfolio import CandidatePosition
        >>> try:
        ...     CandidatePosition.from_json("{}")
        ... except ValueError:
        ...     print("missing fields")
        missing fields
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to JSON.

        Returns
        -------
        str
            JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the instrument has no JSON representation.
        """
        ...

    @property
    def attributes(self) -> dict[str, str | float]:
        """
        Candidate attributes.

        Returns
        -------
        dict[str, str | float]
            Attribute values keyed by name.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def id(self) -> str:
        """
        Candidate position identifier.

        Returns
        -------
        str
            Candidate identifier, unique among candidates and absent from
            existing positions; becomes the position identifier when traded.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def entity_id(self) -> str:
        """
        Candidate entity identifier.

        Returns
        -------
        str
            Candidate entity identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def max_weight(self) -> float:
        """
        Maximum allowed candidate weight.

        Returns
        -------
        float
            Maximum allowed candidate weight.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def min_weight(self) -> float:
        """
        Hard lower bound on the candidate's weight.

        Returns
        -------
        float
            Minimum candidate weight; a positive value forces the candidate in.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def instrument_id(self) -> str:
        """
        Underlying instrument identifier.

        Returns
        -------
        str
            Underlying instrument identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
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

class TradeUniverse(_FactoryOnly):
    """
    Universe of tradeable existing positions and candidate additions.

    Build with :meth:`all_positions` or :meth:`filtered`, chain
    :meth:`with_candidate` / :meth:`allow_shorting_candidates`, and attach
    it to a :class:`PortfolioOptimizationSpec` via ``with_trade_universe``.

    Examples
    --------
    >>> from finstack_quant.portfolio import TradeUniverse
    >>> TradeUniverse.all_positions().tradeable_filter.kind
    'all'
    """

    @classmethod
    def all_positions(cls) -> TradeUniverse:
        """
        Universe where every existing position is tradeable and no candidates exist.

        Returns
        -------
        TradeUniverse
            Default universe.

        Notes
        -----
        This constructor does not raise.

        Examples
        --------
        >>> from finstack_quant.portfolio import TradeUniverse
        >>> TradeUniverse.all_positions().allow_short_candidates
        False
        """
        ...

    @classmethod
    def filtered(cls, filter: PositionFilter) -> TradeUniverse:
        """
        Universe where only positions matching ``filter`` may trade.

        Parameters
        ----------
        filter : PositionFilter
            Filter selecting the tradeable existing positions.

        Returns
        -------
        TradeUniverse
            Universe with the supplied tradeable filter and no candidates.

        Notes
        -----
        This constructor does not raise.

        Examples
        --------
        >>> from finstack_quant.portfolio import PositionFilter, TradeUniverse
        >>> TradeUniverse.filtered(PositionFilter.by_entity_id("E1")).tradeable_filter.kind
        'by_entity_id'
        """
        ...

    def with_candidate(self, candidate: CandidatePosition) -> TradeUniverse:
        """
        Return a copy with ``candidate`` appended.

        Parameters
        ----------
        candidate : CandidatePosition
            Instrument the optimizer may add.

        Returns
        -------
        TradeUniverse
            New universe; the receiver is unchanged.

        Notes
        -----
        This method does not raise.
        """
        ...

    def allow_shorting_candidates(self) -> TradeUniverse:
        """
        Return a copy that lets candidates take negative weights.

        Returns
        -------
        TradeUniverse
            New universe with ``allow_short_candidates`` set.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.portfolio import TradeUniverse
        >>> TradeUniverse.all_positions().allow_shorting_candidates().allow_short_candidates
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> TradeUniverse:
        """
        Parse from JSON.

        Parameters
        ----------
        json : str
            JSON produced by :meth:`to_json`.

        Returns
        -------
        TradeUniverse
            Reconstructed universe.

        Raises
        ------
        ValueError
            If the payload or an embedded candidate instrument is invalid.

        Examples
        --------
        >>> from finstack_quant.portfolio import TradeUniverse
        >>> TradeUniverse.from_json("{}").candidates
        []
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to JSON.

        Returns
        -------
        str
            JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If a candidate instrument has no JSON representation.
        """
        ...

    @property
    def tradeable_filter(self) -> PositionFilter:
        """
        Filter selecting tradeable positions.

        Returns
        -------
        PositionFilter
            Filter selecting tradeable positions.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def held_filter(self) -> PositionFilter | None:
        """
        Optional filter selecting positions whose weights and exact quantities
        stay fixed under every weighting scheme, including zero-PV holdings.
        Returns
        -------
        PositionFilter or None
            Filter defining held existing positions, or ``None`` if no explicit
            held filter is configured.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def candidates(self) -> list[CandidatePosition]:
        """
        Candidate new positions.
        Returns
        -------
        list[CandidatePosition]

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def allow_short_candidates(self) -> bool:
        """
        Whether candidates may receive negative weights.

        Returns
        -------
        bool
            Whether candidates may receive negative weights.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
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

class PortfolioOptimizationSpec:
    """
    JSON-serializable portfolio optimization specification.

    Examples
    --------
    >>> from finstack_quant.portfolio import (
    ...     MetricExpr,
    ...     Objective,
    ...     PerPositionMetric,
    ...     Portfolio,
    ...     PortfolioOptimizationSpec,
    ... )
    >>> objective = Objective.maximize(MetricExpr.weighted_sum(PerPositionMetric.pv_base()))
    >>> spec_json = '{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'
    >>> PortfolioOptimizationSpec(Portfolio.from_json(spec_json), objective).objective.direction
    'maximize'
    """

    def __init__(
        self,
        portfolio: Portfolio,
        objective: Objective,
    ) -> None:
        """
        Create an optimization specification with value weighting, zero-fill
        missing metrics, the default trade universe and no constraints or label.

        Parameters
        ----------
        portfolio : Portfolio
            Built :class:`Portfolio` defining positions and starting weights; its
            canonical spec is captured. Load JSON text with ``Portfolio.from_json``.
        objective : Objective
            Direction and metric expression the optimizer should solve for.

        Raises
        ------
        TypeError
            If ``portfolio`` is not a ``Portfolio`` or ``objective`` is not an ``Objective``.

        Examples
        --------
        >>> from finstack_quant.portfolio import (
        ...     MetricExpr,
        ...     Objective,
        ...     PerPositionMetric,
        ...     Portfolio,
        ...     PortfolioOptimizationSpec,
        ... )
        >>> objective = Objective.maximize(MetricExpr.weighted_sum(PerPositionMetric.pv_base()))
        >>> spec_json = '{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'
        >>> str(PortfolioOptimizationSpec(Portfolio.from_json(spec_json), objective).weighting)
        'value_weight'
        """
        ...

    def with_trade_universe(self, universe: TradeUniverse) -> PortfolioOptimizationSpec:
        """
        Return a copy restricted to ``universe``.

        Parameters
        ----------
        universe : TradeUniverse
            Tradeable/held filters and candidate additions the optimizer
            honours.

        Returns
        -------
        PortfolioOptimizationSpec
            New spec; the receiver is unchanged.

        Notes
        -----
        This method does not raise.
        """
        ...

    @property
    def trade_universe(self) -> TradeUniverse | None:
        """
        Trade universe restricting the optimizer.

        Returns
        -------
        TradeUniverse | None
            ``None`` means every position is tradeable and no candidates.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def with_constraint(self, constraint: Constraint) -> PortfolioOptimizationSpec:
        """
        Return a copy with an additional constraint.

        Parameters
        ----------
        constraint : Constraint
            Constraint to append to the current optimization specification. An explicit
            budget replaces the implicit budget when solving, which keeps the starting
            book's net share ``sum(w_i) == net / gross`` (one for a long-only book);
            ``unit_scaling`` weighting has no implicit budget and requires one.

        Returns
        -------
        PortfolioOptimizationSpec
            Copy with ``constraint`` appended after the existing constraints.

        Notes
        -----
        This builder returns a copy with the field set and does not raise.

        """
        ...

    def with_objective(self, objective: Objective) -> PortfolioOptimizationSpec:
        """
        Return a copy with a replacement objective.

        Parameters
        ----------
        objective : Objective
            New direction and metric expression that replaces the existing one.

        Returns
        -------
        PortfolioOptimizationSpec
            Copy with the existing objective replaced by ``objective``.

        Notes
        -----
        This builder returns a copy with the field set and does not raise.

        """
        ...

    def with_weighting(self, weighting: WeightingScheme) -> PortfolioOptimizationSpec:
        """
        Return a copy with a replacement weighting scheme.

        Parameters
        ----------
        weighting : WeightingScheme
            Market-value or notional convention used to calculate portfolio weights.

        Returns
        -------
        PortfolioOptimizationSpec
            Copy with the existing weighting scheme replaced by ``weighting``.

        Notes
        -----
        This builder returns a copy with the field set and does not raise.

        """
        ...

    def with_missing_metric_policy(self, policy: MissingMetricPolicy) -> PortfolioOptimizationSpec:
        """
        Return a copy with a replacement missing-metric policy.

        Parameters
        ----------
        policy : MissingMetricPolicy
            Policy defining how positions without required metric data are handled.

        Returns
        -------
        PortfolioOptimizationSpec
            Copy with the existing missing-metric policy replaced by ``policy``.

        Notes
        -----
        This builder returns a copy with the field set and does not raise.

        """
        ...

    def with_label(self, label: str) -> PortfolioOptimizationSpec:
        """
        Return a copy with a human-readable label.

        Parameters
        ----------
        label : str
            Stable reader-facing name for reports, diagnostics, and persistence.

        Returns
        -------
        PortfolioOptimizationSpec
            Copy with its audit and reporting label set to ``label``.

        Notes
        -----
        This builder returns a copy with the field set and does not raise.

        """
        ...

    @staticmethod
    def from_json(json: str) -> PortfolioOptimizationSpec:
        """
        Deserialize an optimization specification from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized portfolio optimization specification, normally
            produced by ``PortfolioOptimizationSpec.to_json``.

        Returns
        -------
        PortfolioOptimizationSpec
            Validated `PortfolioOptimizationSpec` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or cannot be deserialized into the documented portfolio type.

        Examples
        --------
        >>> from finstack_quant.portfolio import (
        ...     MetricExpr,
        ...     Objective,
        ...     PerPositionMetric,
        ...     Portfolio,
        ...     PortfolioOptimizationSpec,
        ... )
        >>> objective = Objective.maximize(MetricExpr.weighted_sum(PerPositionMetric.pv_base()))
        >>> spec_json = '{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'
        >>> original = PortfolioOptimizationSpec(Portfolio.from_json(spec_json), objective)
        >>> PortfolioOptimizationSpec.from_json(original.to_json()).objective.direction
        'maximize'
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this optimization specification to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `PortfolioOptimizationSpec`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def objective(self) -> Objective:
        """
        Objective maximized or minimized by this optimization spec.

        Returns
        -------
        Objective
            Objective maximized or minimized by this optimization spec.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def constraints(self) -> list[Constraint]:
        """
        Optimization constraints.

        Returns
        -------
        list[Constraint]
            Optimization constraints.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def weighting(self) -> WeightingScheme:
        """
        Weighting scheme used by the optimization.

        Returns
        -------
        WeightingScheme
            Weighting scheme used by the optimization.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def missing_metric_policy(self) -> MissingMetricPolicy:
        """
        Policy for missing per-position metrics.
        Returns
        -------
        MissingMetricPolicy

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def label(self) -> str | None:
        """
        Optional human-readable label.

        Returns
        -------
            Optional human-readable label.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def portfolio_spec(self) -> PortfolioSpec:
        """
        Return the captured portfolio specification.

        Returns
        -------
        PortfolioSpec
            A fresh dict with the canonical portfolio wire fields, including
            the positions and their instrument specifications.

        Raises
        ------
        ValueError
            If the stored portfolio cannot be serialized to its wire shape.
        """
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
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

class PortfolioOptimizationResult(_FactoryOnly):
    """
    Result of an optimization run.

    Round-trips through ``to_json`` / ``from_json`` and therefore supports
    ``pickle``, ``copy.deepcopy``, and ``multiprocessing``.

    Examples
    --------
    >>> from finstack_quant.portfolio import PortfolioOptimizationResult
    >>> try:
    ...     PortfolioOptimizationResult()
    ... except TypeError as exc:
    ...     print(exc)
    cannot create 'finstack_quant.portfolio.PortfolioOptimizationResult' instances
    """

    @property
    def plot(self) -> PortfolioOptimizationResultPlots:
        """
        Charts of this result.

        ``result.plot()`` compares current and optimized position weights.
        See :class:`~finstack_quant.reporting.accessors.PortfolioOptimizationResultPlots`.

        Returns
        -------
        PortfolioOptimizationResultPlots
            Chart helper bound to this result.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def meta(self) -> dict[str, Any]:
        """Return Rust solver configuration and numerical provenance.

        Returns
        -------
        dict[str, Any]
            Canonical ResultsMeta fields, including numeric mode, rounding policy, and execution stamps.

        Raises
        ------
        ValueError
            If metadata cannot be converted to Python.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PortfolioOptimizationResult:
        """
        Rebuild a `PortfolioOptimizationResult` from ``to_json`` output.

        Parameters
        ----------
        json : str
            Canonical JSON produced by :meth:`to_json`.

        Returns
        -------
        PortfolioOptimizationResult
            The reconstructed optimization result, field for field.

        Raises
        ------
        ValueError
            If ``json`` is malformed or does not match the wire schema.

        Examples
        --------
        >>> from finstack_quant import portfolio
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import Bond
        >>> bond = Bond.example()
        >>> holding = portfolio.Position("B", bond, 1.0)
        >>> book = portfolio.Portfolio.builder("book", "USD", "2025-01-15").position(holding).build()
        >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, book.as_of, 0.04, "act_365f"))
        >>> objective = portfolio.Objective.maximize(
        ...     portfolio.MetricExpr.weighted_sum(portfolio.PerPositionMetric.pv_base())
        ... )
        >>> spec = portfolio.PortfolioOptimizationSpec(book, objective).with_constraint(
        ...     portfolio.Constraint.budget(1.0)
        ... )
        >>> result = portfolio.optimize_portfolio(spec, market)
        >>> restored = portfolio.PortfolioOptimizationResult.from_json(result.to_json())
        >>> restored.optimal_weights
        {'B': 1.0}
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this optimization result to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `PortfolioOptimizationResult`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def status(self) -> OptimizationStatus:
        """
        Solver status after the portfolio optimization run.
        Returns
        -------
        OptimizationStatus

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def is_feasible(self) -> bool:
        """
        Whether the solver returned a feasible portfolio.
        Returns
        -------
        bool
            ``status.is_feasible``; derived from :attr:`status`, never stored.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def objective_value(self) -> float:
        """
        Objective value at the solution.

        Returns
        -------
        float
            Objective value at the solution.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def current_weights(self) -> dict[str, float]:
        """
        Current weights by position ID.

        Returns
        -------
        dict[str, float]
            Current weights by position ID.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def optimal_weights(self) -> dict[str, float]:
        """
        Optimized target weights by position ID.

        Returns
        -------
        dict[str, float]
            Optimized target weights by position ID.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def weight_deltas(self) -> dict[str, float]:
        """
        Target less current weight by position ID.

        Returns
        -------
        dict[str, float]
            Target less current weight by position ID.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def implied_quantities(self) -> dict[str, float]:
        """
        Implied target quantities by position ID.

        Returns
        -------
        dict[str, float]
            Quantities in each position's unit convention, including percentage
            points for ``percentage``. Held existing positions retain their exact
            current quantity under every weighting scheme, including zero-PV
            holdings.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def constraint_slacks(self) -> dict[str, float]:
        """
        Constraint slack values by constraint label.

        A declared weight bound of a traded position reports per side as
        ``<label>[<position_id>].min`` (slack ``w - min``) or ``.max`` (slack
        ``max - w``), where ``<label>`` is the ``weight_bounds`` constraint's
        label (``weight_bounds`` when unlabeled) or ``candidate_bounds`` for a
        candidate's own bounds. Default boxes and held positions report none.

        Returns
        -------
        dict[str, float]
            Constraint slack values by constraint label; positive is slack,
            zero is binding.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def turnover(self) -> float:
        """
        Total turnover implied by the solution.

        Returns
        -------
        float
            Total turnover implied by the solution.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def degraded_positions(self) -> list[str]:
        """
        Positions whose pricing failed, so their PV came from the PV-only fallback.

        Such a position reported no metrics, so any metric the objective or a
        bound reads entered the problem as missing (see
        :attr:`missing_metric_positions`). Populated under the ``zero`` and
        ``exclude`` missing-metric policies; ``strict`` raises instead.

        Returns
        -------
        list[str]
            Position IDs in decision order; empty when every position priced.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def missing_metric_positions(self) -> list[str]:
        """
        Positions missing an input that the objective or a metric bound reads.

        Under the ``zero`` policy the coefficient was filled with 0; under
        ``exclude`` the position was frozen at its current weight. Includes
        degraded positions that lack such an input.

        Returns
        -------
        list[str]
            Position IDs in decision order; empty when every input was present.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def label(self) -> str | None:
        """
        Optional human-readable label copied from the optimization specification.

        Returns
        -------
        str | None
            Stable reporting label set on the input spec, or ``None`` when unlabeled.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_trade_list(self) -> list[TradeSpec]:
        """
        Convert weight deltas into trade specifications.
        Returns
        -------
        list[TradeSpec]
            Material trades sorted by descending absolute quantity change.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def new_position_trades(self) -> list[TradeSpec]:
        """
        Return trade specs for new candidate positions only.
        Returns
        -------
        list[TradeSpec]
            New-candidate subset of ``to_trade_list()``, preserving its order.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the per-position weight and quantity solution as an
        :class:`~finstack_quant.core.table.ArrowTable`.

        ``current_weights``, ``optimal_weights``, ``weight_deltas`` and
        ``implied_quantities`` share one position key space, so they are
        joined into a single table. The row axis is the union of their keys,
        ordered by first appearance (``current_weights`` first); a value
        missing from one map becomes null in that column.

        Columns: ``position_id``, ``current_weight``, ``optimal_weight``,
        ``weight_delta`` (all fractions of the portfolio, not percentages),
        ``implied_quantity`` (units / face / notional per the weighting scheme).

        Returns
        -------
        ArrowTable
            One row per position.

        Raises
        ------
        ValueError
            If the table cannot be constructed.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the per-position weight and quantity solution, indexed by ``position_id``.

        Returns
        -------
        pd.DataFrame
            One row per position; indexed by ``position_id``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the per-position weight and quantity solution as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per position with ``position_id`` column.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the per-position weight and quantity solution as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per position with ``position_id`` column.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_trade_table(self) -> ArrowTable:
        """
        Export :meth:`to_trade_list` as an :class:`~finstack_quant.core.table.ArrowTable`.

        One row per trade, in the same order as :meth:`to_trade_list` (sorted
        by absolute quantity delta, largest first).

        Columns: ``position_id``, ``instrument_id``, ``trade_type``
        (``"existing"``, ``"new_position"``, ``"close_out"``),
        ``current_quantity``, ``target_quantity``, ``delta_quantity``,
        ``direction`` (``"buy"``, ``"sell"``, ``"hold"``), ``current_weight``,
        ``target_weight`` (weights are fractions, not percentages).

        Returns
        -------
        ArrowTable
            One row per trade; a solution that requires no trades yields a
            zero-row table that still carries the column schema.

        Raises
        ------
        ValueError
            If the table cannot be constructed.
        """
        ...

    def binding_constraints(self) -> list[tuple[str, float]]:
        """
        Return constraints with near-zero slack as ``(label, slack)`` pairs.

        Reads the stored ``binding_constraints`` names of the JSON wire form and
        looks each slack up in :attr:`constraint_slacks`. A position held at a
        declared weight bound is listed as ``<label>[<position_id>].min`` or
        ``.max``, for example ``position_limits[BBB].max``.

        Returns
        -------
        list[tuple[str, float]]
            Binding constraints in slack order; empty for an infeasible solve.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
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
