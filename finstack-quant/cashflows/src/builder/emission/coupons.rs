//! Coupon rate projection and cashflow emission.
//!
//! [`project_coupons`] fixes every coupon rate first. [`emit_coupon`] then turns
//! one projected coupon into cash and PIK rows on the balances it accrued on.

use crate::builder::date_generation::CompiledPeriod;
use crate::builder::floating_replay::{floating_interest, settle_floating_rate_amount};
use crate::builder::index_conventions::{RatePublication, overnight_index_basis};
use crate::builder::legs::{AccrualGrid, CouponLeg, CouponRate, FloatingTerms};
use crate::builder::orchestrator::BuildState;
use crate::builder::overnight::{
    MultiSegmentOvernightInput, OvernightIndexRates, OvernightObservationSchedule,
    OvernightRateConstraints, SegmentIndex, project_multisegment_overnight,
};
use crate::builder::periods::compute_reset_date;
use crate::builder::rate_helpers::{observed_index_fixing, project_term_rate};
use crate::builder::{
    FloatingCouponSpec, FloatingRateSpec, OvernightCoupon, OvernightIndexConstraintApplication,
    SchedulePeriod,
};
use crate::fixings::ProjectedFixing;
use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::decimal::{f64_to_decimal, f64_to_decimal_model_value};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, InputError, Result};
use rust_decimal::Decimal;
use smallvec::SmallVec;
use std::sync::Arc;

/// Market data that one coupon leg projects from. Empty for a fixed leg.
#[derive(Default)]
pub(in crate::builder) struct IndexSource<'a> {
    curve: Option<Arc<ForwardCurve>>,
    fixings: Option<&'a ScalarTimeSeries>,
    /// Valuation date, or the market's later fixings-known-through date.
    as_of: Option<Date>,
    published_today: bool,
}

impl<'a> IndexSource<'a> {
    pub(in crate::builder) fn new(
        leg: &CouponLeg,
        market: Option<&'a MarketContext>,
        as_of: Option<Date>,
    ) -> Self {
        let CouponRate::Floating(terms) = &leg.rate else {
            return Self::default();
        };
        let index_id = terms.spec.index_id.as_str();
        let curve = market.and_then(|m| m.get_forward(&terms.spec.forward_curve_id).ok());
        let as_of = market
            .zip(as_of)
            .map(|(m, date)| m.get_information_date(date));
        Self {
            fixings: market.and_then(|m| m.get_series(fixing_series_id(index_id)).ok()),
            published_today: market
                .zip(as_of)
                .is_some_and(|(m, as_of)| m.get_fixing_published(index_id, as_of)),
            curve,
            as_of,
        }
    }

    fn cutoff(&self, spec: &FloatingRateSpec) -> Result<Date> {
        self.as_of.ok_or_else(|| {
            Error::Validation(format!(
                "floating coupon on {} needs a market and an as_of date",
                spec.index_id
            ))
        })
    }

    /// Published term fixing, else the projected term rate.
    fn term_rate(
        &self,
        grid: &AccrualGrid,
        terms: &FloatingTerms,
        reset: &SchedulePeriod,
        reset_date: Date,
    ) -> Result<f64> {
        let spec = &terms.spec;
        let index_id = spec.index_id.as_str();
        let as_of = self.cutoff(spec)?;
        if let Some(fixing) = observed_index_fixing(
            reset_date,
            self.fixings,
            index_id,
            as_of,
            self.published_today,
        )? {
            return Ok(fixing);
        }
        let curve = self.curve.as_deref().ok_or_else(|| InputError::NotFound {
            id: format!(
                "forward curve '{}' for {index_id} reset on {reset_date}",
                spec.forward_curve_id
            ),
        })?;
        // An early end cuts the accrual, not the deposit the index was fixed for.
        let contractual = grid.cut.and_then(|cut| {
            reset_components(terms, cut.period)
                .find(|full| full.accrual_start == reset.accrual_start)
        });
        let reset = contractual.as_ref().unwrap_or(reset);
        let (start, end) = (reset.accrual_start, reset.accrual_end);
        project_term_rate(
            spec,
            reset_date,
            (start, end, grid.year_fraction(reset, start, end)?),
            curve,
            terms.fixing_calendar,
        )
    }
}

/// Contractual or curve-projected rate of one coupon period.
///
/// Level payments, debt sculpting and coupon emission all read the same rates,
/// day counts, fixings, caps, floors and overnight compounding from here.
#[derive(Debug, Clone)]
pub(crate) struct ProjectedPeriodRate {
    /// Period accrual start date.
    pub(crate) accrual_start: Date,
    /// Period accrual end date (economic boundary).
    pub(crate) accrual_end: Date,
    /// Adjusted cash payment date.
    pub(crate) payment_date: Date,
    /// Exact contractual accrual year fraction for the full period.
    pub(crate) year_fraction: f64,
    /// Contractual fixed rate or projected all-in floating rate (decimal, e.g., 0.05 = 5%).
    pub(crate) rate: f64,
    /// Exact rate of a fixed coupon.
    fixed_rate: Option<Decimal>,
    /// Each reset of a floating coupon settles separately. A blended rate loses
    /// the last digits that matter when the entire coupon is capitalized.
    resets: SmallVec<[ProjectedReset; 1]>,
}

/// One index reset of a floating coupon.
#[derive(Debug, Clone, Copy)]
struct ProjectedReset {
    reset_date: Date,
    year_fraction: f64,
    index: SegmentIndex,
    all_in_rate: f64,
}

/// Every coupon of a plan in date order, and the fixings its rates used.
#[derive(Default)]
pub(crate) struct ProjectedCoupons {
    pub(crate) periods: Vec<ProjectedPeriodRate>,
    pub(in crate::builder) fixings: Vec<ProjectedFixing>,
}

impl ProjectedPeriodRate {
    pub(super) fn is_floating(&self) -> bool {
        self.fixed_rate.is_none()
    }

    pub(crate) fn interest(&self, opening: Money) -> Result<Decimal> {
        if let Some(rate) = self.fixed_rate {
            return checked_fixed_coupon_amount(opening.amount_decimal(), rate, self.year_fraction);
        }
        let notional = opening.amount_decimal().as_f64();
        self.resets.iter().try_fold(Decimal::ZERO, |total, reset| {
            let cash = floating_interest(notional, reset.year_fraction, reset.all_in_rate);
            total
                .checked_add(f64_to_decimal_model_value(cash)?)
                .ok_or_else(|| Error::Validation("projected interest exceeds Decimal range".into()))
        })
    }
}

/// Contractual fixed interest for a constant balance over a year fraction.
fn checked_fixed_coupon_amount(base: Decimal, rate: Decimal, yf: f64) -> Result<Decimal> {
    let yf_dec = f64_to_decimal(yf)?;
    base.checked_mul(rate)
        .and_then(|amount| amount.checked_mul(yf_dec))
        .ok_or_else(|| Error::Validation("fixed coupon amount exceeds Decimal range".into()))
}

/// Parts of a coupon that observe their index separately.
fn reset_components(
    terms: &FloatingTerms,
    parent: SchedulePeriod,
) -> impl Iterator<Item = SchedulePeriod> + '_ {
    let starts = terms.reset_starts.as_deref().unwrap_or(&[]);
    let first = starts.partition_point(|start| *start <= parent.accrual_start);
    let last = starts.partition_point(|start| *start < parent.accrual_end);
    let mut start = parent.accrual_start;
    starts[first..last]
        .iter()
        .copied()
        .chain([parent.accrual_end])
        .map(move |end| {
            let period = SchedulePeriod {
                accrual_start: start,
                accrual_end: end,
                ..parent
            };
            start = end;
            period
        })
}

/// Reset date of one reset component, and the index rate of each part of it.
///
/// `segments` are the end date and year fraction of each part, in date order.
fn project_index(
    grid: &AccrualGrid,
    terms: &FloatingTerms,
    source: &IndexSource<'_>,
    reset: &SchedulePeriod,
    segments: &[(Date, f64)],
    fixings: &mut Vec<ProjectedFixing>,
) -> Result<(Date, Vec<SegmentIndex>)> {
    let spec = &terms.spec;
    let index_id = spec.index_id.as_str();
    let convention = grid.schedule.business_day_convention;
    let Some(method) = terms.overnight() else {
        let reset_date = terms.term_reset.date(
            index_id,
            reset.accrual_start,
            spec.reset_lag_days,
            Some(convention),
        )?;
        let rate = source.term_rate(grid, terms, reset, reset_date)?;
        fixings.push(ProjectedFixing {
            series_id: fixing_series_id(index_id),
            date: reset_date,
            value: Some(rate),
        });
        let index = SegmentIndex {
            constrained_rate: rate,
            projected_rate: rate,
            growth_without_time: 0.0,
        };
        return Ok((reset_date, vec![index; segments.len()]));
    };
    // The overnight row records the contractual start. Daily fixings are dated
    // separately in the compiled observation schedule.
    let reset_date = if spec.reset_lag_days == 0 {
        reset.accrual_start
    } else {
        compute_reset_date(
            reset.accrual_start,
            spec.reset_lag_days,
            convention,
            terms.fixing_calendar,
        )?
    };
    let day_count_basis = overnight_index_basis(index_id, spec.overnight_basis)?;
    let observations = OvernightObservationSchedule::compile(
        reset.accrual_start,
        reset.accrual_end,
        method,
        terms.fixing_calendar,
    )?;
    let application = spec.overnight_index_constraints;
    // Keep unbounded prefixes: the engine applies final period bounds once.
    let daily = application == OvernightIndexConstraintApplication::Daily;
    let constraints = OvernightRateConstraints {
        application,
        index_floor_bp: terms.rate_params.index_floor_bp.filter(|_| daily),
        index_cap_bp: terms.rate_params.index_cap_bp.filter(|_| daily),
    };
    let index_rates = OvernightIndexRates {
        index_id,
        publication: RatePublication::resolve(index_id)?,
        fixings: source.fixings,
        curve: source.curve.as_deref(),
        as_of: source.cutoff(spec)?,
        published_today: source.published_today,
    };
    let indices = project_multisegment_overnight(
        &MultiSegmentOvernightInput {
            rate_params: &terms.rate_params,
            observations: &observations,
            day_count_basis,
            constraints,
            parent_fraction: grid.year_fraction(reset, reset.accrual_start, reset.accrual_end)?,
        },
        &index_rates,
        segments.iter().copied(),
        fixings,
    )?;
    Ok((reset_date, indices))
}

/// Project the rate of every coupon over its whole period.
pub(in crate::builder) fn project_coupons(
    legs: &[CouponLeg],
    sources: &[IndexSource<'_>],
) -> Result<ProjectedCoupons> {
    let mut projected = ProjectedCoupons::default();
    for (leg, source) in legs.iter().zip(sources) {
        let grid = &leg.grid;
        for entry in &grid.periods {
            let period = &entry.period;
            let year_fraction =
                grid.year_fraction(period, period.accrual_start, period.accrual_end)?;
            let mut resets = SmallVec::new();
            let (rate, fixed_rate) = match &leg.rate {
                CouponRate::Fixed(rate) => (rate.as_f64(), Some(*rate)),
                CouponRate::Floating(terms) => {
                    let mut rate_accrual = 0.0;
                    for reset in reset_components(terms, *period) {
                        let fraction =
                            grid.year_fraction(period, reset.accrual_start, reset.accrual_end)?;
                        let (reset_date, indices) = project_index(
                            grid,
                            terms,
                            source,
                            &reset,
                            &[(reset.accrual_end, fraction)],
                            &mut projected.fixings,
                        )?;
                        for index in indices {
                            let all_in_rate = settle_floating_rate_amount(
                                &terms.settlement,
                                1.0,
                                index.constrained_rate,
                                index.projected_rate,
                                fraction,
                            )?
                            .all_in_rate;
                            rate_accrual += all_in_rate * fraction;
                            resets.push(ProjectedReset {
                                reset_date,
                                year_fraction: fraction,
                                index,
                                all_in_rate,
                            });
                        }
                    }
                    let rate = if year_fraction > 0.0 {
                        rate_accrual / year_fraction
                    } else {
                        0.0
                    };
                    (rate, None)
                }
            };
            projected.periods.push(ProjectedPeriodRate {
                accrual_start: period.accrual_start,
                accrual_end: period.accrual_end,
                payment_date: period.payment_date,
                year_fraction,
                rate,
                fixed_rate,
                resets,
            });
        }
    }
    Ok(projected)
}

/// One coupon of the plan, ready to emit.
#[derive(Clone, Copy)]
pub(in crate::builder) struct Coupon<'a> {
    pub(in crate::builder) leg: &'a CouponLeg,
    pub(in crate::builder) source: &'a IndexSource<'a>,
    pub(in crate::builder) entry: &'a CompiledPeriod,
    pub(in crate::builder) projected: &'a ProjectedPeriodRate,
}

/// What scheduled amortization reads from the coupon ending on its date.
pub(in crate::builder) struct EmittedCoupon {
    /// Interest capitalized by the coupon.
    pub(in crate::builder) pik_interest: Decimal,
    /// Effective annual rate over the balances the coupon accrued on.
    pub(in crate::builder) effective_rate: f64,
    /// Accrual factor of the whole coupon period.
    pub(in crate::builder) year_fraction: f64,
    /// Contractual accrual metadata of the whole coupon period.
    pub(in crate::builder) accrual: CashFlowAccrual,
}

/// Interest earned on one constant balance.
struct Earned {
    start: Date,
    end: Date,
    reset_date: Option<Date>,
    year_fraction: f64,
    rate: f64,
    index_rate: Option<f64>,
    /// Rate times years earned beyond `rate * year_fraction`.
    growth: f64,
    interest: Decimal,
}

/// Interest of each balance segment and reset of `coupon`, in date order.
fn earned_interest(coupon: &Coupon<'_>, state: &BuildState) -> Result<SmallVec<[Earned; 1]>> {
    let grid = &coupon.leg.grid;
    let period = &coupon.entry.period;
    let balances = |span: &SchedulePeriod| {
        super::balances::balance_segments(
            &state.outstanding_history,
            span.accrual_start,
            span.accrual_end,
            state.outstanding,
        )
    };
    // A balance held for the whole span keeps the fraction the span was projected with.
    let fraction = |span: &SchedulePeriod, projected: f64, start: Date, end: Date| {
        if start == span.accrual_start && end == span.accrual_end {
            Ok(projected)
        } else {
            grid.year_fraction(period, start, end)
        }
    };
    let mut earned = SmallVec::new();
    let terms = match &coupon.leg.rate {
        CouponRate::Floating(terms) => terms,
        CouponRate::Fixed(rate) => {
            for (start, end, balance) in balances(period) {
                let year_fraction = fraction(period, coupon.projected.year_fraction, start, end)?;
                earned.push(Earned {
                    start,
                    end,
                    reset_date: None,
                    year_fraction,
                    rate: coupon.projected.rate,
                    index_rate: None,
                    growth: 0.0,
                    interest: checked_fixed_coupon_amount(balance, *rate, year_fraction)?,
                });
            }
            return Ok(earned);
        }
    };
    for (reset, projected) in reset_components(terms, *period).zip(&coupon.projected.resets) {
        let segments = balances(&reset);
        let fractions = segments
            .iter()
            .map(|&(start, end, _)| {
                Ok((end, fraction(&reset, projected.year_fraction, start, end)?))
            })
            .collect::<Result<SmallVec<[(Date, f64); 1]>>>()?;
        // The projected rate covers the whole reset. A changing overnight balance
        // needs the cumulative rate at each change.
        let indices = if terms.overnight().is_some() && segments.len() > 1 {
            let mut known_fixings = Vec::new();
            project_index(
                grid,
                terms,
                coupon.source,
                &reset,
                &fractions,
                &mut known_fixings,
            )?
            .1
        } else {
            vec![projected.index; segments.len()]
        };
        for ((&(start, end, balance), &(_, year_fraction)), index) in
            segments.iter().zip(&fractions).zip(indices)
        {
            let balance = balance.as_f64();
            let settled = settle_floating_rate_amount(
                &terms.settlement,
                balance,
                index.constrained_rate,
                index.projected_rate,
                year_fraction,
            )?;
            let growth = terms.settlement.rate_params.gearing * index.growth_without_time;
            earned.push(Earned {
                start,
                end,
                reset_date: Some(projected.reset_date),
                year_fraction,
                rate: settled.all_in_rate,
                index_rate: Some(settled.projected_index_rate),
                growth,
                interest: f64_to_decimal_model_value(settled.total_amount + balance * growth)?,
            });
        }
    }
    Ok(earned)
}

/// Split a contractual Decimal coupon total into `(cash, pik)` legs.
///
/// The capitalized amount is rounded once by [`super::generated_principal`] and
/// posted to `stock`. A split pays the exact remainder in cash, so the two legs
/// always sum to the coupon.
fn split_cash_pik_decimal(
    total: Decimal,
    cash_fraction: Decimal,
    pik_fraction: Decimal,
    context: &str,
    stock: &mut Money,
) -> Result<(Decimal, Decimal)> {
    if pik_fraction.is_zero() {
        return Ok((total, Decimal::ZERO));
    }
    let share = total.checked_mul(pik_fraction).ok_or_else(|| {
        Error::Validation(format!(
            "{context} PIK coupon amount exceeds the supported decimal range"
        ))
    })?;
    let ccy = stock.currency();
    let pik = Money::from_decimal(super::generated_principal(share), ccy);
    let (closing, posted) = super::post_modelled_principal(*stock, pik)?;
    *stock = closing;
    if cash_fraction.is_zero() {
        return Ok((Decimal::ZERO, posted.amount_decimal()));
    }
    let cash = Money::from_decimal(total, ccy)
        .checked_sum_exact([posted.checked_neg()])?
        .amount_decimal();
    if !total.is_zero() && (cash.is_zero() || cash.is_sign_negative() != total.is_sign_negative()) {
        return Err(Error::Validation(format!(
            "{context} split cannot preserve the cash coupon's sign at the capitalized amount's precision"
        )));
    }
    Ok((cash, posted.amount_decimal()))
}

/// Emit the cash and PIK rows of one coupon and capitalize its PIK interest.
///
/// # Errors
///
/// Returns `Error::Validation` when the coupon would capitalize a negative
/// amount. Reducing principal through a negative-rate PIK coupon is not
/// modelled, so it fails instead of being dropped.
pub(in crate::builder) fn emit_coupon(
    coupon: &Coupon<'_>,
    ccy: Currency,
    state: &mut BuildState,
) -> Result<EmittedCoupon> {
    let CouponLeg {
        grid,
        coupon_type,
        rate,
    } = coupon.leg;
    let period = &coupon.entry.period;
    let (label, kind) = match rate {
        CouponRate::Floating(_) => ("floating", CFKind::Floating),
        CouponRate::Fixed(_) if coupon.entry.is_stub => ("fixed", CFKind::Stub),
        CouponRate::Fixed(_) => ("fixed", CFKind::Fixed),
    };
    let accrual = grid.accrual(period, period.accrual_start, period.accrual_end, None)?;
    let earned = earned_interest(coupon, state)?;
    let (cash_fraction, pik_fraction) = coupon_type.split_parts()?;

    let opening = Money::from_decimal(state.outstanding, ccy);
    let mut stock = opening;
    for piece in &earned {
        let (cash, pik) = split_cash_pik_decimal(
            piece.interest,
            cash_fraction,
            pik_fraction,
            label,
            &mut stock,
        )?;
        let row = |date, reset_date, amount, kind| -> Result<CashFlowParams> {
            let accrual = grid
                .accrual(period, piece.start, piece.end, piece.index_rate)?
                .with_coupon_period(&accrual)?;
            Ok(CashFlowParams::new(
                date,
                reset_date,
                amount,
                kind,
                piece.year_fraction,
                Some(piece.rate),
            )
            .with_accrual(accrual))
        };
        if !cash_fraction.is_zero() {
            let amount = Money::from_decimal(cash, ccy);
            state
                .flows
                .push(row(period.payment_date, piece.reset_date, amount, kind)?.build()?);
        }
        if !pik.is_zero() {
            // PIK is a noncash balance event: zero cash, explicit capitalization
            // (record CORE-CONVENTIONS-015 #1, #4).
            let end = period.accrual_end;
            state.flows.push(
                row(end, None, Money::zero(ccy), CFKind::Pik)?
                    .with_principal(Money::from_decimal(pik, ccy), end)
                    .build()?,
            );
        }
    }

    let pik_interest = if stock.amount_decimal() == opening.amount_decimal() {
        Decimal::ZERO
    } else {
        stock
            .checked_sum_exact([opening.checked_neg()])?
            .amount_decimal()
    };
    if pik_interest < Decimal::ZERO {
        return Err(Error::Validation(format!(
            "negative PIK coupon amount {pik_interest} on {}: de-capitalizing PIK is not \
             supported; floor the all-in rate at zero or use a cash coupon",
            period.accrual_end
        )));
    }
    state.outstanding = stock.amount_decimal();

    if let CouponRate::Floating(terms) = rate
        && terms.overnight().is_some()
    {
        state.overnight_coupons.push(OvernightCoupon {
            accrual: accrual.clone(),
            payment_date: period.payment_date,
            currency: ccy,
            spec: FloatingCouponSpec {
                rate_spec: terms.spec.clone(),
                coupon_type: *coupon_type,
                schedule: grid.schedule.clone(),
            },
        });
    }

    let year_fraction = coupon.projected.year_fraction;
    let effective_rate = match rate {
        CouponRate::Fixed(_) => coupon.projected.rate,
        CouponRate::Floating(_) if year_fraction > 0.0 => {
            let growth: f64 = earned.iter().map(|piece| piece.growth).sum();
            let rate_accrual = earned
                .iter()
                .fold(growth, |sum, piece| sum + piece.rate * piece.year_fraction);
            rate_accrual / year_fraction
        }
        CouponRate::Floating(_) => 0.0,
    };
    Ok(EmittedCoupon {
        pik_interest,
        effective_rate,
        year_fraction,
        accrual,
    })
}
