"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/valuation/corporate.rs``."""

from __future__ import annotations

from decimal import Decimal
import datetime
from collections.abc import Sequence
from typing import Any, Literal, TypedDict
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.statements import CheckReport, FinancialModelSpec, MonteCarloResults, StatementResult
from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.statements_analytics._checks import CreditPolicy, ThreeStatementPolicy
from finstack_quant.statements_analytics._credit_context import CreditContextReport
from finstack_quant.statements_analytics._analysis.results import TornadoEntry
from finstack_quant.statements_analytics._valuation.inputs import (
    DcfInputs,
    DcfOptions,
    EquityBridge,
    TerminalValueSpec,
    ValuationDiscounts,
)
from finstack_quant.statements_analytics._valuation.sensitivity import CorporateValuationResult
from finstack_quant._wire.statements_analytics import (
    CorporateAnalysisOptions,
    DcfInputs as DcfInputsWire,
    DcfOptions as DcfOptionsWire,
    TerminalValueSpec as TerminalValueSpecWire,
)

class LboCheckPolicies:
    """
    Policies of the LBO model check suite.

    The suite merges the three-statement and credit-underwriting checks, both
    of which read standard taxonomy items from the model by id.

    Parameters
    ----------
    three_statement : ThreeStatementPolicy | dict | None
        Dated openings and comparison policy of the three-statement checks.
        ``None`` uses the default policy.
    credit : CreditPolicy | dict | None
        Thresholds and comparison policy of the credit checks; its leverage
        warning band is replaced with ``(0, 8)``. ``None`` uses the default
        policy. Its ``config`` must equal the three-statement policy's.

    Raises
    ------
    ValueError
        If a policy dict is malformed.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CreditPolicy, LboCheckPolicies
    >>> m = LboCheckPolicies(credit=CreditPolicy(coverage_min_warn=2.0))
    >>> m.credit.coverage_min_warn
    2.0
    >>> LboCheckPolicies().three_statement.opening_cash is None
    True
    """
    def __init__(
        self,
        three_statement: ThreeStatementPolicy | dict[str, Any] | None = None,
        credit: CreditPolicy | dict[str, Any] | None = None,
    ) -> None: ...
    @property
    def three_statement(self) -> ThreeStatementPolicy:
        """
        Policy of the three-statement checks.

        This property does not raise.

        Returns
        -------
        ThreeStatementPolicy
            Dated openings and comparison policy.
        """
    @property
    def credit(self) -> CreditPolicy:
        """
        Policy of the credit-underwriting checks.

        This property does not raise.

        Returns
        -------
        CreditPolicy
            Warning thresholds and comparison policy.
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
    def from_json(json: str) -> LboCheckPolicies:
        """
        Deserialize from canonical JSON (unknown fields are rejected).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        LboCheckPolicies
            Deserialize from canonical JSON (unknown fields are rejected).

        Raises
        ------
        ValueError
            If ``json`` is not a valid ``LboCheckPolicies`` document.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import LboCheckPolicies
        >>> LboCheckPolicies.from_json("{")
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

class CorporateAnalysis(_FactoryOnly):
    """Orchestrated statement + equity + credit analysis envelope.

    Examples
    --------
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import run_corporate_analysis
    >>> b = ModelBuilder("m")
    >>> _ = b.periods("2024Q1..Q2", None)
    >>> _ = b.value("revenue", [("2024Q1", 1.0), ("2024Q2", 2.0)])
    >>> analysis = run_corporate_analysis(b.build())
    >>> analysis.equity is None
    True
    """
    @property
    def statement(self) -> StatementResult:
        """
        Full statement evaluation.

        This property does not raise.

        Returns
        -------
        StatementResult
            Full statement evaluation.
        """
    @property
    def equity(self) -> CorporateValuationResult | None:
        """
        DCF valuation, or ``None`` when no ``dcf`` was requested.

        This property does not raise.

        Returns
        -------
        CorporateValuationResult | None
            DCF valuation, or ``None`` when no ``dcf`` was requested.
        """
    @property
    def credit(self) -> dict[str, CreditContextReport]:
        """Get the per-instrument credit coverage and leverage observations.

        This property does not raise.

        Returns
        -------
        dict[str, CreditContextReport]
            Borrowing IDs mapped to their admitted periods, measures, and coverage evidence.
        """
        ...
    def to_arrow(self) -> ArrowTable:
        """
        Export the per-instrument credit metrics as a long ``ArrowTable``.

        One row per borrowing, elected period, and measure. Columns are
        ``instrument_id``, ``period``, ``measure``, ``status``, ``ratio``,
        ``source_id``, and ``reason``. Ratio is null for non-measured
        results, and selected references keep their source identifiers.

        Returns
        -------
        ArrowTable
            Long-format per-instrument credit metrics table.

        Raises
        ------
        ValueError
            If the result cannot be converted to an Arrow table.
        """
    def to_pandas(self) -> pd.DataFrame:
        """
        Export the per-instrument credit metrics as a long pandas ``DataFrame``.

        Columns match :meth:`to_arrow`.

        Returns
        -------
        pd.DataFrame
            Long-format per-instrument credit metrics DataFrame.

        Raises
        ------
        ImportError
            If pandas is not installed in the running interpreter.
        ValueError
            If the result cannot be converted to a pandas DataFrame.
        """
    def to_polars(self) -> pl.DataFrame:
        """
        Export the per-instrument credit metrics as a long Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Long-format per-instrument credit metrics Polars frame.

        Raises
        ------
        ImportError
            If polars is not installed in the running interpreter.
        ValueError
            If the result cannot be converted to a Polars DataFrame.
        """
    def to_pyarrow(self) -> Any:
        """
        Export the per-instrument credit metrics as a long ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Long-format per-instrument credit metrics PyArrow table.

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
    def from_json(json: str) -> CorporateAnalysis:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        CorporateAnalysis
            The value decoded from the supplied JSON document.

        Raises
        ------
        ValueError
            If ``json`` is not a valid ``CorporateAnalysis`` document.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CorporateAnalysis
        >>> CorporateAnalysis.from_json("{")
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

class WaccInputs:
    """Capital-structure inputs with exact capital weights and annual effective costs.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import WaccInputs
    >>> inputs = WaccInputs(
    ...     equity_weight="0.6", cost_of_equity=0.10, debt_weight="0.4", cost_of_debt=0.05, tax_rate=0.25
    ... )
    >>> WaccInputs.from_json(inputs.to_json()) == inputs
    True
    """

    def __init__(
        self,
        *,
        equity_weight: Decimal | str | int,
        cost_of_equity: float,
        debt_weight: Decimal | str | int,
        cost_of_debt: float,
        tax_rate: float,
    ) -> None:
        """Build the inputs by keyword.

        Parameters
        ----------
        equity_weight : Decimal or str or int
            Equity share of total capital as a decimal fraction; non-negative.
        cost_of_equity : float
            Required return on equity in decimal form (``0.115`` = 11.5%).
        debt_weight : Decimal or str or int
            Debt share of total capital as a decimal fraction; non-negative and
            summing with ``equity_weight`` to ``1.0``.
        cost_of_debt : float
            Pre-tax marginal borrowing yield in decimal form.
        tax_rate : float
            Marginal corporate tax rate as a decimal in ``[0, 1]``.

        Raises
        ------
        TypeError
            If either capital weight is not supplied as an exact decimal.
        ValueError
            If either weight cannot be represented exactly.
        """

    @property
    def equity_weight(self) -> Decimal:
        """Equity share of total capital as a decimal fraction.

        This property does not raise.

        Returns
        -------
        Decimal
            The exact equity weight.
        """

    @property
    def cost_of_equity(self) -> float:
        """Required return on equity as a decimal.

        This property does not raise.

        Returns
        -------
        float
            The cost of equity.
        """

    @property
    def debt_weight(self) -> Decimal:
        """Debt share of total capital as a decimal fraction.

        This property does not raise.

        Returns
        -------
        Decimal
            The exact debt weight.
        """

    @property
    def cost_of_debt(self) -> float:
        """Pre-tax cost of debt as a decimal.

        This property does not raise.

        Returns
        -------
        float
            The pre-tax cost of debt.
        """

    @property
    def tax_rate(self) -> float:
        """Marginal corporate tax rate as a decimal.

        This property does not raise.

        Returns
        -------
        float
            The tax rate.
        """

    @staticmethod
    def from_json(json: str) -> WaccInputs:
        """Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            ``WaccInputs`` JSON (strict: unknown or missing fields are rejected).

        Returns
        -------
        WaccInputs
            Reconstructed inputs.

        Raises
        ------
        ValueError
            If the payload is not valid ``WaccInputs`` JSON.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import WaccInputs
        >>> text = '{"equity_weight": "1", "cost_of_equity": 0.1, "debt_weight": "0", "cost_of_debt": 0.05, "tax_rate": 0.25}'
        >>> str(WaccInputs.from_json(text).equity_weight)
        '1'
        """

    def to_json(self) -> str:
        """Serialize to compact JSON.

        Returns
        -------
        str
            JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

def wacc(inputs: WaccInputs) -> float:
    """Weighted-average cost of capital (WACC).

    ``WACC = w_E * r_E + w_D * r_D * (1 - T)``.

    Parameters
    ----------
    inputs : WaccInputs
        Exact nonnegative market-value weights summing to one, annual effective
        equity and pre-tax debt costs above -100%, and a tax rate in [0, 1].

    Returns
    -------
    float
        Blended discount rate as a decimal fraction.

    Raises
    ------
    ValueError
        If weights are negative or fail to sum exactly to one, an annual
        effective cost or the result is nonfinite or at or below -100%,
        or the tax rate falls outside ``[0, 1]``.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import WaccInputs, wacc
    >>> inputs = WaccInputs(
    ...     equity_weight="0.6", cost_of_equity=0.10, debt_weight="0.4", cost_of_debt=0.05, tax_rate=0.25
    ... )
    >>> abs(wacc(inputs) - 0.075) < 1e-12
    True
    """

def run_corporate_analysis(
    model: FinancialModelSpec,
    options: CorporateAnalysisOptions | None = None,
    market: MarketContext | None = None,
) -> CorporateAnalysis:
    """Run the full corporate analysis pipeline.

    Evaluates statements and optionally runs DCF equity valuation plus credit
    context through the Rust ``run_corporate_analysis`` (the same entry point
    and the same ``options`` document WASM ``runCorporateAnalysis`` takes).

    Parameters
    ----------
    model : FinancialModelSpec
        A ``FinancialModelSpec``.
    options : CorporateAnalysisOptions | None
        The Rust ``CorporateAnalysisOptions`` serde form, as a dict. Every
        key is optional; ``None`` or an omitted key takes the
        default below, and an unknown key raises ``ValueError``:

        * ``dcf``: complete ``CorporateDcfRequest`` wire document, whose cut
          applies to the entire analysis.
        * ``cut``: explicit valuation date, observation cutoff, and reporting
          currency for credit or market data when no DCF is requested. When
          both cuts are supplied, they must match.
        * ``credit``: borrowing requests with unique reporting periods,
          elected measures, named statement nodes, and same-date borrowing-
          scoped collateral or enterprise valuations with source IDs.
        * ``check_suite``: suite including the non-finite check for any DCF,
          credit, or capital-structure evaluation.
    market : MarketContext | None
        Market pricing data shared across the dated statement run. Requires a
        cut in ``options["cut"]`` or ``options["dcf"]["cut"]``.

    Returns
    -------
    CorporateAnalysis
        ``statement`` (``StatementResult``), ``equity``
        (``CorporateValuationResult`` or ``None``), and ``credit`` (a mapped
        ``CreditContextReport`` per selected borrowing).

    Raises
    ------
    ValueError
        If input is malformed, duplicated, or lacks an eligible cut, a dated
        model has no source snapshot, the cut or checks fail, or
        any valuation or credit request is invalid.
    KeyError
        If a referenced node is missing from the model.

    Examples
    --------
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import run_corporate_analysis
    >>> b = ModelBuilder("m")
    >>> _ = b.periods("2024Q1..Q2", None)
    >>> _ = b.value("revenue", [("2024Q1", 1.0), ("2024Q2", 2.0)])
    >>> run_corporate_analysis(b.build()).statement.node_count
    1
    """
