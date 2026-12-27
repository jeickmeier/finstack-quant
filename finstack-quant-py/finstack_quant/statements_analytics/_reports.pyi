"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/reports.rs``."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import CreditAssessmentPlots
from finstack_quant.statements import StatementResult

class CreditAssessment(_FactoryOnly):
    """Structured credit assessment: leverage, coverage and free cash flow at a
    period plus the ascending per-period series.

    Ratios are ``None`` when their inputs have mixed scalar/money
    representations, different currencies, or non-finite arithmetic.
    Trailing-year ratios step through the results' period plan in its own
    calendar: they need every annual, semiannual, quarterly or monthly period
    of the twelve months, or every calendar day of a daily plan (a
    business-day grid is incomplete, so its ratios are ``None``).

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CreditAssessment
    >>> a = CreditAssessment.from_json(
    ...     '{"period":"2025Q4","leverage_ratio":3.0,"interest_coverage":null,"free_cash_flow":null,"series":[]}'
    ... )
    >>> a.period, a.leverage_ratio
    ('2025Q4', 3.0)
    """
    @property
    def plot(self) -> CreditAssessmentPlots:
        """
        Charts of this assessment.

        ``assessment.plot()`` compares trailing leverage and interest coverage over
        time.
        See :class:`~finstack_quant.reporting.accessors.CreditAssessmentPlots`.

        Returns
        -------
        CreditAssessmentPlots
            Chart helper bound to this assessment.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def period(self) -> str:
        """
        Assessment period-id string (e.g. ``"2025Q4"``).

        This property does not raise.

        Returns
        -------
        str
            Assessment period-id string (e.g. ``"2025Q4"``).
        """
    @property
    def currency(self) -> str | None:
        """
        ISO-4217 currency inferred from monetary nodes, or ``None`` for scalar models.

        This property does not raise.

        Returns
        -------
        str | None
            ISO-4217 currency code such as ``"USD"`` or ``"EUR"``, or ``None``.
        """
    @property
    def leverage_ratio(self) -> float | None:
        """
        Gross leverage ratio (debt / TTM EBITDA) at ``period`` in turns, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Leverage ratio at ``period`` in turns, or ``None``.
        """
    @property
    def net_leverage(self) -> float | None:
        """
        Net leverage ratio ((debt - cash) / TTM EBITDA) at ``period`` in turns, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Net leverage ratio in turns, or ``None``.
        """
    @property
    def interest_coverage(self) -> float | None:
        """
        Total interest coverage at ``period`` in turns, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Interest coverage at ``period`` in turns, or ``None``.
        """
    @property
    def cash_interest_coverage(self) -> float | None:
        """
        Cash interest coverage (TTM EBITDA / TTM cash interest) at ``period`` in turns, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Cash interest coverage in turns, or ``None``.
        """
    @property
    def ebitda_less_capex_coverage(self) -> float | None:
        """
        ``(TTM EBITDA - TTM CapEx) / TTM interest`` at ``period`` in turns, or ``None``.

        The interest is ``cash_interest`` when the model has that item, and
        ``interest_expense`` otherwise.

        This property does not raise.

        Returns
        -------
        float | None
            EBITDA-less-CapEx coverage in turns, or ``None``.
        """
    @property
    def fcf_to_debt(self) -> float | None:
        """
        TTM free cash flow over period-end gross debt at ``period`` (decimal), or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Decimal FCF-to-debt ratio (``0.10`` = 10%), or ``None``.
        """
    @property
    def free_cash_flow(self) -> float | None:
        """
        Free cash flow at ``period`` in model units, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Free cash flow at ``period``, or ``None``.
        """
    @property
    def total_liquidity(self) -> float | None:
        """
        Total liquidity (cash plus undrawn revolver) at ``period`` in model units, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Total liquidity at ``period``, or ``None``.
        """
    @property
    def series(self) -> list[CreditAssessmentPoint]:
        """
        Ascending per-period points up to and including ``period``.

        This property does not raise.

        Returns
        -------
        list[CreditAssessmentPoint]
            Ascending per-period points up to and including ``period``.
        """
    def to_text(self) -> str:
        """Format this period's available headline credit metrics.

        Ratios use multiples (for example, 3.00x) and FCF/Debt uses percentages.
        Monetary amounts are printed in native units prefixed by ISO currency code
        when monetary (never assuming ``$`` or silently scaling by ``1e6``).
        Unavailable metrics are omitted. This method does not raise.

        Returns
        -------
        str
            Multiline text headed by the assessment's period.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditAssessment
        >>> CreditAssessment.from_json('{"period":"2025Q4","series":[]}').to_text().splitlines()[0]
        'Credit Assessment as of 2025Q4'
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the per-period series as an ``ArrowTable``.

        Columns: ``period`` (period-id string), ``leverage_ratio``,
        ``interest_coverage`` (turns), ``free_cash_flow`` (model units);
        null where a metric is unavailable. One row per period, ascending.

        Returns
        -------
        ArrowTable
            Per-period credit assessment series table.

        Raises
        ------
        ValueError
            If the result cannot be converted to an Arrow table.
        """
    def to_pandas(self) -> pd.DataFrame:
        """
        Export the per-period series as a pandas ``DataFrame``.

        Columns match :meth:`to_arrow` (with ``NaN`` where a metric is
        unavailable). One row per period, ascending.

        Returns
        -------
        pd.DataFrame
            Per-period credit assessment series DataFrame.

        Raises
        ------
        ImportError
            If pandas is not installed in the running interpreter.
        ValueError
            If the result cannot be converted to a pandas DataFrame.
        """
    def to_polars(self) -> pl.DataFrame:
        """
        Export the per-period series as a Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Per-period credit assessment series Polars frame.

        Raises
        ------
        ImportError
            If polars is not installed in the running interpreter.
        ValueError
            If the result cannot be converted to a Polars DataFrame.
        """
    def to_pyarrow(self) -> Any:
        """
        Export the per-period series as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Per-period credit assessment series PyArrow table.

        Raises
        ------
        ImportError
            If pyarrow is not installed in the running interpreter.
        ValueError
            If the result cannot be converted to a PyArrow table.
        """
    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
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
    def from_json(json: str) -> CreditAssessment:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        CreditAssessment
            The value decoded from the supplied JSON document.

        Raises
        ------
        ValueError
            If ``json`` is not a valid ``CreditAssessment`` document.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditAssessment
        >>> CreditAssessment.from_json("{")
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

class CreditAssessmentPoint(_FactoryOnly):
    """
    One period's structured credit metrics.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CreditAssessmentPoint
    >>> [field for field in ("period", "leverage_ratio") if hasattr(CreditAssessmentPoint, field)]
    ['period', 'leverage_ratio']
    """
    @property
    def period(self) -> str:
        """
        Period-id string (e.g. ``"2025Q4"``).

        This property does not raise.

        Returns
        -------
        str
            Period-id string (e.g. ``"2025Q4"``).
        """
    @property
    def leverage_ratio(self) -> float | None:
        """
        Total debt / TTM EBITDA in turns, or ``None`` without a full window.

        This property does not raise.

        Returns
        -------
        float | None
            Total debt / TTM EBITDA in turns, or ``None`` without a full window.
        """
    @property
    def net_leverage(self) -> float | None:
        """
        Net debt / TTM EBITDA in turns, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Net leverage ratio in turns, or ``None``.
        """
    @property
    def interest_coverage(self) -> float | None:
        """
        TTM EBITDA / TTM interest expense in turns, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            TTM EBITDA / TTM interest expense in turns, or ``None``.
        """
    @property
    def cash_interest_coverage(self) -> float | None:
        """
        TTM EBITDA / TTM cash interest expense in turns, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Cash interest coverage in turns, or ``None``.
        """
    @property
    def ebitda_less_capex_coverage(self) -> float | None:
        """
        ``(TTM EBITDA - TTM CapEx) / TTM interest`` in turns, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            EBITDA-less-CapEx coverage in turns, or ``None``.
        """
    @property
    def fcf_to_debt(self) -> float | None:
        """
        TTM free cash flow / gross debt as a decimal, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Decimal FCF-to-debt ratio, or ``None``.
        """
    @property
    def free_cash_flow(self) -> float | None:
        """
        Free cash flow at the period in model units, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Free cash flow at the period in model units, or ``None``.
        """
    @property
    def total_liquidity(self) -> float | None:
        """
        Total liquidity at the period in model units, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Total liquidity at the period in model units, or ``None``.
        """

    def to_json(self) -> str:
        """Serialize this CreditAssessmentPoint to its native JSON representation.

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
    def from_json(json: str) -> CreditAssessmentPoint:
        """Read a CreditAssessmentPoint from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        CreditAssessmentPoint
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the CreditAssessmentPoint contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditAssessmentPoint
        >>> try:
        ...     CreditAssessmentPoint.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

class PLSummaryReport(_FactoryOnly):
    """P&L summary of selected line items across periods.

    Built by ``pl_summary_report``; renders to text, an ``ArrowTable``, or a
    pandas / Polars / PyArrow table from the same Rust implementation.

    Examples
    --------
    >>> from finstack_quant.statements import ModelBuilder, Evaluator
    >>> from finstack_quant.statements_analytics import pl_summary_report
    >>> b = ModelBuilder("m")
    >>> _ = b.periods("2025Q1..Q2", None)
    >>> _ = b.value("revenue", [("2025Q1", 1.0), ("2025Q2", 2.0)])
    >>> report = pl_summary_report(Evaluator().evaluate(b.build()), ["revenue"], ["2025Q1", "2025Q2"])
    >>> list(report.to_pandas()["value"])
    [1.0, 2.0]
    """
    @property
    def line_items(self) -> list[str]:
        """
        Node ids shown as rows.

        This property does not raise.

        Returns
        -------
        list[str]
            Node ids shown as rows.
        """
    @property
    def periods(self) -> list[str]:
        """
        Period-id strings shown as columns.

        This property does not raise.

        Returns
        -------
        list[str]
            Period-id strings shown as columns.
        """
    def to_text(self) -> str:
        """
        Render the box-drawn text table.

        This method reads already-computed state and does not raise.

        Returns
        -------
        str
            Render the box-drawn text table.
        """
    def to_arrow(self) -> ArrowTable:
        """
        Export the report as a long ``ArrowTable``.

        Columns: ``line_item``, ``period``, ``value`` (nullable; missing line
        items are null rather than ``0.0``).

        Returns
        -------
        ArrowTable
            Long-format P&L summary table.

        Raises
        ------
        ValueError
            If the report cannot be represented as an Arrow table.
        """
    def to_pandas(self) -> pd.DataFrame:
        """
        Export the report as a long pandas ``DataFrame``.

        Columns: ``line_item``, ``period`` (period-id string), ``value`` (the
        node's value in its own units; ``NaN`` where the line item is missing).
        One row per (line item, period). Pivot with
        ``df.pivot(index="line_item", columns="period", values="value")`` for
        the line-items-by-periods layout of the text report.

        Returns
        -------
        pd.DataFrame
            Long-format P&L summary DataFrame.

        Raises
        ------
        ImportError
            If pandas is not installed in the running interpreter.
        ValueError
            If the report cannot be converted to a pandas DataFrame.
        """
    def to_polars(self) -> pl.DataFrame:
        """
        Export the report as a long Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Long-format P&L summary Polars frame.

        Raises
        ------
        ImportError
            If polars is not installed in the running interpreter.
        ValueError
            If the report cannot be converted to a Polars DataFrame.
        """
    def to_pyarrow(self) -> Any:
        """
        Export the report as a long ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Long-format P&L summary PyArrow table.

        Raises
        ------
        ImportError
            If pyarrow is not installed in the running interpreter.
        ValueError
            If the report cannot be converted to a PyArrow table.
        """
    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __reduce__(self) -> tuple[object, tuple[StatementResult, list[str], list[str]]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[StatementResult, list[str], list[str]]]
            The ``pl_summary_report`` factory and its ``(results, line_items, periods)`` arguments.
        """
        ...

def credit_assessment(
    results: StatementResult,
    period: str,
) -> CreditAssessment:
    """Compute a structured credit assessment (gross/net leverage, total/cash/CapEx coverage, FCF/Debt, liquidity).

    The inputs are standard taxonomy items read from ``results`` by id:
    ``total_debt``, ``ebitda`` and ``interest_expense``, and, for the ratios
    that need them, ``cash`` (net leverage), ``cash_interest`` (cash interest
    coverage and EBITDA-less-CapEx coverage), ``capex``, ``free_cash_flow``
    and ``total_liquidity``. A ratio whose item ``results`` lacks is ``None``.
    Flow items (``ebitda``, ``interest_expense``, ``cash_interest``,
    ``capex``, ``free_cash_flow``) hold each period's own figure, a quarter's
    in a quarterly model; the ratios sum them over the trailing year.

    Parameters
    ----------
    results : StatementResult
        Evaluated statement results whose nodes carry standard taxonomy ids.
    period : str
        Period identifier for the assessment (``"2025Q4"``, ``"2025M03"``,
        ``"FY2025"``). This is a ``PeriodId``, not a date, and it must be a
        period of ``results`` in the model's own frequency: ``"2025"`` is the
        annual period, not the last quarter of a quarterly model.

    Returns
    -------
    CreditAssessment
        Point-in-time ratios at ``period`` plus the ``series`` over every
        period of ``results.periods`` up to ``period``, in timeline order.
        Ratios are ``None`` when their inputs have mixed scalar/money
        representations, different currencies, or non-finite arithmetic.
        Trailing-year ratios step through the results' period plan in its own
        calendar: they need every annual, semiannual, quarterly or monthly period
        of the twelve months, or every calendar day of a daily plan (a
        business-day grid is incomplete, so its ratios are ``None``).

    Raises
    ------
    ValueError
        If ``period`` is invalid or absent from ``results.periods``,
        or a ratio requires a twelve-month window on a weekly plan.

    Examples
    --------
    >>> from finstack_quant.statements import ModelBuilder, Evaluator
    >>> from finstack_quant.statements_analytics import credit_assessment
    >>> b = ModelBuilder("m")
    >>> _ = b.periods("2025Q1..Q4", None)
    >>> _ = b.value("ebitda", [(f"2025Q{q}", 25.0) for q in range(1, 5)])
    >>> _ = b.value("total_debt", [(f"2025Q{q}", 300.0) for q in range(1, 5)])
    >>> credit_assessment(Evaluator().evaluate(b.build()), "2025Q4").leverage_ratio
    3.0
    """

def pl_summary_report(results: StatementResult, line_items: list[str], periods: list[str]) -> PLSummaryReport:
    """Build a P&L summary report for selected line items and periods.

    Parameters
    ----------
    results : StatementResult
        A ``StatementResult``.
    line_items : list[str]
        Node ids to include as rows.
    periods : list[str]
        Period-id strings for columns (e.g. ``["2025Q1", "2025Q2"]``).

    Returns
    -------
    PLSummaryReport
        Report with ``to_text()``, ``to_arrow()``, ``to_pandas()``, ``to_polars()``, and ``to_pyarrow()``.

    Raises
    ------
    ValueError
        If a period does not parse.

    Examples
    --------
    >>> from finstack_quant.statements import ModelBuilder, Evaluator
    >>> from finstack_quant.statements_analytics import pl_summary_report
    >>> b = ModelBuilder("m")
    >>> _ = b.periods("2025Q1..Q2", None)
    >>> _ = b.value("revenue", [("2025Q1", 1.0), ("2025Q2", 2.0)])
    >>> pl_summary_report(Evaluator().evaluate(b.build()), ["revenue"], ["2025Q1"]).periods
    ['2025Q1']
    """
