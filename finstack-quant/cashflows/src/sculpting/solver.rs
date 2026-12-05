//! Deterministic DSCR / target-coverage debt sculpting solver.

use super::spec::{
    CfadsAlignment, SculptedDebtResult, SculptedPeriod, SculptingBindingConstraint,
    SculptingRequest,
};
use crate::builder::{
    AmortizationSpec, CashFlowBuilder, CashFlowSchedule, CouponType, FeeAccrualBasis, FeeBase,
    FeeSpec, FixedCouponSpec, FloatingCouponSpec, RateSpec,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::Date;
use finstack_quant_core::decimal::{f64_to_decimal, f64_to_decimal_model_value};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use rust_decimal::Decimal;
use std::collections::BTreeMap;

/// Prepared per-period sculpting inputs.
struct PreparedPeriod {
    accrual_start: Date,
    accrual_end: Date,
    payment_date: Date,
    year_fraction: f64,
    rate: f64,
    cost_factor: f64,
    cfads: f64,
    target_dscr: f64,
    target_ds: f64,
    is_io: bool,
}

fn validate_request(request: &SculptingRequest) -> Result<()> {
    if request.issue_date >= request.maturity {
        return Err(Error::Validation(format!(
            "sculpt_debt: issue_date {} must precede maturity {}",
            request.issue_date, request.maturity
        )));
    }
    if request.cfads.is_empty() {
        return Err(Error::Validation(
            "sculpt_debt: cfads must be non-empty".into(),
        ));
    }
    for (date, money) in &request.cfads {
        if money.currency() != request.currency {
            return Err(Error::CurrencyMismatch {
                expected: request.currency,
                actual: money.currency(),
            });
        }
        if !money.amount().is_finite() || money.amount() < 0.0 {
            return Err(Error::Validation(format!(
                "sculpt_debt: CFADS on {date} must be finite and non-negative; got {}",
                money.amount()
            )));
        }
    }
    request.target_dscr.validate()?;
    if request.periodic_fee_bp < Decimal::ZERO {
        return Err(Error::Validation(format!(
            "sculpt_debt: periodic_fee_bp must be non-negative; got {}",
            request.periodic_fee_bp
        )));
    }
    if let Some(grace) = request.constraints.grace_end
        && (grace < request.issue_date || grace >= request.maturity)
    {
        return Err(Error::Validation(format!(
            "sculpt_debt: grace_end {grace} must lie in [issue_date, maturity)"
        )));
    }
    if let Some(balloon) = request.constraints.target_balloon {
        if balloon.currency() != request.currency {
            return Err(Error::CurrencyMismatch {
                expected: request.currency,
                actual: balloon.currency(),
            });
        }
        if !balloon.amount().is_finite() || balloon.amount() < 0.0 {
            return Err(Error::Validation(format!(
                "sculpt_debt: target_balloon must be finite and non-negative; got {}",
                balloon.amount()
            )));
        }
    }
    if let Some(max_debt) = request.constraints.max_debt {
        if max_debt.currency() != request.currency {
            return Err(Error::CurrencyMismatch {
                expected: request.currency,
                actual: max_debt.currency(),
            });
        }
        if !max_debt.amount().is_finite() || max_debt.amount() <= 0.0 {
            return Err(Error::Validation(format!(
                "sculpt_debt: max_debt must be finite and strictly positive; got {}",
                max_debt.amount()
            )));
        }
    }
    if let Some(llcr) = request.constraints.min_llcr
        && (!llcr.is_finite() || llcr <= 0.0)
    {
        return Err(Error::Validation(format!(
            "sculpt_debt: min_llcr must be finite and strictly positive; got {llcr}"
        )));
    }
    Ok(())
}

fn configure_rate_leg(builder: &mut CashFlowBuilder, request: &SculptingRequest) -> Result<()> {
    match &request.rate {
        RateSpec::Fixed { rate } => {
            let _ = builder.fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: f64_to_decimal(*rate)?,
                schedule: request.schedule.clone(),
            });
        }
        RateSpec::Floating(spec) => {
            if let Some(starts) = crate::builder::term_reset_starts(
                spec,
                &request.schedule,
                request.issue_date,
                request.maturity,
            )? {
                builder.term_reset_starts(starts);
            }
            let _ = builder.floating_cf(FloatingCouponSpec {
                coupon_type: CouponType::Cash,
                rate_spec: spec.clone(),
                schedule: request.schedule.clone(),
            });
        }
    }
    Ok(())
}

/// Exact constrained backward capacity given uniform DSCR uplift `lambda >= 1.0`.
///
/// Computes the maximum initial principal `B_0` that satisfies:
/// - `DSCR_i >= lambda * target_dscr_i` for every period `i`,
/// - `P_i >= 0` when `non_negative_principal` is enabled,
/// - `P_i == 0` during interest-only grace periods (`is_io`), and
/// - closing balance reaches at least `target_balloon` (reconciled exactly in forward pass).
fn backward_capacity(
    periods: &[PreparedPeriod],
    target_balloon: f64,
    lambda: f64,
    non_negative_principal: bool,
) -> Result<f64> {
    let mut b_next = target_balloon;
    for p in periods.iter().rev() {
        let available_ds = p.target_ds / lambda;
        let cap_i = if p.cost_factor > 0.0 {
            available_ds / p.cost_factor
        } else {
            f64::INFINITY
        };
        if non_negative_principal && target_balloon > cap_i + 1e-9 {
            return Err(Error::Validation(format!(
                "sculpt_debt: target_balloon ({target_balloon:.2}) exceeds interest coverage \
                 capacity ({cap_i:.2}) on {}",
                p.accrual_end
            )));
        }
        let b_prev = if p.is_io {
            if non_negative_principal {
                b_next.min(cap_i)
            } else {
                b_next
            }
        } else {
            let unconstrained = (b_next + available_ds) / (1.0 + p.cost_factor);
            if non_negative_principal {
                unconstrained.min(cap_i)
            } else {
                unconstrained
            }
        };
        b_next = b_prev;
    }
    Ok(b_next.max(0.0))
}

/// Forward principal schedule given `(b0, lambda)` hitting `target_balloon`.
fn forward_principals(
    periods: &[PreparedPeriod],
    b0: f64,
    target_balloon: f64,
    lambda: f64,
    non_negative_principal: bool,
) -> Vec<f64> {
    let mut principals = Vec::with_capacity(periods.len());
    let mut bal = b0;
    let last_amort_idx = periods.iter().rposition(|p| !p.is_io);
    for (idx, p) in periods.iter().enumerate() {
        let p_i = if p.is_io {
            0.0
        } else if Some(idx) == last_amort_idx {
            (bal - target_balloon).max(0.0)
        } else {
            let available_ds = p.target_ds / lambda;
            let raw_p = available_ds - bal * p.cost_factor;
            let max_repay = (bal - target_balloon).max(0.0);
            if non_negative_principal {
                raw_p.clamp(0.0, max_repay)
            } else {
                raw_p.min(max_repay)
            }
        };
        bal -= p_i;
        principals.push(p_i);
    }
    principals
}

/// Compute `PV(CFADS)` discounted either by `llcr_discount_curve_id` or by
/// the debt's own period interest+fee discount factors.
fn compute_pv_cfads(
    request: &SculptingRequest,
    periods: &[PreparedPeriod],
    market: Option<&MarketContext>,
) -> Result<f64> {
    if let Some(curve_id) = &request.constraints.llcr_discount_curve_id {
        let market = market.ok_or_else(|| {
            Error::Validation(format!(
                "sculpt_debt: llcr_discount_curve_id '{}' requires a MarketContext",
                curve_id.as_str()
            ))
        })?;
        let curve = market.get_discount(curve_id.as_str())?;
        let mut pv = 0.0;
        for p in periods {
            let df = curve.df_between_dates(request.issue_date, p.payment_date)?;
            pv += p.cfads * df;
        }
        Ok(pv)
    } else {
        let mut df = 1.0_f64;
        let mut pv = 0.0_f64;
        for p in periods {
            df /= 1.0 + p.cost_factor;
            pv += p.cfads * df;
        }
        Ok(pv)
    }
}

/// Solve a deterministic DSCR-sculpted debt capacity and principal repayment
/// schedule from forecast CFADS and credit terms.
///
/// Uses [`CashFlowBuilder`]'s exact coupon schedule and fixed/floating rate
/// projection so the emitted [`AmortizationSpec::CustomPrincipal`] reproduces
/// the target coverage ratios when plugged into [`CashFlowBuilder`], `Bond`,
/// or `TermLoan`.
///
/// # Arguments
///
/// * `request` - CFADS schedule, target DSCR profile (constant or stepped),
///   rate and schedule conventions, recurring fee spread, and optional sizing
///   constraints (`grace_end`, `target_balloon`, `max_debt`, `min_llcr`,
///   `non_negative_principal`).
/// * `market` - Optional [`MarketContext`] supplying forward curves, historical
///   fixings, and any optional `llcr_discount_curve_id` discount curve.
///
/// # Errors
///
/// Returns a validation error if dates, currencies, CFADS alignment, target
/// DSCRs, constraints, or rate projections are invalid, or if `target_balloon`
/// exceeds the CFADS-supported debt capacity.
pub fn sculpt_debt(
    request: &SculptingRequest,
    market: Option<&MarketContext>,
) -> Result<SculptedDebtResult> {
    validate_request(request)?;

    let mut probe = CashFlowSchedule::builder();
    let _ = probe.principal(
        Money::from((1_i64, request.currency)),
        request.issue_date,
        request.maturity,
    );
    configure_rate_leg(&mut probe, request)?;
    let projected = probe.project_period_rates(market, request.as_of)?;
    if projected.is_empty() {
        return Err(Error::Validation(
            "sculpt_debt: schedule conventions produced zero coupon periods".into(),
        ));
    }

    // Align CFADS to coupon periods
    let period_cfads: Vec<f64> = match request.cfads_alignment {
        CfadsAlignment::Exact => {
            let mut by_date = BTreeMap::<Date, f64>::new();
            for &(date, money) in &request.cfads {
                if by_date.insert(date, money.amount()).is_some() {
                    return Err(Error::Validation(format!(
                        "sculpt_debt: duplicate CFADS entry on {date} under exact alignment"
                    )));
                }
            }
            if by_date.len() != projected.len() {
                return Err(Error::Validation(format!(
                    "sculpt_debt: exact CFADS alignment expects {} entries matching coupon \
                     accrual ends, got {}",
                    projected.len(),
                    by_date.len()
                )));
            }
            projected
                .iter()
                .map(|p| {
                    by_date.get(&p.accrual_end).copied().ok_or_else(|| {
                        Error::Validation(format!(
                            "sculpt_debt: missing exact CFADS entry for coupon accrual end {}",
                            p.accrual_end
                        ))
                    })
                })
                .collect::<Result<Vec<_>>>()?
        }
        CfadsAlignment::AggregateByPeriod => {
            let first_start = projected[0].accrual_start;
            let last_end = projected[projected.len() - 1].accrual_end;
            if let Some((bad_date, _)) = request
                .cfads
                .iter()
                .find(|(d, _)| *d <= first_start || *d > last_end)
            {
                return Err(Error::Validation(format!(
                    "sculpt_debt: CFADS date {bad_date} lies outside schedule horizon ({first_start}, {last_end}]"
                )));
            }
            projected
                .iter()
                .map(|p| {
                    request
                        .cfads
                        .iter()
                        .filter(|(d, _)| *d > p.accrual_start && *d <= p.accrual_end)
                        .map(|(_, m)| m.amount())
                        .sum::<f64>()
                })
                .collect()
        }
    };

    let fee_rate = request.periodic_fee_bp.as_f64() * 1e-4;
    let mut periods = Vec::with_capacity(projected.len());
    for (proj, cfads_amt) in projected.into_iter().zip(period_cfads) {
        let target_dscr = request.target_dscr.at(proj.accrual_end)?;
        let cost_factor = (proj.rate + fee_rate) * proj.year_fraction;
        if !cost_factor.is_finite() || 1.0 + cost_factor <= 0.0 {
            return Err(Error::Validation(format!(
                "sculpt_debt: period cost factor 1 + {cost_factor} must be finite and positive on {}",
                proj.accrual_end
            )));
        }
        let is_io = request
            .constraints
            .grace_end
            .is_some_and(|ge| proj.accrual_end <= ge);
        periods.push(PreparedPeriod {
            accrual_start: proj.accrual_start,
            accrual_end: proj.accrual_end,
            payment_date: proj.payment_date,
            year_fraction: proj.year_fraction,
            rate: proj.rate,
            cost_factor,
            cfads: cfads_amt,
            target_dscr,
            target_ds: cfads_amt / target_dscr,
            is_io,
        });
    }

    let target_balloon = request
        .constraints
        .target_balloon
        .map_or(0.0, |m| m.amount());
    let non_neg = request.constraints.non_negative_principal;

    // 1. Unconstrained DSCR-sculpted capacity
    let unconstrained_f64 = backward_capacity(&periods, target_balloon, 1.0, non_neg)?;
    if unconstrained_f64 + 1e-9 < target_balloon {
        return Err(Error::Validation(format!(
            "sculpt_debt: target_balloon ({target_balloon:.2}) exceeds sculpted debt capacity ({unconstrained_f64:.2})"
        )));
    }

    // 2. Evaluate secondary constraints (max_debt, min_llcr)
    let pv_cfads = compute_pv_cfads(request, &periods, market)?;
    let mut sized_f64 = unconstrained_f64;
    let mut binding = SculptingBindingConstraint::Dscr;

    if let Some(max_debt) = request.constraints.max_debt
        && max_debt.amount() < sized_f64
    {
        sized_f64 = max_debt.amount();
        binding = SculptingBindingConstraint::MaxDebt;
    }
    if let Some(min_llcr) = request.constraints.min_llcr {
        let llcr_cap = pv_cfads / min_llcr;
        if llcr_cap < sized_f64 {
            sized_f64 = llcr_cap;
            binding = SculptingBindingConstraint::MinLlcr;
        }
    }
    if sized_f64 + 1e-9 < target_balloon {
        return Err(Error::Validation(format!(
            "sculpt_debt: target_balloon ({target_balloon:.2}) exceeds constrained debt size ({sized_f64:.2})"
        )));
    }

    // 3. Solve uniform DSCR uplift lambda >= 1.0 when max_debt or min_llcr binds
    let lambda = if binding == SculptingBindingConstraint::Dscr || sized_f64 <= 0.0 {
        1.0
    } else {
        let target = sized_f64;
        // Closed-form guess; exact when target_balloon == 0 and no clamp changes
        let guess = (unconstrained_f64 / target).max(1.0);
        let cap_at_guess =
            backward_capacity(&periods, target_balloon, guess, non_neg).unwrap_or(target);
        if (cap_at_guess - target).abs() <= 1e-9 * target.max(1.0) {
            guess
        } else {
            let solver = BrentSolver::new(1e-12, 200)?;
            let upper = (guess * 100.0).max(1_000.0);
            let half_width = (guess - 1.0).max(0.25);
            solver.solve(
                |lam| {
                    let lam = lam.max(1.0);
                    Ok(
                        match backward_capacity(&periods, target_balloon, lam, non_neg) {
                            Ok(cap) => cap - target,
                            Err(_) => -target,
                        },
                    )
                },
                guess.clamp(1.0, upper),
                1.0,
                upper,
                half_width,
                25,
            )?
        }
    };

    // 4. Compute exact forward principal schedule and convert to exact Decimal
    let raw_principals = forward_principals(&periods, sized_f64, target_balloon, lambda, non_neg);
    let sized_dec = f64_to_decimal_model_value(sized_f64)?;
    let balloon_dec = request
        .constraints
        .target_balloon
        .map_or(Decimal::ZERO, |m| m.amount_decimal());
    let total_amort_target = (sized_dec - balloon_dec).max(Decimal::ZERO);

    let last_pos_idx = raw_principals.iter().rposition(|&p| p > 1e-12);
    let mut items: Vec<(Date, Money)> = Vec::new();
    let mut running_amort = Decimal::ZERO;
    for (idx, (&p_f64, period)) in raw_principals.iter().zip(&periods).enumerate() {
        if Some(idx) == last_pos_idx {
            let rem = (total_amort_target - running_amort).max(Decimal::ZERO);
            if rem > Decimal::ZERO {
                items.push((
                    period.accrual_end,
                    Money::from_decimal(rem, request.currency),
                ));
                running_amort += rem;
            }
        } else if p_f64 > 1e-12 {
            let p_dec = f64_to_decimal_model_value(p_f64)?.min(total_amort_target - running_amort);
            if p_dec > Decimal::ZERO {
                items.push((
                    period.accrual_end,
                    Money::from_decimal(p_dec, request.currency),
                ));
                running_amort += p_dec;
            }
        }
    }

    let amortization = AmortizationSpec::CustomPrincipal { items };

    // 5. Materialize & validate the canonical CashFlowSchedule
    let sized_money = Money::from_decimal(sized_dec, request.currency);
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(sized_money, request.issue_date, request.maturity)
        .amortization(amortization.clone());
    configure_rate_leg(&mut builder, request)?;
    if !request.periodic_fee_bp.is_zero() {
        let _ = builder.fee(FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: request.periodic_fee_bp,
            frequency: request.schedule.frequency,
            day_count: request.schedule.day_count,
            business_day_convention: request.schedule.business_day_convention,
            calendar_id: request.schedule.calendar_id.to_string(),
            stub: request.schedule.stub,
            accrual_basis: FeeAccrualBasis::TimeWeightedAverage,
        });
    }
    let schedule = builder.build_with_cutoff(market, request.as_of)?;

    // 6. Build per-period diagnostics from the materialized flows
    let mut interest_by_pay_date = BTreeMap::<Date, Decimal>::new();
    let mut fee_by_pay_date = BTreeMap::<Date, Decimal>::new();
    let mut amort_by_econ_date = BTreeMap::<Date, Decimal>::new();
    for cf in schedule.get_flows() {
        match cf.get_kind() {
            CFKind::Fixed | CFKind::Floating | CFKind::Stub => {
                *interest_by_pay_date.entry(cf.get_date()).or_default() +=
                    cf.get_amount().amount_decimal();
            }
            CFKind::Fee | CFKind::UsageFee => {
                *fee_by_pay_date.entry(cf.get_date()).or_default() +=
                    cf.get_amount().amount_decimal();
            }
            CFKind::Amortization => {
                let econ = cf.get_balance_date().unwrap_or_else(|| cf.get_date());
                *amort_by_econ_date.entry(econ).or_default() += cf.get_amount().amount_decimal();
            }
            _ => {}
        }
    }

    let mut out_periods = Vec::with_capacity(periods.len());
    let mut opening = sized_dec;
    let mut total_cfads = 0.0_f64;
    let mut total_ds_all = 0.0_f64;
    let mut min_dscr = f64::INFINITY;
    for p in &periods {
        let interest_dec = interest_by_pay_date
            .get(&p.payment_date)
            .copied()
            .unwrap_or(Decimal::ZERO);
        let fee_dec = fee_by_pay_date
            .get(&p.payment_date)
            .copied()
            .unwrap_or(Decimal::ZERO);
        let amort_dec = amort_by_econ_date
            .get(&p.accrual_end)
            .copied()
            .unwrap_or(Decimal::ZERO);
        let ds_dec = interest_dec + fee_dec + amort_dec;
        let closing = (opening - amort_dec).max(Decimal::ZERO);
        let ds_f64 = ds_dec.as_f64();
        let actual_dscr = if ds_f64 > 1e-12 {
            let ratio = p.cfads / ds_f64;
            min_dscr = min_dscr.min(ratio);
            Some(ratio)
        } else {
            None
        };
        total_cfads += p.cfads;
        total_ds_all += ds_f64;
        out_periods.push(SculptedPeriod {
            accrual_start: p.accrual_start,
            accrual_end: p.accrual_end,
            payment_date: p.payment_date,
            cfads: Money::from_decimal(f64_to_decimal_model_value(p.cfads)?, request.currency),
            target_dscr: p.target_dscr,
            actual_dscr,
            effective_rate: p.rate,
            year_fraction: p.year_fraction,
            opening_balance: Money::from_decimal(opening, request.currency),
            interest: Money::from_decimal(interest_dec, request.currency),
            fees: Money::from_decimal(fee_dec, request.currency),
            scheduled_principal: Money::from_decimal(amort_dec, request.currency),
            total_debt_service: Money::from_decimal(ds_dec, request.currency),
            closing_balance: Money::from_decimal(closing, request.currency),
        });
        opening = closing;
    }

    let average_dscr = if total_ds_all > 1e-12 {
        total_cfads / total_ds_all
    } else {
        0.0
    };
    let min_dscr = if min_dscr.is_finite() { min_dscr } else { 0.0 };
    let llcr = if sized_f64 > 1e-12 {
        Some(pv_cfads / sized_f64)
    } else {
        None
    };

    Ok(SculptedDebtResult {
        sized_principal: sized_money,
        unconstrained_principal: Money::from_decimal(
            f64_to_decimal_model_value(unconstrained_f64)?,
            request.currency,
        ),
        binding_constraint: binding,
        dscr_uplift_factor: lambda,
        min_dscr,
        average_dscr,
        llcr,
        amortization,
        schedule,
        periods: out_periods,
    })
}
