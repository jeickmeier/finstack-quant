"""Stub declarations mirroring ``finstack-quant-py/src/bindings/covenants/report.rs``."""

from __future__ import annotations

from datetime import date
from decimal import Decimal
from typing import Any, Literal

import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.covenants._spec import ComparisonRounding

CovenantValue = Money | Decimal | float
CovenantScope = Literal["maintenance", "incurrence"]
CovenantOutcome = Literal[
    "passed",
    "breached",
    "indeterminate",
    "inactive",
    "waived",
    "untriggered",
    "incomplete",
    "requires_external_assessment",
]
ThresholdSource = Literal["static", "schedule", "amendment"]
HeadroomOverflow = Literal["absolute_and_relative", "relative_only"]
IndeterminateReason = Literal[
    "non_positive_denominator",
    "negative_gross_leverage",
    "negative_gross_leverage_and_non_positive_denominator",
]

class CovenantReport(_FactoryOnly):
    """Self-describing result of evaluating one covenant on one observation date.

    Distinguishes assessed outcomes (``passed`` / ``breached``) from
    ``indeterminate``, ``inactive``, ``waived``, ``untriggered``,
    ``incomplete``, and ``requires_external_assessment``.

    Construct via :meth:`CovenantEngine.evaluate` or :meth:`from_json`.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.covenants import CovenantReport
    >>> report = CovenantReport.from_json(
    ...     json.dumps({
    ...         "covenant_id": "lev",
    ...         "covenant_type": "Debt/EBITDA <= 5.00x",
    ...         "as_of": "2025-03-31",
    ...         "scope": "maintenance",
    ...         "outcome": "breached",
    ...         "actual_value": 5.5,
    ...         "threshold": 5.0,
    ...         "threshold_source": "static",
    ...         "headroom": -0.1,
    ...         "headroom_raw": -0.5,
    ...         "details": "Exceeded",
    ...     })
    ... )
    >>> report.outcome, report.passed
    ('breached', False)
    >>> report == CovenantReport.from_json(report.to_json())
    True
    """

    @staticmethod
    def from_json(json: str) -> CovenantReport:
        """Deserialize and validate a ``CovenantReport`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching the ``CovenantReport`` wire schema.

        Returns
        -------
        CovenantReport
            Validated report instance.

        Raises
        ------
        ValueError
            If ``json`` has duplicate keys, unknown fields, inconsistent outcome
            fields, blank identifiers, or non-finite numbers.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.covenants import CovenantReport
        >>> report = CovenantReport.from_json(
        ...     json.dumps({
        ...         "covenant_id": "lev",
        ...         "covenant_type": "Debt/EBITDA <= 5.00x",
        ...         "as_of": "2025-03-31",
        ...         "scope": "maintenance",
        ...         "outcome": "passed",
        ...         "actual_value": 3.5,
        ...         "threshold": 5.0,
        ...         "threshold_source": "static",
        ...         "headroom": 0.3,
        ...         "headroom_raw": 1.5,
        ...     })
        ... )
        >>> CovenantReport.from_json(report.to_json()).headroom_raw
        1.5
        """
        ...

    def to_json(self) -> str:
        """Serialize this validated report to canonical JSON text.

        Returns
        -------
        str
            Compact canonical JSON string accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the report fails validation or cannot be serialized.
        """
        ...

    @property
    def covenant_id(self) -> str:
        """Return the stable covenant instance identifier (``Covenant.label``).

        Returns
        -------
        str
            Non-blank instance label matching the engine map key. Does not raise.
        """
        ...

    @property
    def covenant_type(self) -> str:
        """Return the human-readable covenant condition aligned with its effective threshold.

        Returns
        -------
        str
            For example ``"Debt/EBITDA <= 5.00x"``. Does not raise.
        """
        ...

    @property
    def as_of(self) -> date:
        """Return the calendar observation date on which the covenant was assessed.

        Returns
        -------
        date
            Observation test date.

        Raises
        ------
        ValueError
            If the stored date falls outside Python's calendar range.
        """
        ...

    @property
    def scope(self) -> CovenantScope:
        """Return the contractual testing scope.

        Returns
        -------
        Literal["maintenance", "incurrence"]
            ``"maintenance"`` or ``"incurrence"``.

        Raises
        ------
        ValueError
            If the stored scope label cannot be serialized.
        """
        ...

    @property
    def outcome(self) -> CovenantOutcome:
        """Return the explicit evaluation outcome.

        Returns
        -------
        CovenantOutcome
            One of ``"passed"``, ``"breached"``, ``"indeterminate"``, ``"inactive"``,
            ``"waived"``, ``"untriggered"``, ``"incomplete"``, or
            ``"requires_external_assessment"``.

        Raises
        ------
        ValueError
            If the stored outcome label cannot be serialized.
        """
        ...

    @property
    def passed(self) -> bool | None:
        """Return ``True`` for ``passed``, ``False`` for ``breached``, and ``None`` otherwise.

        Returns
        -------
        bool | None
            Nullable pass flag; ``None`` for indeterminate, waived, inactive,
            untriggered, incomplete, and qualitative outcomes. Does not raise.
        """
        ...

    @property
    def is_actual(self) -> bool | None:
        """Return the caller-supplied actual/projected flag when known.

        Returns
        -------
        bool | None
            ``True`` for historical actuals, ``False`` for projections, or ``None``. Does not raise.
        """
        ...

    @property
    def actual_value(self) -> CovenantValue | None:
        """Return the observed metric value when numerically assessed.

        Returns
        -------
        Money | Decimal | float | None
            Observed value in native domain, or ``None`` when indeterminate or unassessed. Does not raise.
        """
        ...

    @property
    def threshold(self) -> CovenantValue | None:
        """Return the effective threshold after schedule and amendment resolution.

        Returns
        -------
        Money | Decimal | float | None
            Effective threshold in native domain, or ``None`` when absent. Does not raise.
        """
        ...

    @property
    def threshold_source(self) -> ThresholdSource | None:
        """Return the source that produced :attr:`threshold`.

        Returns
        -------
        Literal["static", "schedule", "amendment"] | None
            Source tag, or ``None`` when no threshold applies.

        Raises
        ------
        ValueError
            If the stored label cannot be serialized.
        """
        ...

    @property
    def headroom(self) -> float | None:
        """Return the signed cushion divided by ``|threshold|``.

        Returns
        -------
        float | None
            Relative buffer (positive = passing), or ``None`` when undefined or overflowed. Does not raise.
        """
        ...

    @property
    def headroom_raw(self) -> CovenantValue | None:
        """Return the signed absolute cushion in native metric units and precision.

        Returns
        -------
        Money | Decimal | float | None
            Absolute buffer (positive = passing), or ``None`` when unassessed or overflowed. Does not raise.
        """
        ...

    @property
    def headroom_overflow(self) -> HeadroomOverflow | None:
        """Return the overflow indicator if headroom exceeded representable bounds.

        Returns
        -------
        Literal["absolute_and_relative", "relative_only"] | None
            Overflow classification, or ``None`` when no overflow occurred.

        Raises
        ------
        ValueError
            If the stored label cannot be serialized.
        """
        ...

    @property
    def indeterminate_reason(self) -> IndeterminateReason | None:
        """Return the invalid ratio-domain reason when applicable.

        Returns
        -------
        IndeterminateReason | None
            Reason string for indeterminate ratios or contractual-breach elections.

        Raises
        ------
        ValueError
            If the stored label cannot be serialized.
        """
        ...

    @property
    def missing_metric(self) -> str | None:
        """Return the missing metric identifier when :attr:`outcome` is ``"incomplete"``.

        Returns
        -------
        str | None
            Missing observation key, or ``None`` when all required inputs were present. Does not raise.
        """
        ...

    @property
    def cure_status(self) -> dict[str, Any] | None:
        """Return separate cure-period context when an uncured episode exists on :attr:`as_of`.

        Returns
        -------
        dict[str, Any] | None
            Mapping with ``episode_id``, ``breach_date``, ``cure_deadline``, and
            ``in_cure_period``, or ``None``.

        Raises
        ------
        ValueError
            If the cure status cannot be serialized.
        """
        ...

    @property
    def applied_rounding(self) -> ComparisonRounding | None:
        """Return the agreement rounding rule actually applied during comparison.

        Returns
        -------
        ComparisonRounding | None
            Applied rounding rule, or ``None`` when unrounded or indeterminate. Does not raise.
        """
        ...

    @property
    def source_id(self) -> str | None:
        """Return the optional caller-supplied source/run identifier.

        Returns
        -------
        str | None
            Source identifier, or ``None`` when omitted. Does not raise.
        """
        ...

    @property
    def meta(self) -> dict[str, Any] | None:
        """Return the applied engine configuration metadata preserved verbatim on restore.

        Returns
        -------
        dict[str, Any] | None
            Metadata mapping when the engine carried a ``FinstackConfig``, or ``None``.

        Raises
        ------
        ValueError
            If metadata cannot be serialized.
        """
        ...

    @property
    def details(self) -> str | None:
        """Return the optional human-readable explanation of the evaluation result.

        Returns
        -------
        str | None
            Diagnostic text, or ``None`` when omitted. Does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export this report as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-row table carrying all canonical report columns.

        Raises
        ------
        ValueError
            If validation or Arrow conversion fails.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export this report as a single-row pandas DataFrame.

        Returns
        -------
        pd.DataFrame
            Single-row table carrying all canonical report columns.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If validation or conversion fails.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export this report as a single-row ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            Single-row table constructed via Arrow PyCapsule.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If validation or conversion fails.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export this report as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Single-row table constructed via Arrow PyCapsule.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If validation or conversion fails.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    def _repr_html_(self) -> str | None: ...
    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(CovenantReport.from_json, (canonical_json,))``.
        """
        ...
