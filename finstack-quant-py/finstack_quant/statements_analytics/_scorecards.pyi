"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/scorecards.rs``."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.rating_scales import RatingScaleEntry, RatingScaleRegistry
from finstack_quant.core.table import ArrowTable
from finstack_quant.statements import FinancialModelSpec, StatementResult

class ScorecardMetric:
    """
    Define one weighted metric in a credit-rating scorecard.

    Parameters
    ----------
    name : str
        Stable metric label used in scorecard reports and validation errors.
    formula : str
        Statement-model formula or node expression used to calculate the metric.
    weight : float
        Non-negative contribution weight for the composite rating; defaults to
        ``1.0`` before normalization across usable metrics.
    thresholds : Mapping[str, tuple[float, float]] or None
        Mapping that defines rating thresholds for the calculated metric;
        ``None`` means no thresholds.
    description : str or None
        Optional reader-facing explanation of the metric and its credit meaning.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import ScorecardMetric
    >>> metric = ScorecardMetric("leverage", "total_debt / ebitda", weight=0.5)
    >>> (metric.name, metric.weight)
    ('leverage', 0.5)

    """

    def __init__(
        self,
        name: str,
        formula: str,
        weight: float = 1.0,
        thresholds: Mapping[str, tuple[float, float]] | None = None,
        description: str | None = None,
    ) -> None:
        """
        Define one weighted formula and its rating thresholds.

        Parameters
        ----------
        name : str
            Stable metric label used in reports and validation diagnostics.
        formula : str
            Statement formula or node expression evaluated for the metric.
        weight : float, default 1.0
            Non-negative contribution weight before normalization across usable metrics.
        thresholds : Mapping[str, tuple[float, float]] or None, default None
            Mapping of rating label to its lower and upper threshold pair.
            ``None`` means no thresholds.
        description : str or None, default None
            Optional reader-facing explanation of the metric's credit meaning.

        Raises
        ------
        ValueError
            If ``thresholds`` is malformed or does not map ratings to numeric ranges.

        """
        ...

    @property
    def name(self) -> str:
        """
        Metric name, used as the key in the report's metric scores.

        Returns
        -------
        str
            Metric name.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def formula(self) -> str:
        """
        DSL formula evaluated to produce the metric value.

        Returns
        -------
        str
            DSL formula for the metric.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def weight(self) -> float:
        """
        Weight of this metric in the overall score.

        Weights are relative and need not sum to 1; the report divides the included
        weight by the configured weight to report ``weight_coverage``.

        Returns
        -------
        float
            Relative weight of the metric in the overall score.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def description(self) -> str | None:
        """
        Optional human-readable description of the metric.

        Returns
        -------
        str or None
            Metric description, or ``None`` when unset.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def thresholds(self) -> dict[str, tuple[float, float]]:
        """
        Return a copy of the rating thresholds ordered by rating label.

        This property does not raise. Mutating the returned dictionary does
        not change the metric's stored thresholds.

        Returns
        -------
        dict[str, tuple[float, float]]
            Rating labels mapped to lower and upper bounds in the units of
            the metric formula; an empty dictionary when no bands are configured.
        """
        ...
    def to_json(self) -> str:
        """
        Serialize this object to canonical JSON.

        Returns
        -------
        str
            Canonical JSON representation of this `ScorecardMetric`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    @staticmethod
    def from_json(json: str) -> ScorecardMetric:
        """
        Deserialize one scorecard metric from canonical JSON.

        Parameters
        ----------
        json : str
            JSON payload containing metric formula, weight, and thresholds.

        Returns
        -------
        ScorecardMetric
            Validated `ScorecardMetric` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If ``json`` is malformed or violates this type's serialized schema.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ScorecardMetric
        >>> metric = ScorecardMetric("leverage", "total_debt / ebitda", weight=0.5)
        >>> ScorecardMetric.from_json(metric.to_json()).formula
        'total_debt / ebitda'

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

class ScorecardConfig:
    """
    Configuration for credit scorecard analysis.

    ``period`` optionally pins the rated period (e.g. ``"2025Q4"``); when
    ``None`` the scorecard rates the last actual period in the model if any
    exists, otherwise the last model period.

    Parameters
    ----------
    rating_scale : str
        Id of the scale, in the registry the extension is built with, used to
        interpret metric thresholds. Required: there is no default scale.
    metrics : list[ScorecardMetric]
        Weighted metric definitions used to calculate the composite rating.
    min_rating : str or None
        A complete rating below this floor fails the scorecard while retaining
        the grade for diagnostics. ``None`` imposes no floor.
    period : str or None
        Optional model period to rate; ``None`` chooses the latest available
        actual or model period.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import ScorecardConfig
    >>> config = ScorecardConfig("internal", period="2025Q1")
    >>> (config.rating_scale, config.period, config.metrics)
    ('internal', '2025Q1', [])

    """

    def __init__(
        self,
        rating_scale: str,
        metrics: list[ScorecardMetric] = ...,
        min_rating: str | None = None,
        period: str | None = None,
    ) -> None:
        """
        Configure rating scale, weighted metrics, and rated period selection.

        Parameters
        ----------
        rating_scale : str
            Id of the scale in the supplied registry; matched after trim and
            ASCII lowercasing.
        metrics : list[ScorecardMetric]
            Weighted metric definitions included in the composite rating.
        min_rating : str or None, default None
            A complete rating below this floor fails the scorecard. ``None``
            imposes no floor.
        period : str or None, default None
            Model period to rate; ``None`` selects the latest actual period,
            falling back to the last model period.

        Notes
        -----
        Construction does not raise; arguments are stored as supplied.
        """
        ...

    @property
    def rating_scale(self) -> str:
        """
        Id of the scale in the supplied registry.

        Returns
        -------
        str
            Rating scale identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def min_rating(self) -> str | None:
        """
        Minimum acceptable rating on ``rating_scale``, or ``None`` when the scorecard
        imposes no floor.

        Returns
        -------
        str or None
            Minimum acceptable rating, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def period(self) -> str | None:
        """
        Period to rate, as a period-id string (e.g. ``"2025Q4"``).

        ``None`` means the last actual period in the model if any exists, otherwise the
        last model period.

        Returns
        -------
        str or None
            Period-id string to rate, or ``None`` for the default period.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def metrics(self) -> list[ScorecardMetric]:
        """
        Metric definitions evaluated by the scorecard, in configured order.

        Returns
        -------
        list[ScorecardMetric]
            Metric definitions in configured order.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    def validate(self, registry: RatingScaleRegistry) -> None:
        """
        Validate this configuration against a registry without executing.

        Parameters
        ----------
        registry : RatingScaleRegistry
            Caller-supplied registry holding ``rating_scale``.

        Raises
        ------
        ValueError
            If the registry has no such scale, a threshold or minimum-rating
            label is unknown to the selected scale or repeats after trim and
            ASCII case folding, a weight is negative or non-finite, the total
            weight is implausible, or the period is not a valid period id.
        """
        ...
    def to_json(self) -> str:
        """
        Serialize this object to canonical JSON.

        Returns
        -------
        str
            Canonical JSON representation of this `ScorecardConfig`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    @staticmethod
    def from_json(json: str) -> ScorecardConfig:
        """
        Deserialize a credit-scorecard configuration from canonical JSON.

        Parameters
        ----------
        json : str
            JSON payload containing scale, metrics, period selection, and
            optional minimum-rating policy.

        Returns
        -------
        ScorecardConfig
            Validated `ScorecardConfig` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If ``json`` is malformed or violates this type's serialized schema.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ScorecardConfig
        >>> config = ScorecardConfig("agency_style", period="2025Q1")
        >>> ScorecardConfig.from_json(config.to_json()).period
        '2025Q1'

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

class ScorecardReport(_FactoryOnly):
    """
    Report produced by ``CreditScorecardExtension.execute``.

    ``data`` includes the rated ``period``, the ``partial`` flag, and
    ``weight_coverage`` alongside the per-metric scores and rating.

    With incomplete positive-weight evidence or a metric execution failure,
    status is ``"failed"`` and the
    ``rating`` and ``total_score`` data entries are ``None``; ``partial`` is true.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import ScorecardReport
    >>> report = ScorecardReport.from_json('{"status":"success","message":"Complete"}')
    >>> (report.status, report.message, report.errors)
    ('success', 'Complete', [])

    """

    @property
    def status(self) -> str:
        """
        Overall scorecard status after metric evaluation.

        Returns
        -------
        str
            Overall scorecard status after metric evaluation.

        Raises
        ------
        RuntimeError
            If the stored enum cannot be rendered as its canonical Rust wire label.
        """
        ...
    @property
    def message(self) -> str:
        """
        Human-readable summary of the run.

        Returns
        -------
        str
            Summary message for the run.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def warnings(self) -> list[str]:
        """
        Non-fatal warnings raised while scoring (e.g. an excluded metric).

        Returns
        -------
        list[str]
            Non-fatal warnings raised while scoring.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def errors(self) -> list[str]:
        """
        Per-metric failures. A non-empty list means ``status`` is ``"failed"``.

        Returns
        -------
        list[str]
            Per-metric failure messages.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def data(self) -> dict[str, Any]:
        """
        Return the structured report payload as a Python dictionary.

        The dictionary is reconstructed from canonical JSON, so mutations to
        it do not modify the report. An absent payload is an empty dictionary.

        Returns
        -------
        dict[str, Any]
            A copy of the scorecard payload with the rated ``period``, metric
            scores, rating, ``partial`` flag and ``weight_coverage``. Missing
            payload fields remain absent; JSON null values become ``None``.

        Raises
        ------
        ValueError
            If the payload cannot be converted through canonical JSON.
        """
        ...
    def to_json(self) -> str:
        """
        Serialize this object to canonical JSON.

        Returns
        -------
        str
            Canonical JSON representation of this `ScorecardReport`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    @staticmethod
    def from_json(json: str) -> ScorecardReport:
        """
        Deserialize a credit-scorecard report from canonical JSON.

        Parameters
        ----------
        json : str
            JSON payload returned by a scorecard extension execution.

        Returns
        -------
        ScorecardReport
            Validated `ScorecardReport` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If ``json`` is malformed or violates this type's serialized schema.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ScorecardReport
        >>> ScorecardReport.from_json('{"status":"success","message":"Complete"}').status
        'success'

        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the report header as a single-row ``ArrowTable``.

        Columns: ``status``, ``message``, ``rating``, ``rating_scale``,
        ``period``, ``total_score``, ``partial``, ``weight_coverage``,
        ``warning_count``, ``error_count``.

        ``period`` is the rated period-id string. ``weight_coverage`` is a
        decimal fraction in ``[0, 1]``: the included metric weight over the
        configured metric weight, so ``0.8`` means a fifth of the configured
        weight was excluded. ``partial`` is ``True`` when any metric was
        excluded or errored. Fields absent from the report payload are null.
        Per-metric detail lives in :meth:`to_metric_scores_table`.

        Returns
        -------
        ArrowTable
            One row describing the scorecard run.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        RuntimeError
            If the report status cannot be rendered as its canonical Rust wire label.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the report header as a single-row pandas ``DataFrame``.

        Columns match :meth:`to_arrow`. Fields absent from the report payload
        are ``None``. Per-metric detail lives in :meth:`to_metric_scores_table`.

        Returns
        -------
        pandas.DataFrame
            One row describing the scorecard run.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be represented as a pandas DataFrame.
        RuntimeError
            If the report status cannot be rendered as its canonical Rust wire label.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the report header as a single-row Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            One row describing the scorecard run.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be represented as a Polars DataFrame.
        RuntimeError
            If the report status cannot be rendered as its canonical Rust wire label.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the report header as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row describing the scorecard run.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the result cannot be represented as a PyArrow table.
        RuntimeError
            If the report status cannot be rendered as its canonical Rust wire label.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_metric_scores_table(self) -> ArrowTable:
        """
        Export the per-metric scores as an ``ArrowTable``.

        Columns: ``metric``, ``value``, ``score``, ``weight``,
        ``weighted_score``. One row per scored metric, in configured order; a
        report with no scored metrics still carries the full column schema.

        ``value`` is the metric's evaluated value in its own units, ``score``
        its mapped rating score, ``weight`` the configured weight, and
        ``weighted_score`` is ``score * weight``. Metrics that errored or were
        excluded do not appear here - see ``errors`` and ``weight_coverage``.

        Returns
        -------
        ArrowTable
            One row per scored metric.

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
        """
        ...

class CreditScorecardExtension:
    """
    Credit scorecard extension for rating assignment and stress testing.

    The selected registry entry is resolved once at construction and kept
    as an immutable snapshot; threshold and minimum-rating labels are checked
    against it before any evaluation.

    Examples
    --------
    >>> from finstack_quant.core.rating_scales import (
    ...     RatingLevel,
    ...     RatingScaleEntry,
    ...     RatingScaleRegistry,
    ...     ScorecardScale,
    ... )
    >>> from finstack_quant.statements_analytics import ScorecardConfig, CreditScorecardExtension
    >>> scale = ScorecardScale("Internal", [RatingLevel("A", 90.0, 80.0), RatingLevel("B", 70.0, 0.0)])
    >>> registry = RatingScaleRegistry([RatingScaleEntry("internal", "credit policy 2026", scale)])
    >>> CreditScorecardExtension(ScorecardConfig("internal"), registry).rating_scale.source
    'credit policy 2026'

    """

    def __repr__(self) -> str:
        """Display the identifier of the resolved rating scale.

        Returns
        -------
        str
            A summary naming the extension and its scale.
        """
        ...

    def __init__(self, config: ScorecardConfig, registry: RatingScaleRegistry) -> None:
        """
        Create an extension on a scale of the supplied registry.

        Parameters
        ----------
        config : ScorecardConfig
            Rating scale id, weighted metrics, and period-selection policy to use.
        registry : RatingScaleRegistry
            Caller-supplied registry holding ``config.rating_scale``.

        Returns
        -------
        None

        Raises
        ------
        ValueError
            If ``ScorecardConfig.validate`` rejects *config* against *registry*.
        """
        ...
    @property
    def rating_scale(self) -> RatingScaleEntry:
        """
        Snapshot of the selected registry entry.

        Returns
        -------
        RatingScaleEntry
            The id, source and scale the extension was built on.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def config(self) -> ScorecardConfig:
        """
        Return the configuration this extension runs with.

        Returns
        -------
        ScorecardConfig
            The configuration supplied at construction.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    def execute(self, model: FinancialModelSpec, results: StatementResult) -> ScorecardReport:
        """
        Calculate a credit scorecard against evaluated statement results.

        Parameters
        ----------
        model : FinancialModelSpec
            Model specification used to resolve nodes.
        results : StatementResult
            Evaluated statement result to rate.

        Returns
        -------
        ScorecardReport
            Scorecard status, diagnostics, rating, and per-metric results for
            the supplied model evaluation.

        Raises
        ------
        ValueError
            If the scorecard configuration, model, or statement results are invalid.

        """
        ...

    ...
