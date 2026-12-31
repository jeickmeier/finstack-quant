"""Stub declarations mirroring ``finstack-quant-py/src/bindings/cashflows/builder/rates.rs``."""

from __future__ import annotations

from finstack_quant.cashflows.builder._specs.amortization import AmortizationSpec, Notional
from finstack_quant.cashflows.builder._orchestrator import CashFlowBuilder
from finstack_quant.cashflows.builder._schedule import CashFlowMeta, CashFlowSchedule, merge_cashflow_schedules
from finstack_quant.cashflows.builder._specs.coupon import (
    CouponType,
    FixedCouponSpec,
    FloatingCouponSpec,
    FloatingLegCompounding,
    FloatingRateSpec,
    OvernightIndexConstraintApplication,
    StepUpCouponSpec,
)
from finstack_quant.cashflows.builder._specs.default import DefaultModelSpec
from finstack_quant.cashflows.builder._specs.fees import FeeAccrualBasis, FeeBase, FeeSpec
from finstack_quant.cashflows.builder._specs.prepayment import PrepaymentModelSpec
from finstack_quant.cashflows.builder._specs.recovery import RecoveryModelSpec
from finstack_quant.cashflows.builder._specs.schedule import PrincipalExchange, ScheduleParams

def abs_to_smm(speed: float, month: int) -> float:
    """
    Convert an ABS speed to the single-month mortality for a seasoning month.

    Mirrors Rust ``builder::abs_to_smm`` (the kernel behind
    ``PrepaymentModelSpec.abs``). The ABS convention prepays a
    constant share of the original loan count each month:
    ``SMM_t = speed / (1 - speed * (t - 1))``, capped at ``1.0`` once the
    benchmark loan count is depleted. This terminal rate continues thereafter.

    Parameters
    ----------
    speed : float
        Monthly prepayment as a decimal fraction of the original loan count
        (``0.015`` = 1.5% ABS), in ``[0, 1]``.
    month : int
        Applied loan month from origination, starting at one.

    Returns
    -------
    float
        Single-month mortality as a decimal in ``[0, 1]``.

    Raises
    ------
    ValueError
        If ``speed`` is non-finite or outside ``[0, 1]``, or ``month`` is zero.
    OverflowError
        If ``month`` is negative or exceeds 4,294,967,295.

    Examples
    --------
    >>> from finstack_quant.cashflows.builder import abs_to_smm
    >>> assert abs(abs_to_smm(0.015, 11) - 0.01764705882352941) < 1e-12
    """
    ...

def annual_to_monthly(annual: float) -> float:
    """Convert annual conditional prepayment or default mortality to monthly mortality.

    Uses ``monthly = 1 - (1 - annual) ** (1 / 12)`` for both CPR/SMM and CDR/MDR.

    Parameters
    ----------
    annual : float
        Finite annual conditional mortality as a decimal in ``[0, 1]``;
        ``0.06`` represents 6% CPR or CDR. No calendar day-count adjustment applies.

    Returns
    -------
    float
        Monthly conditional mortality as a decimal. Zero and one map to themselves.

    Raises
    ------
    ValueError
        If ``annual`` is non-finite or outside ``[0, 1]``.
    RuntimeError
        If a positive annual rate gives an unrepresentably small monthly rate.

    Examples
    --------
    >>> from finstack_quant.cashflows.builder import annual_to_monthly
    >>> assert abs(annual_to_monthly(annual=0.06) - 0.005143012831822946) < 1e-12
    """
    ...

def monthly_to_annual(monthly: float) -> float:
    """Convert monthly conditional prepayment or default mortality to annual mortality.

    Uses ``annual = 1 - (1 - monthly) ** 12`` for both SMM/CPR and MDR/CDR.

    Parameters
    ----------
    monthly : float
        Finite monthly conditional mortality as a decimal in ``[0, 1]``;
        ``0.01`` represents 1% SMM or MDR. Annualization uses twelve monthly periods.

    Returns
    -------
    float
        Annual conditional mortality as a decimal. Zero and one map to themselves.

    Raises
    ------
    ValueError
        If ``monthly`` is non-finite or outside ``[0, 1]``.

    Examples
    --------
    >>> from finstack_quant.cashflows.builder import annual_to_monthly, monthly_to_annual
    >>> assert abs(monthly_to_annual(monthly=0.005143012831822946) - 0.06) < 1e-12
    """
    ...
