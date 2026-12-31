//! Coupon rate projection and cashflow emission.
//!
//! [`project_coupons`] fixes every coupon rate first. [`emit_coupon`] then turns
//! one projected coupon into cash and PIK rows on the balances it accrued on.

use crate::builder::TermObservation;
use crate::builder::coupon_amount::{allocate, exact, interest, weight};
use crate::builder::coupon_api::reserve;
use crate::builder::coupon_calculation::amount;
use crate::builder::date_generation::CompiledPeriod;
use crate::builder::index_conventions::overnight_index_basis;
use crate::builder::legs::{CouponLeg, CouponRate, FloatingTerms};
use crate::builder::orchestrator::BuildState;
use crate::builder::overnight::{
    OvernightIndexRates, OvernightObservationSchedule, OvernightProjection,
    OvernightRateConstraints,
};
use crate::builder::{CouponCalculation, CouponContribution};
use crate::builder::{FloatingCouponSpec, FloatingRateSpec, OvernightCoupon, SchedulePeriod};
use crate::fixings::ProjectedFixing;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::decimal::decimal_to_f64_nearest;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use rust_decimal::Decimal;

/// Market data that one coupon leg projects from. Empty for a fixed leg.
#[derive(Default)]
pub(in crate::builder) struct IndexSource<'a> {
    market: Option<&'a MarketContext>,
    currency: Option<Currency>,
    as_of: Option<Date>,
}

impl<'a> IndexSource<'a> {
    pub(in crate::builder) fn new(
        leg: &CouponLeg,
        market: Option<&'a MarketContext>,
        as_of: Option<Date>,
        currency: Currency,
    ) -> Self {
        if matches!(leg.rate, CouponRate::Fixed(_)) {
            return Self::default();
        }
        Self {
            market,
            as_of,
            currency: Some(currency),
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
    fn term_rate(&self, terms: &FloatingTerms, period: &SchedulePeriod) -> Result<TermObservation> {
        let market = self
            .market
            .ok_or_else(|| Error::Validation("term coupon requires a market snapshot".into()))?;
        let currency = self
            .currency
            .ok_or_else(|| Error::Validation("term coupon requires a denomination".into()))?;
        TermObservation::select(
            &terms.spec,
            crate::builder::TermRequest {
                currency,
                start: period.accrual_start,
                end: period.accrual_end,
                fixing_convention: terms.fixing_convention,
                as_of: self.cutoff(&terms.spec)?,
                market,
            },
            period.reset_date,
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
    /// Admitted annual quote, never converted through the display rate.
    quote: Decimal,
    term: Option<TermObservation>,
    components: Vec<(CompiledPeriod, TermObservation)>,
    overnight: Option<OvernightProjection>,
}

/// Every coupon of a plan in date order, and the fixings its rates used.
#[derive(Default)]
pub(crate) struct ProjectedCoupons {
    pub(crate) periods: Vec<ProjectedPeriodRate>,
    pub(in crate::builder) fixings: Vec<ProjectedFixing>,
}

impl ProjectedPeriodRate {
    pub(super) fn is_floating(&self) -> bool {
        self.term.is_some() || !self.components.is_empty() || self.overnight.is_some()
    }

    pub(crate) fn interest(&self, opening: Money) -> Result<Decimal> {
        interest(opening.amount_decimal(), self.quote, self.year_fraction)
    }
}

fn overnight_projection(
    terms: &FloatingTerms,
    source: &IndexSource<'_>,
    parent: &SchedulePeriod,
    projected_fixings: &mut Vec<ProjectedFixing>,
) -> Result<OvernightProjection> {
    let spec = &terms.spec;
    let index_id = spec.index_id.as_str();
    let observations = OvernightObservationSchedule::compile(
        parent.accrual_start,
        parent.accrual_end,
        spec.compounding,
        terms.fixing_calendar,
    )?;
    let constraints = OvernightRateConstraints {
        application: spec
            .overnight_index_constraints
            .ok_or_else(|| Error::Validation("missing overnight bounds application".into()))?,
        index_floor_bp: terms.rate_params.index_floor_bp,
        index_cap_bp: terms.rate_params.index_cap_bp,
    };
    let market = source
        .market
        .ok_or_else(|| Error::Validation("overnight coupon requires a market snapshot".into()))?;
    let index_rates = OvernightIndexRates::new(spec, market, source.cutoff(spec)?)?;
    OvernightProjection::resolve(
        observations,
        overnight_index_basis(index_id, spec.overnight_basis)?,
        constraints,
        &terms.rate_params,
        index_rates,
        projected_fixings,
    )
}

// An accelerated maturity cuts earnings, never the underlying deposit.
// The next product-owned reset can precede the original payment boundary.
fn observation_period(leg: &CouponLeg, period: &SchedulePeriod) -> Result<SchedulePeriod> {
    let Some(cut) = &leg.grid.cut else {
        return Ok(*period);
    };
    if period.accrual_start < cut.period.accrual_start {
        return Ok(*period);
    }
    let mut end = cut.period.accrual_end;
    if let CouponRate::Floating(terms) = &leg.rate {
        let starts = &terms.observation_starts;
        if let Some(next) = starts.get(starts.partition_point(|&date| date <= period.accrual_start))
        {
            end = end.min(*next);
        }
    }
    cut.period.slice(period.accrual_start, end)
}

/// Project the contractual quote once over the whole parent.
pub(in crate::builder) fn project_coupons(
    legs: &[CouponLeg],
    sources: &[IndexSource<'_>],
) -> Result<ProjectedCoupons> {
    if legs.len() != sources.len() {
        return Err(Error::Validation("missing coupon projection source".into()));
    }
    let mut projected = ProjectedCoupons::default();
    for (leg, source) in legs.iter().zip(sources) {
        let grid = &leg.grid;
        reserve(&mut projected.periods, grid.periods.len())?;
        for entry in &grid.periods {
            let period = &entry.period;
            let year_fraction = period.accrual_year_fraction;
            let mut overnight = None;
            let mut term = None;
            let mut components = Vec::new();
            let quote = match &leg.rate {
                CouponRate::Fixed(rate) => *rate,
                CouponRate::Floating(terms) if terms.overnight().is_some() => {
                    let projection =
                        overnight_projection(terms, source, period, &mut projected.fixings)?;
                    let rate = projection.rate;
                    overnight = Some(projection);
                    rate
                }
                CouponRate::Floating(terms) => {
                    let starts = &terms.observation_starts;
                    let inner = &starts[starts.partition_point(|date| *date <= period.accrual_start)
                        ..starts.partition_point(|date| *date < period.accrual_end)];
                    if inner.is_empty() {
                        let observation =
                            source.term_rate(terms, &observation_period(leg, period)?)?;
                        if let Some(fixing) = observation.projected_fixing()? {
                            reserve(&mut projected.fixings, 1)?;
                            projected.fixings.push(fixing);
                        }
                        let quote = observation.rate;
                        term = Some(observation);
                        quote
                    } else {
                        // Payment sizing uses the sum of contractual coupon growth.
                        // Actual cash and PIK retain each original Decimal quote.
                        reserve(&mut components, inner.len() + 1)?;
                        let mut start = period.accrual_start;
                        let mut growth = num_rational::BigRational::default();
                        for end in inner
                            .iter()
                            .copied()
                            .chain(std::iter::once(period.accrual_end))
                        {
                            let mut slice = period
                                .slice(start, end)?
                                .with_events(period.payment_date, None)?;
                            if start != period.accrual_start {
                                slice.unadjusted_start = start;
                            }
                            if end != period.accrual_end {
                                slice.unadjusted_end = end;
                            }
                            let observation =
                                source.term_rate(terms, &observation_period(leg, &slice)?)?;
                            if let Some(fixing) = observation.projected_fixing()? {
                                reserve(&mut projected.fixings, 1)?;
                                projected.fixings.push(fixing);
                            }
                            growth += exact(observation.rate)
                                * exact(weight(slice.accrual_year_fraction)?);
                            components.push((
                                CompiledPeriod {
                                    period: slice,
                                    is_stub: entry.is_stub,
                                },
                                observation,
                            ));
                            start = end;
                        }
                        let alpha = weight(year_fraction)?;
                        if alpha.is_zero() {
                            if growth != num_rational::BigRational::default() {
                                return Err(Error::Validation(
                                    "nonzero term growth on a zero-length payment clock".into(),
                                ));
                            }
                            Decimal::ZERO
                        } else {
                            crate::builder::coupon_amount::restore(&(growth / exact(alpha)))?
                        }
                    }
                }
            };
            projected.periods.push(ProjectedPeriodRate {
                accrual_start: period.accrual_start,
                accrual_end: period.accrual_end,
                payment_date: period.payment_date,
                year_fraction,
                rate: decimal_to_f64_nearest(quote),
                quote,
                term,
                components,
                overnight,
            });
        }
    }
    Ok(projected)
}

/// One coupon of the plan, ready to emit.
#[derive(Clone, Copy)]
pub(in crate::builder) struct Coupon<'a> {
    pub(in crate::builder) leg: &'a CouponLeg,
    pub(in crate::builder) entry: &'a CompiledPeriod,
    pub(in crate::builder) projected: &'a ProjectedPeriodRate,
}

/// What scheduled amortization reads from the coupon ending on its date.
pub(in crate::builder) struct EmittedCoupon {
    /// Interest capitalized by the coupon.
    pub(in crate::builder) pik_interest: Decimal,
}

/// Accumulate over the original parent clock. The admitted prefix replaces
/// the previous one only after its exact monotone increment is known.
fn contributions(
    coupon: &Coupon<'_>,
    state: &BuildState,
    ccy: Currency,
) -> Result<Vec<CouponContribution>> {
    let period = &coupon.entry.period;
    let balances = super::balances::balance_segments(
        &state.outstanding_history,
        period.accrual_start,
        period.accrual_end,
    )?;
    let mut parts = Vec::new();
    let mut increments = Vec::new();
    reserve(&mut parts, balances.len())?;
    reserve(&mut increments, balances.len())?;
    let mut previous = Decimal::ZERO;
    for (_, end, balance) in balances {
        let prefix = weight(if end == period.accrual_end {
            coupon.projected.year_fraction
        } else {
            coupon
                .leg
                .grid
                .year_fraction(period, period.accrual_start, end)?
        })?;
        let delta = prefix
            .checked_sub(previous)
            .filter(|d| *d >= Decimal::ZERO && exact(*d) == exact(prefix) - exact(previous))
            .ok_or_else(|| {
                Error::Validation("nonmonotone or unrepresentable coupon weight".into())
            })?;
        increments.push((end, delta));
        previous = prefix;
        parts.push(CouponContribution {
            end,
            balance: Money::from_decimal(balance, ccy),
            prefix,
            unit_growth: exact(coupon.projected.quote) * exact(delta),
        });
    }
    // With a constant balance the residual construction telescopes exactly to
    // the quoted rate times the whole admitted parent fraction.
    if let CouponRate::Floating(terms) = &coupon.leg.rate
        && terms.overnight().is_some()
        && parts.len() > 1
    {
        let frozen = coupon
            .projected
            .overnight
            .as_ref()
            .ok_or_else(|| Error::Validation("missing frozen observations".into()))?;
        let data = frozen.allocate(
            terms.rate_params.gearing,
            period.accrual_year_fraction,
            increments.into_iter(),
        )?;
        if data.len() != parts.len() {
            return Err(Error::Validation("incomplete overnight parent".into()));
        }
        for (part, index) in parts.iter_mut().zip(data) {
            part.unit_growth = index;
        }
    }
    Ok(parts)
}

/// Stage all rows and the closing stock before publishing any of this coupon.
pub(in crate::builder) fn emit_coupon(
    coupon: &Coupon<'_>,
    ccy: Currency,
    state: &mut BuildState,
) -> Result<EmittedCoupon> {
    if coupon.projected.components.is_empty() {
        return emit_observation(coupon, ccy, state, None);
    }
    let full = &coupon.entry.period;
    let original = full.accrual(full.accrual_start, full.accrual_end, None)?;
    let mut pik_interest = Decimal::ZERO;
    for (entry, term) in &coupon.projected.components {
        let period = entry.period;
        let projected = ProjectedPeriodRate {
            accrual_start: period.accrual_start,
            accrual_end: period.accrual_end,
            year_fraction: period.accrual_year_fraction,
            payment_date: period.payment_date,
            quote: term.rate,
            rate: decimal_to_f64_nearest(term.rate),
            term: Some(term.clone()),
            overnight: None,
            components: Vec::new(),
        };
        let reset = Coupon {
            leg: coupon.leg,
            entry,
            projected: &projected,
        };
        let earned = emit_observation(&reset, ccy, state, Some(&original))?;
        pik_interest = pik_interest
            .checked_add(earned.pik_interest)
            .ok_or_else(|| Error::Validation("term capitalization overflows Decimal".into()))?;
    }
    Ok(EmittedCoupon { pik_interest })
}

fn emit_observation(
    coupon: &Coupon<'_>,
    ccy: Currency,
    state: &mut BuildState,
    settlement: Option<&finstack_quant_core::cashflow::CashFlowAccrual>,
) -> Result<EmittedCoupon> {
    let CouponLeg {
        grid,
        coupon_type,
        rate,
    } = coupon.leg;
    let period = &coupon.entry.period;
    let projected = coupon.projected;
    let parts = contributions(coupon, state, ccy)?;
    let total = amount(&parts)?;
    let mut stock = Money::from_decimal(state.outstanding, ccy);
    let (cash, pik) = allocate(total, *coupon_type, &mut stock)?;
    let term = projected.term.as_ref();
    let accrual = grid.accrual(
        period,
        period.accrual_start,
        period.accrual_end,
        term.map(|o| o.raw_rate),
    )?;
    let accrual = if let Some(original) = settlement {
        accrual.with_coupon_period(original)?
    } else {
        accrual
    };
    let calculation = CouponCalculation {
        accrual: accrual.clone(),
        unadjusted_start: period.unadjusted_start,
        unadjusted_end: period.unadjusted_end,
        anchor: grid.anchor,
        original_end: Some(observation_period(coupon.leg, period)?.accrual_end)
            .filter(|end| *end > period.accrual_end),
        payment_date: period.payment_date,
        is_stub: coupon.entry.is_stub,
        coupon_type: *coupon_type,
        rate: projected.quote,
        floating: match rate {
            CouponRate::Fixed(_) => None,
            CouponRate::Floating(terms) => Some(terms.spec.clone()),
        },
        fixing_convention: match rate {
            CouponRate::Fixed(_) => None,
            CouponRate::Floating(terms) => terms.fixing_convention,
        },
        term: projected.term.clone(),
        contributions: parts,
        payer: false,
        total: Money::from_decimal(total, ccy),
        cash: Money::from_decimal(cash, ccy),
        pik: Money::from_decimal(pik, ccy),
        deferral: None,
    };
    let cash_row = calculation.cash_row()?;
    let pik_row = calculation.pik_row()?;
    reserve(&mut state.flows, 2)?;
    reserve(&mut state.coupon_calculations, 1)?;
    if let CouponRate::Floating(terms) = rate
        && terms.overnight().is_some()
    {
        reserve(&mut state.overnight_coupons, 1)?;
        state.overnight_coupons.push(OvernightCoupon {
            accrual,
            payment_date: period.payment_date,
            currency: ccy,
            spec: FloatingCouponSpec {
                rate_spec: terms.spec.clone(),
                coupon_type: *coupon_type,
                schedule: grid.schedule.clone(),
            },
            observations: projected
                .overnight
                .as_ref()
                .ok_or_else(|| Error::Validation("missing frozen observations".into()))?
                .rows
                .clone(),
        });
    }
    state.coupon_calculations.push(calculation);
    state.flows.extend(cash_row);
    state.flows.extend(pik_row);
    state.outstanding = stock.amount_decimal();
    Ok(EmittedCoupon { pik_interest: pik })
}
