"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/covenants.rs``."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
import datetime as dt
from datetime import date
from typing import Any, Literal

import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.covenants import CovenantEngine, CovenantForecastConfig, FutureBreach
from finstack_quant.reporting.accessors import StatementCovenantAssessmentPlots
from finstack_quant.statements import FinancialModelSpec, StatementResult
from finstack_quant._wire.statements_analytics import (
    CovenantBridge,
    CovenantCushionBinding,
    CovenantObservationBinding,
    RunProvenance,
    StatementCovenantPeriod,
)

class StatementCovenantSpec:
    """Select effective covenant terms and qualified statement observations.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import StatementCovenantSpec
    >>> spec = StatementCovenantSpec(
    ...     scope="maintenance",
    ...     covenant_ids=["max_leverage"],
    ...     periods=["2025Q1"],
    ...     observed_through="2025-04-30",
    ...     bindings={"leverage": {"node": "net_leverage", "unit": {"kind": "ratio"}}},
    ... )
    """

    def __init__(
        self,
        *,
        scope: Literal["maintenance", "incurrence"],
        covenant_ids: Sequence[str],
        periods: Sequence[str],
        observed_through: date | str,
        bindings: Mapping[str, CovenantObservationBinding],
    ) -> None:
        """Name the exact tests, observation periods and dated evidence.

        Parameters
        ----------
        scope : str
            Contract test scope, either maintenance or incurrence.
        covenant_ids : Sequence[str]
            Unique covenant instance IDs in display order.
        periods : Sequence[str]
            Unique requested period IDs in model timeline order.
        observed_through : date or str
            Inclusive information cutoff, as a date or ISO YYYY-MM-DD.
        bindings : Mapping[str, CovenantObservationBinding]
            Metric IDs and exact statement nodes with ratio or ISO currency units.

        Raises
        ------
        ValueError
            If a date, period, scope or binding has an invalid representation.
        """
        ...

    def to_json(self) -> str:
        """Serialize this StatementCovenantSpec to its native JSON representation.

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
    def from_json(json: str) -> StatementCovenantSpec:
        """Read a StatementCovenantSpec from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        StatementCovenantSpec
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the StatementCovenantSpec contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import StatementCovenantSpec
        >>> try:
        ...     StatementCovenantSpec.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def scope(self) -> Literal["maintenance", "incurrence"]:
        """Return the contractual testing scope.

        Returns
        -------
        Literal['maintenance', 'incurrence']
            The wire label ``maintenance`` for recurring tests or ``incurrence`` for event-
            triggered tests.

        Raises
        ------
        ValueError
            If the stored variant cannot be represented by its canonical label.
        """
        ...

    @property
    def covenant_ids(self) -> list[str]:
        """Return the elected covenant IDs in their authored order.

        Reading this property never raises.

        Returns
        -------
        list[str]
            An ordered list of exact identifiers matched against the covenant engine.
        """
        ...

    @property
    def periods(self) -> list[str]:
        """Return the exact selected statement periods in order.

        Reading this property never raises.

        Returns
        -------
        list[str]
            The ordered fiscal or calendar period labels tested against the contractual terms.
        """
        ...

    @property
    def observed_through(self) -> date:
        """Return the inclusive publication cutoff used to admit observations.

        Returns
        -------
        date
            The inclusive date held fixed when verifying statement provenance.

        Raises
        ------
        ValueError
            If the stored date is outside the range of Python's calendar dates.
        """
        ...

    @property
    def bindings(self) -> dict[str, CovenantObservationBinding]:
        """Return the authored metric-to-node and unit bindings.

        Returns
        -------
        dict[str, CovenantObservationBinding]
            A mapping from contractual metric IDs to case-sensitive statement nodes and ratio or
            monetary units.

        Raises
        ------
        ValueError
            If a stored record cannot be serialized to its canonical wire form.
        """
        ...

class StatementCovenantAssessment(_FactoryOnly):
    """Covenant terms and available evidence for each elected period.

    Examples
    --------
    >>> from datetime import date
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantEngine, CovenantTemplate
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import StatementCovenantSpec
    >>> from finstack_quant.statements_analytics import assess_statement_covenants, forecast_statement_covenants
    >>> builder = ModelBuilder("borrower")
    >>> _ = builder.periods("2025Q1..Q2", None)
    >>> _ = builder.source_snapshot("approved-forecast")
    >>> _ = builder.value("ratio", [("2025Q1", 3.0), ("2025Q2", 5.0)])
    >>> _ = builder.value("ebitda", [("2025Q1", 100.0), ("2025Q2", 100.0)])
    >>> model = builder.build()
    >>> cutoff = date(2024, 12, 31)
    >>> results = Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    >>> t = lambda lbl: {
    ...     "label": lbl,
    ...     "scope": "incurrence",
    ...     "test_frequency": {"count": 3, "unit": "months"},
    ...     "is_active": True,
    ...     "cure_period_days": None,
    ...     "consequences": [],
    ... }
    >>> p = ConsequenceConflictPolicy(
    ...     rate_increase="max_rate",
    ...     cash_sweep="max_fraction",
    ...     cash_trap="max_fraction",
    ...     accelerate_maturity="earliest_date",
    ... )
    >>> tmpl = CovenantTemplate.cov_lite(
    ...     total_leverage={
    ...         "terms": t("max_total_leverage"),
    ...         "threshold": 4.0,
    ...         "metric_id": "total_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     senior_leverage={
    ...         "terms": t("max_senior_leverage"),
    ...         "threshold": 2.5,
    ...         "metric_id": "senior_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     negative_restriction={"terms": t("negative"), "description": "No liens"},
    ...     conflict_policy=p,
    ... )
    >>> engine = CovenantEngine.from_template(tmpl)
    >>> spec = StatementCovenantSpec(
    ...     scope="incurrence",
    ...     covenant_ids=["max_total_leverage"],
    ...     periods=["2025Q1", "2025Q2"],
    ...     observed_through=cutoff,
    ...     bindings={
    ...         "total_leverage": {"node": "ratio", "unit": {"kind": "ratio"}},
    ...         "ebitda": {"node": "ebitda", "unit": {"kind": "ratio"}},
    ...     },
    ... )
    >>> assessment = assess_statement_covenants(engine, model, results, spec)
    >>> assessment.to_pandas()["passed"].tolist()
    [True, False]
    """

    @property
    def plot(self) -> StatementCovenantAssessmentPlots:
        """
        Charts of this assessment.

        ``assessment.plot(covenant_id=...)`` tracks one covenant's headroom.
        See :class:`~finstack_quant.reporting.accessors.StatementCovenantAssessmentPlots`.

        Returns
        -------
        StatementCovenantAssessmentPlots
            Chart helper bound to this assessment.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def scope(self) -> Literal["maintenance", "incurrence"]:
        """Return the contractual testing scope evaluated in this assessment.

        Returns
        -------
        Literal['maintenance', 'incurrence']
            The wire label ``maintenance`` for recurring tests or
            ``incurrence`` for event-triggered tests.

        Raises
        ------
        ValueError
            If the stored variant cannot be represented by its canonical label.
        """
        ...

    @property
    def provenance(self) -> RunProvenance:
        """Return source identity and dates for the admitted statement evaluation.

        Returns
        -------
        RunProvenance
            Run identity, model and information cutoff used for the report.

        Raises
        ------
        ValueError
            If run metadata cannot be converted to Python.
        """
        ...

    @property
    def periods(self) -> list[StatementCovenantPeriod]:
        """Return dated covenant assessment evidence for every selected period.

        Returns
        -------
        list[StatementCovenantPeriod]
            Ordered period records containing reporting dates, observations,
            effective terms, and per-covenant outcomes (including
            ``"requires_external_assessment"`` for descriptive covenants).

        Raises
        ------
        ValueError
            If period assessment records cannot be converted to Python.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Return a row per period and covenant as an ``ArrowTable``.

        Returns
        -------
        ArrowTable
            One row per period and selected covenant, including ``state``
            (such as ``"requires_external_assessment"``), availability, and raw
            headroom.

        Raises
        ------
        ValueError
            If the table cannot be constructed.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Return a row per period and covenant, with nullable pass and raw headroom.

        Returns
        -------
        pd.DataFrame
            One row per period and selected covenant, including availability and raw headroom.

        Raises
        ------
        ImportError
            If ``pandas`` is unavailable.
        ValueError
            If the table cannot be constructed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Return a row per period and covenant as a Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            One row per period and selected covenant, including availability and raw headroom.

        Raises
        ------
        ImportError
            If ``polars`` is unavailable.
        ValueError
            If the table cannot be constructed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Return a row per period and covenant as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per period and selected covenant, including availability and raw headroom.

        Raises
        ------
        ImportError
            If ``pyarrow`` is unavailable.
        ValueError
            If the table cannot be constructed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """Return evidence and assessment states as JSON.

        Returns
        -------
        str
            Serialized run identity and dated observations, effective terms and reports.

        Raises
        ------
        ValueError
            If the result cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> StatementCovenantAssessment:
        """Rebuild the native StatementCovenantAssessment from its JSON record.

        Parameters
        ----------
        json : str
            JSON object with the dated evidence and fields of this record.

        Returns
        -------
        StatementCovenantAssessment
            Decoded native value.

        Raises
        ------
        ValueError
            If the JSON syntax or field values are invalid.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import StatementCovenantAssessment
        >>> try:
        ...     StatementCovenantAssessment.from_json("null")
        ... except ValueError:
        ...     print("A record is required")
        A record is required
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and native JSON arguments for pickle."""
        ...

class StatementCovenantForecast(_FactoryOnly):
    """Prospective breaches and their assessment coverage.

    Examples
    --------
    >>> from datetime import date
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.covenants import (
    ...     ConsequenceConflictPolicy,
    ...     CovenantEngine,
    ...     CovenantForecastConfig,
    ...     CovenantTemplate,
    ... )
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import StatementCovenantSpec
    >>> from finstack_quant.statements_analytics import assess_statement_covenants, forecast_statement_covenants
    >>> builder = ModelBuilder("borrower")
    >>> _ = builder.periods("2025Q1..Q2", None)
    >>> _ = builder.source_snapshot("approved-forecast")
    >>> _ = builder.value("ratio", [("2025Q1", 3.0), ("2025Q2", 5.0)])
    >>> _ = builder.value("ebitda", [("2025Q1", 100.0), ("2025Q2", 100.0)])
    >>> model = builder.build()
    >>> cutoff = date(2024, 12, 31)
    >>> results = Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    >>> t = lambda lbl: {
    ...     "label": lbl,
    ...     "scope": "incurrence",
    ...     "test_frequency": {"count": 3, "unit": "months"},
    ...     "is_active": True,
    ...     "cure_period_days": None,
    ...     "consequences": [],
    ... }
    >>> p = ConsequenceConflictPolicy(
    ...     rate_increase="max_rate",
    ...     cash_sweep="max_fraction",
    ...     cash_trap="max_fraction",
    ...     accelerate_maturity="earliest_date",
    ... )
    >>> tmpl = CovenantTemplate.cov_lite(
    ...     total_leverage={
    ...         "terms": t("max_total_leverage"),
    ...         "threshold": 4.0,
    ...         "metric_id": "total_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     senior_leverage={
    ...         "terms": t("max_senior_leverage"),
    ...         "threshold": 2.5,
    ...         "metric_id": "senior_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     negative_restriction={"terms": t("negative"), "description": "No liens"},
    ...     conflict_policy=p,
    ... )
    >>> engine = CovenantEngine.from_template(tmpl)
    >>> spec = StatementCovenantSpec(
    ...     scope="incurrence",
    ...     covenant_ids=["max_total_leverage"],
    ...     periods=["2025Q1", "2025Q2"],
    ...     observed_through=cutoff,
    ...     bindings={
    ...         "total_leverage": {"node": "ratio", "unit": {"kind": "ratio"}},
    ...         "ebitda": {"node": "ebitda", "unit": {"kind": "ratio"}},
    ...     },
    ... )
    >>> config = CovenantForecastConfig.deterministic("incurrence")
    >>> forecast = forecast_statement_covenants(engine, model, results, spec, config)
    >>> [breach.breach_date.isoformat() for breach in forecast.breaches]
    ['2025-06-30']
    """

    @property
    def config(self) -> CovenantForecastConfig:
        """Return the resolved forecast configuration used for this run.

        Returns
        -------
        CovenantForecastConfig
            Resolved configuration carrying scope, mode, and optional cutoff. Does not raise.
        """
        ...

    @property
    def sampling_meta(self) -> dict[str, Any] | None:
        """Return Monte Carlo sampling counts when run in Monte Carlo mode.

        Returns
        -------
        dict[str, Any] | None
            Sampling counts mapping, or ``None`` for deterministic/analytic runs.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def assessment(self) -> StatementCovenantAssessment:
        """Return all elected forecast observations, including missing evidence.

        This property does not raise.

        Returns
        -------
        StatementCovenantAssessment
            Dated coverage and evidence for every selected forecast period.
        """
        ...

    @property
    def breaches(self) -> list[FutureBreach]:
        """Return breach evidence sorted by observation date and then by covenant ID.

        This property does not raise.

        Returns
        -------
        list[FutureBreach]
            Projected breached tests sorted by reporting date and covenant ID.
        """
        ...

    @property
    def reference_date(self) -> date | None:
        """Return the explicit stochastic forecast anchor date, or ``None`` if deterministic.

        Returns
        -------
        date | None
            Anchor date for stochastic runs, or ``None`` in deterministic mode.

        Raises
        ------
        ValueError
            If the date falls outside the Python calendar range.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export the forecast breaches with ISO dates and nullable observations and headroom.

        Returns
        -------
        ArrowTable
            Arrow table in native row order.

        Raises
        ------
        ValueError
            If the export cannot be represented with the declared columns.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export the forecast breaches with ISO dates and nullable observations and headroom.

        Returns
        -------
        pd.DataFrame
            Pandas data frame in native row order.

        Raises
        ------
        ValueError
            If the export cannot be represented with the declared columns.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export the forecast breaches with ISO dates and nullable observations and headroom.

        Returns
        -------
        pl.DataFrame
            Polars data frame in native row order.

        Raises
        ------
        ValueError
            If the export cannot be represented with the declared columns.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export the forecast breaches with ISO dates and nullable observations and headroom.

        Returns
        -------
        Any
            Pyarrow table in native row order.

        Raises
        ------
        ValueError
            If the export cannot be represented with the declared columns.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """Serialize this StatementCovenantForecast to its native JSON representation.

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
    def from_json(json: str) -> StatementCovenantForecast:
        """Read a StatementCovenantForecast from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        StatementCovenantForecast
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the StatementCovenantForecast contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import StatementCovenantForecast
        >>> try:
        ...     StatementCovenantForecast.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

def assess_statement_covenants(
    engine: CovenantEngine,
    model: FinancialModelSpec,
    results: StatementResult,
    spec: StatementCovenantSpec,
) -> StatementCovenantAssessment:
    """Assess the selected historical and projected reporting dates.

    Parameters
    ----------
    engine : CovenantEngine
        Contract terms, windows, waiver dates and threshold schedule.
    model : FinancialModelSpec
        Statement model with its source and publication dates.
    results : StatementResult
        Statement run for the exact model and information cutoff.
    spec : StatementCovenantSpec
        Contract scope, test IDs, period IDs and typed named observations.

    Returns
    -------
    StatementCovenantAssessment
        Per-date statuses, available evidence and original-unit signed headroom.

    Raises
    ------
    ValueError
        If the model, result, scope, requested dates or typed bindings are invalid.
    KeyError
        If an explicitly requested covenant or period is unknown.

    Examples
    --------
    >>> from datetime import date
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantEngine, CovenantTemplate
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import StatementCovenantSpec
    >>> from finstack_quant.statements_analytics import assess_statement_covenants, forecast_statement_covenants
    >>> builder = ModelBuilder("borrower")
    >>> _ = builder.periods("2025Q1..Q2", None)
    >>> _ = builder.source_snapshot("approved-forecast")
    >>> _ = builder.value("ratio", [("2025Q1", 3.0), ("2025Q2", 5.0)])
    >>> _ = builder.value("ebitda", [("2025Q1", 100.0), ("2025Q2", 100.0)])
    >>> model = builder.build()
    >>> cutoff = date(2024, 12, 31)
    >>> results = Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    >>> t = lambda lbl: {
    ...     "label": lbl,
    ...     "scope": "incurrence",
    ...     "test_frequency": {"count": 3, "unit": "months"},
    ...     "is_active": True,
    ...     "cure_period_days": None,
    ...     "consequences": [],
    ... }
    >>> p = ConsequenceConflictPolicy(
    ...     rate_increase="max_rate",
    ...     cash_sweep="max_fraction",
    ...     cash_trap="max_fraction",
    ...     accelerate_maturity="earliest_date",
    ... )
    >>> tmpl = CovenantTemplate.cov_lite(
    ...     total_leverage={
    ...         "terms": t("max_total_leverage"),
    ...         "threshold": 4.0,
    ...         "metric_id": "total_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     senior_leverage={
    ...         "terms": t("max_senior_leverage"),
    ...         "threshold": 2.5,
    ...         "metric_id": "senior_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     negative_restriction={"terms": t("negative"), "description": "No liens"},
    ...     conflict_policy=p,
    ... )
    >>> engine = CovenantEngine.from_template(tmpl)
    >>> spec = StatementCovenantSpec(
    ...     scope="incurrence",
    ...     covenant_ids=["max_total_leverage"],
    ...     periods=["2025Q1", "2025Q2"],
    ...     observed_through=cutoff,
    ...     bindings={
    ...         "total_leverage": {"node": "ratio", "unit": {"kind": "ratio"}},
    ...         "ebitda": {"node": "ebitda", "unit": {"kind": "ratio"}},
    ...     },
    ... )
    >>> assessment = assess_statement_covenants(engine, model, results, spec)
    >>> assessment.to_pandas()["passed"].tolist()
    [True, False]
    """
    ...

def forecast_statement_covenants(
    engine: CovenantEngine,
    model: FinancialModelSpec,
    results: StatementResult,
    spec: StatementCovenantSpec,
    config: CovenantForecastConfig,
) -> StatementCovenantForecast:
    """Forecast breaches with explicit reporting coverage.

    Parameters
    ----------
    engine : CovenantEngine
        Contract terms, windows, waiver dates and threshold schedule.
    model : FinancialModelSpec
        Statement model with its source and publication dates.
    results : StatementResult
        Statement run for the exact model and information cutoff.
    spec : StatementCovenantSpec
        Contract scope, test IDs, forecast period IDs and typed named observations.
    config : CovenantForecastConfig
        Forecast policy with an explicit mode, matching scope, and stochastic cutoff/reference date when applicable.

    Returns
    -------
    StatementCovenantForecast
        Dated breach evidence and coverage across all selected forecast periods.

    Raises
    ------
    ValueError
        If the evidence, typed bindings, forecast parameters or dates are invalid.
    KeyError
        If an explicitly requested covenant or period is unknown.

    Examples
    --------
    >>> from datetime import date
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.covenants import (
    ...     ConsequenceConflictPolicy,
    ...     CovenantEngine,
    ...     CovenantForecastConfig,
    ...     CovenantTemplate,
    ... )
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import StatementCovenantSpec
    >>> from finstack_quant.statements_analytics import assess_statement_covenants, forecast_statement_covenants
    >>> builder = ModelBuilder("borrower")
    >>> _ = builder.periods("2025Q1..Q2", None)
    >>> _ = builder.source_snapshot("approved-forecast")
    >>> _ = builder.value("ratio", [("2025Q1", 3.0), ("2025Q2", 5.0)])
    >>> _ = builder.value("ebitda", [("2025Q1", 100.0), ("2025Q2", 100.0)])
    >>> model = builder.build()
    >>> cutoff = date(2024, 12, 31)
    >>> results = Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    >>> t = lambda lbl: {
    ...     "label": lbl,
    ...     "scope": "incurrence",
    ...     "test_frequency": {"count": 3, "unit": "months"},
    ...     "is_active": True,
    ...     "cure_period_days": None,
    ...     "consequences": [],
    ... }
    >>> p = ConsequenceConflictPolicy(
    ...     rate_increase="max_rate",
    ...     cash_sweep="max_fraction",
    ...     cash_trap="max_fraction",
    ...     accelerate_maturity="earliest_date",
    ... )
    >>> tmpl = CovenantTemplate.cov_lite(
    ...     total_leverage={
    ...         "terms": t("max_total_leverage"),
    ...         "threshold": 4.0,
    ...         "metric_id": "total_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     senior_leverage={
    ...         "terms": t("max_senior_leverage"),
    ...         "threshold": 2.5,
    ...         "metric_id": "senior_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     negative_restriction={"terms": t("negative"), "description": "No liens"},
    ...     conflict_policy=p,
    ... )
    >>> engine = CovenantEngine.from_template(tmpl)
    >>> spec = StatementCovenantSpec(
    ...     scope="incurrence",
    ...     covenant_ids=["max_total_leverage"],
    ...     periods=["2025Q1", "2025Q2"],
    ...     observed_through=cutoff,
    ...     bindings={
    ...         "total_leverage": {"node": "ratio", "unit": {"kind": "ratio"}},
    ...         "ebitda": {"node": "ebitda", "unit": {"kind": "ratio"}},
    ...     },
    ... )
    >>> config = CovenantForecastConfig.deterministic("incurrence")
    >>> forecast = forecast_statement_covenants(engine, model, results, spec, config)
    >>> [breach.breach_date.isoformat() for breach in forecast.breaches]
    ['2025-06-30']
    """
    ...

class CovenantCushionRow(_FactoryOnly):
    """Per-period, per-covenant EBITDA cushion, equity cure, and debt paydown row.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CovenantCushionRow
    >>> payload = '{"period":"2025Q1","date":"2025-03-31","covenant_id":"max_lev","passed":true,"actual_value":3.0,"threshold":4.0,"ebitda_cushion_fraction":0.25}'
    >>> row = CovenantCushionRow.from_json(payload)
    >>> (row.covenant_id, row.ebitda_cushion_fraction)
    ('max_lev', 0.25)
    """

    @property
    def period(self) -> str:
        """Return the assessment period identifier.

        Returns
        -------
        str
            Period label such as ``"2025Q1"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def date(self) -> dt.date:
        """Return the inclusive period-end observation date.

        Returns
        -------
        date
            Calendar closing date of the assessed period.

        Raises
        ------
        ValueError
            If the stored date is outside Python's calendar range.
        """
        ...

    @property
    def covenant_id(self) -> str:
        """Return the covenant instance identifier.

        Returns
        -------
        str
            Identifier matching ``CovenantAssessment.covenant_id``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def passed(self) -> bool | None:
        """Return whether the covenant passed, or ``None`` if unassessed/inactive.

        Returns
        -------
        bool | None
            Compliance verdict for the period.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def actual_value(self) -> float | None:
        """Return the observed covenant metric value, or ``None`` if unassessed.

        Returns
        -------
        float | None
            Observed ratio or balance value.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def threshold(self) -> float | None:
        """Return the effective covenant threshold after step-downs and waivers.

        Returns
        -------
        float | None
            Active threshold tested in the period, or ``None`` if unassessed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ebitda_cushion_fraction(self) -> float | None:
        """Return percentage EBITDA drop before breach as a decimal.

        Returns
        -------
        float | None
            ``1 - actual / threshold`` for EBITDA max-leverage tests
            (``MaxDebtToEbitda``, ``MaxTotalLeverage``, ``MaxSeniorLeverage``,
            ``MaxNetDebtToEbitda``) and ``1 - threshold / actual`` for EBITDA
            min-coverage tests (``MinInterestCoverage``,
            ``MinFixedChargeCoverage``, ``MinDscr``), negative when in breach.
            ``None`` for non-EBITDA covenants, net-cash leverage, non-positive
            EBITDA or service, or unavailable values.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def denominator_cushion_amount(self) -> Money | None:
        """Return signed monetary EBITDA cushion before breach in reporting currency.

        Returns
        -------
        Money | None
            Positive dollar headroom or negative deficit for supported EBITDA
            leverage/coverage covenants, or ``None`` for non-EBITDA covenants,
            net-cash leverage, non-positive debt service, unguarded fallback
            cases, or missing bound component nodes.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def equity_cure_required(self) -> Money | None:
        """Return non-negative EBITDA equity cure required to restore compliance.

        Returns
        -------
        Money | None
            Zero when passing or in net cash, required monetary EBITDA addition
            when breaching (for supported EBITDA leverage tests with
            non-negative debt and coverage tests with positive service), or
            ``None`` for non-EBITDA covenants, invalid domains, or missing nodes.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def debt_paydown_required(self) -> Money | None:
        """Return non-negative debt paydown required to satisfy a max-leverage test.

        Returns
        -------
        Money | None
            Zero when passing or in net cash, required monetary debt reduction
            when breaching with positive EBITDA, or ``None`` for non-leverage
            covenants, non-positive EBITDA with positive debt, or unbound nodes.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_json(self) -> str:
        """Serialize this CovenantCushionRow to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CovenantCushionRow:
        """Read a CovenantCushionRow from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON produced by :meth:`to_json`.

        Returns
        -------
        CovenantCushionRow
            Decoded cushion row.

        Raises
        ------
        ValueError
            If ``json`` is malformed or fails schema validation.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CovenantCushionRow
        >>> CovenantCushionRow.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

def compute_covenant_cushions(
    assessment: StatementCovenantAssessment,
    results: StatementResult,
    bindings: Sequence[CovenantCushionBinding] | None = None,
) -> list[CovenantCushionRow]:
    """Compute per-period EBITDA fractional cushions, dollar cushions, equity cures, and debt paydowns.

    Parameters
    ----------
    assessment : StatementCovenantAssessment
        Assessed covenant report produced by :func:`assess_statement_covenants`.
    results : StatementResult
        Evaluated statement results holding monetary numerator/denominator nodes
        referenced by ``bindings``.
    bindings : Sequence[CovenantCushionBinding] | None, default None
        Optional list of ``{"covenant_id": str, "numerator_node": str | None,
        "denominator_node": str | None}`` bindings for dollar cushion and cure sizing.
        Covenants without a binding still receive ``ebitda_cushion_fraction`` when assessed.

    Returns
    -------
    list[CovenantCushionRow]
        One cushion row per ``(period, covenant)`` entry in ``assessment``.

    Raises
    ------
    ValueError
        If ``bindings`` has duplicate covenant IDs or mixed currencies in the same period.

    Examples
    --------
    >>> from datetime import date
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantEngine, CovenantTemplate
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import (
    ...     StatementCovenantSpec,
    ...     assess_statement_covenants,
    ...     compute_covenant_cushions,
    ... )
    >>> b = ModelBuilder("borrower")
    >>> _ = b.periods("2025Q1..Q1", None)
    >>> _ = b.source_snapshot("snap")
    >>> _ = b.value("lev", [("2025Q1", 3.0)])
    >>> _ = b.value("ebitda", [("2025Q1", 100.0)])
    >>> model = b.build()
    >>> cutoff = date(2024, 12, 31)
    >>> res = Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    >>> t = lambda lbl: {
    ...     "label": lbl,
    ...     "scope": "incurrence",
    ...     "test_frequency": {"count": 3, "unit": "months"},
    ...     "is_active": True,
    ...     "cure_period_days": None,
    ...     "consequences": [],
    ... }
    >>> p = ConsequenceConflictPolicy(
    ...     rate_increase="max_rate",
    ...     cash_sweep="max_fraction",
    ...     cash_trap="max_fraction",
    ...     accelerate_maturity="earliest_date",
    ... )
    >>> tmpl = CovenantTemplate.cov_lite(
    ...     total_leverage={
    ...         "terms": t("max_total_leverage"),
    ...         "threshold": 4.0,
    ...         "metric_id": "total_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     senior_leverage={
    ...         "terms": t("max_senior_leverage"),
    ...         "threshold": 2.5,
    ...         "metric_id": "senior_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     negative_restriction={"terms": t("negative"), "description": "No liens"},
    ...     conflict_policy=p,
    ... )
    >>> engine = CovenantEngine.from_template(tmpl)
    >>> spec = StatementCovenantSpec(
    ...     scope="incurrence",
    ...     covenant_ids=["max_total_leverage"],
    ...     periods=["2025Q1"],
    ...     observed_through=cutoff,
    ...     bindings={
    ...         "total_leverage": {"node": "lev", "unit": {"kind": "ratio"}},
    ...         "ebitda": {"node": "ebitda", "unit": {"kind": "ratio"}},
    ...     },
    ... )
    >>> rows = compute_covenant_cushions(assess_statement_covenants(engine, model, res, spec), res)
    >>> rows[0].ebitda_cushion_fraction
    0.25
    """
    ...

def covenant_cushions_table(rows: Sequence[CovenantCushionRow]) -> ArrowTable:
    """Export covenant cushion rows as an ``ArrowTable``.

    Parameters
    ----------
    rows : Sequence[CovenantCushionRow]
        Cushion rows returned by :func:`compute_covenant_cushions`.

    Returns
    -------
    ArrowTable
        Arrow table with ``period``, ``date``, ``covenant_id``, ``passed``,
        ``actual_value``, ``threshold``, ``ebitda_cushion_fraction``, dollar
        cushion, equity cure, debt paydown, and currency columns.

    Raises
    ------
    ValueError
        If the table cannot be constructed from ``rows``.

    Examples
    --------
    >>> from datetime import date
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantEngine, CovenantTemplate
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import (
    ...     StatementCovenantSpec,
    ...     assess_statement_covenants,
    ...     compute_covenant_cushions,
    ...     covenant_cushions_table,
    ... )
    >>> b = ModelBuilder("borrower")
    >>> _ = b.periods("2025Q1..Q1", None)
    >>> _ = b.source_snapshot("snap")
    >>> _ = b.value("lev", [("2025Q1", 3.0)])
    >>> _ = b.value("ebitda", [("2025Q1", 100.0)])
    >>> model = b.build()
    >>> cutoff = date(2024, 12, 31)
    >>> res = Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    >>> t = lambda lbl: {
    ...     "label": lbl,
    ...     "scope": "incurrence",
    ...     "test_frequency": {"count": 3, "unit": "months"},
    ...     "is_active": True,
    ...     "cure_period_days": None,
    ...     "consequences": [],
    ... }
    >>> p = ConsequenceConflictPolicy(
    ...     rate_increase="max_rate",
    ...     cash_sweep="max_fraction",
    ...     cash_trap="max_fraction",
    ...     accelerate_maturity="earliest_date",
    ... )
    >>> tmpl = CovenantTemplate.cov_lite(
    ...     total_leverage={
    ...         "terms": t("max_total_leverage"),
    ...         "threshold": 4.0,
    ...         "metric_id": "total_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     senior_leverage={
    ...         "terms": t("max_senior_leverage"),
    ...         "threshold": 2.5,
    ...         "metric_id": "senior_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     negative_restriction={"terms": t("negative"), "description": "No liens"},
    ...     conflict_policy=p,
    ... )
    >>> engine = CovenantEngine.from_template(tmpl)
    >>> spec = StatementCovenantSpec(
    ...     scope="incurrence",
    ...     covenant_ids=["max_total_leverage"],
    ...     periods=["2025Q1"],
    ...     observed_through=cutoff,
    ...     bindings={
    ...         "total_leverage": {"node": "lev", "unit": {"kind": "ratio"}},
    ...         "ebitda": {"node": "ebitda", "unit": {"kind": "ratio"}},
    ...     },
    ... )
    >>> rows = compute_covenant_cushions(assess_statement_covenants(engine, model, res, spec), res)
    >>> covenant_cushions_table(rows).num_rows
    1
    """
    ...

def covenant_bridge(
    before: tuple[StatementCovenantAssessment, StatementResult, str],
    after: tuple[StatementCovenantAssessment, StatementResult, str],
    binding: CovenantCushionBinding,
) -> CovenantBridge:
    """Split the change in one covenant ratio between two assessments.

    Compare two quarters of one statement run, or one quarter as first filed
    and as restated by running the statement at two publication cutoffs. With
    numerator ``n`` and denominator ``d``, the numerator effect is
    ``(n1 - n0) / d0``, the denominator effect is ``n0 * (1/d1 - 1/d0)`` and the
    interaction is ``(n1 - n0) * (1/d1 - 1/d0)``.

    Parameters
    ----------
    before : tuple[StatementCovenantAssessment, StatementResult, str]
        Earlier side as the assessment, the statement results behind it and the
        assessed period label, for example ``"2025Q3"``.
    after : tuple[StatementCovenantAssessment, StatementResult, str]
        Later side in the same form.
    binding : CovenantCushionBinding
        Covenant ID with both ``numerator_node`` and ``denominator_node``. The
        nodes hold money in one currency and their quotient is the tested ratio.

    Returns
    -------
    CovenantBridge
        Dictionary with the covenant ID, both tests with their components,
        thresholds and headroom, and ``change``, ``numerator_effect``,
        ``denominator_effect`` and ``interaction`` in turns of the ratio. The
        three effects sum to ``change``.

    Raises
    ------
    TypeError
        A side is not a tuple of an assessment, a result and a period label.
    ValueError
        A period label does not parse, the two sides have different model IDs, a
        side has no numeric test, its results come from another run, a component is
        missing, the currencies differ, a denominator is not positive or the bound
        nodes do not give the tested ratio.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.covenants import Covenant, CovenantEngine, CovenantSpec, CovenantType
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import (
    ...     StatementCovenantSpec,
    ...     assess_statement_covenants,
    ...     covenant_bridge,
    ... )
    >>> usd = lambda *amounts: list(zip(["2025Q1", "2025Q2"], [Money(x, "USD") for x in amounts]))
    >>> builder = ModelBuilder("borrower").source_snapshot("filings")
    >>> _ = builder.periods("2025Q1..Q2", None)
    >>> _ = builder.value_money("debt", usd(400.0, 450.0))
    >>> _ = builder.value_money("ebitda", usd(100.0, 80.0))
    >>> _ = builder.compute("leverage", "debt / ebitda")
    >>> model = builder.build()
    >>> results = Evaluator().evaluate_with_market(model, MarketContext(), "2024-12-31", "2024-12-31")
    >>> terms = Covenant(CovenantType.max_total_leverage(5.0), "leverage", "maintenance", "3M", True, 30)
    >>> engine = CovenantEngine([CovenantSpec.with_metric(terms, "leverage").with_denominator_metric("ebitda")])
    >>> spec = StatementCovenantSpec(
    ...     scope="maintenance",
    ...     covenant_ids=["leverage"],
    ...     periods=["2025Q1", "2025Q2"],
    ...     observed_through="2024-12-31",
    ...     bindings={
    ...         "leverage": {"node": "leverage", "unit": {"kind": "ratio"}},
    ...         "ebitda": {"node": "ebitda", "unit": {"kind": "money", "currency": "USD"}},
    ...     },
    ... )
    >>> tests = assess_statement_covenants(engine, model, results, spec)
    >>> bridge = covenant_bridge(
    ...     (tests, results, "2025Q1"),
    ...     (tests, results, "2025Q2"),
    ...     {"covenant_id": "leverage", "numerator_node": "debt", "denominator_node": "ebitda"},
    ... )
    >>> [round(bridge[key], 3) for key in ("numerator_effect", "denominator_effect", "interaction", "change")]
    [0.5, 1.0, 0.125, 1.625]
    """
    ...
