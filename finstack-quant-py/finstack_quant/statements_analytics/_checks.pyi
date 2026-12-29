"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/checks.rs``."""

from __future__ import annotations

from datetime import date
from typing import Any
from finstack_quant.statements import CheckConfig, CheckReport
from finstack_quant.statements import FinancialModelSpec
from finstack_quant.statements import StatementResult
from finstack_quant._wire.statements_analytics import (
    CheckReport as CheckReportWire,
    CheckSuiteSpec,
    CreditPolicy as CreditPolicyWire,
    DatedOpening,
    ThreeStatementPolicy as ThreeStatementPolicyWire,
)

class CreditPolicy:
    """
    Thresholds and comparison policy of the credit-underwriting check suite.

    The suite reads its line items from the model by standard taxonomy id
    (``total_debt``, ``ebitda``, ``interest_expense``, ``free_cash_flow``,
    ``cash``, ``cash_burn``); nothing here names a node. Every parameter is
    keyword-only and optional.

    Raises
    ------
    ValueError
        If a keyword is unknown or a value does not have its wire form.
    TypeError
        If a positional argument is passed.

    Parameters
    ----------
    leverage_warn : tuple[float, float] | None
        ``(min, max)`` debt/EBITDA warning band in turns; leverage outside it
        warns. The error band is fixed at ``(0, 10)``. ``None`` uses the
        Rust default ``(0.0, 6.0)``.
    coverage_min_warn : float | None
        Minimum EBITDA/interest coverage in turns before a warning. ``None``
        uses the Rust default ``1.5``.
    config : CheckConfig | dict | None
        Comparison and reporting policy of the suite. Omitting this keyword
        or passing ``None`` selects the default exact comparison. Supply a
        tolerance for floating-point models. In JSON, omit the field to use
        the default. An explicit ``null`` is invalid.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CreditPolicy
    >>> CreditPolicy(leverage_warn=(4.0, 6.0), config=None).leverage_warn
    (4.0, 6.0)
    >>> CreditPolicy().coverage_min_warn is None
    True
    """
    def __init__(
        self,
        *,
        leverage_warn: tuple[float, float] | None = None,
        coverage_min_warn: float | None = None,
        config: CheckConfig | dict[str, Any] | None = None,
    ) -> None: ...
    @property
    def leverage_warn(self) -> tuple[float, float] | None:
        """
        ``(min, max)`` leverage warning band in turns, or ``None``.

        This property does not raise.

        Returns
        -------
        tuple[float, float] | None
            ``(min, max)`` leverage warning band in turns, or ``None`` for
            the default ``(0.0, 6.0)``.
        """
    @property
    def config(self) -> CheckConfig:
        """
        Comparison and reporting policy of the suite.

        This property does not raise.

        Returns
        -------
        CheckConfig
            The policy the suite runs under. Identities are compared exactly
            unless it states a tolerance.
        """
    @property
    def coverage_min_warn(self) -> float | None:
        """
        Minimum coverage in turns before a warning, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Minimum coverage in turns before a warning, or ``None`` for the
            default ``1.5``.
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
    def from_json(json: str) -> CreditPolicy:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        CreditPolicy
            The value decoded from the supplied JSON document.

        Raises
        ------
        ValueError
            If ``json`` is not a valid ``CreditPolicy`` document, including one
            that carries a node key of the removed node mappings.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditPolicy
        >>> CreditPolicy.from_json("{")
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

class ThreeStatementPolicy:
    """
    Dated openings and comparison policy of the three-statement check suite.

    The suite reads its line items from the model by standard taxonomy id
    (``total_assets``, ``net_income``, ``cash``, ...); nothing here names a
    node. Every parameter is keyword-only and optional.

    Raises
    ------
    ValueError
        If a keyword is unknown or a value does not have its wire form.
    TypeError
        If a positional argument is passed.

    Parameters
    ----------
    opening_cash : DatedOpening | None
        Opening cash at the start of the first period, as
        ``{"date": "2025-01-01", "value": 80.0}`` (``value`` is a number, or
        ``{"amount", "currency"}`` for money). Without it the cash
        roll-forward, and so the suite, is incomplete.
    opening_retained_earnings : DatedOpening | None
        Opening retained earnings at the start of the first period, in the
        same form. Without it the retained-earnings reconciliation, and so
        the suite, is incomplete.
    opening_dividends_payable : DatedOpening | None
        Dividends payable at the start of the first period, in the same form.
        It is read only when the model has ``dividends_payable``, whose
        movement bridges dividends declared to dividends paid. Without it the
        dividend reconciliation does not compare the first period, and so the
        suite is incomplete.
    config : CheckConfig | dict | None
        Comparison and reporting policy of the suite. Omitting this keyword
        or passing ``None`` selects the default exact comparison. Supply a
        tolerance for floating-point models. In JSON, omit the field to use
        the default. An explicit ``null`` is invalid.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import ThreeStatementPolicy
    >>> policy = ThreeStatementPolicy(opening_cash={"date": "2025-01-01", "value": 80.0}, config=None)
    >>> policy.opening_cash["value"]
    80.0
    >>> ThreeStatementPolicy().opening_cash is None
    True
    """
    def __init__(
        self,
        *,
        opening_cash: DatedOpening | None = None,
        opening_retained_earnings: DatedOpening | None = None,
        opening_dividends_payable: DatedOpening | None = None,
        config: CheckConfig | dict[str, Any] | None = None,
    ) -> None: ...
    @property
    def config(self) -> CheckConfig:
        """
        Comparison and reporting policy of the suite.

        This property does not raise.

        Returns
        -------
        CheckConfig
            The policy the suite runs under. Identities are compared exactly
            unless it states a tolerance.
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
            a number or ``{"amount", "currency"}``. With ``None`` the cash
            roll-forward, and so the suite, is incomplete.
        """
    @property
    def opening_retained_earnings(self) -> dict[str, Any] | None:
        """
        Opening retained earnings at the first period boundary, or ``None``.

        This property does not raise.

        Returns
        -------
        dict[str, Any] | None
            ``{"date", "value"}`` as for :attr:`opening_cash`. With ``None``
            the retained-earnings reconciliation, and so the suite, is
            incomplete.
        """
    @property
    def opening_dividends_payable(self) -> dict[str, Any] | None:
        """
        Opening dividends payable at the first period boundary, or ``None``.

        This property does not raise.

        Returns
        -------
        dict[str, Any] | None
            ``{"date", "value"}`` as for :attr:`opening_cash`. With ``None``
            and a model that has ``dividends_payable``, the dividend
            reconciliation does not compare the first period.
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
    def from_json(json: str) -> ThreeStatementPolicy:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        ThreeStatementPolicy
            The value decoded from the supplied JSON document.

        Raises
        ------
        ValueError
            If ``json`` is not a valid ``ThreeStatementPolicy`` document, including one
            that carries a node key of the removed node mappings.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ThreeStatementPolicy
        >>> ThreeStatementPolicy.from_json("{")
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

def run_checks(
    model: FinancialModelSpec,
    observation_cutoff: date | str,
    spec: CheckSuiteSpec,
    results: StatementResult | None = None,
) -> CheckReport:
    """Run checks from a suite spec against a model.

    Resolves both built-in and formula checks from the spec, evaluates the
    model (unless ``results`` is supplied), and returns a full check report.

    Parameters
    ----------
    model : FinancialModelSpec
        A ``FinancialModelSpec``.
    observation_cutoff : date | str
        Inclusive observation date (a date or ISO ``YYYY-MM-DD``), or
        ``"full_snapshot"`` to read all observations. Supplied results must
        have been evaluated from this model at the same cutoff.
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
        If the cutoff is invalid or differs from supplied results, a spec
        payload or check configuration is invalid, formula parsing or
        evaluation fails, accounting operands have incompatible currencies or
        units, or supplied result units conflict with the model declarations.
    TypeError
        If the cutoff is neither a string nor a date-like object.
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
    >>> run_checks(b.build(), "full_snapshot", spec).passed
    True
    """

def run_credit_underwriting_checks(
    model: FinancialModelSpec,
    observation_cutoff: date | str,
    policy: CreditPolicy | CreditPolicyWire | None = None,
    results: StatementResult | None = None,
) -> CheckReport:
    """Run the built-in credit-underwriting check suite.

    The suite reads standard taxonomy items from the model by id: leverage
    from ``total_debt`` and ``ebitda``, coverage from ``ebitda`` and
    ``interest_expense``, the cash-flow sign from ``free_cash_flow``, the
    liquidity runway from ``cash`` and ``cash_burn``, and trends in
    ``ebitda`` and ``total_debt``. Leverage and coverage are the core of
    the suite: when the model lacks an item of either, that check and the
    report are ``incomplete``. Any other check whose items the model lacks
    is listed as ``unevaluated``, with one informational finding whose
    ``nodes`` are the missing ids, and does not change the report's
    outcome.

    Parameters
    ----------
    model : FinancialModelSpec
        A model whose nodes carry standard taxonomy ids, such as one imported
        with ``ModelBuilder.import_mapped``.
    observation_cutoff : date | str
        Inclusive observation date (a date or ISO ``YYYY-MM-DD``), or
        ``"full_snapshot"`` to read all observations. Supplied results must
        have been evaluated from this model at the same cutoff.
    policy : CreditPolicy | dict | None
        Warning thresholds and comparison policy, typed or as a serde dict.
        ``None`` uses the defaults.
    results : StatementResult | None
        Pre-computed evaluation results; skips re-evaluation when provided.

    Returns
    -------
    CheckReport
        Typed report with summary, findings, JSON, and DataFrame accessors.

    Raises
    ------
    ValueError
        If the cutoff is invalid or differs from supplied results, the policy
        is malformed, or the evaluation fails.
    TypeError
        If the cutoff is neither a string nor a date-like object.
    KeyError
        If ``results`` is omitted and a model formula references a node that
        does not exist. A standard item missing from the model does not
        raise: its check is reported as unevaluated, or as incomplete when
        it is a core check.

    Examples
    --------
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import run_credit_underwriting_checks
    >>> b = ModelBuilder("m")
    >>> _ = b.periods("2024Q1..Q2", None)
    >>> _ = b.value("total_debt", [("2024Q1", 400.0), ("2024Q2", 390.0)])
    >>> _ = b.value("ebitda", [("2024Q1", 80.0), ("2024Q2", 84.0)])
    >>> import json
    >>> report = json.loads(run_credit_underwriting_checks(b.build(), "full_snapshot").to_json())
    >>> by_id = {r["check_id"]: r for r in report["results"]}
    >>> by_id["fcf_sign"]["outcome"], by_id["fcf_sign"]["findings"][0]["nodes"]
    ('unevaluated', ['free_cash_flow'])
    >>> by_id["coverage_floor"]["outcome"], report["outcome"]
    ('incomplete', 'incomplete')
    """

def run_three_statement_checks(
    model: FinancialModelSpec,
    observation_cutoff: date | str,
    policy: ThreeStatementPolicy | ThreeStatementPolicyWire | None = None,
    results: StatementResult | None = None,
) -> CheckReport:
    """Run the built-in three-statement check suite.

    The suite reads standard taxonomy items from the model by id: the
    balance sheet identity from ``total_assets``, ``total_liabilities`` and
    ``total_equity``; the retained-earnings and cash roll-forwards from
    ``retained_earnings``, ``net_income``, ``dividends``, ``cash`` and
    ``net_change_in_cash`` with the policy's dated openings; and the
    depreciation, capex, dividend, interest, working-capital and tax-rate
    checks from their own items. The retained-earnings roll-forward
    subtracts ``dividends_declared``. If the model reports cash ``dividends``
    without a declared figure, the retained-earnings check is incomplete.
    The PP&E roll-forward adds
    ``ppe_additions``, or ``capex`` when the model has no such split.

    The balance sheet identity and the two roll-forwards are the core of
    the suite: when the model lacks an item of one, or the policy does not
    state its opening, that check and the report are ``incomplete``. Any
    other check that cannot run is listed as ``unevaluated``, with one
    informational finding that says why (its ``nodes`` are the missing ids
    when an item is missing, and empty when the reason is something else,
    such as a model with no capital structure); it does not change the
    report's outcome.

    Parameters
    ----------
    model : FinancialModelSpec
        A model whose nodes carry standard taxonomy ids, such as one imported
        with ``ModelBuilder.import_mapped``.
    observation_cutoff : date | str
        Inclusive observation date (a date or ISO ``YYYY-MM-DD``), or
        ``"full_snapshot"`` to read all observations. Supplied results must
        have been evaluated from this model at the same cutoff.
    policy : ThreeStatementPolicy | dict | None
        Dated openings and comparison policy, typed or as a serde dict.
        ``None`` states no opening, so both roll-forwards and the report
        are incomplete.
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
        If the cutoff is invalid or differs from supplied results, a policy
        payload is malformed, evaluation fails,
        accounting operands have incompatible currencies/units, or supplied
        result units conflict with model declarations or explicit monetary values.
    TypeError
        If the cutoff is neither a string nor a date-like object.
    KeyError
        If ``results`` is omitted and a model formula references a node that
        does not exist. A standard item missing from the model does not
        raise: its check is reported as unevaluated, or as incomplete when
        it is a core check.

    Examples
    --------
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import run_three_statement_checks
    >>> b = ModelBuilder("m")
    >>> _ = b.periods("2024Q1..Q2", None)
    >>> _ = b.value("total_assets", [("2024Q1", 100.0), ("2024Q2", 110.0)])
    >>> _ = b.value("total_liabilities", [("2024Q1", 60.0), ("2024Q2", 65.0)])
    >>> _ = b.value("total_equity", [("2024Q1", 40.0), ("2024Q2", 45.0)])
    >>> import json
    >>> report = json.loads(run_three_statement_checks(b.build(), "full_snapshot").to_json())
    >>> by_id = {r["check_id"]: r for r in report["results"]}
    >>> by_id["balance_sheet_articulation"]["outcome"]
    'pass'
    >>> by_id["effective_tax_rate"]["findings"][0]["nodes"]
    ['tax_expense', 'ebt']
    """
