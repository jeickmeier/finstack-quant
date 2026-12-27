"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/factor/risk/budget.rs``."""

from __future__ import annotations

from typing import Any

import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.models.factor.risk._contributions import PositionRiskDecomposition
from finstack_quant.reporting.accessors import RiskBudgetResultPlots

def evaluate_risk_budget_from_decomposition(
    decomp: PositionRiskDecomposition,
    target_var_share: list[float],
    utilization_threshold: float,
) -> RiskBudgetResult:
    """
    Evaluate a risk budget against a position risk decomposition.

    Reads each position's component VaR and the portfolio VaR from ``decomp``,
    then applies ``evaluate_risk_budget``. Rows keep the decomposition's position
    order, which is the order the positions were supplied to it.

    Parameters
    ----------
    decomp : PositionRiskDecomposition
        Decomposition supplying the position ids, component VaRs (losses
        negative) and portfolio VaR.
    target_var_share : list[float]
        Target fraction of portfolio VaR in ``[0, 1]`` per position, aligned
        with ``decomp.var_contributions``; a non-empty budget must sum to one
        within 0.05.
    utilization_threshold : float
        Positive finite actual-to-target ratio above which a breach is flagged.

    Returns
    -------
    RiskBudgetResult
        Per-position utilization and excess, ``total_overbudget`` and ``has_breach``.

    Raises
    ------
    TypeError
        If the threshold is a Boolean or lacks a real numeric value.
    ValueError
        If ``target_var_share`` does not have one entry per position, a target is
        non-finite or outside ``[0, 1]``, targets do not sum to one, the threshold
        is non-positive, or non-zero component VaR is paired with zero portfolio VaR.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import PositionRiskDecomposition, evaluate_risk_budget_from_decomposition
    >>> doc = '{"raw_portfolio_var":-1.0,"raw_portfolio_es":-1.2,"portfolio_var":-1.0,"portfolio_es":-1.2,"confidence":0.95,"tail_mass":null,"method":"parametric","var_contributions":[{"position_id":"P1","component_var":-1.0,"relative_var":1.0,"marginal_var":-1.0,"incremental_var":null}],"es_contributions":[],"n_positions":1,"euler_residual":0.0}'
    >>> evaluate_risk_budget_from_decomposition(PositionRiskDecomposition.from_json(doc), [1.0], 1.2).has_breach
    False
    """
    ...

def evaluate_risk_budget(
    position_ids: list[str],
    actual_var: list[float],
    target_var_share: list[float],
    portfolio_var: float,
    utilization_threshold: float,
) -> RiskBudgetResult:
    """
    Compare actual position VaR against target risk-budget shares.

    Parameters
    ----------
    position_ids : list[str]
        Unique nonblank position identifiers aligned with ``actual_var`` and
        ``target_var_share``.
    actual_var : list[float]
        Finite position component VaR amounts.
    target_var_share : list[float]
        Finite target share in ``[0, 1]`` per position; shares must sum to one
        within an absolute tolerance of ``0.05``.
    portfolio_var : float
        Finite total portfolio VaR used to convert target shares
        into target VaR amounts.
    utilization_threshold : float
        Positive finite actual-to-target ratio above which a breach is flagged.

    Returns
    -------
    RiskBudgetResult
        Typed per-position utilization, excess VaR, and breach diagnostics.

    Raises
    ------
    TypeError
        If the threshold is a Boolean or lacks a real numeric value.
    ValueError
        If input lengths differ, a position ID is blank or duplicated, or risk-budget
        inputs are invalid.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import evaluate_risk_budget
    >>> result = evaluate_risk_budget(["A", "B"], [1.0, 2.0], [0.5, 0.5], 3.0, 1.2)
    >>> (result.has_breach, result.total_overbudget)
    (True, 0.5)
    """
    ...

class PositionBudgetEntry(_FactoryOnly):
    """
    Per-position budget comparison entry.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import PositionBudgetEntry
    >>> item = PositionBudgetEntry.from_json(
    ...     '{"position_id":"P1","actual_component_var":1.0,"target_component_var":0.8,'
    ...     '"utilization":1.25,"excess":0.2,"breach":true}'
    ... )
    >>> (item.position_id, item.utilization, item.breach)
    ('P1', 1.25, True)
    """

    @staticmethod
    def from_json(json: str) -> PositionBudgetEntry:
        """
        Deserialize a risk-budget entry from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized per-position budget comparison, normally
            produced by ``PositionBudgetEntry.to_json``.

        Returns
        -------
        PositionBudgetEntry
            Validated `PositionBudgetEntry` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or cannot be deserialized into the documented portfolio type.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import PositionBudgetEntry
        >>> item = PositionBudgetEntry.from_json(
        ...     '{"position_id":"P1","actual_component_var":1.0,"target_component_var":0.8,'
        ...     '"utilization":1.25,"excess":0.2,"breach":true}'
        ... )
        >>> item.excess
        0.2
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this risk-budget entry to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `PositionBudgetEntry`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` used by :mod:`pickle`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def position_id(self) -> str:
        """
        Portfolio position identifier.

        Returns
        -------
        str
            Portfolio position identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def actual_component_var(self) -> float:
        """
        Component VaR for this position, signed as the decomposition reports it.

        Losses are negative: when the portfolio VaR is negative, a position
        that consumes risk has a negative component VaR and a hedge a
        positive one. Compare it with ``target_component_var`` through
        ``utilization`` and ``excess``, which are both on the consuming side.

        Returns
        -------
        float
            Component VaR in the decomposition's units and sign.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def target_component_var(self) -> float:
        """
        Budgeted component VaR: the target share times ``abs(portfolio_var)``.

        Always nonnegative, a level of risk consumed rather than a signed
        loss, so it is the magnitude of the budget beside a signed
        ``actual_component_var``. ``utilization`` divides the consuming-side
        component (``actual_component_var`` times the sign of the portfolio
        VaR) by this level.

        Returns
        -------
        float
            Nonnegative target level in the decomposition's units.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def utilization(self) -> float:
        """
        Actual-to-target utilization ratio.

        Returns
        -------
        float
            Actual-to-target utilization ratio on the consuming side; ``inf``
            for a position using risk with a zero target, and ``0.0`` for one
            with neither a target nor any use (never a breach).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def excess(self) -> float:
        """
        Actual component VaR less target component VaR.

        Returns
        -------
        float
            Actual component VaR less target component VaR.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def breach(self) -> bool:
        """Read the position's stored risk-budget breach status.

        Returns
        -------
        bool
            ``True`` when this position's utilization ratio strictly exceeded
            the threshold used to evaluate the budget. Utilization at the
            threshold gives ``False``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export this budget entry as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``position_id``, ``actual_component_var``,
        ``target_component_var``, ``utilization``, ``excess``, ``breach``.

        Returns
        -------
        ArrowTable
            Exactly one row, with the same schema :meth:`RiskBudgetResult.to_arrow` emits.

        Raises
        ------
        ValueError
            If the result cannot be converted into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export this budget entry as a single-row pandas ``DataFrame`` (lazily imports ``pandas``).

        Columns: ``position_id``, ``actual_component_var``,
        ``target_component_var``, ``utilization``, ``excess``, ``breach``.

        Returns
        -------
        pd.DataFrame
            Exactly one row, with the same schema
            :meth:`RiskBudgetResult.to_pandas` emits.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the result cannot be serialized into a pandas object.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export this budget entry as a single-row Polars ``DataFrame`` (lazily imports ``polars``).

        Columns: ``position_id``, ``actual_component_var``,
        ``target_component_var``, ``utilization``, ``excess``, ``breach``.

        Returns
        -------
        polars.DataFrame
            Exactly one row, with the same schema :meth:`RiskBudgetResult.to_polars` emits.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the result cannot be converted into a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export this budget entry as a single-row ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Columns: ``position_id``, ``actual_component_var``,
        ``target_component_var``, ``utilization``, ``excess``, ``breach``.

        Returns
        -------
        pyarrow.Table
            Exactly one row, with the same schema :meth:`RiskBudgetResult.to_pyarrow` emits.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the result cannot be converted into a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...

class RiskBudgetResult(_FactoryOnly):
    """
    Budget evaluation result across positions.

    Examples
    --------
    >>> from finstack_quant.models.factor.risk import RiskBudgetResult
    >>> result = RiskBudgetResult.from_json(
    ...     '{"positions":[],"total_overbudget":0.0,"has_breach":false,"utilization_threshold":1.1}'
    ... )
    >>> (result.total_overbudget, result.has_breach)
    (0.0, False)
    """

    @staticmethod
    def from_json(json: str) -> RiskBudgetResult:
        """
        Deserialize a risk-budget result from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical serialized portfolio risk-budget result, normally
            produced by ``RiskBudgetResult.to_json``.

        Returns
        -------
        RiskBudgetResult
            Validated `RiskBudgetResult` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or budget position IDs are blank or duplicated.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import RiskBudgetResult
        >>> RiskBudgetResult.from_json(
        ...     '{"positions":[],"total_overbudget":0.0,"has_breach":false,"utilization_threshold":1.1}'
        ... ).positions
        []
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this risk-budget result to JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `RiskBudgetResult`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Serialize through canonical JSON for Python pickling.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reducer tuple ``(from_json, (json,))`` used by :mod:`pickle`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def plot(self) -> RiskBudgetResultPlots:
        """
        Charts of this budget.

        ``budget.plot()`` compares each position's VaR use with its budget.
        See :class:`~finstack_quant.reporting.accessors.RiskBudgetResultPlots`.

        Returns
        -------
        RiskBudgetResultPlots
            Chart helper bound to this budget.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def total_overbudget(self) -> float:
        """
        Total amount above target risk budgets.

        Returns
        -------
        float
            Total amount above target risk budgets.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def has_breach(self) -> bool:
        """
        Whether any position exceeds the utilization threshold.
        Returns
        -------
        bool
            ``True`` when any position has :attr:`PositionBudgetEntry.breach` set.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def utilization_threshold(self) -> float:
        """
        Utilization ratio above which a position breaches its budget.

        The value supplied to the evaluation: ``1.10`` flags a position whose
        component VaR is more than 10% above its target. Charts draw the
        breach line here.

        Returns
        -------
        float
            Strictly positive utilization threshold (actual over target).

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.models.factor.risk import evaluate_risk_budget
        >>> evaluate_risk_budget(["A", "B"], [60.0, 40.0], [0.5, 0.5], 100.0, 1.1).utilization_threshold
        1.1
        """
        ...

    @property
    def positions(self) -> list[PositionBudgetEntry]:
        """
        Per-position risk-budget entries.
        Returns
        -------
        list[PositionBudgetEntry]

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the per-position budget comparison as an :class:`~finstack_quant.core.table.ArrowTable`.

        One row per entry of :attr:`positions`. The scalars
        :attr:`total_overbudget` and :attr:`has_breach` are header metadata
        and are not repeated per row.

        Columns: ``position_id``, ``actual_component_var``,
        ``target_component_var``, ``utilization`` (ratio, not percentage),
        ``excess``, ``breach`` (utilization above the threshold).

        Returns
        -------
        ArrowTable
            One row per budgeted position.

        Raises
        ------
        ValueError
            If the result cannot be converted into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the per-position budget comparison as a pandas ``DataFrame`` (lazily imports ``pandas``).

        One row per entry of :attr:`positions`. The scalars
        :attr:`total_overbudget` and :attr:`has_breach` are header metadata
        and are not repeated per row.

        Columns: ``position_id``, ``actual_component_var``,
        ``target_component_var``, ``utilization`` (ratio, not percentage),
        ``excess``.

        Returns
        -------
        pd.DataFrame
            One row per budgeted position.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If the result cannot be serialized into a pandas object.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the per-position budget comparison as a Polars ``DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            One row per budgeted position with columns ``position_id``,
            ``actual_component_var``, ``target_component_var``,
            ``utilization``, ``excess``.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If the result cannot be converted into a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the per-position budget comparison as a ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            One row per budgeted position with columns ``position_id``,
            ``actual_component_var``, ``target_component_var``,
            ``utilization``, ``excess``.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If the result cannot be converted into a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
        """
        ...
