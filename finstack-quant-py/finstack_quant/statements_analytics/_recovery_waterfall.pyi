"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/recovery_waterfall.rs``."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.statements_analytics import RecoveryWaterfallSpec
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import RecoveryWaterfallReportPlots
from finstack_quant.statements import FinancialModelSpec, StatementResult

class RecoveryWaterfallReport(_FactoryOnly):
    """
    Absolute-priority recovery waterfall report across enterprise-value or EBITDA-multiple cases.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import RecoveryWaterfallReport
    >>> payload = (
    ...     '{"as_of":"2025Q4","currency":"USD","ltm_ebitda":{"amount":"100","currency":"USD"},"claims":[],"cases":[]}'
    ... )
    >>> report = RecoveryWaterfallReport.from_json(payload)
    >>> (report.as_of, report.currency)
    ('2025Q4', 'USD')
    """

    @staticmethod
    def from_json(json: str) -> RecoveryWaterfallReport:
        """
        Deserialize from canonical JSON produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON-encoded ``RecoveryWaterfallReport``.

        Returns
        -------
        RecoveryWaterfallReport
            Decoded recovery waterfall report.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import RecoveryWaterfallReport
        >>> RecoveryWaterfallReport.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this report to canonical JSON.

        Returns
        -------
        str
            Canonical JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the report cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            :meth:`from_json` and the ``to_json`` text.
        """
        ...

    def cases_table(self) -> ArrowTable:
        """
        One row per valuation case with its value bridge and totals.

        Returns
        -------
        ArrowTable
            Columns ``case``, ``enterprise_value``, ``admin_costs``,
            ``eligible_cash``, ``distributable_value``, ``total_claims``,
            ``total_recovered``, ``total_recovery_fraction`` (null without
            claims), ``residual_equity_value`` (amounts in :attr:`currency`)
            and ``fulcrum`` (fulcrum tranche ids joined by ``", "``).

        Raises
        ------
        ValueError
            If the Arrow table cannot be built.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import RecoveryWaterfallReport
        >>> report = RecoveryWaterfallReport.from_json(
        ...     '{"as_of":"2025Q4","currency":"USD","ltm_ebitda":null,"claims":[],"cases":[]}'
        ... )
        >>> report.cases_table().num_rows
        0
        """
        ...

    def __repr__(self) -> str:
        """
        Return ``repr(self)``.

        Returns
        -------
        str
            Concise summary of the recovery waterfall report.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export long-form recovery rows across all cases and tranches as an ``ArrowTable``.

        Returns
        -------
        ArrowTable
            Columns ``case``, ``id``, ``rank``, ``payment_class``, ``claim``,
            ``recovered``, ``recovery_fraction``, ``shortfall``, ``is_fulcrum``,
            ``attachment_multiple``, ``detachment_multiple``, and
            ``equity_cushion_before_impairment``.

        Raises
        ------
        ValueError
            If the table cannot be constructed.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export long-form recovery rows across all cases and tranches as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            Columns match :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the frame cannot be constructed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export long-form recovery rows across all cases and tranches as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            Columns match :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the frame cannot be constructed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export long-form recovery rows across all cases and tranches as a ``pyarrow.Table``.

        Returns
        -------
        Any
            Columns match :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the table cannot be constructed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @property
    def plot(self) -> RecoveryWaterfallReportPlots:
        """
        Charts of this report.

        ``report.plot(case)`` compares recoveries and shortfalls by tranche in one
        valuation case.
        See :class:`~finstack_quant.reporting.accessors.RecoveryWaterfallReportPlots`.

        Returns
        -------
        RecoveryWaterfallReportPlots
            Chart helper bound to this report.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def as_of(self) -> str:
        """
        Reporting period identifier at which default claims are sized.

        Returns
        -------
        str
            Period identifier such as ``"2025Q4"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def currency(self) -> str:
        """
        ISO-4217 reporting currency shared by every monetary value in the report.

        Returns
        -------
        str
            Currency code such as ``"USD"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ltm_ebitda(self) -> Money | None:
        """
        LTM EBITDA from the underlying capital-structure summary.

        Returns
        -------
        Money | None
            LTM EBITDA in :attr:`currency`, or ``None`` when the LTM window is short.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def claims(self) -> list[dict[str, Any]]:
        """
        Sized default claims, attachment/detachment points, and market creation multiples.

        Returns
        -------
        list[dict[str, Any]]
            Serialized ``RecoveryTrancheClaim`` records in seniority order.

        Raises
        ------
        ValueError
            If the stored claims cannot be serialized.
        """
        ...

    @property
    def cases(self) -> list[dict[str, Any]]:
        """
        Per-case APR recovery allocation results in input case order.

        Returns
        -------
        list[dict[str, Any]]
            Serialized ``RecoveryCaseResult`` records with ``enterprise_value``,
            ``admin_costs``, ``eligible_cash``, ``distributable_value``,
            ``fulcrum_tranche_ids``, ``residual_equity_value``, and ``tranches``.
            With a ``group``, also the ``structure`` that was solved and
            ``entity_recovery``, the payments by pool and entity.

        Raises
        ------
        ValueError
            If the stored cases cannot be serialized.
        """
        ...

def recovery_waterfall(
    results: StatementResult,
    model: FinancialModelSpec,
    spec: RecoveryWaterfallSpec,
) -> RecoveryWaterfallReport:
    """
    Run an absolute-priority (APR) recovery waterfall across enterprise-value or EBITDA-multiple cases.

    Parameters
    ----------
    results : StatementResult
        Evaluated statement results containing ``cs_cashflows`` and any EBITDA/cash nodes.
    model : FinancialModelSpec
        Financial model defining the capital structure, payment classes, and period plan.
    spec : RecoveryWaterfallSpec
        Serialized ``RecoveryWaterfallSpec`` with ``summary_config``,
        ``cases`` (each naming ``valuation`` as ``enterprise_value`` or ``ebitda_multiple``),
        optional ``admin_cost_fraction`` (decimal), ``include_cash`` (bool),
        ``include_accrued_interest`` (bool), ``revolver_default_draw``
        (``"drawn_only"``, ``"full_draw_cash_retained"``, or
        ``"full_draw_cash_burned"``), and optional ``market_prices_pct`` map.
        An optional ``group`` states who owes and owns what: ``entities``,
        ``pools``, ``claims`` (``liens`` and ``obligors`` by tranche id),
        ``intercompany`` loans and the ``cash_entity``. Every case then uses
        ``{"kind": "group_values", "entities": {...}, "pools": {...}}``.

    Returns
    -------
    RecoveryWaterfallReport
        Sized claims, attachment/detachment multiples, per-case tranche recoveries,
        fulcrum identifications, and tabular export methods.

    Raises
    ------
    ValueError
        If ``spec`` is invalid, ``cases`` is empty, ``admin_cost_fraction`` is outside
        ``[0, 1]``, an EBITDA-multiple case lacks positive LTM EBITDA, ``group``
        and the case values do not fit each other, or the underlying capital
        structure cannot be consolidated.

    Examples
    --------
    >>> from datetime import date
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import recovery_waterfall
    >>> from finstack_quant.valuations.instruments import Bond
    >>> builder = ModelBuilder("borrower")
    >>> _ = builder.periods("2025..2025", None)
    >>> _ = builder.value("ebitda", [("2025", 100.0)])
    >>> _ = builder.value("cash", [("2025", 20.0)])
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .id("1L")
    ...     .notional(Money(400.0, Currency("USD")))
    ...     .issue_date(date(2024, 1, 1))
    ...     .maturity(date(2029, 12, 31))
    ...     .discount_curve_id("USD-OIS")
    ...     .build()
    ... )
    >>> _ = builder.add_debt("1L", bond)
    >>> model = builder.build()
    >>> report = recovery_waterfall(
    ...     Evaluator().evaluate(model),
    ...     model,
    ...     {
    ...         "summary_config": {"period": "2025", "ebitda_node": "ebitda", "cash_node": "cash"},
    ...         "cases": [{"name": "downside", "valuation": {"kind": "ebitda_multiple", "multiple": 3.0}}],
    ...         "admin_cost_fraction": 0.05,
    ...     },
    ... )
    >>> report.cases[0]["fulcrum_tranche_ids"]
    ['1L']
    """
    ...
