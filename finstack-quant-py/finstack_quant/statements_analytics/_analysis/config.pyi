"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/analysis/config.rs``."""

from __future__ import annotations

from typing import Any, Literal
import pandas as pd
import polars as pl
from finstack_quant.core.table import ArrowTable
from finstack_quant.statements import StatementResult

class ParameterSpec:
    """
    One parameter to vary in a sensitivity run.

    Each perturbation replaces the node's value in ``period`` only; it does
    not re-anchor the node's forecast in later periods (see
    ``run_sensitivity``).

    The constructor stores the supplied values and does not raise.

    Parameters
    ----------
    node_id : str
        Node identifier to perturb.
    period : str
        Period-id string of the perturbed value (e.g. ``"2025Q2"``).
    base_value : float
        Unperturbed value, recorded for reference.
    perturbations : list[float]
        Absolute replacement values applied one at a time.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import ParameterSpec
    >>> ParameterSpec.with_percentages("revenue", "2025Q2", 100.0, [-10.0, 10.0]).perturbations
    [90.0, 110.00000000000001]
    """
    def __init__(self, node_id: str, period: str, base_value: float, perturbations: list[float]) -> None: ...
    @staticmethod
    def with_percentages(node_id: str, period: str, base_value: float, pct_range: list[float]) -> ParameterSpec:
        """
        Build a spec whose perturbations are ``base_value * (1 + pct / 100)``.

        Parameters
        ----------
        node_id : str
            Node identifier to perturb.
        period : str
            Period-id string of the perturbed value.
        base_value : float
            Finite, nonzero level in node units. Each run checks this value
            against the model's evaluated forecast cell.
        pct_range : list[float]
            Nonempty relative percentage moves. A move of ``10.0`` takes
            ``100`` to ``110`` and a decimal rate of ``0.05`` to ``0.055``.

        Returns
        -------
        ParameterSpec
            Single-cell shocks. The JSON form retains the original percentage range.

        Raises
        ------
        ValueError
            If ``period`` does not parse, ``base_value`` is zero, the range is
            empty, any input is non-finite, or a converted shock overflows.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ParameterSpec
        >>> ParameterSpec.with_percentages("revenue", "2025Q1", 100.0, [-0.1, 0.1]).perturbations
        [99.9, 100.1]
        """
    @staticmethod
    def forecast_path(
        node_id: str,
        mode: Literal["absolute", "additive", "multiplicative_pct"],
        perturbations: list[float],
    ) -> ParameterSpec:
        """
        Build a forecast-path parameter shocking every forecast period of ``node_id``.

        Parameters
        ----------
        node_id : str
            Statement node identifier whose forecast periods are shocked together.
        mode : Literal["absolute", "additive", "multiplicative_pct"]
            ``"absolute"`` sets every forecast period to the perturbation value;
            ``"additive"`` adds it to each baseline forecast period;
            ``"multiplicative_pct"`` scales baseline forecast periods by ``1 + pct / 100``.
        perturbations : list[float]
            Direct levels or changes in node units for absolute or additive
            mode. Adding ``0.01`` to a decimal rate adds one percentage point.
            In multiplicative mode ``10`` scales each level by ``1.10``.

        Returns
        -------
        ParameterSpec
            Path-wide sensitivity parameter specification.

        Raises
        ------
        ValueError
            If ``mode`` is not one of the supported path shock modes.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ParameterSpec
        >>> ParameterSpec.forecast_path("ebitda", "multiplicative_pct", [-10.0, 0.0, 10.0]).parameter_key
        'ebitda@forecast'
        """
    @staticmethod
    def curve_parallel_bp(
        curve_id: str,
        curve_kind: Literal["forward", "discount"],
        perturbations: list[float],
    ) -> ParameterSpec:
        """
        Build a parallel interest-rate curve shift parameter in basis points.

        Parameters
        ----------
        curve_id : str
            Identifier of the forward or discount curve in ``MarketContext``.
        curve_kind : Literal["forward", "discount"]
            Curve registry target (``"forward"`` or ``"discount"``).
        perturbations : list[float]
            Parallel shifts in basis points. A shift of ``100`` adds one
            percentage point (``0.01`` in decimal rate units).

        Returns
        -------
        ParameterSpec
            Curve-shock sensitivity parameter specification.

        Raises
        ------
        ValueError
            If ``curve_kind`` is not ``"forward"`` or ``"discount"``.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ParameterSpec
        >>> ParameterSpec.curve_parallel_bp("USD-SOFR-3M", "forward", [0.0, 200.0]).parameter_key
        'curve:forward:USD-SOFR-3M'
        """
    @property
    def node_id(self) -> str:
        """
        Node identifier (or curve identifier for ``curve_parallel_bp`` targets).

        This property does not raise.

        Returns
        -------
        str
            Node or curve identifier to perturb.
        """
    @property
    def period(self) -> str | None:
        """
        Period-id string for single-cell targets, or ``None`` for path/curve targets.

        This property does not raise.

        Returns
        -------
        str | None
            Period-id string of the perturbed cell, or ``None``.
        """
    @property
    def base_value(self) -> float:
        """
        Unperturbed value.

        This property does not raise.

        Returns
        -------
        float
            Unperturbed value.
        """
    @property
    def perturbations(self) -> list[float]:
        """
        Shock values applied one at a time.

        This property does not raise.

        Returns
        -------
        list[float]
            Absolute levels for cells, including resolved percentage ranges.
            Forecast paths retain the mode's units and curves retain basis points.
        """
    @property
    def parameter_key(self) -> str:
        """
        Canonical parameter key recorded in ``SensitivityResult`` and tornado entries.

        This property does not raise.

        Returns
        -------
        str
            ``"{node}@{period}"``, ``"{node}@forecast"``, or
            ``"curve:{curve_kind}:{curve_id}"``.
        """
    @property
    def target(self) -> dict[str, Any]:
        """
        Explicit tagged sensitivity target (``cell``, ``forecast_path``, or ``curve_parallel_bp``).

        Returns
        -------
        dict[str, Any]
            Serialized ``SensitivityTarget`` dictionary identifying the perturbed
            cell, forecast path, or market rate curve.

        Raises
        ------
        ValueError
            If the stored target cannot be serialized.
        """
    def to_json(self) -> str:
        """
        Serialize to canonical JSON.

        Returns
        -------
        str
            Canonical JSON encoding of this value, accepted by
            :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
    @staticmethod
    def from_json(json: str) -> ParameterSpec:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        ParameterSpec
            The value decoded from the supplied JSON document.

        Raises
        ------
        ValueError
            If ``json`` is invalid. Supply exactly one of ``perturbations``
            and ``pct_range``. The latter requires a single cell with a finite,
            nonzero ``base_value``.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ParameterSpec
        >>> ParameterSpec.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class SensitivityConfig:
    """
    Configuration for statement sensitivity analysis.

    Parameters
    ----------
    mode : str
        ``"diagonal"`` (one-at-a-time), ``"full_grid"`` or ``"tornado"``.
    parameters : list[ParameterSpec]
        Parameters to vary across scenarios.
    target_metrics : list[str]
        Node identifiers tracked across scenarios.

    Raises
    ------
    ValueError
        If ``mode`` is not one of ``"diagonal"``, ``"full_grid"``, or ``"tornado"``.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import ParameterSpec, SensitivityConfig
    >>> cfg = SensitivityConfig("diagonal", target_metrics=["profit"])
    >>> cfg.add_parameter(ParameterSpec.with_percentages("revenue", "2025Q2", 100.0, [-10.0, 10.0]))
    >>> cfg.parameters[0].perturbations
    [90.0, 110.00000000000001]
    """
    def __init__(
        self,
        mode: Literal["diagonal", "full_grid", "tornado"],
        parameters: list[ParameterSpec] = ...,
        target_metrics: list[str] = ...,
    ) -> None: ...
    def add_parameter(self, param: ParameterSpec) -> None:
        """Append a parameter specification to vary.

        Parameters
        ----------
        param : ParameterSpec
            Parameter specification defining the node, period, base value, and
            replacement perturbation values.

        Notes
        -----
        This mutator does not raise for a valid :class:`ParameterSpec`.
        """
    @property
    def parameters(self) -> list[ParameterSpec]:
        """
        Configured parameters in insertion order.

        This property does not raise.

        Returns
        -------
        list[ParameterSpec]
            Configured parameters in insertion order.
        """
    @staticmethod
    def from_json(json: str) -> SensitivityConfig:
        """
        Rebuild a ``SensitivityConfig`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        SensitivityConfig
            The value decoded from the supplied JSON document.

        Raises
        ------
        ValueError
            If ``json`` is malformed or is not a valid ``SensitivityConfig`` document.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import SensitivityConfig
        >>> SensitivityConfig.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """
    def to_json(self) -> str:
        """
        Serialize to canonical JSON.

        Returns
        -------
        str
            Canonical JSON encoding of this ``SensitivityConfig``, accepted by
            :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
    @property
    def mode(self) -> str:
        """
        Analysis mode: ``"diagonal"``, ``"full_grid"``, or ``"tornado"`` (the
        serde name, identical to ``to_json``).

        This property does not raise.

        Returns
        -------
        str
            Analysis mode: ``"diagonal"``, ``"full_grid"``, or ``"tornado"`` (the serde name, identical to ``to_json``).
        """
    @property
    def target_metrics(self) -> list[str]:
        """
        Node identifiers of the statement metrics tracked across scenarios.

        This property does not raise.

        Returns
        -------
        list[str]
            Node identifiers of the statement metrics tracked across scenarios.
        """
    @property
    def parameter_count(self) -> int:
        """
        Number of configured parameters (one `ParameterSpec` per entry).

        This property does not raise.

        Returns
        -------
        int
            Number of configured parameters (one `ParameterSpec` per entry).
        """

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class VarianceConfig:
    """
    Configuration for comparing two statement results.

    The constructor stores the supplied values and does not raise.

    Parameters
    ----------
    baseline_label : str
        Label reported for the baseline side of the comparison.
    comparison_label : str
        Label reported for the comparison side.
    metrics : list[str]
        Statement node ids compared, in report order.
    periods : list[str]
        Period ids (for example ``"2025Q1"``) the comparison covers.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import VarianceConfig
    >>> VarianceConfig.from_json("{")
    Traceback (most recent call last):
    ValueError: ...
    """
    def __init__(self, baseline_label: str, comparison_label: str, metrics: list[str], periods: list[str]) -> None: ...
    @staticmethod
    def from_json(json: str) -> VarianceConfig:
        """
        Rebuild a ``VarianceConfig`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        VarianceConfig
            The value decoded from the supplied JSON document.

        Raises
        ------
        ValueError
            If ``json`` is malformed or is not a valid ``VarianceConfig`` document.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import VarianceConfig
        >>> VarianceConfig.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """
    def to_json(self) -> str:
        """
        Serialize to canonical JSON.

        Returns
        -------
        str
            Canonical JSON encoding of this ``VarianceConfig``, accepted by
            :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
    @property
    def baseline_label(self) -> str:
        """
        Label for the baseline scenario (e.g. ``"management_case"``).

        This property does not raise.

        Returns
        -------
        str
            Label for the baseline scenario (e.g. ``"management_case"``).
        """
    @property
    def comparison_label(self) -> str:
        """
        Label for the comparison scenario (e.g. ``"bank_case"``).

        This property does not raise.

        Returns
        -------
        str
            Label for the comparison scenario (e.g. ``"bank_case"``).
        """
    @property
    def metrics(self) -> list[str]:
        """
        Node identifiers of the metrics compared between the two scenarios.

        This property does not raise.

        Returns
        -------
        list[str]
            Node identifiers of the metrics compared between the two scenarios.
        """
    @property
    def periods(self) -> list[str]:
        """
        Periods to compare, as period-id strings (e.g. ``"2025Q1"``).

        This property does not raise.

        Returns
        -------
        list[str]
            Periods to compare, as period-id strings (e.g. ``"2025Q1"``).
        """

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class ScenarioSet:
    """
    Named scenario definitions for statement-model evaluation.

    Parameters
    ----------
    scenarios : dict[str, dict[str, float | Money | dict[str, float | Money] | ForecastSpec]]
        Scenario name to overrides. Each override value is a model-wide value
        applied to every forecast period (``{"revenue": 90.0}``), a
        ``{period: value}`` dict applied to the named forecast periods only
        (``{"growth": {"2025Q3": 0.02}}``), or a ``ForecastSpec`` that
        replaces the node's forecast (``{"revenue": ForecastSpec.growth(0.02)}``):
        its method and every parameter, such as curves, seeds and
        volatilities. Per-period values win over a model-wide value for that
        period, and explicit values win over the forecast. Across a parent
        chain the child's forecast replaces the parent's for the same node.
    parents : dict[str, str] | None
        Optional scenario name to parent scenario name for inheritance.
    market_shocks : dict[str, list[dict[str, Any]]] | None
        Optional scenario name to list of ``MarketRateShock`` dicts
        (``{"curve_id": str, "curve_kind": "forward" | "discount", "shift_bp": float}``)
        applied to ``MarketContext`` when evaluating that scenario (inherited
        and overridden by ``(curve_kind, curve_id)`` along parent chains).

    Raises
    ------
    ValueError
        If a scenario override, parent mapping, or market shock list is malformed
        or references an unknown scenario.

    Examples
    --------
    >>> from finstack_quant.statements import ForecastSpec
    >>> from finstack_quant.statements_analytics import ScenarioSet
    >>> ScenarioSet({"base": {}, "down": {"revenue": {"2025Q2": 90.0}}}, parents={"down": "base"}).names
    ['base', 'down']
    >>> ScenarioSet({"slow": {"revenue": ForecastSpec.growth(0.01)}}).names
    ['slow']
    """
    def __init__(self, scenarios: Any, parents: Any | None = None, market_shocks: Any | None = None) -> None: ...
    @staticmethod
    def from_json(json: str) -> ScenarioSet:
        """
        Rebuild a ``ScenarioSet`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        ScenarioSet
            The value decoded from the supplied JSON document.

        Raises
        ------
        ValueError
            If ``json`` is malformed or is not a valid ``ScenarioSet`` document.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ScenarioSet
        >>> ScenarioSet.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """
    def to_json(self) -> str:
        """
        Serialize to canonical JSON.

        Returns
        -------
        str
            Canonical JSON encoding of this ``ScenarioSet``, accepted by
            :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
    @property
    def names(self) -> list[str]:
        """
        Scenario names in definition (insertion) order.

        This property does not raise.

        Returns
        -------
        list[str]
            Scenario names in definition (insertion) order.
        """
    def trace(self, scenario: str) -> list[str]:
        """Resolve a scenario's inheritance lineage, root-first.

        Parameters
        ----------
        scenario : str
            Name of the scenario to trace.

        Returns
        -------
        list[str]
            Scenario names from the root ancestor through to `scenario`.

        Raises
        ------
        ValueError
            If the scenario is unknown or its parent chain contains a cycle.
        """

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
