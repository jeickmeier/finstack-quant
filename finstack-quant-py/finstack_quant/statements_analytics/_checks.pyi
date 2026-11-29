"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/checks.rs``."""

from __future__ import annotations

from typing import Any
from finstack_quant.statements import CheckConfig, CheckReport
from finstack_quant.statements import FinancialModelSpec
from finstack_quant.statements import StatementResult
from finstack_quant._wire.statements_analytics import (
    CheckReport as CheckReportWire,
    CheckSuiteSpec,
    CreditMapping as CreditMappingWire,
    DatedOpening,
    ThreeStatementMapping as ThreeStatementMappingWire,
)

class CreditMapping:
    """
    Node-id mapping for the credit-underwriting check suite.

    Every parameter is keyword-only: Rust reads the keywords as the
    ``CreditMapping`` serde struct, whose optional ids default to ``None``.

    Raises
    ------
    ValueError
        If a required field is missing, a keyword is unknown, or a value
        does not have its wire form.
    TypeError
        If a positional argument is passed.

    Parameters
    ----------
    debt_node : str
        Total-debt node.
    ebitda_node : str
        EBITDA node.
    interest_expense_node : str
        Interest-expense node.
    fcf_node : str | None
        Free-cash-flow node (enables the FCF sign check).
    cash_node : str | None
        Cash balance node (enables the liquidity check).
    cash_burn_node : str | None
        Cash-burn node (liquidity runway).
    leverage_warn : tuple[float, float] | None
        ``(min, max)`` debt/EBITDA warning band in turns; leverage outside it
        warns. The error band is fixed at ``(0, 10)``. ``None`` uses the
        Rust default ``(0.0, 6.0)``.
    coverage_min_warn : float | None
        Minimum EBITDA/interest coverage in turns before a warning.
    config : CheckConfig | dict | None
        Comparison and reporting policy of the suite. ``None`` compares
        identities exactly; state a tolerance for floating-point models.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CreditMapping
    >>> CreditMapping(
    ...     debt_node="total_debt",
    ...     ebitda_node="ebitda",
    ...     interest_expense_node="interest_expense",
    ...     leverage_warn=(4.0, 6.0),
    ... ).leverage_warn
    (4.0, 6.0)
    """
    def __init__(
        self,
        *,
        debt_node: str,
        ebitda_node: str,
        interest_expense_node: str,
        fcf_node: str | None = None,
        cash_node: str | None = None,
        cash_burn_node: str | None = None,
        leverage_warn: tuple[float, float] | None = None,
        coverage_min_warn: float | None = None,
        config: CheckConfig | dict[str, Any] | None = None,
    ) -> None: ...
    @property
    def debt_node(self) -> str:
        """
        Total-debt node.

        This property does not raise.

        Returns
        -------
        str
            Total-debt node.
        """
    @property
    def ebitda_node(self) -> str:
        """
        Statement node id read as EBITDA by the credit metrics.

        This property does not raise.

        Returns
        -------
        str
            Node id resolved against the evaluated statement model.
        """
    @property
    def interest_expense_node(self) -> str:
        """
        Interest-expense node.

        This property does not raise.

        Returns
        -------
        str
            Interest-expense node.
        """
    @property
    def fcf_node(self) -> str | None:
        """
        Free-cash-flow node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Free-cash-flow node, or ``None``.
        """
    @property
    def cash_node(self) -> str | None:
        """
        Cash balance node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Cash balance node, or ``None``.
        """
    @property
    def cash_burn_node(self) -> str | None:
        """
        Cash-burn node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Cash-burn node, or ``None``.
        """
    @property
    def leverage_warn(self) -> tuple[float, float] | None:
        """
        ``(min, max)`` leverage warning band in turns, or ``None``.

        This property does not raise.

        Returns
        -------
        tuple[float, float] | None
            ``(min, max)`` leverage warning band in turns, or ``None``.
        """
    @property
    def config(self) -> CheckConfig:
        """
        Comparison and reporting policy of the suite.

        This property does not raise.

        Returns
        -------
        CheckConfig
            The policy the suite built from this mapping runs under.
            Identities are compared exactly unless it states a tolerance.
        """
    @property
    def coverage_min_warn(self) -> float | None:
        """
        Minimum coverage in turns before a warning, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Minimum coverage in turns before a warning, or ``None``.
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
    def from_json(json: str) -> CreditMapping:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        CreditMapping
            The value decoded from the supplied JSON document.

        Raises
        ------
        ValueError
            If ``json`` is not a valid ``CreditMapping`` document.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditMapping
        >>> CreditMapping.from_json("{")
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

class ThreeStatementMapping:
    """
    Node-id mapping for the three-statement check suite.

    Required ids name the balance-sheet articulation nodes; optional ids switch
    on the reconciliation checks that need them (depreciation, interest, tax,
    cash-flow subtotals, capex, dividends, working capital, debt roll-forwards).

    Every parameter is keyword-only: Rust reads the keywords as the
    ``ThreeStatementMapping`` serde struct, whose optional ids default to ``None`` and whose
    optional lists default to ``[]``.

    Raises
    ------
    ValueError
        If a required field is missing, a keyword is unknown, or a value
        does not have its wire form.
    TypeError
        If a positional argument is passed.

    Parameters
    ----------
    cash_node : str
        Cash balance node.
    retained_earnings_node : str
        Retained-earnings balance node.
    net_income_node : str
        Net-income node.
    assets_nodes : list[str]
        Nodes summed to total assets. Required, as in the Rust/JSON form.
    liabilities_nodes : list[str]
        Nodes summed to total liabilities. Required, as in the Rust/JSON form.
    equity_nodes : list[str]
        Nodes summed to total equity. Required, as in the Rust/JSON form.
    ppe_node : str | None
        Net PP&E balance node.
    depreciation_node : str | None
        Depreciation-expense node.
    interest_expense_node : str | None
        Interest-expense node.
    tax_expense_node : str | None
        Tax-expense node.
    pretax_income_node : str | None
        Pre-tax income node.
    cfo_node : str | None
        Cash from operations node.
    cfi_node : str | None
        Cash from investing node.
    cff_node : str | None
        Cash from financing node.
    total_cf_node : str | None
        Net change in cash node.
    capex_node : str | None
        Capital-expenditure node.
    dividends_node : str | None
        Dividends-paid node.
    ppe_additions_node : str | None
        PP&E additions node (capex reconciliation).
    intangible_additions_node : str | None
        Intangible additions node (capex reconciliation).
    dividends_equity_node : str | None
        Dividends recorded in the equity roll-forward.
    debt_balance_nodes : list[tuple[str, str | None]]
        ``(balance_node, rate_node)`` pairs for interest reconciliation.
        Default ``[]``.
    cs_interest_node : str | None
        Capital-structure interest node.
    wc_change_cf_node : str | None
        Working-capital change node on the cash-flow statement.
    current_assets_nodes : list[str]
        Current-asset nodes for the working-capital check. Default ``[]``.
    current_liabilities_nodes : list[str]
        Current-liability nodes for the working-capital check. Default ``[]``.
    opening_cash : DatedOpening | None
        Opening cash at the start of the first period, as
        ``{"date": "2025-01-01", "value": 80.0}`` (``value`` is a number, or
        ``{"amount", "currency"}`` for money). The cash roll-forward runs only
        when it and ``total_cf_node`` are both given.
    opening_retained_earnings : DatedOpening | None
        Opening retained earnings at the start of the first period, in the
        same form. The retained-earnings reconciliation runs only when given.
    config : CheckConfig | dict | None
        Comparison and reporting policy of the suite. ``None`` compares
        identities exactly; state a tolerance for floating-point models.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import ThreeStatementMapping
    >>> m = ThreeStatementMapping(
    ...     cash_node="cash",
    ...     retained_earnings_node="retained_earnings",
    ...     net_income_node="net_income",
    ...     assets_nodes=["cash"],
    ...     liabilities_nodes=[],
    ...     equity_nodes=["retained_earnings"],
    ... )
    >>> m.cash_node
    'cash'
    """
    def __init__(
        self,
        *,
        cash_node: str,
        retained_earnings_node: str,
        net_income_node: str,
        assets_nodes: list[str],
        liabilities_nodes: list[str],
        equity_nodes: list[str],
        ppe_node: str | None = None,
        depreciation_node: str | None = None,
        interest_expense_node: str | None = None,
        tax_expense_node: str | None = None,
        pretax_income_node: str | None = None,
        cfo_node: str | None = None,
        cfi_node: str | None = None,
        cff_node: str | None = None,
        total_cf_node: str | None = None,
        capex_node: str | None = None,
        dividends_node: str | None = None,
        ppe_additions_node: str | None = None,
        intangible_additions_node: str | None = None,
        dividends_equity_node: str | None = None,
        debt_balance_nodes: list[tuple[str, str | None]] = ...,
        cs_interest_node: str | None = None,
        wc_change_cf_node: str | None = None,
        current_assets_nodes: list[str] = ...,
        current_liabilities_nodes: list[str] = ...,
        opening_cash: DatedOpening | None = None,
        opening_retained_earnings: DatedOpening | None = None,
        config: CheckConfig | dict[str, Any] | None = None,
    ) -> None: ...
    @property
    def cash_node(self) -> str:
        """
        Cash balance node.

        This property does not raise.

        Returns
        -------
        str
            Cash balance node.
        """
    @property
    def retained_earnings_node(self) -> str:
        """
        Retained-earnings balance node.

        This property does not raise.

        Returns
        -------
        str
            Retained-earnings balance node.
        """
    @property
    def net_income_node(self) -> str:
        """
        Net-income node.

        This property does not raise.

        Returns
        -------
        str
            Net-income node.
        """
    @property
    def assets_nodes(self) -> list[str]:
        """
        Nodes summed to total assets.

        This property does not raise.

        Returns
        -------
        list[str]
            Nodes summed to total assets.
        """
    @property
    def liabilities_nodes(self) -> list[str]:
        """
        Nodes summed to total liabilities.

        This property does not raise.

        Returns
        -------
        list[str]
            Nodes summed to total liabilities.
        """
    @property
    def equity_nodes(self) -> list[str]:
        """
        Nodes summed to total equity.

        This property does not raise.

        Returns
        -------
        list[str]
            Nodes summed to total equity.
        """
    @property
    def ppe_node(self) -> str | None:
        """
        Net PP&E node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Net PP&E node, or ``None``.
        """
    @property
    def depreciation_node(self) -> str | None:
        """
        Depreciation-expense node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Depreciation-expense node, or ``None``.
        """
    @property
    def interest_expense_node(self) -> str | None:
        """
        Interest-expense node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Interest-expense node, or ``None``.
        """
    @property
    def tax_expense_node(self) -> str | None:
        """
        Tax-expense node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Tax-expense node, or ``None``.
        """
    @property
    def pretax_income_node(self) -> str | None:
        """
        Pre-tax income node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Pre-tax income node, or ``None``.
        """
    @property
    def cfo_node(self) -> str | None:
        """
        Cash from operations node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Cash from operations node, or ``None``.
        """
    @property
    def cfi_node(self) -> str | None:
        """
        Cash from investing node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Cash from investing node, or ``None``.
        """
    @property
    def cff_node(self) -> str | None:
        """
        Cash from financing node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Cash from financing node, or ``None``.
        """
    @property
    def total_cf_node(self) -> str | None:
        """
        Net change in cash node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Net change in cash node, or ``None``.
        """
    @property
    def capex_node(self) -> str | None:
        """
        Capital-expenditure node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Capital-expenditure node, or ``None``.
        """
    @property
    def dividends_node(self) -> str | None:
        """
        Dividends-paid node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Dividends-paid node, or ``None``.
        """
    @property
    def ppe_additions_node(self) -> str | None:
        """
        PP&E additions node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            PP&E additions node, or ``None``.
        """
    @property
    def intangible_additions_node(self) -> str | None:
        """
        Intangible additions node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Intangible additions node, or ``None``.
        """
    @property
    def dividends_equity_node(self) -> str | None:
        """
        Dividends node in the equity roll-forward, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Dividends node in the equity roll-forward, or ``None``.
        """
    @property
    def debt_balance_nodes(self) -> list[Any]:
        """
        ``(balance_node, rate_node)`` pairs for interest reconciliation.

        This property does not raise.

        Returns
        -------
        list[Any]
            ``(balance_node, rate_node)`` pairs for interest reconciliation.
        """
    @property
    def cs_interest_node(self) -> str | None:
        """
        Capital-structure interest node, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Capital-structure interest node, or ``None``.
        """
    @property
    def wc_change_cf_node(self) -> str | None:
        """
        Working-capital change node on the cash-flow statement, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Working-capital change node on the cash-flow statement, or ``None``.
        """
    @property
    def current_assets_nodes(self) -> list[str]:
        """
        Current-asset nodes.

        This property does not raise.

        Returns
        -------
        list[str]
            Current-asset nodes.
        """
    @property
    def config(self) -> CheckConfig:
        """
        Comparison and reporting policy of the suite.

        This property does not raise.

        Returns
        -------
        CheckConfig
            The policy the suite built from this mapping runs under.
            Identities are compared exactly unless it states a tolerance.
        """
    @property
    def opening_cash(self) -> dict[str, Any] | None:
        """
        Opening cash at the first period boundary, or ``None``.

        This property does not raise.

        Returns
        -------
        dict[str, Any] | None
            ``{"date", "value"}``: the ISO date of the balance and its value,
            a number or ``{"amount", "currency"}``. ``None`` leaves the cash
            roll-forward out of the suite.
        """
    @property
    def opening_retained_earnings(self) -> dict[str, Any] | None:
        """
        Opening retained earnings at the first period boundary, or ``None``.

        This property does not raise.

        Returns
        -------
        dict[str, Any] | None
            ``{"date", "value"}`` as for :attr:`opening_cash`. ``None``
            leaves the retained-earnings reconciliation out of the suite.
        """
    @property
    def current_liabilities_nodes(self) -> list[str]:
        """
        Current-liability nodes.

        This property does not raise.

        Returns
        -------
        list[str]
            Current-liability nodes.
        """
    @property
    def all_nodes(self) -> list[str]:
        """
        Every node id referenced by the mapping.

        This property does not raise.

        Returns
        -------
        list[str]
            Every node id referenced by the mapping.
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
    def from_json(json: str) -> ThreeStatementMapping:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        ThreeStatementMapping
            The value decoded from the supplied JSON document.

        Raises
        ------
        ValueError
            If ``json`` is not a valid ``ThreeStatementMapping`` document.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ThreeStatementMapping
        >>> ThreeStatementMapping.from_json("{")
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

def render_check_report_html(report: CheckReport | CheckReportWire) -> str:
    """Render a check report as HTML with inline styles.

    Parameters
    ----------
    report : CheckReport | dict
        Typed report or its serde dict.

    Returns
    -------
    str
        HTML-formatted report suitable for Jupyter notebooks.

    Raises
    ------
    ValueError
        If ``report`` is not a valid ``CheckReport`` payload.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import render_check_report_html
    >>> render_check_report_html({})
    Traceback (most recent call last):
    ValueError: ...
    """

def render_check_report_text(report: CheckReport | CheckReportWire) -> str:
    """Render a check report as plain text.

    Parameters
    ----------
    report : CheckReport | dict
        Typed report or its serde dict.

    Returns
    -------
    str
        Human-readable plain-text report.

    Raises
    ------
    ValueError
        If ``report`` is not a valid ``CheckReport`` payload.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import render_check_report_text
    >>> render_check_report_text({})
    Traceback (most recent call last):
    ValueError: ...
    """

def run_checks(model: FinancialModelSpec, spec: CheckSuiteSpec, results: StatementResult | None = None) -> CheckReport:
    """Run checks from a suite spec against a model.

    Resolves both built-in and formula checks from the spec, evaluates the
    model (unless ``results`` is supplied), and returns a full check report.

    Parameters
    ----------
    model : FinancialModelSpec
        A ``FinancialModelSpec``.
    spec : CheckSuiteSpec | dict
        Typed ``finstack_quant.statements.CheckSuiteSpec`` or its serde dict.
    results : StatementResult | None
        Pre-computed evaluation results, or a rollup of them
        (``StatementResult.rollup``), which is checked at its target periods;
        when provided the model is not re-evaluated. Accounting identity checks require supplied node-unit
        metadata to agree with the model's declarations or explicit monetary values.

    Returns
    -------
    CheckReport
        Typed report with summary, findings, JSON, and DataFrame accessors.

    Raises
    ------
    ValueError
        If a spec payload is malformed, a check configuration
        is invalid, formula parsing or evaluation fails, accounting operands
        have incompatible currencies/units, or supplied result units conflict
        with the model's declarations or explicit monetary values.
    KeyError
        If a check references a node missing from the model.

    Examples
    --------
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import run_checks
    >>> b = ModelBuilder("m")
    >>> _ = b.periods("2024Q1..Q2", None)
    >>> _ = b.value("revenue", [("2024Q1", 1.0), ("2024Q2", 2.0)])
    >>> spec = {
    ...     "name": "s",
    ...     "builtin_checks": [],
    ...     "formula_checks": [
    ...         {
    ...             "id": "pos",
    ...             "name": "positive",
    ...             "category": "internal_consistency",
    ...             "severity": "error",
    ...             "mode": "predicate",
    ...             "scope": "all_periods",
    ...             "formula": "revenue > 0",
    ...             "message_template": "bad {period}",
    ...         }
    ...     ],
    ... }
    >>> run_checks(b.build(), spec).passed
    True
    """

def run_credit_underwriting_checks(
    model: FinancialModelSpec, mapping: CreditMapping | CreditMappingWire, results: StatementResult | None = None
) -> CheckReport:
    """Run the built-in credit-underwriting check suite.

    Parameters
    ----------
    model : FinancialModelSpec
        A ``FinancialModelSpec``.
    mapping : CreditMapping | dict
        Typed node mapping or its serde dict.
    results : StatementResult | None
        Pre-computed evaluation results; skips re-evaluation when provided.

    Returns
    -------
    CheckReport
        Typed report with summary, findings, JSON, and DataFrame accessors.

    Raises
    ------
    ValueError
        If the mapping is malformed or the evaluation fails.
    KeyError
        If ``results`` is omitted and a model formula references a node that
        does not exist. A mapped node that is missing from the model does not
        raise: its check is skipped or reported as a finding.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CreditMapping, run_credit_underwriting_checks
    >>> mapping = CreditMapping(debt_node="total_debt", ebitda_node="ebitda", interest_expense_node="interest_expense")
    >>> callable(run_credit_underwriting_checks)
    True
    """

def run_three_statement_checks(
    model: FinancialModelSpec,
    mapping: ThreeStatementMapping | ThreeStatementMappingWire,
    results: StatementResult | None = None,
) -> CheckReport:
    """Run the built-in three-statement check suite.

    Parameters
    ----------
    model : FinancialModelSpec
        A ``FinancialModelSpec``.
    mapping : ThreeStatementMapping | dict
        Typed node mapping or its serde dict.
    results : StatementResult | None
        Pre-computed evaluation results; skips re-evaluation when provided.
        Supplied accounting-node units must agree with the model's declarations
        or explicit monetary values.

    Returns
    -------
    CheckReport
        Typed report with summary, findings, JSON, and DataFrame accessors.

    Raises
    ------
    ValueError
        If a mapping payload is malformed, evaluation fails,
        accounting operands have incompatible currencies/units, or supplied
        result units conflict with model declarations or explicit monetary values.
    KeyError
        If ``results`` is omitted and a model formula references a node that
        does not exist. A mapped node that is missing from the model does not
        raise: its check is skipped or reported as a finding.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import ThreeStatementMapping, run_three_statement_checks
    >>> mapping = ThreeStatementMapping(
    ...     cash_node="cash",
    ...     retained_earnings_node="retained_earnings",
    ...     net_income_node="net_income",
    ...     assets_nodes=["assets"],
    ...     liabilities_nodes=["liabilities"],
    ...     equity_nodes=["equity"],
    ... )
    >>> callable(run_three_statement_checks)
    True
    """
