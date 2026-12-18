//! Deterministic DSCR / target-coverage debt sculpting solver.

use super::spec::{
    CfadsAlignment, SculptedDebtResult, SculptedPeriod, SculptingBindingConstraint,
    SculptingRequest,
};
use crate::builder::{
    AmortizationSpec, CashFlowBuilder, CashFlowSchedule, CouponType, FeeAccrualBasis, FeeBase,
    FeeSpec, FixedCouponSpec, FloatingCouponSpec, ProjectedFeeSegment, ProjectedPeriodRate,
    RateSpec, post_modelled_principal,
};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::Date;
use finstack_quant_core::decimal::{f64_to_decimal, f64_to_decimal_model_value};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use rust_decimal::Decimal;

/// Prepared per-period sculpting inputs.
struct PreparedPeriod {
    coupon: ProjectedPeriodRate,
    fee_factor: f64,
    cost_factor: f64,
    cfads: f64,
    target_dscr: f64,
    target_ds: f64,
    is_io: bool,
}

#[derive(Default, Clone)]
struct PeriodAmounts {
    interest: Decimal,
    capitalized: Decimal,
    fees: Decimal,
    principal: Decimal,
}

struct DiagnosticsSummary {
    periods: Vec<SculptedPeriod>,
    min_dscr: f64,
    total_cfads: f64,
    total_ds_all: f64,
}

impl DiagnosticsSummary {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            periods: Vec::with_capacity(capacity),
            min_dscr: f64::INFINITY,
            total_cfads: 0.0,
            total_ds_all: 0.0,
        }
    }

    fn push(
        &mut self,
        period: &PreparedPeriod,
        opening: Money,
        amounts: PeriodAmounts,
    ) -> Result<Money> {
        let PeriodAmounts {
            interest,
            capitalized,
            fees,
            principal,
        } = amounts;
        let ccy = opening.currency();
        // Each dated installment either capitalizes interest or pays principal.
        let closing =
            opening.checked_sum_exact([Money::from_decimal(capitalized - principal, ccy)])?;
        let debt_service = interest
            .checked_add(fees)
            .and_then(|x| x.checked_add(principal))
            .ok_or_else(|| {
                Error::Validation("sculpt_debt: debt service exceeds Decimal range".into())
            })?;
        let service_amount = debt_service.as_f64();
        let actual_dscr = if service_amount > 1e-12 {
            let ratio = period.cfads / service_amount;
            self.min_dscr = self.min_dscr.min(ratio);
            Some(ratio)
        } else {
            None
        };
        self.total_cfads += period.cfads;
        self.total_ds_all += service_amount;
        self.periods.push(SculptedPeriod {
            accrual_start: period.coupon.accrual_start,
            accrual_end: period.coupon.accrual_end,
            payment_date: period.coupon.payment_date,
            cfads: Money::from_decimal(f64_to_decimal_model_value(period.cfads)?, ccy),
            target_dscr: period.target_dscr,
            actual_dscr,
            effective_rate: period.coupon.rate,
            year_fraction: period.coupon.year_fraction,
            opening_balance: opening,
            interest: Money::from_decimal(interest, ccy),
            capitalized_interest: Money::from_decimal(capitalized, ccy),
            fees: Money::from_decimal(fees, ccy),
            scheduled_principal: Money::from_decimal(principal, ccy),
            total_debt_service: Money::from_decimal(debt_service, ccy),
            closing_balance: closing,
        });
        Ok(closing)
    }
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

fn configure_cashflows(builder: &mut CashFlowBuilder, request: &SculptingRequest) -> Result<()> {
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
    Ok(())
}

/// Accumulate sorted observations over each (accrual start, accrual end] interval.
fn aggregate_cfads(
    projected: &[ProjectedPeriodRate],
    observations: impl Iterator<Item = (Date, f64)>,
) -> Vec<f64> {
    let mut observations = observations.peekable();
    let mut totals = Vec::with_capacity(projected.len());
    for period in projected {
        let mut total = 0.0;
        while let Some((date, amount)) =
            observations.next_if(|&(date, _)| date <= period.accrual_end)
        {
            if date > period.accrual_start {
                total += amount;
            }
        }
        totals.push(total);
    }
    totals
}

fn align_cfads(request: &SculptingRequest, projected: &[ProjectedPeriodRate]) -> Result<Vec<f64>> {
    match request.cfads_alignment {
        CfadsAlignment::Exact => {
            let aligned = request.cfads.len() == projected.len()
                && request
                    .cfads
                    .iter()
                    .zip(projected)
                    .all(|((d, _), p)| *d == p.accrual_end);
            if aligned {
                return Ok(request.cfads.iter().map(|(_, m)| m.amount()).collect());
            }
            let mut by_date =
                FxHashMap::with_capacity_and_hasher(request.cfads.len(), Default::default());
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
                .collect()
        }
        CfadsAlignment::AggregateByPeriod => {
            let first_start = projected[0].accrual_start;
            let last_end = projected[projected.len() - 1].accrual_end;
            let mut is_sorted = true;
            let mut prev: Option<(Date, Money)> = None;
            for &(d, m) in &request.cfads {
                if d <= first_start || d > last_end {
                    return Err(Error::Validation(format!(
                        "sculpt_debt: CFADS date {d} lies outside schedule horizon ({first_start}, {last_end}]"
                    )));
                }
                if is_sorted
                    && let Some((prev_d, prev_m)) = prev
                    && (d < prev_d
                        || (d == prev_d && m.amount().total_cmp(&prev_m.amount()).is_lt()))
                {
                    is_sorted = false;
                }
                prev = Some((d, m));
            }
            let amounts = request
                .cfads
                .iter()
                .map(|&(date, money)| (date, money.amount()));
            if is_sorted {
                return Ok(aggregate_cfads(projected, amounts));
            }
            let mut sorted: Vec<_> = amounts.collect();
            sorted.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
            Ok(aggregate_cfads(projected, sorted.into_iter()))
        }
    }
}

/// A constant-balance fee can span several coupons during grace or other
/// zero-principal periods. Use the same fractions as sizing and give the
/// last segment the remainder so attribution preserves the emitted cash.
fn allocate_fee(
    amounts: &mut [PeriodAmounts],
    segments: &[ProjectedFeeSegment],
    next: usize,
    start: Date,
    end: Date,
    amount: Decimal,
) -> Result<usize> {
    // Settlement order can differ from earning order. Only advance directly
    // when the next projected segment matches the actual accrual interval.
    if let Some(segment) = segments.get(next)
        && segment.start == start
        && segment.end == end
    {
        amounts[segment.coupon].fees += amount;
        return Ok(next + 1);
    }
    let first = segments.partition_point(|s| s.end <= start);
    let past = segments.partition_point(|s| s.end <= end);
    let (last, prefix) = segments[first..past]
        .split_last()
        .filter(|(s, _)| s.end == end)
        .ok_or_else(|| {
            Error::Validation(format!(
                "sculpt_debt: unmatched fee accrual {start} to {end}"
            ))
        })?;
    let mut remainder = amount;
    if !prefix.is_empty() {
        let total = prefix.iter().map(|s| s.year_fraction).sum::<f64>() + last.year_fraction;
        for segment in prefix {
            let share = amount * f64_to_decimal(segment.year_fraction / total)?;
            amounts[segment.coupon].fees += share;
            remainder -= share;
        }
    }
    amounts[last.coupon].fees += remainder;
    Ok(past)
}

fn build_diagnostics_from_schedule(
    schedule: &CashFlowSchedule,
    periods: &[PreparedPeriod],
    fee_segments: &[ProjectedFeeSegment],
    balloon: Money,
) -> Result<DiagnosticsSummary> {
    let mut amounts = vec![PeriodAmounts::default(); periods.len()];
    // Components and principal normally belong to the same or next coupon.
    // Rolled dates and PIK can put economic boundaries out of settlement order.
    let mut current = 0_usize;
    let mut period_index = |date| -> Result<usize> {
        if periods
            .get(current)
            .is_some_and(|p| p.coupon.accrual_end == date)
        {
            return Ok(current);
        }
        current = if periods
            .get(current + 1)
            .is_some_and(|p| p.coupon.accrual_end == date)
        {
            current + 1
        } else {
            periods
                .binary_search_by_key(&date, |p| p.coupon.accrual_end)
                .map_err(|_| {
                    Error::Validation(format!("sculpt_debt: no coupon ending on {date}"))
                })?
        };
        Ok(current)
    };
    let mut fee_total = Decimal::ZERO;
    let mut next_fee = 0;
    for cf in schedule.get_flows() {
        let accrual = || {
            cf.get_accrual()
                .as_ref()
                .ok_or_else(|| Error::Validation("sculpt_debt: missing contractual accrual".into()))
        };
        let cash = cf.get_amount().amount_decimal();
        match cf.get_kind() {
            CFKind::Fixed | CFKind::Floating | CFKind::Stub => {
                let component = accrual()?;
                let parent = component.get_coupon_period().unwrap_or(component);
                let idx = period_index(parent.get_end())?;
                if periods[idx].coupon.accrual_start != parent.get_start() {
                    return Err(Error::Validation(
                        "sculpt_debt: mismatched parent coupon".into(),
                    ));
                }
                amounts[idx].interest += cash;
            }
            CFKind::Fee => {
                fee_total = fee_total.checked_add(cash).ok_or_else(|| {
                    Error::Validation("sculpt_debt: periodic fees exceed Decimal range".into())
                })?;
                let fee = accrual()?;
                next_fee = allocate_fee(
                    &mut amounts,
                    fee_segments,
                    next_fee,
                    fee.get_start(),
                    fee.get_end(),
                    cash,
                )?;
            }
            CFKind::Amortization | CFKind::Pik => {
                let idx = period_index(cf.get_balance_date().ok_or_else(|| {
                    Error::Validation("sculpt_debt: missing principal balance date".into())
                })?)?;
                if cf.get_kind() == CFKind::Pik {
                    amounts[idx].capitalized += cf
                        .get_principal_delta()
                        .ok_or_else(|| {
                            Error::Validation("sculpt_debt: missing capitalized interest".into())
                        })?
                        .amount_decimal();
                } else {
                    amounts[idx].principal += cash;
                }
            }
            // Issue funding and final balloon redemption are outside scheduled service.
            _ => {}
        }
    }
    // Regrouping Decimal values may round at different scales. Preserve the
    // contractual fee total in settlement order, down to its final digit.
    if let Some(last) = amounts.iter().rposition(|a| !a.fees.is_zero()) {
        let preceding: Decimal = amounts[..last].iter().map(|a| a.fees).sum();
        if preceding + amounts[last].fees != fee_total {
            amounts[last].fees = fee_total - preceding;
        }
    }
    let mut diagnostics = DiagnosticsSummary::with_capacity(periods.len());
    let mut opening = schedule.get_notional().initial;
    for (period, amount) in periods.iter().zip(amounts) {
        opening = diagnostics.push(period, opening, amount)?;
    }
    // A fully deferred final coupon has no cash leg to absorb a sub-unit
    // rounding residual. Preserve its exact posted balance and require the
    // same target at both solver precision and currency settlement precision.
    let scale = u32::from(balloon.currency().decimals());
    if opening != balloon
        && !(diagnostics.periods.last().is_some_and(|period| {
            period.capitalized_interest.amount_decimal() > Decimal::ZERO
                && period.total_debt_service.amount_decimal().is_zero()
        }) && opening.amount().to_bits() == balloon.amount().to_bits()
            && opening.amount_decimal().round_dp(scale) == balloon.amount_decimal().round_dp(scale))
    {
        return Err(Error::Validation(format!(
            "sculpt_debt: closing balance {opening} differs from target {balloon}"
        )));
    }
    Ok(diagnostics)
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
                p.coupon.accrual_end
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

/// Work back from a balloon through the final periods with no cash service.
/// Rounding their opening balances through f64 can otherwise leave the last
/// installment larger than the entire available coupon.
fn full_pik_opening(period: &PreparedPeriod, closing: Money) -> Result<Money> {
    let ccy = closing.currency();
    let unit_interest = period.coupon.interest(Money::from((1_i64, ccy)))?;
    let amount = Decimal::ONE
        .checked_add(unit_interest)
        .and_then(|factor| closing.amount_decimal().checked_div(factor))
        .ok_or_else(|| Error::Validation("sculpt_debt: invalid PIK growth factor".into()))?;
    let opening = Money::from_decimal(amount, ccy);
    let interest = Money::from_decimal(period.coupon.interest(opening)?, ccy);
    // Floating components settle separately at the actual balance.
    if opening.checked_add(interest)? == closing {
        Ok(opening)
    } else {
        closing.checked_sub(interest)
    }
}

/// Reconcile the final installment against the principal actually posted,
/// retaining the signs of intermediate capitalizations for replay.
fn forward_principals(
    periods: &[PreparedPeriod],
    sized: Money,
    mut balloon: Money,
    lambda: f64,
    non_negative_principal: bool,
) -> Result<(Money, AmortizationSpec)> {
    let mut items = Vec::with_capacity(periods.len());
    let mut active = periods.len();
    if balloon.amount_decimal().is_zero() {
        // Repay the exact outstanding stock on the last funded date. A
        // rounded installment would leave interest accruing on a residual.
        active = periods
            .iter()
            .rposition(|p| p.target_ds > 0.0)
            .map_or(0, |i| i + 1);
    } else if !non_negative_principal {
        for period in periods.iter().rev() {
            if period.is_io || period.target_ds > 0.0 || period.coupon.rate < 0.0 {
                break;
            }
            if period.fee_factor > 0.0 {
                return Err(Error::Validation(format!(
                    "sculpt_debt: cash cannot cover contractual fees on {}",
                    period.coupon.accrual_end
                )));
            }
            balloon = full_pik_opening(period, balloon)?;
            active -= 1;
        }
    }
    let initial = if active == 0 {
        if sized.amount() + 1e-9 * sized.amount().max(1.0) < balloon.amount() {
            return Err(Error::Validation(
                "sculpt_debt: debt size cannot fund the balloon".into(),
            ));
        }
        balloon
    } else {
        sized
    };
    let mut balance = initial;
    let mut has_pik = false;
    let has_balloon = !balloon.amount_decimal().is_zero();
    for (idx, period) in periods.iter().enumerate() {
        let available = period.target_ds / lambda;
        let opening = balance.amount();
        let cost = opening * period.cost_factor;
        let raw = available - cost;
        let tolerance = 1e-9 * available.abs().max(cost.abs()).max(1.0);
        if period.is_io {
            if raw < -tolerance {
                return Err(Error::Validation(format!(
                    "sculpt_debt: grace period cannot cover cash interest and fees on {}",
                    period.coupon.accrual_end
                )));
            }
            continue;
        }
        let terminal = idx + 1 == active;
        // In signed mode the balance may temporarily fall below the balloon
        // when subsequent periods add PIK. Only the terminal target is binding.
        let (limit, limit_amount) = if has_balloon && (terminal || non_negative_principal) {
            let limit = if terminal && active < periods.len() {
                // A final repayment before full deferral can dwarf the residual.
                // Compound the remaining coupons on the balance actually posted.
                balance.checked_sub(balloon)?
            } else {
                balance.checked_sum_exact([balloon.checked_neg()])?
            };
            (limit, limit.amount())
        } else {
            (balance, opening)
        };
        let due = if terminal {
            if raw + tolerance < limit_amount
                || (non_negative_principal && limit.amount_decimal() < Decimal::ZERO)
            {
                return Err(Error::Validation(
                    "sculpt_debt: terminal debt service exceeds available cash".into(),
                ));
            }
            limit
        } else if raw >= limit_amount {
            limit
        } else if raw < 0.0 {
            if non_negative_principal {
                continue;
            }
            let cash_interest = available - opening * period.fee_factor;
            if cash_interest < 0.0 {
                return Err(Error::Validation(format!(
                    "sculpt_debt: cash cannot cover contractual fees on {}",
                    period.coupon.accrual_end
                )));
            }
            // Price the coupon with the builder's exact settlement arithmetic.
            // Rounding a blended f64 shortfall can leave phantom cash or overrun interest.
            let gross = period.coupon.interest(balance)?;
            let deferred = gross - f64_to_decimal_model_value(cash_interest)?;
            Money::from_decimal(-deferred.max(Decimal::ZERO), balance.currency())
        } else {
            Money::from_decimal(f64_to_decimal_model_value(raw)?, balance.currency())
        };
        if due.amount_decimal().is_zero() {
            continue;
        }
        let (closing, change) = post_modelled_principal(balance, due.checked_neg())?;
        has_pik |= change.amount_decimal() > Decimal::ZERO;
        items.push((period.coupon.accrual_end, change.checked_neg()));
        balance = closing;
    }
    let amort = if has_pik {
        AmortizationSpec::Sculpted { items }
    } else {
        AmortizationSpec::CustomPrincipal { items }
    };
    Ok((initial, amort))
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
            let df = curve.df_between_dates(request.issue_date, p.coupon.payment_date)?;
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
/// projection so the emitted [`AmortizationSpec`] reproduces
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

    let mut builder = CashFlowSchedule::builder();
    let _ = builder.principal(
        Money::from((1_i64, request.currency)),
        request.issue_date,
        request.maturity,
    );
    configure_cashflows(&mut builder, request)?;
    let mut plan = builder.compile_plan()?;
    let (projected, projections) = plan.project_period_rates(market, request.as_of)?;
    let fee_segments = plan.sculpting_fee_segments(&projected)?;
    if projected.is_empty() {
        return Err(Error::Validation(
            "sculpt_debt: schedule conventions produced zero coupon periods".into(),
        ));
    }

    // Align CFADS to coupon periods
    let period_cfads = align_cfads(request, &projected)?;

    let fee_rate = request.periodic_fee_bp.as_f64() * 1e-4;
    let mut segments = fee_segments.iter().peekable();
    let mut periods = Vec::with_capacity(projected.len());
    for (proj, cfads_amt) in projected.into_iter().zip(period_cfads) {
        let target_dscr = request.target_dscr.at(proj.accrual_end)?;
        let mut fee_fraction = 0.0;
        while let Some(segment) = segments.next_if(|s| s.coupon == periods.len()) {
            fee_fraction += segment.year_fraction;
        }
        let cost_factor = proj.rate * proj.year_fraction + fee_rate * fee_fraction;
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
            coupon: proj,
            fee_factor: fee_rate * fee_fraction,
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
    if non_neg && unconstrained_f64 + 1e-9 < target_balloon {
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
    if non_neg && sized_f64 + 1e-9 < target_balloon {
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

    let sized_money = Money::from_decimal(f64_to_decimal_model_value(sized_f64)?, request.currency);
    let balloon = request
        .constraints
        .target_balloon
        .unwrap_or_else(|| Money::zero(request.currency));
    let (sized_money, amortization) =
        forward_principals(&periods, sized_money, balloon, lambda, non_neg)?;
    let schedule = plan.project_installments(
        sized_money,
        amortization.clone(),
        projections,
        market,
        request.as_of,
    )?;
    let diag = build_diagnostics_from_schedule(&schedule, &periods, &fee_segments, balloon)?;

    let average_dscr = if diag.total_ds_all > 1e-12 {
        diag.total_cfads / diag.total_ds_all
    } else {
        0.0
    };
    let min_dscr = if diag.min_dscr.is_finite() {
        diag.min_dscr
    } else {
        0.0
    };
    let llcr = if sized_f64 > 1e-12 {
        Some(pv_cfads / sized_f64)
    } else {
        None
    };

    Ok(SculptedDebtResult {
        sized_principal: sized_money,
        unconstrained_principal: if binding == SculptingBindingConstraint::Dscr {
            sized_money
        } else {
            Money::from_decimal(
                f64_to_decimal_model_value(unconstrained_f64)?,
                request.currency,
            )
        },
        binding_constraint: binding,
        dscr_uplift_factor: lambda,
        min_dscr,
        average_dscr,
        llcr,
        amortization,
        schedule,
        periods: diag.periods,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::RollRule;
    use crate::builder::{FloatingRateSpec, OvernightIndexConstraintApplication, ScheduleParams};
    use crate::sculpting::{SculptingConstraints, TargetDscrSpec};
    use finstack_quant_core::dates::{BusinessDayConvention, StubKind, Tenor};
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_core::{currency::Currency, dates::DayCount};
    use time::Month;

    fn d(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).expect("valid date")
    }

    fn usd(amount: f64) -> Money {
        Money::new(amount, Currency::USD).expect("valid USD amount")
    }

    // Independently discounted debt service at 1.25x coverage. QuantLib
    // settlement calendars and 60-digit Decimal deposits on the 4.5%
    // continuous ACT/360 curve, with historical resets through Feb 10.
    // Each row is (coupon fraction, effective rate, fee, interest, repayment).
    // Allow binary curve interpolation and conversion to posted USD amounts.
    fn check_sculpted(
        result: &SculptedDebtResult,
        principal: f64,
        rows: &[(f64, f64, f64, f64, f64)],
    ) {
        assert!(
            (result.sized_principal.amount() - principal).abs() <= 1e-9,
            "principal {:?} expected {principal}",
            result.sized_principal
        );
        assert_eq!(result.periods.len(), rows.len());
        for (period, &(fraction, rate, fee, interest, repayment)) in result.periods.iter().zip(rows)
        {
            assert!((period.year_fraction - fraction).abs() < 1e-14);
            assert!(
                (period.effective_rate - rate).abs() < 1e-13,
                "rate {} expected {rate}",
                period.effective_rate
            );
            assert!((period.fees.amount() - fee).abs() < 1e-9);
            assert!((period.interest.amount() - interest).abs() < 1e-9);
            assert!((period.scheduled_principal.amount() - repayment).abs() < 1e-9);
            assert!((period.actual_dscr.expect("debt service") - 1.25).abs() < 1e-12);
        }
    }

    fn build_round_trip_schedule(
        req: &SculptingRequest,
        res: &SculptedDebtResult,
        market: Option<&MarketContext>,
    ) -> CashFlowSchedule {
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(res.sized_principal, req.issue_date, req.maturity)
            .amortization(res.amortization.clone());
        configure_cashflows(&mut builder, req).expect("configure rate and fee legs");
        builder
            .build_with_cutoff(market, req.as_of)
            .expect("round-trip CashFlowSchedule::builder")
    }

    #[test]
    fn sculpt_debt_multi_reset_act_act_isma_long_stubs_and_imm_match_builder_round_trip() {
        let issue = d(2025, Month::January, 15);
        let maturity = d(2026, Month::November, 1);
        let as_of = d(2025, Month::February, 10);
        let fwd = ForwardCurve::flat(
            "USD-SOFR-3M",
            d(2025, Month::January, 2),
            0.045,
            DayCount::Act360,
        )
        .expect("forward curve");
        let fixings = ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![
                (d(2025, Month::January, 13), 0.044),
                (d(2025, Month::January, 14), 0.044),
                (d(2025, Month::January, 15), 0.044),
                (d(2025, Month::January, 30), 0.0445),
                (d(2025, Month::January, 31), 0.0445),
            ],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("fixings");
        let market = MarketContext::new()
            .insert(fwd)
            .expect("insert fwd")
            .insert_series(fixings);

        let float_spec = FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            spread_bp: Decimal::from(150),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: Tenor::quarterly(),
            index_tenor: Some(Tenor::quarterly()),
            reset_lag_days: 2,
            fixing_calendar_id: Some("usny".into()),
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        };

        // ICMA nominal dates are May/November 1 for the long front
        // and January/July 15 for the long back. Both reset quarterly.
        for (stub, fee_bp, principal, rows) in [
            (
                StubKind::LongFront,
                Decimal::from(0),
                685.8789426513559,
                [
                    (
                        0.7928176795580111,
                        0.059796260702782635,
                        0.0,
                        32.51582837223628,
                        303.4841716277637,
                    ),
                    (
                        0.5,
                        0.06025835120092377,
                        0.0,
                        11.521239204868225,
                        180.47876079513176,
                    ),
                    (
                        0.5,
                        0.060262579125406716,
                        0.0,
                        6.083989771539516,
                        201.9160102284605,
                    ),
                ],
            ),
            (
                StubKind::LongFront,
                Decimal::from(50),
                681.9621007119632,
                [
                    (
                        0.7928176795580111,
                        0.059796260702782635,
                        2.7033580511648263,
                        32.33014056008367,
                        300.9665013887515,
                    ),
                    (
                        0.5,
                        0.06025835120092377,
                        0.9524889983080292,
                        11.479083315012263,
                        179.5684276866797,
                    ),
                    (
                        0.5,
                        0.060262579125406716,
                        0.50356792909133,
                        6.069260434376694,
                        201.42717163653197,
                    ),
                ],
            ),
            (
                StubKind::LongBack,
                Decimal::from(0),
                681.0696270335521,
                [
                    (
                        0.5,
                        0.05963192747681201,
                        0.0,
                        20.30674730296209,
                        139.6932526970379,
                    ),
                    (
                        0.5,
                        0.06025974473321199,
                        0.0,
                        16.311601061055082,
                        159.6883989389449,
                    ),
                    (
                        0.7961956521739131,
                        0.06025708011806439,
                        0.0,
                        18.312024602430718,
                        381.6879753975693,
                    ),
                ],
            ),
            (
                StubKind::LongBack,
                Decimal::from(50),
                676.7955990564125,
                [
                    (
                        0.5,
                        0.05963192747681201,
                        1.6919889976410312,
                        20.179313039778762,
                        138.12869796258022,
                    ),
                    (
                        0.5,
                        0.06025974473321199,
                        1.3466672527345807,
                        16.229964978072342,
                        158.42336776919308,
                    ),
                    (
                        0.7961956521739131,
                        0.06025708011806439,
                        1.5137412400016208,
                        18.24272543535916,
                        380.2435333246392,
                    ),
                ],
            ),
        ] {
            let req = SculptingRequest {
                issue_date: issue,
                maturity,
                currency: Currency::USD,
                cfads: vec![
                    (d(2025, Month::May, 1), usd(200.0)),
                    (d(2025, Month::November, 1), usd(220.0)),
                    (d(2026, Month::May, 1), usd(240.0)),
                    (d(2026, Month::November, 1), usd(260.0)),
                ],
                cfads_alignment: CfadsAlignment::AggregateByPeriod,
                target_dscr: TargetDscrSpec::Constant { dscr: 1.25 },
                rate: RateSpec::Floating(float_spec.clone()),
                schedule: ScheduleParams {
                    frequency: Tenor::semi_annual(),
                    day_count: DayCount::ActActIsma,
                    business_day_convention: BusinessDayConvention::ModifiedFollowing,
                    calendar_id: "usny".into(),
                    stub,
                    end_of_month: false,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                    roll_rule: RollRule::None,
                },
                periodic_fee_bp: fee_bp,
                constraints: SculptingConstraints::default(),
                as_of: Some(as_of),
            };

            let res = sculpt_debt(&req, Some(&market)).expect("ActActIsma long stub sculpt");
            check_sculpted(&res, principal, &rows);

            // The returned amortization must also reproduce each posted flow.
            let rebuilt = build_round_trip_schedule(&req, &res, Some(&market));
            assert_eq!(res.schedule.get_flows(), rebuilt.get_flows());
            assert_eq!(
                res.schedule.get_meta().projected_fixings,
                rebuilt.get_meta().projected_fixings
            );
        }

        // Also verify RollRule::Imm multi-reset floating round-trip parity (Act360, fee = 0)
        let imm_req = SculptingRequest {
            issue_date: d(2025, Month::March, 19),
            maturity: d(2026, Month::March, 18),
            currency: Currency::USD,
            cfads: vec![
                (d(2025, Month::September, 17), usd(200.0)),
                (d(2026, Month::March, 18), usd(220.0)),
            ],
            cfads_alignment: CfadsAlignment::AggregateByPeriod,
            target_dscr: TargetDscrSpec::Constant { dscr: 1.25 },
            rate: RateSpec::Floating(float_spec),
            schedule: ScheduleParams {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: "usny".into(),
                stub: StubKind::ShortFront,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::Imm,
            },
            periodic_fee_bp: Decimal::ZERO,
            constraints: SculptingConstraints::default(),
            as_of: None,
        };
        let imm_res = sculpt_debt(&imm_req, Some(&market)).expect("IMM multi-reset sculpt");
        check_sculpted(
            &imm_res,
            321.01718774777953,
            &[
                (
                    0.5055555555555555,
                    0.060261161870202355,
                    0.0,
                    9.77990584984852,
                    150.22009415015148,
                ),
                (
                    0.5055555555555555,
                    0.06025549379504143,
                    0.0,
                    5.202906402371955,
                    170.79709359762805,
                ),
            ],
        );
        let imm_rebuilt = build_round_trip_schedule(&imm_req, &imm_res, Some(&market));
        assert_eq!(imm_res.schedule.get_flows(), imm_rebuilt.get_flows());
    }

    #[test]
    fn sculpt_debt_rejects_holiday_adjusted_maturity_outside_request_range() {
        let issue = d(2025, Month::January, 1);
        let maturity = d(2026, Month::January, 1);
        let mut schedule = ScheduleParams::usd_sofr_swap();
        schedule.frequency = Tenor::quarterly();

        for fee_bp in [Decimal::ZERO, Decimal::from(25)] {
            let req = SculptingRequest {
                issue_date: issue,
                maturity,
                currency: Currency::USD,
                cfads: vec![
                    (d(2025, Month::April, 1), usd(100.0)),
                    (d(2025, Month::July, 1), usd(100.0)),
                    (d(2025, Month::October, 1), usd(100.0)),
                    (d(2026, Month::January, 1), usd(100.0)),
                ],
                cfads_alignment: CfadsAlignment::AggregateByPeriod,
                target_dscr: TargetDscrSpec::Constant { dscr: 1.25 },
                rate: RateSpec::Fixed { rate: 0.05 },
                schedule: schedule.clone(),
                periodic_fee_bp: fee_bp,
                constraints: SculptingConstraints::default(),
                as_of: None,
            };

            let err = sculpt_debt(&req, None)
                .expect_err("holiday-adjusted accrual_end past maturity must be rejected");
            assert_eq!(
                err.to_string(),
                "Validation error: Date 2026-01-02 is outside the allowed range [2025-01-01 to 2026-01-01]"
            );
        }
    }

    #[test]
    fn sculpt_debt_aggregate_by_period_is_permutation_bit_identical() {
        let issue = d(2025, Month::January, 1);
        let maturity = d(2026, Month::January, 1);
        let d1 = d(2025, Month::March, 15);
        let d2 = d(2025, Month::December, 15);

        let base_schedule = ScheduleParams {
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        };

        let make_req = |cfads: Vec<(Date, Money)>| SculptingRequest {
            issue_date: issue,
            maturity,
            currency: Currency::USD,
            cfads,
            cfads_alignment: CfadsAlignment::AggregateByPeriod,
            target_dscr: TargetDscrSpec::Constant { dscr: 1.0 },
            rate: RateSpec::Fixed { rate: 0.0 },
            schedule: base_schedule.clone(),
            periodic_fee_bp: Decimal::ZERO,
            constraints: SculptingConstraints::default(),
            as_of: None,
        };

        // Non-associative same-date magnitudes: date-sorted descending vs canonical vs unsorted
        let huge_perms = [
            vec![
                (d1, usd(1e16)),
                (d1, usd(1.0)),
                (d1, usd(1.0)),
                (d2, usd(10.0)),
            ],
            vec![
                (d1, usd(1.0)),
                (d1, usd(1.0)),
                (d1, usd(1e16)),
                (d2, usd(10.0)),
            ],
            vec![
                (d2, usd(10.0)),
                (d1, usd(1e16)),
                (d1, usd(1.0)),
                (d1, usd(1.0)),
            ],
            vec![
                (d1, usd(1.0)),
                (d2, usd(10.0)),
                (d1, usd(1e16)),
                (d1, usd(1.0)),
            ],
        ];
        let ref_huge = sculpt_debt(&make_req(huge_perms[0].clone()), None).expect("huge perm 0");
        // Zero coupon and unit coverage make the dated ledger fully repayable.
        assert_eq!(ref_huge.sized_principal.amount(), 10_000_000_000_000_012.0);
        assert_eq!(ref_huge.min_dscr, 1.0);
        assert_eq!(ref_huge.average_dscr, 1.0);
        for perm in &huge_perms[1..] {
            let cur = sculpt_debt(&make_req(perm.clone()), None).expect("huge perm");
            assert_eq!(
                cur.sized_principal.amount_decimal(),
                ref_huge.sized_principal.amount_decimal()
            );
            assert_eq!(
                cur.sized_principal.amount().to_bits(),
                ref_huge.sized_principal.amount().to_bits()
            );
            assert_eq!(cur.min_dscr.to_bits(), ref_huge.min_dscr.to_bits());
            assert_eq!(cur.average_dscr.to_bits(), ref_huge.average_dscr.to_bits());
        }

        // Fractional 1-ULP sensitivity: (0.7, 0.2, 0.1) across date-sorted and unsorted permutations
        let frac_perms = [
            vec![
                (d1, usd(0.7)),
                (d1, usd(0.2)),
                (d1, usd(0.1)),
                (d2, usd(10.0)),
            ],
            vec![
                (d1, usd(0.1)),
                (d1, usd(0.2)),
                (d1, usd(0.7)),
                (d2, usd(10.0)),
            ],
            vec![
                (d2, usd(10.0)),
                (d1, usd(0.7)),
                (d1, usd(0.2)),
                (d1, usd(0.1)),
            ],
            vec![
                (d1, usd(0.2)),
                (d2, usd(10.0)),
                (d1, usd(0.7)),
                (d1, usd(0.1)),
            ],
        ];
        let ref_frac = sculpt_debt(&make_req(frac_perms[0].clone()), None).expect("frac perm 0");
        // Zero coupon and unit coverage make the dated ledger fully repayable.
        assert_eq!(ref_frac.sized_principal.amount(), 11.0);
        assert_eq!(ref_frac.min_dscr, 1.0);
        assert_eq!(ref_frac.average_dscr, 1.0);
        for perm in &frac_perms[1..] {
            let cur = sculpt_debt(&make_req(perm.clone()), None).expect("frac perm");
            assert_eq!(
                cur.sized_principal.amount_decimal(),
                ref_frac.sized_principal.amount_decimal()
            );
            assert_eq!(
                cur.sized_principal.amount().to_bits(),
                ref_frac.sized_principal.amount().to_bits()
            );
            assert_eq!(cur.min_dscr.to_bits(), ref_frac.min_dscr.to_bits());
            assert_eq!(cur.average_dscr.to_bits(), ref_frac.average_dscr.to_bits());
        }
    }
}
