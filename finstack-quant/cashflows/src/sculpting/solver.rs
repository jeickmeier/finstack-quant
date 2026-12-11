//! Deterministic DSCR / target-coverage debt sculpting solver.

use super::spec::{
    CfadsAlignment, SculptedDebtResult, SculptedPeriod, SculptingBindingConstraint,
    SculptingRequest,
};
use crate::builder::{
    AmortizationSpec, CashFlowBuilder, CashFlowMeta, CashFlowSchedule, CouponType, FeeAccrualBasis,
    FeeBase, FeeSpec, FixedCouponSpec, FloatingCouponSpec, Notional, RateSpec, RollRule,
};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext, StubKind};
use finstack_quant_core::decimal::{f64_to_decimal, f64_to_decimal_model_value};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use rust_decimal::Decimal;

/// Conversion factor from basis points to rate (1 bp = 0.0001).
const BP_TO_RATE: Decimal = Decimal::from_parts(1, 0, 0, false, 4);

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
    comp_start_idx: usize,
    comp_end_idx: usize,
}

struct CouponFlowRef {
    parent_start: Date,
    parent_end: Date,
    comp_start: Date,
    flow_idx: usize,
}

struct ProbePeriod {
    accrual_start: Date,
    accrual_end: Date,
    payment_date: Date,
    year_fraction: f64,
    rate: f64,
    comp_start_idx: usize,
    comp_end_idx: usize,
}

struct DirectProbe {
    flows: Vec<CashFlow>,
    day_count: DayCount,
    meta: CashFlowMeta,
    coupon_refs: Vec<CouponFlowRef>,
    redemption_date: Date,
    redemption_effective_date: Date,
}

struct DirectMaterializeParams {
    sized_money: Money,
    amortization: AmortizationSpec,
    fee_rate: f64,
}

struct DiagnosticsSummary {
    periods: Vec<SculptedPeriod>,
    min_dscr: f64,
    total_cfads: f64,
    total_ds_all: f64,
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

fn checked_fee_amount(base: Decimal, bp: Decimal, year_fraction: Decimal) -> Result<Decimal> {
    let mut factors = [base, bp, BP_TO_RATE, year_fraction];
    for remaining in (2..=factors.len()).rev() {
        factors[..remaining].sort_by_key(|factor| factor.abs());
        factors[0] = factors[0]
            .checked_mul(factors[remaining - 1])
            .ok_or_else(|| Error::Validation("periodic fee amount exceeds Decimal range".into()))?;
    }
    Ok(factors[0])
}

fn post_modelled_principal(opening: Money, change: Money) -> Result<(Money, Money)> {
    let closing = opening.checked_add(change).map_err(|error| {
        Error::Validation(format!(
            "outstanding principal exceeds its supported precision: {error}"
        ))
    })?;
    let posted = closing.checked_sum_exact([opening.checked_neg()])?;
    if posted.amount_decimal().is_zero() && !change.amount_decimal().is_zero() {
        return Err(Error::Validation(
            "nonzero modelled principal movement is below the representable stock precision".into(),
        ));
    }
    Ok((closing, posted))
}

fn strip_projected_index_rate(acc: &CashFlowAccrual) -> Result<CashFlowAccrual> {
    if acc.get_projected_index_rate().is_none() {
        return Ok(acc.clone());
    }
    let nominal = acc.get_nominal_dates();
    if nominal.is_empty() {
        CashFlowAccrual::new(
            acc.get_start(),
            acc.get_end(),
            acc.get_day_count(),
            None,
            acc.get_context().clone(),
        )
    } else {
        CashFlowAccrual::from_nominal_dates(
            acc.get_start(),
            acc.get_end(),
            acc.get_day_count(),
            None,
            acc.get_context().clone(),
            nominal.to_vec(),
        )
    }
}

fn extract_probe_periods(
    probe_schedule: CashFlowSchedule,
    request: &SculptingRequest,
) -> Result<(Vec<ProbePeriod>, DirectProbe)> {
    let CashFlowSchedule {
        flows: probe_flows,
        day_count,
        meta: probe_meta,
        ..
    } = probe_schedule;

    let mut coupon_refs = Vec::with_capacity(probe_flows.len());
    let mut redemption: Option<(Date, Date)> = None;
    let mut prev_end: Option<Date> = None;
    let mut strictly_increasing_end = true;

    for (flow_idx, cf) in probe_flows.iter().enumerate() {
        match cf.get_kind() {
            CFKind::Notional if cf.get_amount().amount_decimal() > Decimal::ZERO => {
                redemption = Some((
                    cf.get_date(),
                    cf.get_balance_date().unwrap_or_else(|| cf.get_date()),
                ));
            }
            CFKind::Fixed | CFKind::Floating | CFKind::Stub => {
                let acc = cf.get_accrual().as_ref().ok_or_else(|| {
                    Error::Validation("sculpt_debt: missing coupon accrual metadata".into())
                })?;
                let parent_acc = acc.get_coupon_period().unwrap_or(acc);
                let parent_end = parent_acc.get_end();
                if let Some(prev) = prev_end
                    && parent_end <= prev
                {
                    strictly_increasing_end = false;
                }
                prev_end = Some(parent_end);
                coupon_refs.push(CouponFlowRef {
                    parent_start: parent_acc.get_start(),
                    parent_end,
                    comp_start: acc.get_start(),
                    flow_idx,
                });
            }
            _ => {}
        }
    }

    if !strictly_increasing_end {
        coupon_refs.sort_unstable_by_key(|r| (r.parent_start, r.parent_end, r.comp_start));
    }

    let mut projected = Vec::with_capacity(coupon_refs.len());
    let mut idx = 0;
    while idx < coupon_refs.len() {
        let start_idx = idx;
        let parent_start = coupon_refs[start_idx].parent_start;
        let parent_end = coupon_refs[start_idx].parent_end;
        idx += 1;
        while idx < coupon_refs.len()
            && coupon_refs[idx].parent_start == parent_start
            && coupon_refs[idx].parent_end == parent_end
        {
            idx += 1;
        }
        let end_idx = idx;
        let first_cf = &probe_flows[coupon_refs[start_idx].flow_idx];
        let payment_date = first_cf.get_date();

        let (year_fraction, rate) = if end_idx - start_idx == 1 {
            let yf = first_cf.get_accrual_factor();
            let raw_rate = first_cf.get_rate().unwrap_or(0.0);
            let rate = match &request.rate {
                RateSpec::Fixed { .. } => raw_rate,
                RateSpec::Floating(_) => {
                    if yf > 0.0 {
                        (raw_rate * yf) / yf
                    } else {
                        0.0
                    }
                }
            };
            (yf, rate)
        } else {
            let acc = first_cf.get_accrual().as_ref().ok_or_else(|| {
                Error::Validation("sculpt_debt: missing coupon accrual metadata".into())
            })?;
            let parent_acc = acc.get_coupon_period().unwrap_or(acc);
            let parent_yf = if parent_acc.get_day_count() == DayCount::ActActIsma {
                let ctx = parent_acc.get_context().to_ctx()?;
                if ctx.coupon_period.is_some() {
                    let grid_anchor = match request.schedule.stub {
                        StubKind::ShortFront | StubKind::LongFront => request.maturity,
                        _ => request.issue_date,
                    };
                    crate::builder::date_generation::icma_sliced_year_fraction(
                        parent_start,
                        parent_end,
                        ctx,
                        Some(request.schedule.end_of_month),
                        Some(grid_anchor),
                    )?
                } else {
                    let nominal = parent_acc.get_nominal_dates();
                    if nominal.len() >= 2 {
                        let mut total = NeumaierAccumulator::new();
                        for pair in nominal.windows(2) {
                            let (g_start, g_end) = (pair[0], pair[1]);
                            if g_end > parent_start && g_start < parent_end {
                                total.add(DayCount::ActActIsma.year_fraction(
                                    parent_start.max(g_start),
                                    parent_end.min(g_end),
                                    DayCountContext {
                                        coupon_period: Some((g_start, g_end)),
                                        ..ctx
                                    },
                                )?)?;
                            }
                        }
                        total.get_total()?
                    } else {
                        let grid_anchor = match request.schedule.stub {
                            StubKind::ShortFront | StubKind::LongFront => request.maturity,
                            _ => request.issue_date,
                        };
                        crate::builder::date_generation::icma_sliced_year_fraction(
                            parent_start,
                            parent_end,
                            ctx,
                            Some(request.schedule.end_of_month),
                            Some(grid_anchor),
                        )?
                    }
                }
            } else {
                crate::builder::contractual_accrual(
                    parent_acc.get_day_count(),
                    (parent_start, parent_end),
                    parent_start,
                    parent_end,
                    parent_acc.get_context().to_ctx()?,
                )?
            };
            let mut accum = 0.0_f64;
            for r in &coupon_refs[start_idx..end_idx] {
                let c = &probe_flows[r.flow_idx];
                accum += c.get_rate().unwrap_or(0.0) * c.get_accrual_factor();
            }
            let rate = if parent_yf > 0.0 {
                accum / parent_yf
            } else {
                0.0
            };
            (parent_yf, rate)
        };

        projected.push(ProbePeriod {
            accrual_start: parent_start,
            accrual_end: parent_end,
            payment_date,
            year_fraction,
            rate,
            comp_start_idx: start_idx,
            comp_end_idx: end_idx,
        });
    }

    let (redemption_date, redemption_effective_date) = redemption.unwrap_or_else(|| {
        projected
            .last()
            .map_or((request.maturity, request.maturity), |p| {
                (p.payment_date, p.accrual_end)
            })
    });

    Ok((
        projected,
        DirectProbe {
            flows: probe_flows,
            day_count,
            meta: probe_meta,
            coupon_refs,
            redemption_date,
            redemption_effective_date,
        },
    ))
}

fn align_cfads(request: &SculptingRequest, projected: &[ProbePeriod]) -> Result<Vec<f64>> {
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
            let mut out = Vec::with_capacity(projected.len());
            if is_sorted {
                let mut cf_idx = 0usize;
                for p in projected {
                    while cf_idx < request.cfads.len() && request.cfads[cf_idx].0 <= p.accrual_start
                    {
                        cf_idx += 1;
                    }
                    let mut sum = 0.0_f64;
                    while cf_idx < request.cfads.len() && request.cfads[cf_idx].0 <= p.accrual_end {
                        sum += request.cfads[cf_idx].1.amount();
                        cf_idx += 1;
                    }
                    out.push(sum);
                }
            } else {
                let mut sorted: Vec<(Date, f64)> = request
                    .cfads
                    .iter()
                    .map(|&(d, m)| (d, m.amount()))
                    .collect();
                sorted.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
                let mut cf_idx = 0usize;
                for p in projected {
                    while cf_idx < sorted.len() && sorted[cf_idx].0 <= p.accrual_start {
                        cf_idx += 1;
                    }
                    let mut sum = 0.0_f64;
                    while cf_idx < sorted.len() && sorted[cf_idx].0 <= p.accrual_end {
                        sum += sorted[cf_idx].1;
                        cf_idx += 1;
                    }
                    out.push(sum);
                }
            }
            Ok(out)
        }
    }
}

fn build_diagnostics_from_schedule(
    schedule: &CashFlowSchedule,
    periods: &[PreparedPeriod],
    sized_dec: Decimal,
    ccy: Currency,
) -> Result<DiagnosticsSummary> {
    let cap = periods.len();
    let mut interest_by_pay_date =
        FxHashMap::<Date, Decimal>::with_capacity_and_hasher(cap, Default::default());
    let mut fee_by_pay_date =
        FxHashMap::<Date, Decimal>::with_capacity_and_hasher(cap, Default::default());
    let mut amort_by_econ_date =
        FxHashMap::<Date, Decimal>::with_capacity_and_hasher(cap, Default::default());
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
    for p in periods {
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
            cfads: Money::from_decimal(f64_to_decimal_model_value(p.cfads)?, ccy),
            target_dscr: p.target_dscr,
            actual_dscr,
            effective_rate: p.rate,
            year_fraction: p.year_fraction,
            opening_balance: Money::from_decimal(opening, ccy),
            interest: Money::from_decimal(interest_dec, ccy),
            fees: Money::from_decimal(fee_dec, ccy),
            scheduled_principal: Money::from_decimal(amort_dec, ccy),
            total_debt_service: Money::from_decimal(ds_dec, ccy),
            closing_balance: Money::from_decimal(closing, ccy),
        });
        opening = closing;
    }

    Ok(DiagnosticsSummary {
        periods: out_periods,
        min_dscr,
        total_cfads,
        total_ds_all,
    })
}

fn materialize_sculpted_direct(
    request: &SculptingRequest,
    periods: &[PreparedPeriod],
    probe: DirectProbe,
    period_amort: &[Decimal],
    params: DirectMaterializeParams,
) -> Result<(CashFlowSchedule, DiagnosticsSummary)> {
    if let Some(&(date, _)) = params
        .amortization
        .dated_amounts()
        .iter()
        .find(|(date, _)| *date < request.issue_date || *date > request.maturity)
    {
        return Err(Error::Validation(format!(
            "Date {date} is outside the allowed range [{} to {}]",
            request.issue_date, request.maturity
        )));
    }
    if let Some(&(date, _)) = params
        .amortization
        .dated_amounts()
        .iter()
        .find(|(date, _)| *date > probe.redemption_effective_date)
    {
        return Err(Error::Validation(format!(
            "amortization on {date} is after the effective terminal accrual date {}; \
             amortization must occur before or on the final economic balance boundary",
            probe.redemption_effective_date
        )));
    }
    let ccy = request.currency;
    let sized_money = params.sized_money;
    let sized_dec = sized_money.amount_decimal();
    let has_fee = !request.periodic_fee_bp.is_zero();
    let fixed_rate_dec = match &request.rate {
        RateSpec::Fixed { rate } => Some(f64_to_decimal(*rate)?),
        RateSpec::Floating(_) => None,
    };
    let distinct_pay_dates = periods
        .windows(2)
        .all(|w| w[0].payment_date < w[1].payment_date);

    let fee_cap = if has_fee { periods.len() } else { 0 };
    let mut final_flows = Vec::with_capacity(2 + probe.coupon_refs.len() + periods.len() + fee_cap);
    if !sized_dec.is_zero() {
        final_flows.push(
            CashFlowParams::new(
                request.issue_date,
                None,
                sized_money.checked_neg(),
                CFKind::Notional,
                0.0,
                None,
            )
            .with_principal_delta(Money::zero(ccy))
            .with_principal_date(request.issue_date)
            .build()?,
        );
    }

    let mut out_periods = if distinct_pay_dates {
        Vec::with_capacity(periods.len())
    } else {
        Vec::new()
    };
    let mut opening = sized_dec;
    let mut total_cfads = 0.0_f64;
    let mut total_ds_all = 0.0_f64;
    let mut min_dscr = f64::INFINITY;

    for (p, &sched_amort) in periods.iter().zip(period_amort) {
        let mut interest_dec = Decimal::ZERO;
        let opening_f64 = if fixed_rate_dec.is_none() {
            opening.as_f64()
        } else {
            0.0
        };
        for r in &probe.coupon_refs[p.comp_start_idx..p.comp_end_idx] {
            let probe_cf = &probe.flows[r.flow_idx];
            let yf = probe_cf.get_accrual_factor();
            let coupon_dec = if let Some(rate_dec) = fixed_rate_dec {
                let yf_dec = f64_to_decimal(yf)?;
                opening
                    .checked_mul(rate_dec)
                    .and_then(|amt| amt.checked_mul(yf_dec))
                    .ok_or_else(|| {
                        Error::Validation("fixed coupon amount exceeds Decimal range".into())
                    })?
            } else {
                let all_in_rate = probe_cf.get_rate().unwrap_or(0.0);
                let total_amount = opening_f64 * yf * all_in_rate;
                if !total_amount.is_finite() {
                    return Err(Error::Validation(
                        "floating coupon settlement produced a non-finite value".into(),
                    ));
                }
                f64_to_decimal_model_value(total_amount)?
            };
            interest_dec += coupon_dec;
            let mut cf_params = CashFlowParams::new(
                probe_cf.get_date(),
                probe_cf.get_reset_date(),
                Money::from_decimal(coupon_dec, ccy),
                probe_cf.get_kind(),
                yf,
                probe_cf.get_rate(),
            );
            if let Some(acc) = probe_cf.get_accrual() {
                cf_params = cf_params.with_accrual(acc.clone());
            }
            final_flows.push(cf_params.build()?);
        }

        let fee_dec = if has_fee {
            let yf_dec = f64_to_decimal(p.year_fraction)?;
            let amt = if opening.is_zero() || yf_dec.is_zero() {
                Decimal::ZERO
            } else {
                checked_fee_amount(opening, request.periodic_fee_bp, yf_dec)?
            };
            if !amt.is_zero() {
                let first_cf = &probe.flows[probe.coupon_refs[p.comp_start_idx].flow_idx];
                let mut cf_params = CashFlowParams::new(
                    p.payment_date,
                    None,
                    Money::from_decimal(amt, ccy),
                    CFKind::Fee,
                    p.year_fraction,
                    Some(params.fee_rate),
                );
                if let Some(acc) = first_cf.get_accrual() {
                    let parent_acc = acc.get_coupon_period().unwrap_or(acc);
                    cf_params = cf_params.with_accrual(strip_projected_index_rate(parent_acc)?);
                }
                final_flows.push(cf_params.build()?);
            }
            amt
        } else {
            Decimal::ZERO
        };

        let (amort_dec, closing) = if sched_amort > Decimal::ZERO {
            if sched_amort > opening {
                return Err(Error::Validation(format!(
                    "CustomPrincipal repayment {sched_amort} exceeds outstanding principal {opening} on {}",
                    p.accrual_end
                )));
            }
            let opening_money = Money::from_decimal(opening, ccy);
            let neg_pay = Money::from_decimal(-sched_amort, ccy);
            opening_money.checked_sum_exact([neg_pay])?;
            let (closing_money, movement) = post_modelled_principal(opening_money, neg_pay)?;
            let cash = movement.checked_neg();
            final_flows.push(
                CashFlowParams::new(p.payment_date, None, cash, CFKind::Amortization, 0.0, None)
                    .with_principal_delta(movement)
                    .with_principal_date(p.accrual_end)
                    .build()?,
            );
            (cash.amount_decimal(), closing_money.amount_decimal())
        } else {
            (Decimal::ZERO, opening)
        };

        if distinct_pay_dates {
            let ds_dec = interest_dec + fee_dec + amort_dec;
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
                cfads: Money::from_decimal(f64_to_decimal_model_value(p.cfads)?, ccy),
                target_dscr: p.target_dscr,
                actual_dscr,
                effective_rate: p.rate,
                year_fraction: p.year_fraction,
                opening_balance: Money::from_decimal(opening, ccy),
                interest: Money::from_decimal(interest_dec, ccy),
                fees: Money::from_decimal(fee_dec, ccy),
                scheduled_principal: Money::from_decimal(amort_dec, ccy),
                total_debt_service: Money::from_decimal(ds_dec, ccy),
                closing_balance: Money::from_decimal(closing, ccy),
            });
        }
        opening = closing;
    }

    if opening > Decimal::ZERO {
        let cash = Money::from_decimal(opening, ccy);
        final_flows.push(
            CashFlowParams::new(
                probe.redemption_date,
                None,
                cash,
                CFKind::Notional,
                0.0,
                None,
            )
            .with_principal_delta(cash.checked_neg())
            .with_principal_date(probe.redemption_effective_date)
            .build()?,
        );
    }

    let schedule = CashFlowSchedule::from_flows(
        final_flows,
        Notional {
            initial: sized_money,
            amort: params.amortization,
        },
        probe.day_count,
        probe.meta,
    )?;

    let diag = if distinct_pay_dates {
        DiagnosticsSummary {
            periods: out_periods,
            min_dscr,
            total_cfads,
            total_ds_all,
        }
    } else {
        build_diagnostics_from_schedule(&schedule, periods, sized_dec, ccy)?
    };
    Ok((schedule, diag))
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

    let fee_matches_coupon_schedule = request.periodic_fee_bp.is_zero()
        || (!request.schedule.end_of_month
            && request.schedule.payment_lag_days == 0
            && !request.schedule.adjust_accrual_dates
            && request.schedule.roll_rule == RollRule::None);

    let mut probe = CashFlowSchedule::builder();
    let _ = probe.principal(
        Money::from((1_i64, request.currency)),
        request.issue_date,
        request.maturity,
    );
    configure_rate_leg(&mut probe, request)?;

    let (projected, direct_probe) = if fee_matches_coupon_schedule {
        let probe_schedule = probe.build_with_cutoff(market, request.as_of)?;
        let (periods, direct) = extract_probe_periods(probe_schedule, request)?;
        (periods, Some(direct))
    } else {
        let raw = probe.project_period_rates(market, request.as_of)?;
        let periods = raw
            .into_iter()
            .map(|p| ProbePeriod {
                accrual_start: p.accrual_start,
                accrual_end: p.accrual_end,
                payment_date: p.payment_date,
                year_fraction: p.year_fraction,
                rate: p.rate,
                comp_start_idx: 0,
                comp_end_idx: 0,
            })
            .collect();
        (periods, None)
    };

    if projected.is_empty() {
        return Err(Error::Validation(
            "sculpt_debt: schedule conventions produced zero coupon periods".into(),
        ));
    }

    // Align CFADS to coupon periods
    let period_cfads = align_cfads(request, &projected)?;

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
            comp_start_idx: proj.comp_start_idx,
            comp_end_idx: proj.comp_end_idx,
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
    let mut items: Vec<(Date, Money)> = Vec::with_capacity(periods.len());
    let mut period_amort = vec![Decimal::ZERO; periods.len()];
    let mut running_amort = Decimal::ZERO;
    for (idx, (&p_f64, period)) in raw_principals.iter().zip(&periods).enumerate() {
        if Some(idx) == last_pos_idx {
            let rem = (total_amort_target - running_amort).max(Decimal::ZERO);
            if rem > Decimal::ZERO {
                items.push((
                    period.accrual_end,
                    Money::from_decimal(rem, request.currency),
                ));
                period_amort[idx] = rem;
                running_amort += rem;
            }
        } else if p_f64 > 1e-12 {
            let p_dec = f64_to_decimal_model_value(p_f64)?.min(total_amort_target - running_amort);
            if p_dec > Decimal::ZERO {
                items.push((
                    period.accrual_end,
                    Money::from_decimal(p_dec, request.currency),
                ));
                period_amort[idx] = p_dec;
                running_amort += p_dec;
            }
        }
    }

    let amortization = AmortizationSpec::CustomPrincipal { items };

    // 5 & 6. Materialize canonical CashFlowSchedule and per-period diagnostics
    let sized_money = Money::from_decimal(sized_dec, request.currency);
    let (schedule, diag) = if let Some(direct) = direct_probe {
        materialize_sculpted_direct(
            request,
            &periods,
            direct,
            &period_amort,
            DirectMaterializeParams {
                sized_money,
                amortization: amortization.clone(),
                fee_rate,
            },
        )?
    } else {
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
        let diag =
            build_diagnostics_from_schedule(&schedule, &periods, sized_dec, request.currency)?;
        (schedule, diag)
    };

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
        periods: diag.periods,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::{FloatingRateSpec, OvernightIndexConstraintApplication, ScheduleParams};
    use crate::sculpting::{SculptingConstraints, TargetDscrSpec};
    use finstack_quant_core::dates::{BusinessDayConvention, Tenor};
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::types::CurveId;
    use time::Month;

    fn d(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).expect("valid date")
    }

    fn usd(amount: f64) -> Money {
        Money::new(amount, Currency::USD).expect("valid USD amount")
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
        configure_rate_leg(&mut builder, req).expect("configure rate leg");
        if !req.periodic_fee_bp.is_zero() {
            let _ = builder.fee(FeeSpec::PeriodicBp {
                base: FeeBase::Drawn,
                bp: req.periodic_fee_bp,
                frequency: req.schedule.frequency,
                day_count: req.schedule.day_count,
                business_day_convention: req.schedule.business_day_convention,
                calendar_id: req.schedule.calendar_id.to_string(),
                stub: req.schedule.stub,
                accrual_basis: FeeAccrualBasis::TimeWeightedAverage,
            });
        }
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

        for stub in [StubKind::LongFront, StubKind::LongBack] {
            for fee_bp in [Decimal::ZERO, Decimal::from(50)] {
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
                assert!(res.sized_principal.amount() > 0.0);

                // Verify direct-materialized schedule matches fresh CashFlowSchedule::builder()
                // flow-for-flow, and period year fractions match project_period_rates() bit-for-bit.
                let rebuilt = build_round_trip_schedule(&req, &res, Some(&market));
                assert_eq!(res.schedule.get_flows(), rebuilt.get_flows());

                let mut probe = CashFlowSchedule::builder();
                let _ = probe.principal(Money::from((1_i64, Currency::USD)), issue, maturity);
                configure_rate_leg(&mut probe, &req).expect("probe");
                let projected = probe
                    .project_period_rates(Some(&market), Some(as_of))
                    .expect("project_period_rates");
                assert_eq!(res.periods.len(), projected.len());
                for (p, exp) in res.periods.iter().zip(&projected) {
                    assert_eq!(p.year_fraction.to_bits(), exp.year_fraction.to_bits());
                    assert_eq!(p.effective_rate.to_bits(), exp.rate.to_bits());
                }
            }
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
