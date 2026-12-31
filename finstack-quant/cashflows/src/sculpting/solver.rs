//! Deterministic DSCR / target-coverage debt sculpting solver.

use super::spec::{
    CfadsAlignment, SculptedDebtResult, SculptedPeriod, SculptingBindingConstraint,
    SculptingRequest,
};
use crate::builder::coupon_amount::{exact, restore};
use crate::builder::{
    AmortizationSpec, CashFlowBuilder, CashFlowSchedule, CouponType, FeeAccrualBasis, FeeBase,
    FeeSpec, FixedCouponSpec, FloatingCouponSpec, GENERATED_PRINCIPAL_SCALE, ProjectedFeeSegment,
    ProjectedPeriodRate, RateSpec, generated_principal, post_modelled_principal,
};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::Date;
use finstack_quant_core::decimal::f64_to_decimal_model_value;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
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
                rate: *rate,
                schedule: request.schedule.clone(),
            })?;
        }
        RateSpec::Floating(spec) => {
            let _ = builder.floating_cf(FloatingCouponSpec {
                coupon_type: CouponType::Cash,
                rate_spec: spec.clone(),
                schedule: request.schedule.clone(),
            })?;
        }
    }
    if !request.periodic_fee_bp.is_zero() {
        let _ = builder.fee(FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: request.periodic_fee_bp,
            frequency: request.schedule.get_frequency(),
            day_count: request.schedule.get_day_count(),
            business_day_convention: request.schedule.get_business_day_convention(),
            calendar_id: request
                .schedule
                .get_calendar_id()
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "periodic fee requires a schedule calendar".into(),
                    )
                })?
                .to_string(),
            stub: request.schedule.get_stub(),
            accrual_basis: FeeAccrualBasis::Integrated,
        })?;
    }
    Ok(())
}

/// Accumulate sorted observations over each (accrual start, accrual end] interval.
fn aggregate_cfads(projected: &[ProjectedPeriodRate], observations: Vec<(Date, f64)>) -> Vec<f64> {
    let mut observations = observations.into_iter().peekable();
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
            for &(d, _) in &request.cfads {
                if d <= first_start || d > last_end {
                    return Err(Error::Validation(format!(
                        "sculpt_debt: CFADS date {d} lies outside schedule horizon ({first_start}, {last_end}]"
                    )));
                }
            }
            let mut observations: Vec<_> = request
                .cfads
                .iter()
                .map(|&(date, money)| (date, money.amount()))
                .collect();
            observations.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
            Ok(aggregate_cfads(projected, observations))
        }
    }
}

/// Allocate one fee parent across the actual coupon stocks that earned it.
/// Cumulative shares of the posted cash preserve the full parent amount.
fn allocate_fee(
    amounts: &mut [PeriodAmounts],
    segments: &[ProjectedFeeSegment],
    balances: &[Money],
    start: Date,
    end: Date,
    amount: Decimal,
) -> Result<()> {
    if amount.is_zero() {
        return Ok(());
    }
    let first = segments.partition_point(|s| s.end <= start);
    let past = segments.partition_point(|s| s.end <= end);
    let parts = &segments[first..past];
    if parts.last().is_none_or(|s| s.end != end) {
        return Err(Error::Validation(format!(
            "sculpt_debt: unmatched fee accrual {start} to {end}"
        )));
    }
    let exposure = |segment: &ProjectedFeeSegment| {
        exact(balances[segment.coupon].amount_decimal()) * &segment.accrual_weight
    };
    let total = parts
        .iter()
        .map(exposure)
        .sum::<num_rational::BigRational>();
    if total <= exact(Decimal::ZERO) {
        return Err(Error::Validation(
            "sculpt_debt: nonzero fee has no drawn exposure".into(),
        ));
    }
    let mut accumulated = exact(Decimal::ZERO);
    let mut posted = Decimal::ZERO;
    for segment in parts {
        accumulated += exposure(segment);
        let due = restore(&(exact(amount) * &accumulated / &total))?;
        let fees = &mut amounts[segment.coupon].fees;
        *fees = fees.checked_add(due - posted).ok_or_else(|| {
            Error::Validation("sculpt_debt: attributed fee exceeds Decimal range".into())
        })?;
        posted = due;
    }
    Ok(())
}

fn build_diagnostics_from_schedule(
    schedule: &CashFlowSchedule,
    periods: &[PreparedPeriod],
    fee_segments: &[ProjectedFeeSegment],
    balloon: Money,
) -> Result<DiagnosticsSummary> {
    let mut amounts = vec![PeriodAmounts::default(); periods.len()];
    let period_index = |date| -> Result<usize> {
        periods
            .binary_search_by_key(&date, |p| p.coupon.accrual_end)
            .map_err(|_| Error::Validation(format!("sculpt_debt: no coupon ending on {date}")))
    };
    let fee_balances = if fee_segments.is_empty() {
        Vec::new()
    } else {
        let starts = periods
            .iter()
            .map(|period| period.coupon.accrual_start)
            .collect::<Vec<_>>();
        schedule.outstanding_at_dates(&starts)?
    };
    // The solver emits one cash coupon per projected parent. A composite
    // settlement (including a long ICMA stub) has no single row-level clock.
    // Its parent records the cash remaining after any interest deferral.
    let parents = &schedule.get_meta().coupon_calculations;
    if parents.len() != periods.len() {
        return Err(Error::Validation(
            "sculpt_debt: incomplete coupon calculations".into(),
        ));
    }
    for ((amount, period), parent) in amounts.iter_mut().zip(periods).zip(parents) {
        if parent.accrual.get_start() != period.coupon.accrual_start
            || parent.accrual.get_end() != period.coupon.accrual_end
            || parent.payment_date != period.coupon.payment_date
        {
            return Err(Error::Validation(
                "sculpt_debt: mismatched parent coupon".into(),
            ));
        }
        amount.interest = parent.cash.amount_decimal();
    }
    let mut fee_total = Decimal::ZERO;
    for cf in schedule.get_flows() {
        let cash = cf.get_amount().amount_decimal();
        match cf.get_kind() {
            CFKind::Fee => {
                fee_total = fee_total.checked_add(cash).ok_or_else(|| {
                    Error::Validation("sculpt_debt: periodic fees exceed Decimal range".into())
                })?;
                let fee = cf.get_accrual().as_ref().ok_or_else(|| {
                    Error::Validation("sculpt_debt: missing contractual fee accrual".into())
                })?;
                allocate_fee(
                    &mut amounts,
                    fee_segments,
                    &fee_balances,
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
    let mut opening = schedule
        .get_opening()
        .ok_or_else(|| finstack_quant_core::Error::Validation("tracked principal required".into()))?
        .balance;
    for (period, amount) in periods.iter().zip(amounts) {
        opening = diagnostics.push(period, opening, amount)?;
    }
    // Final periods that defer their whole coupon have no cash leg to absorb
    // rounding, even when they pay a fee, and a rounded coupon cannot land on every target. Each one can
    // miss by two posting units, or by binary64 precision for a floating coupon,
    // and the miss compounds to maturity. Also require the same target at
    // currency settlement precision.
    let posting_unit = Decimal::new(1, GENERATED_PRINCIPAL_SCALE).as_f64();
    let target = balloon.amount();
    let tolerance: f64 = diagnostics
        .periods
        .iter()
        .rev()
        .take_while(|period| {
            period.interest.amount_decimal().is_zero()
                && period.scheduled_principal.amount_decimal().is_zero()
        })
        .map(|period| {
            2.0 * posting_unit * target / period.closing_balance.amount() + f64::EPSILON * target
        })
        .sum();
    let miss = (opening.amount_decimal() - balloon.amount_decimal()).abs();
    let scale = u32::from(balloon.currency().decimals());
    if opening != balloon
        && !(miss.as_f64() <= tolerance
            && opening.amount_decimal().round_dp(scale) == balloon.amount_decimal().round_dp(scale))
    {
        return Err(Error::Validation(format!(
            "sculpt_debt: closing balance {opening} differs from target {balloon}"
        )));
    }
    Ok(diagnostics)
}

impl PreparedPeriod {
    /// Cash due on each unit of opening balance. Interest is due in cash during
    /// grace and whenever capitalization is not allowed. Fees always are.
    fn cash_charge(&self, non_negative_principal: bool) -> f64 {
        if non_negative_principal || self.is_io {
            self.cost_factor
        } else {
            self.cost_factor.min(self.fee_factor)
        }
    }
}

/// Smallest balance at each period start, then at maturity, that can still reach
/// the balloon, and the smallest share of the target debt service that covers
/// the cash charges on the way.
///
/// Without capitalization the balance never rises, so it stays at the balloon or
/// above. With it, a smaller balance can grow into the balloon.
fn smallest_balances(
    periods: &[PreparedPeriod],
    balloon: Money,
    non_negative_principal: bool,
) -> Result<(Vec<Money>, f64)> {
    let mut balances = vec![balloon; periods.len() + 1];
    let mut share = 0.0_f64;
    for (i, p) in periods.iter().enumerate().rev() {
        balances[i] = if non_negative_principal || p.is_io || p.coupon.rate < 0.0 {
            balances[i + 1]
        } else {
            full_pik_opening(p, balances[i + 1])?
        };
        let charge = balances[i].amount() * p.cash_charge(non_negative_principal);
        if charge > 0.0 {
            if charge > p.target_ds + 1e-9 * p.target_ds.max(1.0) {
                return Err(Error::Validation(format!(
                    "sculpt_debt: target_balloon ({:.2}) needs {charge:.2} of cash service on \
                     {}, above the {:.2} that the target coverage allows",
                    balloon.amount(),
                    p.coupon.accrual_end,
                    p.target_ds
                )));
            }
            share = share.max(charge / p.target_ds);
        }
    }
    Ok((balances, share.min(1.0)))
}

/// Largest opening balance of each period, and the balloon after the last one,
/// when `share` of every target debt service may be spent. Also returns the
/// growth of the first balance per unit of `share`.
///
/// Each step takes the smaller of two linear functions of `share`, so the first
/// balance is increasing, concave and piecewise linear in it.
fn supported_balances(
    periods: &[PreparedPeriod],
    balloon: f64,
    share: f64,
    non_negative_principal: bool,
) -> (Vec<f64>, f64) {
    let mut balances = vec![balloon; periods.len() + 1];
    let mut slope = 0.0;
    for (i, p) in periods.iter().enumerate().rev() {
        let available = p.target_ds * share;
        let mut balance = balances[i + 1];
        if !p.is_io {
            balance = (balance + available) / (1.0 + p.cost_factor);
            slope = (slope + p.target_ds) / (1.0 + p.cost_factor);
        }
        let charge = p.cash_charge(non_negative_principal);
        if charge > 0.0 {
            let (cap, cap_slope) = (available / charge, p.target_ds / charge);
            if cap < balance || (cap <= balance && cap_slope < slope) {
                (balance, slope) = (cap, cap_slope);
            }
        }
        balances[i] = balance;
    }
    (balances, slope)
}

/// Smallest share of the target debt service, from `lowest` up, that supports
/// `debt`. Newton steps on a concave piecewise-linear function approach the
/// answer from below and reach it within one step per linear piece.
fn service_share(
    periods: &[PreparedPeriod],
    balloon: f64,
    debt: f64,
    lowest: f64,
    non_negative_principal: bool,
) -> f64 {
    let mut share = lowest;
    while share < 1.0 {
        let (balances, slope) = supported_balances(periods, balloon, share, non_negative_principal);
        let next = share + (debt - balances[0]) / slope;
        if balances[0] >= debt || next <= share {
            break;
        }
        share = next.min(1.0);
    }
    share
}

/// Opening balance that reaches `closing` when the whole coupon is capitalized.
/// Rounding the opening through f64 can otherwise leave the last installment
/// larger than the entire available coupon.
fn full_pik_opening(period: &PreparedPeriod, closing: Money) -> Result<Money> {
    let ccy = closing.currency();
    let unit_interest = period.coupon.interest(Money::from((1_i64, ccy)))?;
    let amount = Decimal::ONE
        .checked_add(unit_interest)
        .and_then(|factor| closing.amount_decimal().checked_div(factor))
        .ok_or_else(|| Error::Validation("sculpt_debt: invalid PIK growth factor".into()))?;
    // The builder capitalizes the rounded coupon, so solve for that amount.
    let opening = Money::from_decimal(generated_principal(amount), ccy);
    let interest = Money::from_decimal(generated_principal(period.coupon.interest(opening)?), ccy);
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
    lowest: &[Money],
    share: f64,
    non_negative_principal: bool,
) -> Result<(Money, AmortizationSpec)> {
    let mut items = Vec::with_capacity(periods.len());
    let balloon = lowest[periods.len()];
    // Coupons after the last period with cash can only be deferred in full, and
    // a loan without a balloon is repaid by then.
    let active = periods
        .iter()
        .rposition(|p| {
            p.target_ds > 0.0
                || (!balloon.amount_decimal().is_zero() && (p.is_io || p.coupon.rate < 0.0))
        })
        .map_or(0, |i| i + 1);
    let initial = if active == 0 || sized.amount_decimal() < lowest[0].amount_decimal() {
        lowest[0]
    } else {
        sized
    };
    let (upper, _) = supported_balances(periods, balloon.amount(), share, non_negative_principal);
    // Binary64 can place the sized balance this far above the cash that repays it.
    let sizing_error = f64::EPSILON * sized.amount() * periods.len() as f64;
    let mut balance = initial;
    let mut has_pik = false;
    for (idx, period) in periods.iter().enumerate() {
        if period.is_io {
            continue;
        }
        let available = period.target_ds * share;
        let opening = balance.amount();
        let cost = opening * period.cost_factor;
        let raw = available - cost;
        let tolerance = 1e-9 * available.max(cost.abs()).max(1.0) + sizing_error;
        // Repay as cash allows, down to the balloon. Later coupons can need a
        // lower balance, because unpaid interest will be added to it.
        let floor = lowest[idx + 1];
        let supported = upper[idx + 1];
        let (closing, slack) = if idx + 1 == active || supported <= floor.amount() + sizing_error {
            // Only this balance reaches the balloon.
            (floor, tolerance)
        } else if supported + sizing_error >= balloon.amount() {
            (balloon, 2.0 * f64::EPSILON * available.max(opening))
        } else {
            // Cash decides the installment unless it clearly repays too much.
            let supported = generated_principal(f64_to_decimal_model_value(supported)?);
            (
                Money::from_decimal(supported, balance.currency()),
                -tolerance,
            )
        };
        let limit = if idx + 1 == active && active < periods.len() {
            // A final repayment before full deferral can dwarf the residual.
            // Compound the remaining coupons on the balance actually posted.
            balance.checked_sub(closing)?
        } else {
            balance.checked_sum_exact([closing.checked_neg()])?
        };
        let gross =
            || -> Result<Decimal> { Ok(generated_principal(period.coupon.interest(balance)?)) };
        let due = if idx >= active {
            Money::from_decimal(-gross()?, balance.currency())
        } else if raw + slack >= limit.amount() {
            if limit.amount_decimal() >= Decimal::ZERO {
                limit
            } else if non_negative_principal {
                return Err(Error::Validation(
                    "sculpt_debt: balance fell below the target balloon".into(),
                ));
            } else {
                // The coupon is the most that can be added in one period.
                Money::from_decimal(limit.amount_decimal().max(-gross()?), balance.currency())
            }
        } else if idx + 1 == active {
            return Err(Error::Validation(
                "sculpt_debt: terminal debt service exceeds available cash".into(),
            ));
        } else if raw < 0.0 {
            if non_negative_principal {
                continue;
            }
            let cash_interest = (available - opening * period.fee_factor).max(0.0);
            // Price the coupon with the builder's exact settlement arithmetic.
            // Rounding a blended f64 shortfall can leave phantom cash or overrun interest.
            let gross = period.coupon.interest(balance)?;
            let deferred = gross - f64_to_decimal_model_value(cash_interest)?;
            let deferred = generated_principal(deferred.max(Decimal::ZERO));
            Money::from_decimal(-deferred, balance.currency())
        } else {
            let installment = generated_principal(f64_to_decimal_model_value(raw)?);
            Money::from_decimal(installment.min(limit.amount_decimal()), balance.currency())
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
/// DSCRs, constraints, or rate projections are invalid, or if CFADS at the
/// target coverage cannot carry `target_balloon` to maturity.
pub fn sculpt_debt(
    request: &SculptingRequest,
    market: Option<&MarketContext>,
) -> Result<SculptedDebtResult> {
    validate_request(request)?;

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::from((1_i64, request.currency)),
            request.issue_date,
            request.issue_date,
            request.maturity,
        )?
        .principal_exchange(crate::builder::PrincipalExchange::InitialAndFinal)?
        .amortization(crate::builder::AmortizationSpec::None)?;
    configure_cashflows(&mut builder, request)?;
    let plan = builder.compile_plan()?;
    let projections = plan.project_coupons(market, request.as_of)?;
    let projected = &projections.periods;
    let fee_segments = plan.sculpting_fee_segments(projected)?;
    if projected.is_empty() {
        return Err(Error::Validation(
            "sculpt_debt: schedule conventions produced zero coupon periods".into(),
        ));
    }

    // Align CFADS to coupon periods
    let period_cfads = align_cfads(request, projected)?;

    let fee_rate = request.periodic_fee_bp.as_f64() * 1e-4;
    let mut segments = fee_segments.iter().peekable();
    let mut periods = Vec::with_capacity(projected.len());
    for (proj, cfads_amt) in projected.iter().zip(period_cfads) {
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
            coupon: proj.clone(),
            fee_factor: fee_rate * fee_fraction,
            cost_factor,
            cfads: cfads_amt,
            target_dscr,
            target_ds: cfads_amt / target_dscr,
            is_io,
        });
    }

    let balloon = request
        .constraints
        .target_balloon
        .unwrap_or_else(|| Money::zero(request.currency));
    let target_balloon = balloon.amount();
    let non_neg = request.constraints.non_negative_principal;

    // 1. Unconstrained DSCR-sculpted capacity
    let (lowest, lowest_share) = smallest_balances(&periods, balloon, non_neg)?;
    let unconstrained_f64 = supported_balances(&periods, target_balloon, 1.0, non_neg).0[0];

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
    if sized_f64 + 1e-9 * sized_f64.max(1.0) < lowest[0].amount() {
        return Err(Error::Validation(format!(
            "sculpt_debt: target_balloon ({target_balloon:.2}) exceeds what the constrained debt \
             size ({sized_f64:.2}) can reach"
        )));
    }

    // 3. Use the smallest share of target debt service that supports the capped
    // size. A balloon keeps it at or above the share its cash charges need.
    let share = if binding == SculptingBindingConstraint::Dscr {
        1.0
    } else {
        service_share(&periods, target_balloon, sized_f64, lowest_share, non_neg)
    };

    let sized_money = Money::from_decimal(f64_to_decimal_model_value(sized_f64)?, request.currency);
    let (sized_money, amortization) =
        forward_principals(&periods, sized_money, &lowest, share, non_neg)?;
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
        // A zero share means that no debt service falls due.
        dscr_uplift_factor: if share > 0.0 { share.recip() } else { 1.0 },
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
    use crate::builder::{FloatingRateSpec, ScheduleParams};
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
            .principal(
                res.sized_principal,
                req.issue_date,
                req.issue_date,
                req.maturity,
            )
            .expect("valid principal")
            .principal_exchange(crate::builder::PrincipalExchange::InitialAndFinal)
            .expect("valid principal exchange")
            .amortization(res.amortization.clone())
            .expect("valid amortization");
        configure_cashflows(&mut builder, req).expect("configure rate and fee legs");
        builder
            .build(market, req.as_of)
            .expect("round-trip CashFlowSchedule::builder")
    }

    #[test]
    fn sculpt_debt_one_term_observation_per_coupon_long_stubs_and_imm() {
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
            forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
            spread_bp: Decimal::from(150),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: Some("usny".into()),
            compounding: crate::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        };

        // ICMA nominal dates are May/November 1 for the long front
        // and January/July 15 for the long back. The 3M quote at each
        // parent start applies to the entire semiannual coupon, including
        // both nominal periods of the long stub. The first fixing is 4.4%.
        for (stub, fee_bp, principal, rows) in [
            (
                StubKind::LongFront,
                Decimal::from(0),
                686.2920776594352,
                [
                    (
                        0.7928176795580111,
                        0.059,
                        0.0,
                        32.102165058030984,
                        303.897834941969,
                    ),
                    (
                        0.5,
                        0.06025974473321199,
                        0.0,
                        11.52148972680221,
                        180.4785102731978,
                    ),
                    (
                        0.5,
                        0.060265413517601445,
                        0.0,
                        6.084267555731604,
                        201.9157324442684,
                    ),
                ],
            ),
            (
                StubKind::LongFront,
                Decimal::from(50),
                682.3713271986583,
                [
                    (
                        0.7928176795580111,
                        0.059,
                        2.704980261132803,
                        31.918767081367072,
                        301.3762526575001,
                    ),
                    (
                        0.5,
                        0.06025974473321199,
                        0.9524876863528954,
                        11.479332968230633,
                        179.56817934541647,
                    ),
                    (
                        0.5,
                        0.060265413517601445,
                        0.5035672379893542,
                        6.06953756626897,
                        201.42689519574168,
                    ),
                ],
            ),
            (
                StubKind::LongBack,
                Decimal::from(0),
                681.2794752387798,
                [
                    (0.5, 0.059, 0.0, 20.097744519544005, 139.902255480456),
                    (
                        0.5,
                        0.06025974473321199,
                        0.0,
                        16.311626533506303,
                        159.6883734664937,
                    ),
                    (
                        0.7961956521739131,
                        0.06025407689444579,
                        0.0,
                        18.31115370816991,
                        381.6888462918301,
                    ),
                ],
            ),
            (
                StubKind::LongBack,
                Decimal::from(50),
                677.0036221876805,
                [
                    (
                        0.5,
                        0.059,
                        1.6925090554692013,
                        19.971606854536574,
                        138.3358840899942,
                    ),
                    (
                        0.5,
                        0.06025974473321199,
                        1.3466693452442158,
                        16.229990196891634,
                        158.42334045786416,
                    ),
                    (
                        0.7961956521739131,
                        0.06025407689444579,
                        1.5137446808215744,
                        18.24185767935629,
                        380.2443976398221,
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
                schedule: ScheduleParams::new(crate::builder::ScheduleParamsInput {
                    frequency: Tenor::semi_annual(),
                    day_count: DayCount::ActActIsma,
                    business_day_convention: BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub,
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                })
                .expect("valid schedule conventions"),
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

        // IMM semiannual coupons also take one 3M quote each (ACT/360, no fee).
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
            schedule: ScheduleParams::new(crate::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                grid: finstack_quant_core::dates::GridMode::QuarterlyImm,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
            periodic_fee_bp: Decimal::ZERO,
            constraints: SculptingConstraints::default(),
            as_of: Some(d(2025, Month::January, 2)),
        };
        let imm_res = sculpt_debt(&imm_req, Some(&market)).expect("IMM term sculpt");
        check_sculpted(
            &imm_res,
            321.01684933889595,
            &[
                (
                    0.5055555555555555,
                    0.06026257900719272,
                    0.0,
                    9.780125529884456,
                    150.21987447011554,
                ),
                (
                    0.5055555555555555,
                    0.06025691069563707,
                    0.0,
                    5.203025131219607,
                    170.79697486878038,
                ),
            ],
        );
        let imm_rebuilt = build_round_trip_schedule(&imm_req, &imm_res, Some(&market));
        assert_eq!(imm_res.schedule.get_flows(), imm_rebuilt.get_flows());
    }

    #[test]
    fn sculpt_debt_covers_the_adjusted_terminal_economic_date() {
        let issue = d(2025, Month::January, 1);
        let maturity = d(2026, Month::January, 1);
        let mut schedule = ScheduleParams::new(crate::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::ShortFront,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions");
        schedule
            .update(|input| input.calendar_id = Some("usny".into()))
            .expect("valid schedule update");
        schedule
            .update(|input| input.adjust_accrual_dates = true)
            .expect("valid schedule update");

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
                rate: RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                schedule: schedule.clone(),
                periodic_fee_bp: fee_bp,
                constraints: SculptingConstraints::default(),
                as_of: None,
            };

            // January 1 is a USNY holiday. The contract's maturity stays
            // January 1 while the last accrual and the payment close January 2.
            let result = sculpt_debt(&req, None).expect("covered adjusted end");
            let close = d(2026, Month::January, 2);
            let last = result.periods.last().expect("last period");
            assert_eq!(last.accrual_end, close);
            assert_eq!(last.payment_date, close);
            assert_eq!(result.schedule.get_meta().maturity, Some(maturity));
            assert_eq!(result.schedule.get_opening().unwrap().through_date, close);
            assert_eq!(last.closing_balance, Money::zero(Currency::USD));
            let rebuilt = build_round_trip_schedule(&req, &result, None);
            assert_eq!(rebuilt.get_flows(), result.schedule.get_flows());
        }
    }

    #[test]
    fn sculpt_debt_aggregate_by_period_is_permutation_bit_identical() {
        let issue = d(2025, Month::January, 1);
        let maturity = d(2026, Month::January, 1);
        let d1 = d(2025, Month::March, 15);
        let d2 = d(2025, Month::December, 15);

        let base_schedule = ScheduleParams::new(crate::builder::ScheduleParamsInput {
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions");

        let make_req = |cfads: Vec<(Date, Money)>| SculptingRequest {
            issue_date: issue,
            maturity,
            currency: Currency::USD,
            cfads,
            cfads_alignment: CfadsAlignment::AggregateByPeriod,
            target_dscr: TargetDscrSpec::Constant { dscr: 1.0 },
            rate: RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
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
