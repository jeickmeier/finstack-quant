"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/factor/risk/report.rs``."""

from __future__ import annotations

from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.models.factor.risk._budget import RiskBudgetResult
from finstack_quant.models.factor.risk._contributions import PositionRiskDecomposition
from finstack_quant.models.factor.risk._stress import StressAttribution

class PositionRiskSource(_FactoryOnly):
    """Prepare the inputs to a normal or empirical loss distribution.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import PositionRiskSource
    >>> source = PositionRiskSource.parametric([100.0], [[0.04]])
    """

    @staticmethod
    def from_json(json: str) -> PositionRiskSource:
        """Restore a parametric or historical position-risk source from canonical JSON.

        The report checks scenario or matrix dimensions against the position IDs.

        Parameters
        ----------
        json : str
            Compact JSON produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        PositionRiskSource
            Restored a parametric or historical position-risk source with its original units and conventions.

        Raises
        ------
        ValueError
            If the JSON is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import PositionRiskSource
        >>> source = PositionRiskSource.parametric([100.0], [[0.04]])
        >>> PositionRiskSource.from_json(source.to_json()).to_json() == source.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize a parametric or historical position-risk source using the canonical wire representation.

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

    @property
    def kind(self) -> str:
        """Return the canonical position-risk source discriminator.

        Returns
        -------
        str
            ``"parametric"`` for a covariance source or ``"historical"`` for a
            scenario P&L matrix source.

        Notes
        -----
        This accessor does not raise; it returns the stored variant label.
        """
        ...

    @staticmethod
    def parametric(
        weights: list[float], covariance: list[list[float]], *, compute_incremental: bool = False
    ) -> PositionRiskSource:
        """Use a covariance-based Euler decomposition.

        Parameters
        ----------
        weights : list[float]
            Signed position exposures in portfolio currency or dimensionless weights for a returns book, in position order.
        covariance : list[list[float]]
            Symmetric positive semidefinite position-return covariance with
            both axes in position order.
        compute_incremental : bool, default False
            Request leave-one-out incremental VaR for each position.

        Returns
        -------
        PositionRiskSource
            Prepared parametric source. The report validates dimensions and covariance.

        Raises
        ------
        TypeError
            If an argument has an incompatible Python type.
        ValueError
            If weights or covariance entries are nonfinite.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import PositionRiskSource
        >>> source = PositionRiskSource.parametric([100.0], [[0.04]], compute_incremental=True)
        """
        ...

    @staticmethod
    def historical(pnls: list[list[float]], *, scenario_ids: list[str] | None = None) -> PositionRiskSource:
        """Use jointly observed scenario P&L across all positions.

        Parameters
        ----------
        pnls : list[list[float]]
            One row per position and one column per shared scenario, in
            portfolio currency. Losses have negative signs.
        scenario_ids : list[str] | None, optional
            Unique nonblank label of each scenario column (for example its date), in
            the column order of ``pnls``. The stress attribution carries it
            onto each tail scenario as ``scenario_id``. ``None`` (the default)
            leaves the tail scenarios identified by index only.

        Returns
        -------
        PositionRiskSource
            Prepared historical source. The report validates dimensions and tail coverage.

        Raises
        ------
        TypeError
            If the matrix cannot be converted to nested numeric sequences.
        ValueError
            If any scenario P&L is nonfinite, a label is blank or repeated, or the label
            count differs from the number of scenarios.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import PositionRiskSource
        >>> source = PositionRiskSource.historical([[-2.0, 1.0, 0.0]], scenario_ids=["d1", "d2", "d3"])
        """
        ...

class PositionRiskBudget:
    """Optional VaR contribution targets to evaluate against the report.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import PositionRiskBudget
    >>> budget = PositionRiskBudget({"A": 0.6, "B": 0.4}, utilization_threshold=1.2)
    """

    @staticmethod
    def from_json(json: str) -> PositionRiskBudget:
        """Restore position VaR budget targets from canonical JSON.

        The report checks the target shares and utilization threshold.

        Parameters
        ----------
        json : str
            Compact JSON produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        PositionRiskBudget
            Restored position VaR budget targets with its original units and conventions.

        Raises
        ------
        ValueError
            If the JSON is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import PositionRiskBudget
        >>> budget = PositionRiskBudget({"A": 0.6, "B": 0.4}, utilization_threshold=1.2)
        >>> PositionRiskBudget.from_json(budget.to_json()).to_json() == budget.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize position VaR budget targets using the canonical wire representation.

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

    def __init__(self, targets: dict[str, float], *, utilization_threshold: float) -> None:
        """Store VaR contribution targets and an explicit breach threshold.

        Parameters
        ----------
        targets : dict[str, float]
            Decimal shares by exact position ID in [0, 1], summing to exactly one for a nonempty book.
        utilization_threshold : float
            Actual-to-target utilization ratio above which to report a breach.

        Raises
        ------
        TypeError
            If position IDs are not strings or any target or threshold is
            Boolean or nonnumeric.
        ValueError
            If a target lies outside [0, 1], nonempty targets do not sum to
            exactly one, an ID is blank, or the threshold is nonpositive or nonfinite.
        """
        ...

    @property
    def targets(self) -> dict[str, float]:
        """Return the ID-keyed target VaR contribution shares.

        Returns
        -------
        dict[str, float]
            Decimal fractions in ``[0, 1]`` keyed by position ID.

        Notes
        -----
        This accessor does not raise; it returns a copy of the stored targets.
        """
        ...

    @property
    def utilization_threshold(self) -> float:
        """Return the actual-to-target utilization ratio breach threshold.

        Returns
        -------
        float
            Configured finite actual-to-target ratio.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

class PositionRiskRequest:
    """Prepared inputs for a single position risk calculation.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import PositionRiskRequest, PositionRiskSource, position_risk_report
    >>> request = PositionRiskRequest(
    ...     ["bond"], PositionRiskSource.parametric([100.0], [[0.04]]), horizon_years=1.0, units="USD", confidence=0.95
    ... )
    >>> assert abs(position_risk_report(request).decomposition.portfolio_var + 32.89707253902943) < 1e-9
    """

    @staticmethod
    def from_json(json: str) -> PositionRiskRequest:
        """Restore a position risk report request from canonical JSON.

        The report validates position order, the loss distribution and optional budget.

        Parameters
        ----------
        json : str
            Compact JSON produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        PositionRiskRequest
            Restored a position risk report request with its original units and conventions.

        Raises
        ------
        ValueError
            If the JSON is malformed or contains blank or duplicate position IDs.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import PositionRiskRequest
        >>> from finstack_quant.models.factor.risk import PositionRiskSource, position_risk_report
        >>> request = PositionRiskRequest(
        ...     ["bond"],
        ...     PositionRiskSource.parametric([100.0], [[0.04]]),
        ...     horizon_years=1.0,
        ...     units="USD",
        ...     confidence=0.95,
        ... )
        >>> loaded = PositionRiskRequest.from_json(request.to_json())
        >>> assert abs(position_risk_report(loaded).decomposition.portfolio_var + 32.89707253902943) < 1e-9
        """
        ...

    def to_json(self) -> str:
        """Serialize a position risk report request using the canonical wire representation.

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

    def __init__(
        self,
        position_ids: list[str],
        source: PositionRiskSource,
        *,
        confidence: float,
        horizon_years: float,
        units: str,
        budget: PositionRiskBudget | None = None,
    ) -> None:
        """Store ordered positions, a source, required confidence and an optional budget.

        Parameters
        ----------
        position_ids : list[str]
            Unique nonblank identifiers ordered to match the source rows.
        source : PositionRiskSource
            Parametric covariance inputs or historical scenario P&Ls.
        confidence : float
            One-sided loss confidence as a decimal strictly between 0.5 and 1.
        horizon_years : float
            Finite nonnegative year fraction covered by the source. A zero horizon
            requires a zero covariance matrix for parametric sources.
        units : str
            ISO reporting currency code or "returns" for a relative-return parametric book.
        budget : PositionRiskBudget, optional
            Target contribution fractions by position. None skips evaluation.

        Raises
        ------
        TypeError
            If an argument has an incompatible Python type. The report
            validates the financial inputs when it prices the loss distribution.
        ValueError
            If confidence or horizon is nonfinite, the risk basis is invalid or IDs are blank or duplicated.
        """
        ...

    @property
    def position_ids(self) -> list[str]:
        """Return the ordered position identifiers aligned to the source rows.

        Returns
        -------
        list[str]
            Copy of the position identifiers in matrix row order.

        Notes
        -----
        This accessor does not raise; it returns the stored identifiers.
        """
        ...

    @property
    def source(self) -> PositionRiskSource:
        """Return the parametric or historical loss-distribution source.

        Returns
        -------
        PositionRiskSource
            Typed source carrying exposures and covariance or scenario P&Ls.

        Notes
        -----
        This accessor does not raise; it returns the stored source.
        """
        ...

    @property
    def confidence(self) -> float:
        """Return the one-sided loss confidence level.

        Returns
        -------
        float
            Finite decimal confidence. The report requires a value strictly inside ``(0.5, 1)``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def horizon_years(self) -> float:
        """Return the horizon of the supplied risk inputs.

        Returns
        -------
        float
            Finite nonnegative year fraction. No further annualization is applied.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def units(self) -> str:
        """Identify the units of the risk figures.

        Returns
        -------
        str
            Reporting currency code or "returns" for a relative-return covariance book.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def budget(self) -> PositionRiskBudget | None:
        """Return the optional position VaR budget specification.

        Returns
        -------
        PositionRiskBudget | None
            Target contribution fractions and breach threshold, or ``None``
            when budget evaluation is skipped.

        Notes
        -----
        This accessor does not raise; it returns the stored budget.
        """
        ...

class PositionRiskReport(_FactoryOnly):
    """
    Position VaR/ES decomposition with its optional risk budget and tail stress
    attribution, as returned by :func:`position_risk_report`.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import position_risk_report
    >>> pnls = [[float(i) for i in range(-50, 50)], [2.0 * i for i in range(-50, 50)]]
    >>> report = position_risk_report({
    ...     "horizon_years": 1.0,
    ...     "units": "USD",
    ...     "confidence": 0.95,
    ...     "position_ids": ["A", "B"],
    ...     "source": {"kind": "historical", "pnls": pnls},
    ... })
    >>> report.stress is not None and report.budget is None
    True
    """

    @property
    def decomposition(self) -> PositionRiskDecomposition:
        """
        Portfolio and per-position VaR/ES (losses negative).

        Returns
        -------
        PositionRiskDecomposition
            The decomposition of the request's source.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def horizon_years(self) -> float:
        """Return the horizon of the supplied risk inputs.

        Returns
        -------
        float
            Finite nonnegative year fraction. No further annualization is applied.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def units(self) -> str:
        """Identify the units of the risk figures.

        Returns
        -------
        str
            Reporting currency code or "returns" for a relative-return covariance book.

        Notes
        -----
        Reading this stored field does not raise.
        """
        ...

    @property
    def budget(self) -> RiskBudgetResult | None:
        """
        Budget evaluation of the decomposition.

        Returns
        -------
        RiskBudgetResult | None
            The per-position budget comparison, or ``None`` when the request had
            no budget.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def stress(self) -> StressAttribution | None:
        """
        Tail stress attribution of a historical source's scenario P&L.

        Returns
        -------
        StressAttribution | None
            The tail attribution, or ``None`` for a parametric source.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON with the canonical field names.

        Returns
        -------
        str
            JSON object with ``decomposition``, ``budget`` and ``stress``.

        Notes
        -----
        Does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PositionRiskReport:
        """
        Deserialize from the JSON produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON object with ``decomposition``, ``budget`` and ``stress``.

        Returns
        -------
        PositionRiskReport
            Reconstructed report.

        Raises
        ------
        ValueError
            If a field is malformed or position IDs disagree across the decomposition, budget and stress.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import PositionRiskReport, position_risk_report
        >>> source = {"kind": "parametric", "weights": [1.0], "covariance": [[0.04]]}
        >>> report = position_risk_report({
        ...     "horizon_years": 1.0,
        ...     "units": "USD",
        ...     "confidence": 0.95,
        ...     "position_ids": ["A"],
        ...     "source": source,
        ... })
        >>> PositionRiskReport.from_json(
        ...     report.to_json()
        ... ).decomposition.portfolio_var == report.decomposition.portfolio_var
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...

def position_risk_report(request: PositionRiskRequest | dict[str, Any]) -> PositionRiskReport:
    """
    Decompose position VaR/ES from a parametric or historical source, with an
    optional risk budget and, for scenario P&L, the tail stress attribution.

    Parameters
    ----------
    request : PositionRiskRequest | dict[str, Any]
        ``PositionRiskRequest`` as a dict with ``position_ids``, ``horizon_years``,
        ``units`` (currency or parametric "returns"),
        a required ``confidence`` (decimal strictly inside ``(0.5, 1)``), a ``source`` tagged by ``kind`` and an optional
        ``budget``. ``{"kind": "parametric", "weights", "covariance",
        "compute_incremental"}`` takes exposures in portfolio currency, an
        ``n x n`` covariance in position order and an incremental-VaR flag
        (default ``False``). At a zero horizon all covariances must be zero.
        The historical input ``{"kind": "historical", "pnls"}`` takes one row of
        scenario P&L per position, losses negative. ``budget`` is
        ``{"targets", "utilization_threshold"}``: target VaR shares by exact position ID
        summing to exactly one and a positive finite breach ratio.

    Returns
    -------
    PositionRiskReport
        The decomposition, the budget evaluation (``None`` without a budget)
        and the stress attribution (``None`` for a parametric source).

    Raises
    ------
    TypeError
        If a budget target key is not a string.
    ValueError
        If the request is malformed or has an unknown field or kind, the
        position IDs are blank or repeat, the source dimensions disagree, the covariance is
        invalid, too few scenarios resolve the tail, the confidence is outside
        ``(0.5, 1)``, or the budget is malformed.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import position_risk_report
    >>> source = {"kind": "parametric", "weights": [1.0, 2.0], "covariance": [[0.04, 0.0], [0.0, 0.01]]}
    >>> report = position_risk_report({
    ...     "horizon_years": 1.0,
    ...     "units": "USD",
    ...     "confidence": 0.95,
    ...     "position_ids": ["A", "B"],
    ...     "source": source,
    ... })
    >>> assert abs(report.decomposition.portfolio_var + 0.4652348614706693) < 1e-10
    """
    ...
