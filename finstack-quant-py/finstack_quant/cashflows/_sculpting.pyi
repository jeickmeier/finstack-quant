"""Stub declarations mirroring ``finstack-quant-py/src/bindings/cashflows/sculpting.rs``."""

from __future__ import annotations

from typing import Any
import pandas as pd
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.cashflows import SculptedPeriod, SculptingRequest
from finstack_quant.cashflows.builder import AmortizationSpec, CashFlowSchedule
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import SculptedDebtResultPlots

class SculptedDebtResult(_FactoryOnly):
    """
    DSCR-sculpted debt sizing result, schedule, and per-period coverage diagnostics.

    Returned by :func:`sculpt_debt` or deserialized via :meth:`from_json`.
    Provides typed accessors for the sized principal, binding constraint,
    replayable :class:`AmortizationSpec`, materialized
    :class:`CashFlowSchedule`, and tabular exports of per-period DSCR metrics.

    Examples
    --------
    >>> from finstack_quant.cashflows import sculpt_debt
    >>> req = {
    ...     "issue_date": "2025-01-15",
    ...     "maturity": "2026-01-15",
    ...     "currency": "USD",
    ...     "cfads": [
    ...         ["2025-07-15", {"amount": "650000", "currency": "USD"}],
    ...         ["2026-01-15", {"amount": "650000", "currency": "USD"}],
    ...     ],
    ...     "target_dscr": {"type": "constant", "dscr": 1.3},
    ...     "rate": {"fixed": {"rate": "0.06"}},
    ...     "schedule": {
    ...         "frequency": {"count": 6, "unit": "months"},
    ...         "day_count": "30_360",
    ...         "business_day_convention": "unadjusted",
    ...         "calendar_id": "weekends_only",
    ...         "stub": "none",
    ...         "grid": "natural",
    ...         "adjust_accrual_dates": False,
    ...         "payment_lag_days": 0,
    ...     },
    ... }
    >>> res = sculpt_debt(req)
    >>> res.binding_constraint
    'dscr'
    """

    @staticmethod
    def from_json(json: str) -> SculptedDebtResult:
        """
        Deserialize a ``SculptedDebtResult`` from canonical JSON.

        Parameters
        ----------
        json : str
            JSON string representing a ``SculptedDebtResult``.

        Returns
        -------
        SculptedDebtResult
            The deserialized sculpting result.

        Raises
        ------
        ValueError
            If the JSON payload is malformed or invalid.

        Examples
        --------
        >>> from finstack_quant.cashflows import SculptedDebtResult, sculpt_debt
        >>> req = {
        ...     "issue_date": "2025-01-15",
        ...     "maturity": "2026-01-15",
        ...     "currency": "USD",
        ...     "cfads": [
        ...         ["2025-07-15", {"amount": "650000", "currency": "USD"}],
        ...         ["2026-01-15", {"amount": "650000", "currency": "USD"}],
        ...     ],
        ...     "target_dscr": {"type": "constant", "dscr": 1.3},
        ...     "rate": {"fixed": {"rate": "0.06"}},
        ...     "schedule": {
        ...         "frequency": {"count": 6, "unit": "months"},
        ...         "day_count": "30_360",
        ...         "business_day_convention": "unadjusted",
        ...         "calendar_id": "weekends_only",
        ...         "stub": "none",
        ...         "grid": "natural",
        ...         "adjust_accrual_dates": False,
        ...         "payment_lag_days": 0,
        ...     },
        ... }
        >>> res = sculpt_debt(req)
        >>> SculptedDebtResult.from_json(res.to_json()).binding_constraint
        'dscr'
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this result to canonical JSON.

        Returns
        -------
        str
            Canonical JSON string.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def plot(self) -> SculptedDebtResultPlots:
        """
        Charts of this sculpted debt.

        ``debt.plot()`` compares cash available with debt service, and
        ``debt.plot(coverage=True)`` the coverage ratio with its target.
        See :class:`~finstack_quant.reporting.accessors.SculptedDebtResultPlots`.

        Returns
        -------
        SculptedDebtResultPlots
            Chart helper bound to this sculpted debt.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def sized_principal(self) -> Money:
        """
        Final sized initial principal respecting all active constraints.

        Returns
        -------
        Money
            Sized initial debt notional in the request currency.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def unconstrained_principal(self) -> Money:
        """
        Pure DSCR-sculpted capacity before ``max_debt`` and ``min_llcr`` caps.

        Returns
        -------
        Money
            Unconstrained DSCR debt capacity in the request currency.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def binding_constraint(self) -> str:
        """
        Constraint that determined ``sized_principal``: ``"dscr"``, ``"max_debt"``, or ``"min_llcr"``.

        Returns
        -------
        str
            Snake-case label of the binding sizing constraint.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def dscr_uplift_factor(self) -> float:
        """
        Uniform DSCR multiplier applied when ``max_debt`` or ``min_llcr`` bound.

        It is the largest one that every period can meet, so interest on a
        balloon can keep it low. ``1.0`` when DSCR binds or no debt service
        falls due.

        Returns
        -------
        float
            Positive scalar DSCR uplift factor.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def min_dscr(self) -> float:
        """
        Minimum realized DSCR across all periods with positive debt service.

        Returns
        -------
        float
            Minimum period DSCR ratio.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def average_dscr(self) -> float:
        """
        Total CFADS divided by total scheduled debt service over the loan life.

        Returns
        -------
        float
            Lifetime average DSCR ratio.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def llcr(self) -> float | None:
        """
        Realized Loan Life Coverage Ratio (``PV(CFADS) / sized_principal``), or ``None`` if debt is zero.

        Returns
        -------
        float | None
            Loan life coverage ratio.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def amortization(self) -> AmortizationSpec:
        """
        Read the dated amortization rule for rebuilding this loan.

        Returns
        -------
        AmortizationSpec
            Ordinary repayments use ``custom_principal``. When the schedule
            capitalizes interest, ``sculpted`` stores repayments as positive
            installments and capitalized interest as negative installments.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def schedule(self) -> CashFlowSchedule:
        """
        Materialized and validated ``CashFlowSchedule`` matching ``sized_principal`` and ``amortization``.

        Returns
        -------
        CashFlowSchedule
            Complete cashflow schedule for the sculpted facility.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def periods(self) -> list[SculptedPeriod]:
        """
        Read balances, debt service and coverage by contractual accrual period.

        Returns
        -------
        list[SculptedPeriod]
            Chronological records with ISO dates and amounts in the loan
            currency. Cash debt service includes ``interest``, ``fees`` earned
            during the period and ``scheduled_principal``. The noncash
            ``capitalized_interest`` increases the closing balance. A terminal
            balloon is redeemed separately after that balance is measured.

        Raises
        ------
        ValueError
            If conversion to Python objects fails.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export per-period sculpting diagnostics as a zero-copy ``ArrowTable``.

        Returns
        -------
        ArrowTable
            Columnar table of sculpted period cashflows and DSCR metrics.

        Raises
        ------
        ValueError
            If table assembly fails.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export per-period sculpting diagnostics as a ``pandas.DataFrame``.

        Returns
        -------
        pandas.DataFrame
            DataFrame with one row per debt-service period.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If table assembly fails.
        """
        ...

    def to_polars(self) -> Any:
        """
        Export per-period sculpting diagnostics as a ``polars.DataFrame``.

        Returns
        -------
        Any
            Polars DataFrame with one row per debt-service period.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If table assembly fails.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export per-period sculpting diagnostics as a ``pyarrow.Table``.

        Returns
        -------
        Any
            PyArrow Table with one row per debt-service period.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If table assembly fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON argument.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

def sculpt_debt(
    request: SculptingRequest,
    market: MarketContext | None = None,
) -> SculptedDebtResult:
    """
    Size debt capacity and sculpt a principal repayment schedule to target DSCR coverage.

    Parameters
    ----------
    request : SculptingRequest
        ``SculptingRequest`` wire mapping specifying ``issue_date``, ``maturity``,
        ``currency``, ``cfads``, ``target_dscr`` (``{"type": "constant", "dscr": ...}``
        or ``{"type": "stepped", "schedule": [...]}``), ``rate``, ``schedule``,
        and optional ``cfads_alignment``, ``periodic_fee_bp``, ``constraints``,
        and ``as_of``, which a floating ``rate`` requires. Enter annual rates as decimals and fees in annual basis
        points. Fees settle on their contractual dates and count toward coverage
        in the periods that earn them. Set ``constraints.non_negative_principal``
        to ``False`` to allow unpaid coupon interest to increase principal as
        payment in kind (PIK). The default is ``True``. Fees, and interest in
        the grace period, stay payable in cash and limit the debt size. PIK
        keeps 12 decimal places, so when the last periods pay no cash the closing balance can
        miss ``constraints.target_balloon`` in the last places.
    market : MarketContext | None, default None
        Optional market context supplying forward curves, historical fixings,
        and any optional ``llcr_discount_curve_id`` discount curve.

    Returns
    -------
    SculptedDebtResult
        Sized principal, binding constraint, replayable ``AmortizationSpec``,
        materialized ``CashFlowSchedule``, and per-period DSCR diagnostics.

    Raises
    ------
    ValueError
        If the terms are invalid, CFADS dates fail to align, or CFADS at the
        target coverage cannot carry the balloon to maturity.
    KeyError
        If a requested curve is absent from the supplied market.
    RuntimeError
        If the sizing solver fails to converge.

    Examples
    --------
    >>> from finstack_quant.cashflows import sculpt_debt
    >>> req = {
    ...     "issue_date": "2025-01-15",
    ...     "maturity": "2026-01-15",
    ...     "currency": "USD",
    ...     "cfads": [
    ...         ["2025-07-15", {"amount": "650000", "currency": "USD"}],
    ...         ["2026-01-15", {"amount": "650000", "currency": "USD"}],
    ...     ],
    ...     "target_dscr": {"type": "constant", "dscr": 1.3},
    ...     "rate": {"fixed": {"rate": "0.06"}},
    ...     "schedule": {
    ...         "frequency": {"count": 6, "unit": "months"},
    ...         "day_count": "30_360",
    ...         "business_day_convention": "unadjusted",
    ...         "calendar_id": "weekends_only",
    ...         "stub": "none",
    ...         "grid": "natural",
    ...         "adjust_accrual_dates": False,
    ...         "payment_lag_days": 0,
    ...     },
    ... }
    >>> assert abs(sculpt_debt(req).min_dscr - 1.3) < 1e-10
    """
    ...
