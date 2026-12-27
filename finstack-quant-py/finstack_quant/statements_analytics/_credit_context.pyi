"""Dated borrower credit measurements and typed corporate credit metrics."""

from collections.abc import Sequence
import datetime
from typing import Any, Literal, TypedDict

import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import CreditContextReportPlots
from finstack_quant.statements import StatementResult

from finstack_quant._wire.statements_analytics import CreditReferenceValue

_Measure = Literal[
    "cash_dscr",
    "cash_and_pik_dscr",
    "cash_dscr_with_fees",
    "interest_coverage",
    "loan_to_value",
    "debt_to_enterprise_value",
]

class _ReferenceValue(TypedDict):
    measure: Literal["loan_to_value", "debt_to_enterprise_value"]
    date: datetime.date | str
    amount: Money
    source_id: str

class CreditContextSpec:
    """Select one borrowing, one statement run, and explicitly named credit ratios.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CreditContextSpec
    >>> request = CreditContextSpec(
    ...     borrowing_id="term",
    ...     run_id="approved-run",
    ...     currency="USD",
    ...     periods=["2025Q1"],
    ...     measures=["cash_dscr"],
    ...     cfads_node="cfads",
    ...     reference_values=[],
    ... )
    >>> isinstance(request, CreditContextSpec)
    True
    """

    def __init__(
        self,
        *,
        borrowing_id: str,
        run_id: str,
        currency: str,
        periods: Sequence[str],
        measures: Sequence[_Measure],
        reference_values: Sequence[_ReferenceValue],
        cfads_node: str | None = None,
        earnings_node: str | None = None,
        recognized_interest_node: str | None = None,
        cash_fees_node: str | None = None,
    ) -> None:
        """Author the reporting scope and monetary sources the selected ratios need.

        Parameters
        ----------
        borrowing_id : str
            Contractual identifier of the borrowing in the evaluated capital structure.
        run_id : str
            Content identity of the point-in-time statement and capital cashflows.
        currency : str
            ISO denomination of all selected ratio operands.
        periods : sequence of str
            Explicit unique period labels belonging to the identified statement run.
        measures : sequence of labels
            Distinct credit measures in reporting order.
        reference_values : sequence of mappings
            Sourced borrowing-scoped positive collateral or enterprise values in the
            reporting currency, each matched to its particular closing date.
        cfads_node : str or None
            Same-currency cash flow available for debt service, required for all DSCR variants.
        earnings_node : str or None
            Same-currency earnings for interest coverage.
        recognized_interest_node : str or None
            Same-basis recognized interest, including PIK, for interest coverage.
        cash_fees_node : str or None
            Elected cash fees for the fee-inclusive DSCR denominator.

        Raises
        ------
        ValueError
            If a supplied field does not match the native wire type.
        """
        ...

    def to_json(self) -> str:
        """Serialize this CreditContextSpec to its native JSON representation.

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
    def from_json(json: str) -> CreditContextSpec:
        """Read a CreditContextSpec from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        CreditContextSpec
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the CreditContextSpec contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditContextSpec
        >>> try:
        ...     CreditContextSpec.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def borrowing_id(self) -> str:
        """Return the exact borrowing identifier carried by the verified capital run.

        Reading this property never raises.

        Returns
        -------
        str
            The borrowing key as authored, with its original spelling and case.
        """
        ...

    @property
    def run_id(self) -> str:
        """Return the expected statement and capital run identity.

        Reading this property never raises.

        Returns
        -------
        str
            The expected run identifier against which evaluation checks provenance.
        """
        ...

    @property
    def currency(self) -> str:
        """Return the reporting currency for all operands.

        Reading this property never raises.

        Returns
        -------
        str
            ISO-4217 currency code applied to the numerator, denominator, and dated reference amounts.
        """
        ...

    @property
    def periods(self) -> list[str]:
        """Return the selected statement periods in reporting order.

        Reading this property never raises.

        Returns
        -------
        list[str]
            The exact fiscal or calendar period labels admitted by the expected run.
        """
        ...

    @property
    def measures(self) -> list[_Measure]:
        """Return the elected credit measures in reporting order.

        Returns
        -------
        list[_Measure]
            The canonical snake_case labels of the ratios selected for measurement.

        Raises
        ------
        ValueError
            If the stored variant cannot be represented by its canonical label.
        """
        ...

    @property
    def cfads_node(self) -> str | None:
        """Return the DSCR cash-flow numerator node, or None when omitted.

        Reading this property never raises.

        Returns
        -------
        str | None
            The cash flow available for debt service observation used by the DSCR variants.
        """
        ...

    @property
    def earnings_node(self) -> str | None:
        """Return the interest coverage earnings node, or None when omitted.

        Reading this property never raises.

        Returns
        -------
        str | None
            The same-currency operating result referenced by interest coverage.
        """
        ...

    @property
    def recognized_interest_node(self) -> str | None:
        """Return the recognized interest node, including PIK, or None when omitted.

        Reading this property never raises.

        Returns
        -------
        str | None
            The statement observation including paid and capitalized interest on the borrowing.
        """
        ...

    @property
    def cash_fees_node(self) -> str | None:
        """Return the cash fee node for fee-inclusive DSCR, or None when omitted.

        Reading this property never raises.

        Returns
        -------
        str | None
            The same-currency fee observation used in cash DSCR including fees.
        """
        ...

    @property
    def reference_values(self) -> list[CreditReferenceValue]:
        """Return the dated collateral and enterprise references as native wire records.

        Returns
        -------
        list[CreditReferenceValue]
            Ordered records containing the measure, valuation date, exact decimal amount with
            ISO currency, and source ID.

        Raises
        ------
        ValueError
            If a stored record cannot be serialized to its canonical wire form.
        """
        ...

class CreditContextReport(_FactoryOnly):
    """Dated credit measurements and coverage for an identified borrowing.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CreditContextReport
    >>> hasattr(CreditContextReport, "rows")
    True
    """

    @property
    def plot(self) -> CreditContextReportPlots:
        """
        Charts of this report.

        ``report.plot()`` follows the borrowing's cash debt service coverage, and
        ``report.plot(measure)`` another reported ratio.
        See :class:`~finstack_quant.reporting.accessors.CreditContextReportPlots`.

        Returns
        -------
        CreditContextReportPlots
            Chart helper bound to this report.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def borrowing_id(self) -> str:
        """Get the admitted borrowing's contractual identity.

        This property does not raise.

        Returns
        -------
        str
            Borrowing ID from the evaluated capital structure.
        """
        ...

    @property
    def currency(self) -> str:
        """Return the ISO-4217 reporting currency of all ratio operands.

        This property does not raise.

        Returns
        -------
        str
            Three-letter ISO-4217 currency code for the evaluated credit report.
        """
        ...

    @property
    def run(self) -> dict[str, Any]:
        """Return provenance metadata for the admitted statement and capital run.

        Returns
        -------
        dict[str, Any]
            Wire-form run identity, model, and publication cutoff metadata.

        Raises
        ------
        ValueError
            If run provenance cannot be converted to Python values.
        """
        ...

    @property
    def rows(self) -> list[CreditMeasureRow]:
        """Get every selected period and measure with its availability.

        This property does not raise.

        Returns
        -------
        list[CreditMeasureRow]
            All elected pairs in report order, including pairs with missing evidence.
        """
        ...

    @property
    def coverage(self) -> list[dict[str, Any]]:
        """Return per-measure observation coverage and qualified minimum summaries.

        Returns
        -------
        list[dict[str, Any]]
            Wire-form coverage counts (measured, inapplicable, unavailable) and
            observed/full-path minima per selected credit measure.

        Raises
        ------
        ValueError
            If coverage records cannot be converted to Python values.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Present dated ratios and their coverage status in a long ``ArrowTable``.

        Returns
        -------
        ArrowTable
            Period, measure, status, ratio, reference source ID and explanation.
            An unknown ratio is null in the table.

        Raises
        ------
        ValueError
            If result data cannot be shaped into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Present dated ratios and their coverage status in a long frame.

        Returns
        -------
        pd.DataFrame
            Period, measure, status, ratio, reference source ID and explanation.
            An unknown ratio is missing in the frame.

        Raises
        ------
        ImportError
            If pandas is unavailable.
        ValueError
            If result data cannot be shaped into a frame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Present dated ratios and their coverage status as a Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Period, measure, status, ratio, reference source ID and explanation.

        Raises
        ------
        ImportError
            If polars is unavailable.
        ValueError
            If result data cannot be shaped into a frame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Present dated ratios and their coverage status as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Period, measure, status, ratio, reference source ID and explanation.

        Raises
        ------
        ImportError
            If pyarrow is unavailable.
        ValueError
            If result data cannot be shaped into a table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def coverage_to_table(self) -> ArrowTable:
        """Get the observation coverage and qualified minima by measure as an ``ArrowTable``.

        Returns
        -------
        ArrowTable
            Rows show measured, inapplicable and unavailable counts, the observed minimum over measured rows, and the full-path minimum when every applicable period is known.

        Raises
        ------
        ValueError
            If result data cannot be shaped into the requested table.
        """
        ...

    def to_json(self) -> str:
        """Serialize this CreditContextReport to its native JSON representation.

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
    def from_json(json: str) -> CreditContextReport:
        """Read a CreditContextReport from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        CreditContextReport
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the CreditContextReport contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditContextReport
        >>> try:
        ...     CreditContextReport.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

class CreditMeasureRow(_FactoryOnly):
    """One ratio observation, preserving the exact monetary operands and dates.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CreditMeasureRow
    >>> hasattr(CreditMeasureRow, "numerator")
    True
    """

    @property
    def period(self) -> str:
        """Get the observation's period.

        This property does not raise.

        Returns
        -------
        str
            Exact reporting period label of the selected observation.
        """
        ...

    @property
    def measure(self) -> _Measure:
        """Get the observation's measure.

        Returns
        -------
        _Measure
            Canonical name of the elected financial measure.

        Raises
        ------
        ValueError
            If the measure cannot be encoded for Python.
        """
        ...

    @property
    def date(self) -> datetime.date:
        """Get the observation's date.

        Returns
        -------
        date
            Last calendar day included in the reporting period.

        Raises
        ------
        OverflowError
            If the date cannot be represented by Python.
        """
        ...

    @property
    def ratio(self) -> float | None:
        """Get the observation's ratio.

        This property does not raise.

        Returns
        -------
        float | None
            Unitless ratio, or None if unavailable or inapplicable.
        """
        ...

    @property
    def numerator(self) -> Money | None:
        """Get the observation's numerator.

        This property does not raise.

        Returns
        -------
        Money | None
            Exact signed monetary numerator, or None if unmeasured.
        """
        ...

    @property
    def denominator(self) -> Money | None:
        """Get the observation's denominator.

        This property does not raise.

        Returns
        -------
        Money | None
            Exact positive monetary denominator, or None if unmeasured.
        """
        ...

    @property
    def reason(self) -> str | None:
        """Get the observation's reason.

        This property does not raise.

        Returns
        -------
        str | None
            Reason the measure is unavailable, or None otherwise.
        """
        ...

    @property
    def reference_source_id(self) -> str | None:
        """Get the observation's reference source id.

        This property does not raise.

        Returns
        -------
        str | None
            Identity of the matched collateral or enterprise valuation, when applicable.
        """
        ...

    def to_json(self) -> str:
        """Serialize this CreditMeasureRow to its native JSON representation.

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
    def from_json(json: str) -> CreditMeasureRow:
        """Read a CreditMeasureRow from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        CreditMeasureRow
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the CreditMeasureRow contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditMeasureRow
        >>> try:
        ...     CreditMeasureRow.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

def evaluate_credit_context(results: StatementResult, spec: CreditContextSpec) -> CreditContextReport:
    """Calculate one borrowing's selected credit ratios on one statement run.

    Parameters
    ----------
    results : StatementResult
        Point-in-time evaluation holding the borrowing's capital cashflow evidence.
    spec : CreditContextSpec
        Matching source identity, dates, currency, borrowing and named ratio inputs.

    Returns
    -------
    CreditContextReport
        Measured, unavailable, and inapplicable ratios for the elected periods.

    Raises
    ------
    ValueError
        If source identity, scope, dates, selected nodes or monetary units are invalid.

    Examples
    --------
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import CreditContextSpec, evaluate_credit_context
    >>> b = ModelBuilder("borrower").periods("2025..2025").currency("USD")
    >>> _ = b.value_scalar("cfads", {"2025": 100})
    >>> request = CreditContextSpec(
    ...     borrowing_id="loan",
    ...     run_id="missing-cut",
    ...     currency="USD",
    ...     periods=["2025"],
    ...     measures=["cash_dscr"],
    ...     cfads_node="cfads",
    ...     reference_values=[],
    ... )
    >>> evaluate_credit_context(Evaluator().evaluate(b.build()), request)
    Traceback (most recent call last):
    ValueError: ...
    """
    ...
