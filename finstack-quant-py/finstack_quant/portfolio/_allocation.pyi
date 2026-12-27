"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/allocation.rs``."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from decimal import Decimal
from typing import Any, Literal
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.portfolio import (
    AllocationCovarianceProvenance,
    AllocationSampleProvenance,
    RiskBudgetControls,
    WeightAllocationSpecDict,
)
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import WeightAllocationResultPlots

class StrategyAllocationInput:
    """One strategy's inputs to the selected allocation scheme.

    Examples
    --------
    >>> from decimal import Decimal
    >>> from finstack_quant.portfolio import StrategyAllocationInput
    >>> strategy = StrategyAllocationInput("credit", fixed_weight="0.5")
    >>> strategy.fixed_weight == Decimal("0.5")
    True
    """

    def __init__(
        self,
        id: str,
        *,
        fixed_weight: Decimal | int | str | None = None,
        returns: Sequence[float] | None = None,
        risk_budget: Decimal | int | str | None = None,
    ) -> None:
        """Store one strategy's allocation inputs.

        Parameters
        ----------
        id : str
            Stable non-empty strategy identifier used in allocation rows.
        fixed_weight : Decimal | int | str, optional
            Exact nonnegative decimal fraction for the ``"fixed"`` scheme;
            forbidden for all other schemes.
        returns : Sequence[float], optional
            Historical simple decimal returns matching ``sample["dates"]``
            intervals for ``"inverse_volatility"`` (``>= -1.0``, with
            ``-1.0`` allowed only on the final interval).
        risk_budget : Decimal | int | str, optional
            Exact nonnegative target contribution fraction for
            ``"risk_budget"``; forbidden for all other schemes.

        Raises
        ------
        TypeError
            If an argument has an incompatible Python type (such as ``float``
            or ``bool`` for an exact decimal field, or text/bytes/mapping for
            ``returns``).
        ValueError
            If an exact decimal string cannot be parsed losslessly or
            ``returns`` has a non-1-D array shape.
        PortfolioError
            If ``returns`` exceeds the allocation return-history byte limit.
        """
        ...

    def to_json(self) -> str:
        """Serialize the strategy allocation input to its Rust wire representation.

        Returns
        -------
        str
            Canonical compact JSON accepted by ``StrategyAllocationInput.from_json``.

        Raises
        ------
        ValueError
            If the stored value cannot be serialized.
        """
        ...

    @staticmethod
    def from_json(json: str) -> StrategyAllocationInput:
        """Restore the strategy allocation input from its Rust wire representation.

        Parameters
        ----------
        json : str
            JSON object with the fields and canonical decimal strings written
            by ``to_json``.

        Returns
        -------
        StrategyAllocationInput
            Reconstructed value with the stored fields.

        Raises
        ------
        ValueError
            If the JSON cannot be decoded as this wire type.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.portfolio import StrategyAllocationInput
        >>> StrategyAllocationInput.from_json('{"id":"credit","fixed_weight":"0.5"}').fixed_weight
        Decimal('0.5')
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and canonical JSON for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``from_json`` and a one-element tuple with its payload.

        Raises
        ------
        ValueError
            If the stored value cannot be serialized.
        """
        ...

    @property
    def id(self) -> str:
        """Return the strategy identifier.

        Returns
        -------
        str
            Stable identifier used to key the resulting allocation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def fixed_weight(self) -> Decimal | None:
        """Return the requested exact fixed weight.

        Returns
        -------
        Decimal | None
            Exact capital fraction for ``"fixed"``, or ``None`` when omitted.

        Raises
        ------
        ValueError
            If the stored decimal cannot be converted to Python ``Decimal``.
        """
        ...

    @property
    def returns(self) -> list[float]:
        """Return the strategy return history.

        Returns
        -------
        list[float]
            Historical simple decimal returns in chronological order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def risk_budget(self) -> Decimal | None:
        """Return the target exact risk budget.

        Returns
        -------
        Decimal | None
            Exact fraction of total strategy risk, or ``None`` when omitted.

        Raises
        ------
        ValueError
            If the stored decimal cannot be converted to Python ``Decimal``.
        """
        ...

class WeightAllocationSpec:
    """Request strategy weights and exact largest-remainder capital allocations.

    Examples
    --------
    >>> from finstack_quant.portfolio import StrategyAllocationInput, WeightAllocationSpec, allocate_weights
    >>> request = WeightAllocationSpec("equal", "100", [StrategyAllocationInput("credit")], capital_decimal_places=2)
    >>> allocate_weights(request).allocations[0]["capital"]
    '100'
    """

    def __init__(
        self,
        scheme: Literal["equal", "fixed", "inverse_volatility", "risk_budget"],
        total_capital: Decimal | int | str,
        strategies: Sequence[StrategyAllocationInput],
        *,
        capital_decimal_places: int,
        sample: AllocationSampleProvenance | Mapping[str, Any] | None = None,
        covariance: AllocationCovarianceProvenance | Mapping[str, Any] | None = None,
        risk_budget_controls: RiskBudgetControls | Mapping[str, Any] | None = None,
    ) -> None:
        """Store validated inputs to the native strategy allocator.

        Parameters
        ----------
        scheme : Literal["equal", "fixed", "inverse_volatility", "risk_budget"]
            Canonical lowercase allocation scheme identifier.
        total_capital : Decimal | int | str
            Exact signed capital to apportion across strategies.
        strategies : Sequence[StrategyAllocationInput]
            Ordered strategy rows; largest-remainder ties break by input order.
        capital_decimal_places : int
            Explicit minor-unit precision in ``0..=12`` used for half-to-even
            capital rounding and largest-remainder apportionment.
        sample : AllocationSampleProvenance | Mapping[str, Any] | None, optional
            For ``"inverse_volatility"`` only, supply ``dates`` (at least three
            strictly increasing ISO dates or ``datetime.date`` objects),
            ``cutoff`` (on or after the last valuation), ``sampling``,
            ``return_basis``, ``currency``, and ``fees`` and ``flows`` labels
            describing the treatment of charges and external cash flows.
        covariance : AllocationCovarianceProvenance | Mapping[str, Any] | None, optional
            For ``"risk_budget"`` only, supply ``strategy_ids`` (rows) and
            ``column_ids`` in strategy order, ``values`` (a square symmetric
            matrix of return covariances as nested sequences, a 2-D numeric
            array, DataFrame or Arrow table), ``horizon``, ``source``,
            ``return_basis``, ``currency`` and an ISO ``cutoff`` date.
        risk_budget_controls : RiskBudgetControls | Mapping[str, Any] | None, optional
            Required for ``"risk_budget"`` and forbidden otherwise; maps
            ``"tolerance"`` (strictly in ``(0, 1)``) and ``"max_sweeps"``
            (``1..=10_000``).

        Raises
        ------
        TypeError
            If an argument has an incompatible Python type (such as ``float``
            or ``bool`` for ``total_capital``, ``bool`` for
            ``capital_decimal_places`` or matrix entries, non-sequence
            ``strategies``, or non-mapping ``covariance``).
        ValueError
            If ``scheme`` is unknown, ``total_capital`` cannot be parsed as an
            exact decimal, ``capital_decimal_places`` is negative or above 28,
            or ``sample`` / ``covariance`` / ``risk_budget_controls`` is malformed.
        PortfolioError
            If ``strategies``, ``sample["dates"]``, or ``covariance`` dimensions
            are empty, nonsquare, or exceed the allocation workspace limit.
        """
        ...

    def to_json(self) -> str:
        """Serialize the strategy allocation specification to its Rust wire representation.

        Returns
        -------
        str
            Canonical compact JSON accepted by ``WeightAllocationSpec.from_json``.

        Raises
        ------
        ValueError
            If the stored value cannot be serialized.
        """
        ...

    @staticmethod
    def from_json(json: str) -> WeightAllocationSpec:
        """Restore the strategy allocation specification from its Rust wire representation.

        Parameters
        ----------
        json : str
            JSON object with the fields and units written by ``to_json``.

        Returns
        -------
        WeightAllocationSpec
            Reconstructed value with the stored fields.

        Raises
        ------
        PortfolioError
            If the JSON cannot be decoded as this wire type or exceeds allocation limits.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.portfolio import StrategyAllocationInput, WeightAllocationSpec
        >>> request = WeightAllocationSpec(
        ...     "equal", "100", [StrategyAllocationInput("credit")], capital_decimal_places=2
        ... )
        >>> WeightAllocationSpec.from_json(request.to_json()).total_capital == Decimal("100")
        True
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and canonical JSON for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``from_json`` and a one-element tuple with its payload.

        Raises
        ------
        ValueError
            If the stored value cannot be serialized.
        """
        ...

    @property
    def scheme(self) -> Literal["equal", "fixed", "inverse_volatility", "risk_budget"]:
        """Return the allocation scheme.

        Returns
        -------
        Literal["equal", "fixed", "inverse_volatility", "risk_budget"]
            Canonical lowercase allocation label.

        Raises
        ------
        ValueError
            If the stored scheme cannot be encoded as a wire label.
        """
        ...

    @property
    def total_capital(self) -> Decimal:
        """Return the exact requested total capital.

        Returns
        -------
        Decimal
            Exact signed amount in units of the reporting currency.

        Raises
        ------
        ValueError
            If the stored decimal cannot be converted to Python ``Decimal``.
        """
        ...

    @property
    def capital_decimal_places(self) -> int:
        """Return the explicit capital rounding precision.

        Returns
        -------
        int
            Number of decimal places in ``0..=12`` applied to apportioned capitals.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def strategies(self) -> list[StrategyAllocationInput]:
        """Return the strategy inputs.

        Returns
        -------
        list[StrategyAllocationInput]
            Typed strategy rows in allocation order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def sample(self) -> dict[str, object] | None:
        """Return the sample provenance mapping when supplied.

        Returns
        -------
        dict[str, object] | None
            Valuation dates, sampling, cutoff, return basis, currency, fees
            and flow treatment for ``"inverse_volatility"``, or ``None``.

        Raises
        ------
        ValueError
            If the stored provenance cannot be converted to Python objects.
        """
        ...

    @property
    def covariance(self) -> dict[str, object] | None:
        """Return the covariance provenance mapping when supplied.

        Returns
        -------
        dict[str, object] | None
            Ordered row and column IDs, matrix values, horizon, source, return
            basis, currency and cutoff for ``"risk_budget"``, or ``None``.

        Raises
        ------
        ValueError
            If the stored covariance provenance cannot be converted to Python objects.
        """
        ...

    @property
    def risk_budget_controls(self) -> dict[str, object] | None:
        """Return the explicit risk-budget solver controls when supplied.

        Returns
        -------
        dict[str, object] | None
            ``tolerance`` and ``max_sweeps`` mapping for ``"risk_budget"``, or ``None``.

        Raises
        ------
        ValueError
            If the stored controls cannot be converted to Python objects.
        """
        ...

class WeightAllocationResult(_FactoryOnly):
    """Strategy weight-allocation result.

    Returned by :func:`allocate_weights`.

    Examples
    --------
    >>> from finstack_quant.portfolio import allocate_weights
    >>> spec = {
    ...     "scheme": "equal",
    ...     "total_capital": "1000",
    ...     "capital_decimal_places": 2,
    ...     "strategies": [{"id": "a"}, {"id": "b"}],
    ... }
    >>> result = allocate_weights(spec)
    >>> result.source.total_capital
    Decimal('1000')
    >>> [row["weight"] for row in result.allocations]
    [0.5, 0.5]
    """

    @property
    def plot(self) -> WeightAllocationResultPlots:
        """
        Charts of this allocation.

        ``allocation.plot()`` compares the capital weight of each strategy.
        See :class:`~finstack_quant.reporting.accessors.WeightAllocationResultPlots`.

        Returns
        -------
        WeightAllocationResultPlots
            Chart helper bound to this allocation.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def source(self) -> WeightAllocationSpec:
        """Return the checked inputs retained for allocation replay.

        Returns
        -------
        WeightAllocationSpec
            Ordered strategies, exact requested capital, precision and all
            scheme-specific inputs, including any return history or covariance.

        Notes
        -----
        This accessor returns a copy and does not raise.
        """
        ...

    @property
    def scheme(self) -> str:
        """Allocation scheme applied (e.g. ``"inverse_volatility"``).

        Returns
        -------
        str
            The stored label from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def allocations(self) -> list[dict[str, object]]:
        """Per-strategy allocation rows as records.

        Each record includes ``id``, ``weight``, canonical exact decimal
        ``capital`` string, ``capital_f64``, and scheme-specific diagnostics
        (``exact_weight``, ``volatility``, or ``target_risk_budget`` /
        ``risk_contribution`` / ``risk_contribution_residual`` /
        ``relative_risk_error`` / ``is_active``).

        Returns
        -------
        list[dict[str, object]]
            JSON-shaped view of the canonical Rust field.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def diagnostics(self) -> dict[str, object]:
        """Portfolio-level rounding, conservation, sample, and solver diagnostics.

        Returns
        -------
        dict[str, object]
            JSON-shaped view of the canonical Rust field.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Per-strategy allocations as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``id``, ``weight``, ``capital`` (``f64`` presentation view),
        ``volatility``, ``risk_contribution``. The schema is pinned, so an
        empty result keeps the same dtypes as a populated one.

        Returns
        -------
        ArrowTable
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Per-strategy allocations as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Per-strategy allocations as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Per-strategy allocations as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """Serialize this result to canonical JSON.

        Returns
        -------
        str
            Canonical JSON wire document, byte-identical to the canonical wire schema.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> WeightAllocationResult:
        """Deserialize and validate a ``WeightAllocationResult`` from JSON produced by :meth:`to_json`.

        Replays the complete source request and checks the ordered rows,
        solver diagnostics and exact capital amounts against the replay.

        Parameters
        ----------
        json : str
            Canonical JSON produced by :meth:`to_json`.

        Returns
        -------
        WeightAllocationResult
            Validated instance reconstructed from the canonical JSON payload.

        Raises
        ------
        PortfolioError
            If ``json`` is malformed, omits source inputs, cannot be replayed
            within the allocation limits or disagrees with the replay.

        Examples
        --------
        >>> from finstack_quant.portfolio import WeightAllocationResult, allocate_weights
        >>> spec = {
        ...     "scheme": "equal",
        ...     "total_capital": "1000",
        ...     "capital_decimal_places": 2,
        ...     "strategies": [{"id": "a"}, {"id": "b"}],
        ... }
        >>> result = allocate_weights(spec)
        >>> WeightAllocationResult.from_json(result.to_json()).to_json() == result.to_json()
        True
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

def allocate_weights(
    spec: WeightAllocationSpec | WeightAllocationSpecDict | Mapping[str, Any],
) -> WeightAllocationResult:
    """Allocate strategy weights and exact capital amounts from a typed specification.

    For ``"inverse_volatility"`` and ``"risk_budget"``, requires explicit
    provenance (aligned valuation dates and return basis, or ordered covariance
    axes, horizon, source, and convergence controls) and solves risk budgeting
    via deterministic cyclic coordinate descent on the strictly positive-definite
    active correlation submatrix while admitting singular inactive sleeves.
    ``total_capital`` is rounded half-to-even at ``capital_decimal_places``
    (``0..=12``) and apportioned exactly via arbitrary-precision rational
    largest remainders, breaking ties in strategy input order.

    Parameters
    ----------
    spec : WeightAllocationSpec | WeightAllocationSpecDict | Mapping[str, Any]
        Typed request or wire mapping carrying ``scheme``, exact string
        ``total_capital``, explicit ``capital_decimal_places``, strategy inputs,
        and required scheme metadata.

    Returns
    -------
    WeightAllocationResult
        Typed result with ``source``, ``scheme``, ``allocations`` (exact ``capital`` strings
        and ``capital_f64`` presentation amounts), ``diagnostics``, and tabular exits.

    Raises
    ------
    TypeError
        If ``spec`` is neither a ``WeightAllocationSpec`` nor a mapping/dict.
    ValueError
        If the wire payload is malformed or contains unknown fields.
    PortfolioError
        If scheme inputs, dates, returns, covariance PSD/PD admission, or
        capital precision or allocation work limits fail validation.
    RuntimeError
        If positive weights/capitals overflow/underflow representable range
        or cyclic coordinate descent exhausts ``max_sweeps``.

    Examples
    --------
    >>> from finstack_quant.portfolio import allocate_weights
    >>> spec = {
    ...     "scheme": "equal",
    ...     "total_capital": "1000",
    ...     "capital_decimal_places": 2,
    ...     "strategies": [{"id": "a"}, {"id": "b"}],
    ... }
    >>> [entry["weight"] for entry in allocate_weights(spec).allocations]
    [0.5, 0.5]
    """
    ...
