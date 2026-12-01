"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/covenants.rs``."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from datetime import date
from typing import Any, Literal

import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.covenants import CovenantEngine, CovenantForecastConfig, FutureBreach
from finstack_quant.statements import FinancialModelSpec, StatementResult
from finstack_quant._wire.statements_analytics import CovenantObservationBinding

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
    >>> from finstack_quant.covenants import CovenantEngine, CovenantForecastConfig, CovenantTemplate
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import StatementCovenantSpec
    >>> from finstack_quant.statements_analytics import assess_statement_covenants, forecast_statement_covenants
    >>> builder = ModelBuilder("borrower")
    >>> _ = builder.periods("2025Q1..Q2", None)
    >>> _ = builder.source_snapshot("approved-forecast")
    >>> _ = builder.value("ratio", [("2025Q1", 3.0), ("2025Q2", 5.0)])
    >>> model = builder.build()
    >>> cutoff = date(2024, 12, 31)
    >>> results = Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    >>> engine = CovenantEngine.from_template(CovenantTemplate.cov_lite(4.0, 2.5))
    >>> spec = StatementCovenantSpec(
    ...     scope="incurrence",
    ...     covenant_ids=["max_total_leverage"],
    ...     periods=["2025Q1", "2025Q2"],
    ...     observed_through=cutoff,
    ...     bindings={"total_leverage": {"node": "ratio", "unit": {"kind": "ratio"}}},
    ... )
    >>> assessment = assess_statement_covenants(engine, model, results, spec)
    >>> assessment.to_pandas()["passed"].tolist()
    [True, False]
    """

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
    def provenance(self) -> dict[str, Any]:
        """Return source identity and dates for the admitted statement evaluation.

        Returns
        -------
        dict[str, Any]
            Run identity, model and information cutoff used for the report.

        Raises
        ------
        ValueError
            If run metadata cannot be converted to Python.
        """
        ...

    @property
    def periods(self) -> list[dict[str, Any]]:
        """Return dated covenant assessment evidence for every selected period.

        Returns
        -------
        list[dict[str, Any]]
            Ordered period records containing reporting dates, observations,
            effective terms, and per-covenant pass/fail outcomes.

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
            One row per period and selected covenant, including availability and raw headroom.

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
    >>> from finstack_quant.covenants import CovenantEngine, CovenantForecastConfig, CovenantTemplate
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import StatementCovenantSpec
    >>> from finstack_quant.statements_analytics import assess_statement_covenants, forecast_statement_covenants
    >>> builder = ModelBuilder("borrower")
    >>> _ = builder.periods("2025Q1..Q2", None)
    >>> _ = builder.source_snapshot("approved-forecast")
    >>> _ = builder.value("ratio", [("2025Q1", 3.0), ("2025Q2", 5.0)])
    >>> model = builder.build()
    >>> cutoff = date(2024, 12, 31)
    >>> results = Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    >>> engine = CovenantEngine.from_template(CovenantTemplate.cov_lite(4.0, 2.5))
    >>> spec = StatementCovenantSpec(
    ...     scope="incurrence",
    ...     covenant_ids=["max_total_leverage"],
    ...     periods=["2025Q1", "2025Q2"],
    ...     observed_through=cutoff,
    ...     bindings={"total_leverage": {"node": "ratio", "unit": {"kind": "ratio"}}},
    ... )
    >>> config = CovenantForecastConfig(reference_date=cutoff).with_scope("incurrence")
    >>> forecast = forecast_statement_covenants(engine, model, results, spec, config)
    >>> [breach.breach_date.isoformat() for breach in forecast.breaches]
    ['2025-06-30']
    """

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
    def reference_date(self) -> date:
        """Return the elected forecast as-of date.

        Returns
        -------
        date
            Elected base date for projecting future covenant tests.

        Raises
        ------
        OverflowError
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
    >>> from finstack_quant.covenants import CovenantEngine, CovenantForecastConfig, CovenantTemplate
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import StatementCovenantSpec
    >>> from finstack_quant.statements_analytics import assess_statement_covenants, forecast_statement_covenants
    >>> builder = ModelBuilder("borrower")
    >>> _ = builder.periods("2025Q1..Q2", None)
    >>> _ = builder.source_snapshot("approved-forecast")
    >>> _ = builder.value("ratio", [("2025Q1", 3.0), ("2025Q2", 5.0)])
    >>> model = builder.build()
    >>> cutoff = date(2024, 12, 31)
    >>> results = Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    >>> engine = CovenantEngine.from_template(CovenantTemplate.cov_lite(4.0, 2.5))
    >>> spec = StatementCovenantSpec(
    ...     scope="incurrence",
    ...     covenant_ids=["max_total_leverage"],
    ...     periods=["2025Q1", "2025Q2"],
    ...     observed_through=cutoff,
    ...     bindings={"total_leverage": {"node": "ratio", "unit": {"kind": "ratio"}}},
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
        Forecast policy with an explicit reference date and matching scope.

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
    >>> from finstack_quant.covenants import CovenantEngine, CovenantForecastConfig, CovenantTemplate
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import StatementCovenantSpec
    >>> from finstack_quant.statements_analytics import assess_statement_covenants, forecast_statement_covenants
    >>> builder = ModelBuilder("borrower")
    >>> _ = builder.periods("2025Q1..Q2", None)
    >>> _ = builder.source_snapshot("approved-forecast")
    >>> _ = builder.value("ratio", [("2025Q1", 3.0), ("2025Q2", 5.0)])
    >>> model = builder.build()
    >>> cutoff = date(2024, 12, 31)
    >>> results = Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    >>> engine = CovenantEngine.from_template(CovenantTemplate.cov_lite(4.0, 2.5))
    >>> spec = StatementCovenantSpec(
    ...     scope="incurrence",
    ...     covenant_ids=["max_total_leverage"],
    ...     periods=["2025Q1", "2025Q2"],
    ...     observed_through=cutoff,
    ...     bindings={"total_leverage": {"node": "ratio", "unit": {"kind": "ratio"}}},
    ... )
    >>> config = CovenantForecastConfig(reference_date=cutoff).with_scope("incurrence")
    >>> forecast = forecast_statement_covenants(engine, model, results, spec, config)
    >>> [breach.breach_date.isoformat() for breach in forecast.breaches]
    ['2025-06-30']
    """
    ...
