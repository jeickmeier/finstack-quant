"""Stub declarations mirroring ``finstack-quant-py/src/bindings/cashflows/schedule_json.rs``."""

from __future__ import annotations

import datetime
from finstack_quant.cashflows.builder import CashFlowSchedule
from finstack_quant.core.market_data import MarketContext
from finstack_quant._wire.cashflows import CashflowScheduleBuildSpec

def build_cashflow_schedule(
    spec: CashflowScheduleBuildSpec,
    market: MarketContext | None = None,
    as_of: datetime.date | str | None = None,
) -> CashFlowSchedule:
    """
    Build a typed ``CashFlowSchedule`` from a build spec.

    Load the market with ``MarketContext.from_json`` and pass the spec as a
    mapping. Reject duplicate keys when decoding JSON into the mapping, since
    the mapping cannot retain them. Call ``to_json()`` on the result to get
    the canonical schedule text.

    Parameters
    ----------
    spec : CashflowScheduleBuildSpec
        ``CashflowScheduleBuildSpec`` as a dict
        (``notional``, ``issue_date``, ``maturity``, ``coupon_program``,
        ``payment_program``, ``fees``, ``principal_events``,
        ``principal_exchange``). Set ``notional.opening_date`` to the date before
        whose movements the opening balance is measured. Every principal
        event requires economic ``date``, settlement ``payment_date``, signed
        ``delta``, signed ``cash`` and ``kind``. Positive cash is a receipt.
    market : MarketContext, optional
        Provides historical index fixings and the forward curves used to
        project outstanding resets.
    as_of : datetime.date or str, optional
        Valuation date overriding ``spec["as_of"]``; a floating coupon needs one
        of the two. Published observations require exact fixings. On the release date, the snapshot must mark
        the index as published to use its fixing.

    Returns
    -------
    CashFlowSchedule
        Canonical typed schedule supporting ``to_arrow()``, ``to_pandas()``,
        ``to_polars()``, and ``to_pyarrow()``.

    Raises
    ------
    ValueError
        If the spec or ``as_of`` is malformed or the schedule fails validation,
        including unsupported roll-grid/ICMA anchors, negative lags, supplied
        historical fixing gaps, curve/date/day-count/arithmetic failures, or a
        floating coupon without ``market`` and a valuation date.
    KeyError
        If a forward curve or fixing that ``market`` should supply is missing.

    Examples
    --------
    >>> from finstack_quant.cashflows import build_cashflow_schedule
    >>> spec = {
    ...     "notional": {
    ...         "initial": {"amount": "1000000", "currency": "USD"},
    ...         "amort": "none",
    ...         "opening_date": "2025-01-15",
    ...     },
    ...     "principal_exchange": "initial_and_final",
    ...     "issue_date": "2025-01-15",
    ...     "maturity": "2026-01-15",
    ...     "coupon_program": [
    ...         {
    ...             "kind": "fixed",
    ...             "spec": {
    ...                 "rate": "0.05",
    ...                 "coupon_type": "cash",
    ...                 "schedule": {
    ...                     "frequency": {"count": 6, "unit": "months"},
    ...                     "day_count": "30_360",
    ...                     "calendar_id": "weekends_only",
    ...                     "business_day_convention": "modified_following",
    ...                     "grid": "natural",
    ...                     "stub": "none",
    ...                     "adjust_accrual_dates": False,
    ...                 },
    ...             },
    ...         }
    ...     ],
    ... }
    >>> str(build_cashflow_schedule(spec).get_flows()[0].kind)
    'notional'
    """
    ...
