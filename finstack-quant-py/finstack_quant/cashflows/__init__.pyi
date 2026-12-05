"""
Cashflow schedule construction, accrual, and aggregation.

Root bindings for ``finstack-quant-cashflows``. Build schedules from a
``CashflowScheduleBuildSpec`` with :func:`build_cashflow_schedule`, assemble
schedules with :mod:`finstack_quant.cashflows.builder`, and compute accrual or
period aggregations with the domain submodules.

Examples:
>>> import datetime
>>> from finstack_quant.core.cashflow import CFKind, CashFlow
>>> from finstack_quant.core.money import Money
>>> CashFlow(datetime.date(2025, 6, 15), Money(100.0, "USD"), CFKind.FIXED, 0.0).amount.amount
100.0

"""

from __future__ import annotations

from finstack_quant.cashflows import accrual as accrual
from finstack_quant.cashflows import aggregation as aggregation
from finstack_quant.cashflows import builder as builder
from finstack_quant.cashflows import fixings as fixings
from finstack_quant.cashflows import schema as schema

from finstack_quant.cashflows._schedule_json import (
    build_cashflow_schedule as build_cashflow_schedule,
)
from finstack_quant.cashflows._sculpting import (
    SculptedDebtResult as SculptedDebtResult,
    sculpt_debt as sculpt_debt,
)

__all__ = [
    "SculptedDebtResult",
    "accrual",
    "aggregation",
    "build_cashflow_schedule",
    "builder",
    "fixings",
    "schema",
    "sculpt_debt",
]
