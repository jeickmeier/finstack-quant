"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/valuation/goal_seek.rs``."""

from __future__ import annotations

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.statements_analytics import DcfDriver, DcfTarget, GoalSeekSearch
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.statements import FinancialModelSpec
from finstack_quant.statements_analytics._valuation.inputs import CorporateDcfRequest
from finstack_quant.statements_analytics._valuation.sensitivity import CorporateValuationResult

class DcfGoalSeekSpec:
    """Choose the DCF input to solve, the output it must give and the search controls.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import DcfGoalSeekSpec
    >>> spec = DcfGoalSeekSpec(
    ...     driver="terminal_growth",
    ...     target="equity_value_per_share",
    ...     target_value=42.0,
    ...     target_tolerance=1e-6,
    ...     driver_tolerance=1e-10,
    ...     max_iterations=100,
    ... )
    >>> (spec.driver, spec.target_value, spec.search)
    ('terminal_growth', 42.0, None)
    """

    def __init__(
        self,
        *,
        driver: DcfDriver,
        target: DcfTarget,
        target_value: Money | float,
        target_tolerance: Money | float,
        driver_tolerance: float,
        max_iterations: int,
        search: GoalSeekSearch | None = None,
    ) -> None:
        """Validate the target, tolerances and any supplied search range.

        Parameters
        ----------
        driver : DcfDriver
            Input to solve: ``"terminal_growth"`` (stable growth, decimal rate),
            ``"wacc"`` (annual decimal rate) or ``"exit_multiple"`` (turns). It must
            be an input the request's terminal method uses.
        target : DcfTarget
            Output to match: ``"enterprise_value"``, ``"equity_value"`` or
            ``"equity_value_per_share"``.
        target_value : Money or float
            Requested output: ``Money`` in the valuation currency, or a nonnegative
            float for ``"equity_value_per_share"``.
        target_tolerance : Money or float
            Nonnegative absolute residual allowance, in the target's units.
        driver_tolerance : float
            Positive root tolerance in the driver's units.
        max_iterations : int
            Positive number of allowed root iterations after locating a bracket.
        search : GoalSeekSearch, optional
            Range of driver values, for example
            ``{"kind": "bracket", "lower": 0.0, "upper": 0.05}``. By default the
            search covers: for terminal growth, -10% up to the lowest of WACC less
            10 bp, the request's stable-growth ceiling and the H-model high growth;
            for WACC, 10 bp above the larger of zero and stable growth up to 50%;
            for an exit multiple, 0 to 100 turns.

        Raises
        ------
        ValueError
            If the target value does not fit the target, or a tolerance, the
            search range or a required key is invalid.
        """
        ...

    def to_json(self) -> str:
        """Serialize this DcfGoalSeekSpec to its native JSON representation.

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
    def from_json(json: str) -> DcfGoalSeekSpec:
        """Read a DcfGoalSeekSpec from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        DcfGoalSeekSpec
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the DcfGoalSeekSpec contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import DcfGoalSeekSpec
        >>> try:
        ...     DcfGoalSeekSpec.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def driver(self) -> DcfDriver:
        """Return the DCF input to solve.

        Returns
        -------
        DcfDriver
            ``"terminal_growth"``, ``"wacc"`` or ``"exit_multiple"``.

        Raises
        ------
        ValueError
            If the stored value cannot be converted to its wire form.
        """
        ...

    @property
    def target(self) -> DcfTarget:
        """Return the DCF output to match.

        Returns
        -------
        DcfTarget
            ``"enterprise_value"``, ``"equity_value"`` or ``"equity_value_per_share"``.

        Raises
        ------
        ValueError
            If the stored value cannot be converted to its wire form.
        """
        ...

    @property
    def target_value(self) -> Money | float:
        """Return the requested output.

        Returns
        -------
        Money | float
            ``Money`` in the valuation currency, or a float for a per-share target.

        Raises
        ------
        MemoryError
            If a Python representation cannot be allocated.
        """
        ...

    @property
    def target_tolerance(self) -> Money | float:
        """Return the absolute residual allowance.

        Returns
        -------
        Money | float
            Nonnegative tolerance in the units of ``target_value``.

        Raises
        ------
        MemoryError
            If a Python representation cannot be allocated.
        """
        ...

    @property
    def driver_tolerance(self) -> float:
        """Return the root tolerance.

        Reading this property never raises.

        Returns
        -------
        float
            Positive tolerance in the driver's units.
        """
        ...

    @property
    def max_iterations(self) -> int:
        """Return the root iteration budget.

        Reading this property never raises.

        Returns
        -------
        int
            Maximum iterations after a bracket is found.
        """
        ...

    @property
    def search(self) -> GoalSeekSearch | None:
        """Return the requested search range.

        Returns
        -------
        GoalSeekSearch | None
            Tagged search record, or None for the default range.

        Raises
        ------
        ValueError
            If the stored value cannot be converted to its wire form.
        """
        ...

class DcfGoalSeekResult(_FactoryOnly):
    """Solved DCF input, the output it gives and the full valuation there.

    Examples
    --------
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import (
    ...     CorporateDcfRequest,
    ...     DcfGoalSeekSpec,
    ...     DcfInputs,
    ...     DcfProjection,
    ...     StatementValuationCut,
    ...     TerminalFcffBasis,
    ...     TerminalValueSpec,
    ...     dcf_goal_seek,
    ... )
    >>> b = ModelBuilder("implied-growth").periods("2025..2025").currency("USD")
    >>> _ = b.source_snapshot("forecast-at-2024-close")
    >>> model = b.value_money("ufcf", [("2025", Money(100, "USD"))]).build()
    >>> request = CorporateDcfRequest(
    ...     cut=StatementValuationCut("2024-12-31", "2024-12-31", "USD"),
    ...     inputs=DcfInputs(wacc=0.10, terminal_value=TerminalValueSpec.gordon_growth(0.02), net_debt_override=50),
    ...     projection=DcfProjection(
    ...         terminal_date="2026-01-01", normalized_annual_fcff=TerminalFcffBasis.authored(Money(100, "USD"))
    ...     ),
    ... )
    >>> spec = DcfGoalSeekSpec(
    ...     driver="terminal_growth",
    ...     target="equity_value",
    ...     target_value=Money(1450, "USD"),
    ...     target_tolerance=Money(0.01, "USD"),
    ...     driver_tolerance=1e-10,
    ...     max_iterations=100,
    ... )
    >>> result = dcf_goal_seek(model, request, spec)
    >>> (result.driver, f"{result.solved_value:.4%}")
    ('terminal_growth', '3.3345%')
    """

    @property
    def driver(self) -> DcfDriver:
        """Return the input that was solved.

        Returns
        -------
        DcfDriver
            ``"terminal_growth"``, ``"wacc"`` or ``"exit_multiple"``.

        Raises
        ------
        ValueError
            If the stored value cannot be converted to its wire form.
        """
        ...

    @property
    def solved_value(self) -> float:
        """Return the solved input.

        Reading this property never raises.

        Returns
        -------
        float
            Decimal rate for growth or WACC, turns for an exit multiple.
        """
        ...

    @property
    def target(self) -> DcfTarget:
        """Return the output that was matched.

        Returns
        -------
        DcfTarget
            ``"enterprise_value"``, ``"equity_value"`` or ``"equity_value_per_share"``.

        Raises
        ------
        ValueError
            If the stored value cannot be converted to its wire form.
        """
        ...

    @property
    def target_value(self) -> Money | float:
        """Return the requested output.

        Returns
        -------
        Money | float
            Requested amount, or a float for a per-share target.

        Raises
        ------
        MemoryError
            If a Python representation cannot be allocated.
        """
        ...

    @property
    def achieved_value(self) -> Money | float:
        """Return the output of the fresh valuation at the solved input.

        Returns
        -------
        Money | float
            Achieved amount, or a float for a per-share target.

        Raises
        ------
        MemoryError
            If a Python representation cannot be allocated.
        """
        ...

    @property
    def residual(self) -> Money | float:
        """Return the achieved less the requested output.

        Returns
        -------
        Money | float
            Signed difference in the units of ``target_value``.

        Raises
        ------
        MemoryError
            If a Python representation cannot be allocated.
        """
        ...

    @property
    def target_tolerance(self) -> Money | float:
        """Return the absolute residual allowance.

        Returns
        -------
        Money | float
            Tolerance the residual was checked against.

        Raises
        ------
        MemoryError
            If a Python representation cannot be allocated.
        """
        ...

    @property
    def driver_tolerance(self) -> float:
        """Return the root tolerance.

        Reading this property never raises.

        Returns
        -------
        float
            Positive tolerance in the driver's units.
        """
        ...

    @property
    def search(self) -> GoalSeekSearch:
        """Return the range that was searched.

        Returns
        -------
        GoalSeekSearch
            Tagged search record: the requested one, or the default used in its place.

        Raises
        ------
        ValueError
            If the stored value cannot be converted to its wire form.
        """
        ...

    @property
    def evaluations(self) -> int:
        """Return the number of DCF valuations.

        Reading this property never raises.

        Returns
        -------
        int
            Valuation count, including the final fresh one.
        """
        ...

    @property
    def valuation(self) -> CorporateValuationResult:
        """Return the full valuation at the solved input.

        Reading this property never raises.

        Returns
        -------
        CorporateValuationResult
            Fresh ``evaluate_dcf`` result: values, bridge and period detail.
        """
        ...

    def to_json(self) -> str:
        """Serialize this DcfGoalSeekResult to its native JSON representation.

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
    def from_json(json: str) -> DcfGoalSeekResult:
        """Read a DcfGoalSeekResult from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        DcfGoalSeekResult
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the DcfGoalSeekResult contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import DcfGoalSeekResult
        >>> try:
        ...     DcfGoalSeekResult.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

def dcf_goal_seek(
    model: FinancialModelSpec,
    request: CorporateDcfRequest,
    spec: DcfGoalSeekSpec,
    market: MarketContext | None = None,
) -> DcfGoalSeekResult:
    """Solve the terminal growth, WACC or exit multiple that gives a target value.

    Answers questions such as "which perpetual growth rate does this equity price
    imply?". Every other input of the request stays fixed, and the value the
    request gives for the solved input is not used. The result comes from a fresh
    ``evaluate_dcf`` at the solved input.

    Value rises or falls steadily with growth and with the multiple, so those
    roots are unique. A forecast whose cash flows change sign can have several
    WACC roots: pass a ``search`` range that holds the one wanted.

    Parameters
    ----------
    model : FinancialModelSpec
        Statement model with a source snapshot and the forecast cash flow.
    request : CorporateDcfRequest
        Valuation cut, WACC, terminal method, equity bridge and share count.
    spec : DcfGoalSeekSpec
        Input to solve, target output, tolerances and optional search range. A
        range must keep stable growth below WACC and any elected ceiling, WACC
        above zero and the multiple nonnegative.
    market : MarketContext, optional
        Market data for linked capital-structure instruments; empty by default.

    Returns
    -------
    DcfGoalSeekResult
        Solved input, achieved output, residual and the valuation there.

    Raises
    ------
    ValueError
        If the terminal method does not use the input, the target is in another
        currency, a per-share target has no ``shares_outstanding``, the range
        leaves the valuation domain, or the DCF inputs are invalid. Also if no
        value in the range gives the target (the message states the output at
        both ends) or the achieved output misses the tolerance.
    KeyError
        If the model has no value for a cash flow or balance the DCF needs.
    RuntimeError
        If a linked capital-structure instrument cannot be evaluated.

    Examples
    --------
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import (
    ...     CorporateDcfRequest,
    ...     DcfGoalSeekSpec,
    ...     DcfInputs,
    ...     DcfProjection,
    ...     StatementValuationCut,
    ...     TerminalFcffBasis,
    ...     TerminalValueSpec,
    ...     dcf_goal_seek,
    ... )
    >>> b = ModelBuilder("implied-growth").periods("2025..2025").currency("USD")
    >>> _ = b.source_snapshot("forecast-at-2024-close")
    >>> model = b.value_money("ufcf", [("2025", Money(100, "USD"))]).build()
    >>> request = CorporateDcfRequest(
    ...     cut=StatementValuationCut("2024-12-31", "2024-12-31", "USD"),
    ...     inputs=DcfInputs(wacc=0.10, terminal_value=TerminalValueSpec.gordon_growth(0.02), net_debt_override=50),
    ...     projection=DcfProjection(
    ...         terminal_date="2026-01-01", normalized_annual_fcff=TerminalFcffBasis.authored(Money(100, "USD"))
    ...     ),
    ... )
    >>> spec = DcfGoalSeekSpec(
    ...     driver="terminal_growth",
    ...     target="equity_value",
    ...     target_value=Money(1450, "USD"),
    ...     target_tolerance=Money(0.01, "USD"),
    ...     driver_tolerance=1e-10,
    ...     max_iterations=100,
    ... )
    >>> implied = dcf_goal_seek(model, request, spec)
    >>> f"{implied.solved_value:.4%}"
    '3.3345%'
    >>> round(implied.valuation.enterprise_value.amount, 4)
    1500.0
    """
    ...
