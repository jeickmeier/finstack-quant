"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/analysis/runners.rs``."""

from __future__ import annotations

from datetime import date
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.statements import FinancialModelSpec, StatementResult
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable, LabeledSeries
from finstack_quant.statements_analytics._analysis.results import (
    BridgeChart,
    ScenarioDiff,
    ScenarioResults,
    SensitivityResult,
    TornadoEntry,
    VarianceReport,
)
from finstack_quant.statements_analytics._analysis.config import ScenarioSet, SensitivityConfig, VarianceConfig
from finstack_quant._wire.statements_analytics import GoalSeekDriver, GoalSeekSearch, GoalSeekTarget

def run_sensitivity(
    model: FinancialModelSpec,
    config: SensitivityConfig,
    market: MarketContext | None = None,
    as_of: date | str | None = None,
    observation_cutoff: date | str | None = None,
) -> SensitivityResult:
    """Run sensitivity analysis on a financial model with optional market context.

    Supports single-cell perturbations, forecast-path shocks
    (:meth:`ParameterSpec.forecast_path`), and parallel interest-rate curve shifts
    (:meth:`ParameterSpec.curve_parallel_bp`). Supply ``market``, ``as_of``, and
    ``observation_cutoff`` together whenever capital-structure instruments or
    rate-curve shocks require market data.

    Parameters
    ----------
    model : FinancialModelSpec
        A ``FinancialModelSpec``.
    config : SensitivityConfig
        The sensitivity mode, parameters, and target metrics.
    market : MarketContext or None, default None
        Optional curves, fixings, and FX context shared across scenarios (required
        for ``curve_parallel_bp`` parameters and floating-rate debt).
    as_of : date, str or None, default None
        Optional capital-structure pricing date (ISO YYYY-MM-DD when string).
    observation_cutoff : date, str or None, default None
        Optional observation cutoff date or ``"full_snapshot"``.

    Returns
    -------
    SensitivityResult
        Typed sensitivity result with per-scenario outputs, ``baseline`` and
        DataFrame exits.

    Raises
    ------
    ValueError
        If the configuration is malformed, optional context inputs are only partly
        supplied, a ``curve_parallel_bp`` shock lacks ``market``, parameters
        duplicate or contain non-finite values, a percentage range's base
        differs from the evaluated forecast cell, or evaluation fails.
    KeyError
        If model evaluation cannot find required market data or a formula reference.

    Examples
    --------
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import ParameterSpec, SensitivityConfig, run_sensitivity
    >>> b = ModelBuilder("m")
    >>> _ = b.periods("2025Q1..Q2", None)
    >>> _ = b.value("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
    >>> _ = b.compute("profit", "revenue * 0.5")
    >>> cfg = SensitivityConfig(
    ...     "diagonal", [ParameterSpec.with_percentages("revenue", "2025Q2", 110.0, [-10.0, 10.0])], ["profit"]
    ... )
    >>> len(run_sensitivity(b.build(), cfg))
    2
    """

def generate_tornado_entries(result: SensitivityResult, metric_node: str, period: str) -> list[TornadoEntry] | None:
    """Generate tornado chart entries for a sensitivity result.

    Parameters
    ----------
    result : SensitivityResult
        The sensitivity result.
    metric_node : str
        Node to extract tornado entries for.
    period : str
        Period at which the metric is read in the baseline and every scenario
        (e.g. ``"2025Q4"``). Required: a shock replaces one forecast cell, so
        the metric moves only in the shocked period and in later periods whose
        formulas read it.

    Returns
    -------
    list[TornadoEntry] or None
        Typed entries sorted by descending absolute swing, with parameter IDs
        preserving the perturbed ``node@period`` key; ``None`` for a full-grid
        run, whose scenarios combine parameters and cannot be ranked.

    Raises
    ------
    ValueError
        If ``period`` does not parse, a
        one-at-a-time run's scenario does not contain exactly one perturbed
        parameter, its unperturbed baseline is absent, the target metric/period
        is missing, or a metric value or impact is non-finite.

    Examples
    --------
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import (
    ...     ParameterSpec,
    ...     SensitivityConfig,
    ...     generate_tornado_entries,
    ...     run_sensitivity,
    ... )
    >>> b = ModelBuilder("m")
    >>> _ = b.periods("2025Q1..Q2", None)
    >>> _ = b.value("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
    >>> _ = b.compute("profit", "revenue * 0.5")
    >>> cfg = SensitivityConfig(
    ...     "diagonal", [ParameterSpec.with_percentages("revenue", "2025Q2", 110.0, [-10.0, 10.0])], ["profit"]
    ... )
    >>> entries = generate_tornado_entries(run_sensitivity(b.build(), cfg), "profit", "2025Q2")
    >>> [entry.parameter_id for entry in entries]
    ['revenue@2025Q2']
    """

def run_variance(base: StatementResult, comparison: StatementResult, config: VarianceConfig) -> VarianceReport:
    """Run variance analysis comparing two statement results.

    Parameters
    ----------
    base : StatementResult
        A ``StatementResult``.
    comparison : StatementResult
        A ``StatementResult``.
    config : VarianceConfig
        The configuration.

    Returns
    -------
    VarianceReport
        Per-metric, per-period variance rows.

    Raises
    ------
    ValueError
        If the configuration is malformed.
    KeyError
        If a configured metric is missing at a configured period.

    Examples
    --------
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import VarianceConfig, run_variance
    >>> def results(revenue):
    ...     b = ModelBuilder("m")
    ...     _ = b.periods("2025Q1..Q1", None)
    ...     _ = b.value("revenue", [("2025Q1", revenue)])
    ...     _ = b.compute("profit", "revenue * 0.5")
    ...     return Evaluator().evaluate(b.build())
    >>> cfg = VarianceConfig("base", "actual", ["profit"], ["2025Q1"])
    >>> run_variance(results(100.0), results(120.0), cfg).rows[0].abs_var
    10.0
    """

def evaluate_scenario_set(
    model: FinancialModelSpec,
    scenario_set: ScenarioSet,
    market: MarketContext | None = None,
    as_of: date | str | None = None,
    observation_cutoff: date | str | None = None,
) -> ScenarioResults:
    """Evaluate each scenario against the same model and observation context.

    Without a supplied context, capital-structure instruments use an empty
    market and the first model period's start as the pricing date, and all
    observations remain visible. To supply a different context, give
    ``market``, ``as_of``, and ``observation_cutoff`` together.

    Parameters
    ----------
    model : FinancialModelSpec
        Baseline model to which each scenario applies its overrides.
    scenario_set : ScenarioSet
        Named scenarios with overrides and optional parent scenarios.
    market : MarketContext or None
        Curves, fixings and FX used to price capital-structure instruments.
    as_of : date, str or None
        Pricing date shared by each scenario. Text uses ISO YYYY-MM-DD.
    observation_cutoff : date, str or None
        Use ``"full_snapshot"`` to read every observation. A date or ISO date
        string reads observations published through that date, inclusive.
        A dated cutoff requires a source snapshot and publication dates
        for actual observations. Undated forecast assumptions stay visible.

    Returns
    -------
    ScenarioResults
        Evaluated statement results keyed by scenario name.

    Raises
    ------
    ValueError
        If the three optional context inputs are only partly supplied,
        a date string or scenario is invalid, a dated cutoff lacks
        provenance, or a statement evaluation fails.
    TypeError
        If a supplied date has an unsupported type.
    KeyError
        If an override names an unknown node, or market data is missing.
    RuntimeError
        If capital-structure cashflow generation or the waterfall fails.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import ScenarioSet, evaluate_scenario_set
    >>> b = ModelBuilder("m")
    >>> _ = b.periods("2025Q1..Q2", None)
    >>> _ = b.value("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
    >>> model = b.build()
    >>> scenarios = ScenarioSet({"base": {}, "down": {"revenue": 90.0}})
    >>> evaluate_scenario_set(model, scenarios).names
    ['base', 'down']
    >>> evaluate_scenario_set(model, scenarios, MarketContext(), "2025-01-01", "full_snapshot").names
    ['base', 'down']
    """

def scenario_diff(
    results: ScenarioResults,
    baseline: str,
    comparison: str,
    metrics: list[str],
    periods: list[str],
) -> ScenarioDiff:
    """Compare two evaluated scenarios metric-by-metric.

    Parameters
    ----------
    results : ScenarioResults
        Evaluated statements keyed by scenario name, from ``evaluate_scenario_set``.
    baseline : str
        Name of the scenario to treat as the baseline.
    comparison : str
        Name of the scenario to compare against the baseline.
    metrics : list[str]
        Node identifiers to compare. Must be non-empty.
    periods : list[str]
        Period identifiers (e.g. ``"2025Q1"``). Must be non-empty.

    Returns
    -------
    ScenarioDiff
        Baseline and comparison names alongside the variance report.

    Raises
    ------
    ValueError
        If ``metrics`` or ``periods`` is empty, a scenario name is unknown, or
        a period fails to parse.
    KeyError
        If a metric is missing at a period in either scenario.

    Examples
    --------
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import ScenarioSet, evaluate_scenario_set, scenario_diff
    >>> b = ModelBuilder("m")
    >>> _ = b.periods("2025Q1..Q1", None)
    >>> _ = b.value("revenue", [("2025Q1", 100.0)])
    >>> _ = b.compute("profit", "revenue * 0.5")
    >>> scenarios = ScenarioSet({"base": {}, "down": {"revenue": 90.0}})
    >>> results = evaluate_scenario_set(b.build(), scenarios)
    >>> scenario_diff(results, "base", "down", ["profit"], ["2025Q1"]).variance.rows[0].abs_var
    -5.0
    """

def variance_bridge(
    base: StatementResult,
    comparison: StatementResult,
    target_metric: str,
    period: str,
    drivers: list[str],
    baseline_label: str,
    comparison_label: str,
) -> BridgeChart:
    """Decompose a metric's scenario variance across named drivers.

    Driver contributions are raw deltas in *driver* units rather than
    sensitivities of the target metric, so they generally do not sum to the
    target variance. The gap is reported in ``BridgeChart.unexplained``.

    Parameters
    ----------
    base : StatementResult
        Baseline evaluated statement result.
    comparison : StatementResult
        Comparison evaluated statement result.
    target_metric : str
        Node identifier whose variance is being explained.
    period : str
        Period identifier (e.g. ``"2025Q4"``).
    drivers : list[str]
        Node identifiers treated as explanatory drivers.
    baseline_label : str
        Display label for the baseline column.
    comparison_label : str
        Display label for the comparison column.

    Returns
    -------
    BridgeChart
        Ordered driver contributions plus the unexplained residual.

    Raises
    ------
    ValueError
        If the period fails to parse.
    KeyError
        If the target or any driver is missing from either result at ``period``.

    Examples
    --------
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import variance_bridge
    >>> def results(revenue):
    ...     b = ModelBuilder("m")
    ...     _ = b.periods("2025Q1..Q1", None)
    ...     _ = b.value("revenue", [("2025Q1", revenue)])
    ...     _ = b.compute("profit", "revenue * 0.5")
    ...     return Evaluator().evaluate(b.build())
    >>> chart = variance_bridge(results(100.0), results(120.0), "profit", "2025Q1", ["revenue"], "base", "actual")
    >>> [(step.driver, step.contribution) for step in chart.steps], chart.unexplained
    ([('revenue', 20.0)], -10.0)
    """

class ForecastMetrics(_FactoryOnly):
    """Forecast accuracy metrics (MAE, MAPE, sMAPE, RMSE).

    Examples
    --------
    >>> from finstack_quant.statements_analytics import backtest_forecast
    >>> metrics = backtest_forecast([100.0, 110.0], [98.0, 112.0])
    >>> metrics.n, metrics.mae
    (2, 2.0)
    """
    @property
    def mae(self) -> float:
        """
        Mean absolute error in data units.

        This property does not raise.

        Returns
        -------
        float
            Mean absolute error in data units.
        """
    @property
    def mape(self) -> float | None:
        """
        Mean absolute percentage error in percent (``5.0`` = 5%).

        This property does not raise.

        Returns
        -------
        float | None
            Percentage error, excluding absolute actuals below ``1e-10``;
            ``None`` when no actual contributes to MAPE.
        """
    @property
    def mape_effective_n(self) -> int:
        """
        Number of observations with a non-zero actual used by ``mape``.

        This property does not raise.

        Returns
        -------
        int
            Number of observations with a non-zero actual used by ``mape``.
        """
    @property
    def smape(self) -> float | None:
        """
        Symmetric MAPE in percent.

        This property does not raise.

        Returns
        -------
        float | None
            Symmetric MAPE in percent, or ``None`` when every denominator
            ``(abs(actual) + abs(forecast)) / 2`` is below ``1e-10``.
        """
    @property
    def rmse(self) -> float:
        """
        Root mean squared error in data units.

        This property does not raise.

        Returns
        -------
        float
            Root mean squared error in data units.
        """
    @property
    def n(self) -> int:
        """
        Number of observations.

        This property does not raise.

        Returns
        -------
        int
            Number of observations.
        """
    def summary(self) -> str:
        """
        One-line human-readable summary (Rust ``ForecastMetrics::summary``).

        This method reads already-computed state and does not raise.

        Returns
        -------
        str
            One-line human-readable summary (Rust ``ForecastMetrics::summary``).
        """
    def to_series(self) -> LabeledSeries:
        """
        Export as a ``LabeledSeries`` indexed by metric name.

        Index: ``mae``, ``mape``, ``mape_effective_n``, ``smape``, ``rmse``,
        ``n``; counts are represented as floats and unavailable percentages
        become null (``NaN`` in ``to_pandas()``).

        Returns
        -------
        LabeledSeries
            Metrics indexed by name, with counts as floats and unavailable
            percentages represented as null.

        Raises
        ------
        ValueError
            If the series cannot be constructed.
        """
    def to_json(self) -> str:
        """
        Serialize to canonical JSON.

        MAPE and sMAPE are percentage numbers (``5.0`` means 5%). Each is
        ``null`` when no observation contributes to its denominator.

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
    def from_json(json: str) -> ForecastMetrics:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        ForecastMetrics
            The value decoded from the supplied JSON document.

        Raises
        ------
        ValueError
            If ``json`` is not a valid ``ForecastMetrics`` document.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ForecastMetrics
        >>> ForecastMetrics.from_json("{")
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

def backtest_forecast(actual: list[float], forecast: list[float]) -> ForecastMetrics:
    """Compute forecast accuracy metrics (MAE, MAPE, sMAPE, RMSE).

    Parameters
    ----------
    actual : list[float]
        Finite observed values in consistent units; negative values are accepted.
    forecast : list[float]
        Finite forecast values in the same units and aligned with ``actual``.

    Returns
    -------
    ForecastMetrics
        Typed metrics with ``summary()`` and ``to_series()``. ``mape`` and
        ``smape`` are ``None`` when no denominator contributes; JSON emits ``null``.

    Raises
    ------
    ValueError
        If the sequences are empty, of different lengths, contain a non-finite
        value, or metric arithmetic overflows.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import backtest_forecast
    >>> backtest_forecast([1.0, 2.0], [1.0, 2.5]).n
    2
    """

class GoalSeekSpec:
    """Elect a driver (single cell, forecast path, or parallel rate shift), target (cell or horizon min/max), and bounded root search.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import GoalSeekSpec
    >>> spec = GoalSeekSpec(
    ...     driver={"kind": "cell", "node": "revenue", "period": "2025Q1"},
    ...     target={"kind": "cell", "node": "profit", "period": "2025Q1"},
    ...     target_value=60.0,
    ...     target_tolerance=1e-9,
    ...     driver_tolerance=1e-12,
    ...     max_iterations=100,
    ...     search={"kind": "bracket", "lower": 0.0, "upper": 200.0},
    ...     as_of="2024-12-31",
    ...     observed_through="2024-12-31",
    ...     update_model=True,
    ... )
    >>> isinstance(spec, GoalSeekSpec)
    True
    """

    def __init__(
        self,
        *,
        driver: GoalSeekDriver,
        target: GoalSeekTarget,
        target_value: Money | float,
        target_tolerance: Money | float,
        driver_tolerance: float,
        max_iterations: int,
        search: GoalSeekSearch,
        as_of: date | str,
        observed_through: date | str,
        update_model: bool,
    ) -> None:
        """Validate and assemble the complete point-in-time solve request.

        Parameters
        ----------
        driver : GoalSeekDriver
            Tagged driver: ``{"kind": "cell", "node": ..., "period": ...}``,
            ``{"kind": "forecast_path", "node": ..., "mode": ...}``, or
            ``{"kind": "curve_parallel_bp", "curve_id": ..., "curve_kind": ...}``.
        target : GoalSeekTarget
            Tagged target: ``{"kind": "cell", "node": ..., "period": ...}`` or
            ``{"kind": "horizon_extreme", "node": ..., "periods": [...], "extreme": "min" | "max"}``.
        target_value : Money or float
            Requested outcome in exactly the target cell's units.
        target_tolerance : Money or float
            Nonnegative absolute residual allowance, in exactly the target's units.
        driver_tolerance : float
            Positive numerical root tolerance in represented driver units.
        max_iterations : int
            Positive number of allowed root iterations after locating a bracket.
        search : GoalSeekSearch
            Explicit finite increasing bracket, or bounded expansion with a starting
            driver, positive initial half-width and maximum number of expansions.
        as_of : date or str
            Held market pricing date for every trial and the final verification.
        observed_through : date or str
            Inclusive publication cutoff on or before as_of.
        update_model : bool
            Return the verified model copy with its solved assumption installed.

        Raises
        ------
        ValueError
            If dates, search limits, tolerances or any required key are invalid.
        """
        ...

    def to_json(self) -> str:
        """Serialize this GoalSeekSpec to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> GoalSeekSpec:
        """Read a GoalSeekSpec from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        GoalSeekSpec
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the GoalSeekSpec contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import GoalSeekSpec
        >>> try:
        ...     GoalSeekSpec.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def driver_tolerance(self) -> float:
        """Return the absolute numerical tolerance in driver units.

        Reading this property never raises.

        Returns
        -------
        float
            A positive absolute solve tolerance expressed in the driver's units.
        """
        ...

    @property
    def max_iterations(self) -> int:
        """Return the iteration limit following bracket construction.

        Reading this property never raises.

        Returns
        -------
        int
            The maximum number of iterations for the root solver after bracketing.
        """
        ...

    @property
    def update_model(self) -> bool:
        """Return whether to retain the trial model with the solved driver installed.

        Reading this property never raises.

        Returns
        -------
        bool
            True includes the solved trial model in the result.
        """
        ...

    @property
    def driver(self) -> GoalSeekDriver:
        """Return the tagged driver specification (cell, forecast path, or curve shift).

        Returns
        -------
        GoalSeekDriver
            Wire record identifying the driver solved by Brent root-finding.

        Raises
        ------
        ValueError
            If a stored record cannot be serialized to its canonical wire form.
        """
        ...

    @property
    def target(self) -> GoalSeekTarget:
        """Return the tagged target specification (single cell or horizon extreme).

        Returns
        -------
        GoalSeekTarget
            Wire record identifying the target observation or horizon extreme matched.

        Raises
        ------
        ValueError
            If a stored record cannot be serialized to its canonical wire form.
        """
        ...

    @property
    def target_value(self) -> Money | float:
        """Return the requested outcome in the target observation's native units.

        Reading this property never raises.

        Returns
        -------
        Money | float
            The requested value as exact Money for a monetary target or as a float for a scalar
            target.
        """
        ...

    @property
    def target_tolerance(self) -> Money | float:
        """Return the absolute tolerance in the target observation's native units.

        Reading this property never raises.

        Returns
        -------
        Money | float
            The nonnegative permitted distance from the target, in its own currency or scalar
            units.
        """
        ...

    @property
    def search(self) -> GoalSeekSearch:
        """Return the admitted bracket or bounded search controls.

        Returns
        -------
        GoalSeekSearch
            A tagged record with the admissible bounds and any authored starting point and
            expansion budget.

        Raises
        ------
        ValueError
            If a stored record cannot be serialized to its canonical wire form.
        """
        ...

    @property
    def as_of(self) -> date:
        """Return the pricing date shared by all trial evaluations.

        Returns
        -------
        date
            The market pricing day shared by every trial and final evaluation.

        Raises
        ------
        ValueError
            If the stored date is outside the range of Python's calendar dates.
        """
        ...

    @property
    def observed_through(self) -> date:
        """Return the inclusive publication cutoff held fixed throughout the solve.

        Returns
        -------
        date
            The latest publication date of actual observations eligible for the solve.

        Raises
        ------
        ValueError
            If the stored date is outside the range of Python's calendar dates.
        """
        ...

class GoalSeekResult(_FactoryOnly):
    """Verified typed driver and fresh target evaluation on the elected cut.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import GoalSeekSpec
    >>> spec = GoalSeekSpec(
    ...     driver={"kind": "cell", "node": "revenue", "period": "2025Q1"},
    ...     target={"kind": "cell", "node": "profit", "period": "2025Q1"},
    ...     target_value=60.0,
    ...     target_tolerance=1e-9,
    ...     driver_tolerance=1e-12,
    ...     max_iterations=100,
    ...     search={"kind": "bracket", "lower": 0.0, "upper": 200.0},
    ...     as_of="2024-12-31",
    ...     observed_through="2024-12-31",
    ...     update_model=True,
    ... )
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import goal_seek
    >>> b = ModelBuilder("forecast").periods("2025Q1..Q1")
    >>> _ = b.source_snapshot("goal-example-forecast")
    >>> _ = b.value_scalar("revenue", {"2025Q1": 100.0})
    >>> _ = b.compute("profit", "revenue * 0.5")
    >>> result = goal_seek(b.build(), spec)
    >>> (result.solved_value, result.achieved_value)
    (120.0, 60.0)
    """

    @property
    def solved_value(self) -> float | Money:
        """Read the reported solved value.

        Returns
        -------
        float | Money
            Driver value selected by the solve in original driver units.

        Raises
        ------
        MemoryError
            If a Python representation cannot be allocated.
        """
        ...

    @property
    def target_value(self) -> float | Money:
        """Read the reported target value.

        Returns
        -------
        float | Money
            Authored target in the target cell’s units.

        Raises
        ------
        MemoryError
            If a Python representation cannot be allocated.
        """
        ...

    @property
    def achieved_value(self) -> float | Money:
        """Read the reported achieved value.

        Returns
        -------
        float | Money
            Target value observed in the fresh evaluation.

        Raises
        ------
        MemoryError
            If a Python representation cannot be allocated.
        """
        ...

    @property
    def residual(self) -> float | Money:
        """Read the reported residual.

        Returns
        -------
        float | Money
            Achieved less requested target, signed in target units.

        Raises
        ------
        MemoryError
            If a Python representation cannot be allocated.
        """
        ...

    @property
    def target_tolerance(self) -> float | Money:
        """Read the reported target tolerance.

        Returns
        -------
        float | Money
            Authored absolute residual tolerance in target units.

        Raises
        ------
        MemoryError
            If a Python representation cannot be allocated.
        """
        ...

    @property
    def driver_tolerance(self) -> float:
        """Read the reported driver tolerance.

        Returns
        -------
        float
            Positive numerical root tolerance in driver units.

        This property does not raise.
        """
        ...

    @property
    def evaluations(self) -> int:
        """Read the reported evaluations.

        Returns
        -------
        int
            Evaluation count including the fresh verification.

        This property does not raise.
        """
        ...

    @property
    def original_run(self) -> dict[str, object]:
        """Read the reported original run.

        Returns
        -------
        dict[str, object]
            Content and cutoff identity of the original evaluation.

        Raises
        ------
        ValueError
            If the stored provenance cannot be serialized.
        """
        ...

    @property
    def solved_run(self) -> dict[str, object]:
        """Read the reported solved run.

        Returns
        -------
        dict[str, object]
            Content and cutoff identity of the verified solved evaluation.

        Raises
        ------
        ValueError
            If the stored provenance cannot be serialized.
        """
        ...

    @property
    def market_hash(self) -> str:
        """Read the reported market hash.

        Returns
        -------
        str
            Canonical content identity of the held market inputs.

        This property does not raise.
        """
        ...

    @property
    def model(self) -> FinancialModelSpec | None:
        """Read the reported model.

        Returns
        -------
        FinancialModelSpec | None
            Verified copy with the solved assumption installed, or None when omitted.

        This property does not raise.
        """
        ...

    def to_json(self) -> str:
        """Serialize the verified result for wire interchange.

        Returns
        -------
        str
            Canonical JSON with typed driver, target and provenance.

        Raises
        ------
        ValueError
            If the result cannot be encoded.
        """
        ...

    @staticmethod
    def from_json(json: str) -> GoalSeekResult:
        """Read a canonical result and validate its embedded model, if present.

        Parameters
        ----------
        json : str
            Exact native goal-seek result document.

        Returns
        -------
        GoalSeekResult
            Decoded result with the same typed values and solved model.

        Raises
        ------
        ValueError
            If the wire values or embedded model are invalid.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import GoalSeekResult
        >>> GoalSeekResult.from_json("{}")
        Traceback (most recent call last):
        ValueError: ...
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support pickling through the canonical result document.

        Returns
        -------
        tuple
            Result loader and its serialized input.

        Raises
        ------
        ValueError
            If the result cannot be encoded.
        """
        ...

def goal_seek(
    model: FinancialModelSpec,
    spec: GoalSeekSpec,
    market: MarketContext | None = None,
) -> GoalSeekResult:
    """Find and verify an editable forecast assumption at fixed observation and market dates.

    Parameters
    ----------
    model : FinancialModelSpec
        Original model containing both the editable assumption and the target.
    spec : GoalSeekSpec
        Named driver and target, typed target amount, tolerances and explicit search bounds.
    market : MarketContext or None
        The held market inputs for linked financing. None uses an empty market.

    Returns
    -------
    GoalSeekResult
        Freshly verified typed outcome, signed target residual, audit provenance and
        the solved model copy when requested. The input model is immutable.

    Raises
    ------
    ValueError
        If the cells, dates, units, search domain or a trial evaluation are invalid,
        or if bracket search or verification cannot achieve the elected target tolerance.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import GoalSeekSpec
    >>> spec = GoalSeekSpec(
    ...     driver={"kind": "cell", "node": "revenue", "period": "2025Q1"},
    ...     target={"kind": "cell", "node": "profit", "period": "2025Q1"},
    ...     target_value=60.0,
    ...     target_tolerance=1e-9,
    ...     driver_tolerance=1e-12,
    ...     max_iterations=100,
    ...     search={"kind": "bracket", "lower": 0.0, "upper": 200.0},
    ...     as_of="2024-12-31",
    ...     observed_through="2024-12-31",
    ...     update_model=True,
    ... )
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import goal_seek
    >>> b = ModelBuilder("forecast").periods("2025Q1..Q1")
    >>> _ = b.source_snapshot("goal-example-forecast")
    >>> _ = b.value_scalar("revenue", {"2025Q1": 100.0})
    >>> _ = b.compute("profit", "revenue * 0.5")
    >>> result = goal_seek(b.build(), spec)
    >>> result.solved_value
    120.0
    """
    ...
