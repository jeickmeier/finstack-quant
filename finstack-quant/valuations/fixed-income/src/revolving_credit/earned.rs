//! Cash interest earned on a scheduled facility's actual balances and observations.

use super::RevolvingCredit;
use super::schedule_projection::{
    build_reset_dates, fixed_rate_at, floating_fixing_date, floating_params_at,
    resolved_overnight_compounding,
};
use super::types::DrawRepaySpec;
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, FloatingLegCompounding, FloatingRateSpec,
    OvernightIndexConstraintApplication, OvernightObservationSchedule, OvernightRateConstraints,
    RateSpec, calculate_floating_rate, overnight_day_count_basis, overnight_index_day_count,
};
use finstack_quant_core::cashflow::CashFlowAccrual;
use finstack_quant_core::dates::{Date, calendar_by_id_strict};
use finstack_quant_core::decimal::decimal_to_f64_nearest;
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use std::collections::BTreeMap;

pub(super) fn cash(
    facility: &RevolvingCredit,
    schedule: &CashFlowSchedule,
    cutoff: Date,
) -> Result<Money> {
    let currency = facility.commitment.currency();
    if facility.is_stochastic() {
        return crate::earned_interest::EarnedCoupons::cash(schedule, cutoff, currency);
    }
    let opening = schedule.get_opening().ok_or_else(|| {
        finstack_quant_core::Error::Validation("tracked principal required".into())
    })?;
    let opening_date = opening.opening_date;
    let initial = opening.balance;
    if initial.currency() != currency {
        return Err(Error::CurrencyMismatch {
            expected: currency,
            actual: initial.currency(),
        });
    }
    let balances = schedule.outstanding_by_date()?;
    let mut splits = facility.step_dates();
    splits.extend(balances.iter().map(|(d, _)| *d));
    let mut has_historical_events = false;
    if let DrawRepaySpec::Deterministic(events) = &facility.draw_repay_spec {
        for event in events {
            if event.date > facility.issue_date && event.date <= opening_date {
                has_historical_events = true;
                splits.push(event.date);
            }
        }
    }
    let mut resets = Vec::new();
    let mut overnight = None;
    let mut fixings = crate::earned_interest::resolved_fixings(schedule)?;
    if let Some(series) = &schedule.get_meta().retained_fixings {
        let rows = fixings.entry(series.id().as_str().to_owned()).or_default();
        for (date, rate) in series.observations() {
            if rows
                .insert(date, rate)
                .is_some_and(|old| old.to_bits() != rate.to_bits())
            {
                return Err(Error::Validation(
                    "conflicting revolver fixing history".into(),
                ));
            }
        }
    }
    let mut observed = None;
    if let RateSpec::Floating(spec) = &facility.rate {
        overnight = resolved_overnight_compounding(spec)?;
        observed = fixings.get(&fixing_series_id(spec.index_id.as_str()));
        if overnight.is_none() {
            resets = build_reset_dates(facility)?.unwrap_or_default();
            splits.extend_from_slice(&resets);
        }
    }
    splits.sort_unstable();
    splits.dedup();
    let mut earned = Money::zero(currency);
    for row in schedule
        .get_flows()
        .iter()
        .filter(|row| row.get_kind().is_coupon() && cutoff < row.get_date())
    {
        let component = row.get_accrual().as_ref().ok_or_else(|| {
            Error::Validation("revolver cash interest requires original accrual dates".into())
        })?;
        if row.get_amount().currency() != currency {
            return Err(Error::CurrencyMismatch {
                expected: currency,
                actual: row.get_amount().currency(),
            });
        }
        if cutoff >= component.get_end() {
            earned = earned.checked_add(row.get_amount())?;
            continue;
        }
        let parent = component.get_coupon_period().unwrap_or(component);
        let mut overnight_state = match (&facility.rate, overnight) {
            (RateSpec::Floating(spec), Some(method)) => {
                let rates = observed.ok_or_else(|| {
                    Error::Validation(format!(
                        "missing revolver observations for {}",
                        spec.index_id
                    ))
                })?;
                Some(OvernightParentEarned::new(
                    facility, spec, method, parent, rates,
                )?)
            }
            _ => None,
        };
        let mut start = component.get_start();
        for end in splits
            .iter()
            .copied()
            .filter(|&d| d > component.get_start() && d < component.get_end())
            .chain(std::iter::once(component.get_end()))
        {
            if cutoff <= start {
                break;
            }
            let through = cutoff.min(end);
            let elapsed =
                facility
                    .day_count
                    .year_fraction(start, through, parent.day_count_context()?)?;
            let per_unit = match &facility.rate {
                RateSpec::Fixed { rate } => fixed_rate_at(facility, rate.as_f64(), start) * elapsed,
                RateSpec::Floating(spec) => {
                    if let Some(ov) = overnight_state.as_mut() {
                        ov.advance_to(
                            start,
                            through,
                            elapsed,
                            start == component.get_start() && through == component.get_end(),
                        )?
                    } else {
                        let rates = observed.ok_or_else(|| {
                            Error::Validation(format!(
                                "missing revolver observations for {}",
                                spec.index_id
                            ))
                        })?;
                        let reset = resets
                            .partition_point(|&d| d <= start)
                            .checked_sub(1)
                            .map_or(parent.get_start(), |i| resets[i]);
                        let fixing = floating_fixing_date(spec, reset, facility)?;
                        let index = observation(rates, spec, fixing)?;
                        decimal_to_f64_nearest(calculate_floating_rate(
                            index,
                            &floating_params_at(facility, spec, start)?,
                        )?) * elapsed
                    }
                }
            };
            let balance = if has_historical_events && start < opening_date {
                super::cashflow_engine::calculate_drawn_balance_at_date(
                    facility,
                    opening_date,
                    start,
                )?
                .amount()
            } else {
                crate::balance_path::balance_on(&balances, start, initial).amount()
            };
            earned = earned.checked_add(Money::from_model_value(balance * per_unit, currency)?)?;
            start = end;
        }
    }
    Ok(earned)
}

fn observation(rates: &BTreeMap<Date, f64>, spec: &FloatingRateSpec, date: Date) -> Result<f64> {
    rates.get(&date).copied().ok_or_else(|| {
        Error::Validation(format!(
            "missing revolver observation for {} on {date}",
            spec.index_id
        ))
    })
}

struct OvernightParentEarned<'a> {
    facility: &'a RevolvingCredit,
    spec: &'a FloatingRateSpec,
    observations: OvernightObservationSchedule,
    accumulator: finstack_quant_cashflows::builder::OvernightRateAccumulator,
    rates: &'a BTreeMap<Date, f64>,
    application: OvernightIndexConstraintApplication,
    coupon_years: f64,
    index_years: f64,
    prev_growth: f64,
}

impl<'a> OvernightParentEarned<'a> {
    fn new(
        facility: &'a RevolvingCredit,
        spec: &'a FloatingRateSpec,
        method: FloatingLegCompounding,
        parent: &'a CashFlowAccrual,
        rates: &'a BTreeMap<Date, f64>,
    ) -> Result<Self> {
        let base_params = floating_params_at(facility, spec, parent.get_start())?;
        let calendar = calendar_by_id_strict(spec.get_fixing_calendar_id()?)?;
        let basis = overnight_index_day_count(spec.index_id.as_str(), spec.overnight_basis)?;
        let coupon_years = facility.day_count.year_fraction(
            parent.get_start(),
            parent.get_end(),
            parent.day_count_context()?,
        )?;
        let observations = OvernightObservationSchedule::compile(
            parent.get_start(),
            parent.get_end(),
            method,
            calendar,
        )?;
        let application = spec.overnight_index_constraints.ok_or_else(|| {
            Error::Validation("overnight revolver requires index constraint placement".into())
        })?;
        let constraints = OvernightRateConstraints {
            application,
            index_floor_bp: base_params.index_floor_bp,
            index_cap_bp: base_params.index_cap_bp,
        };
        let basis_days = overnight_day_count_basis(basis)?;
        let window_days: u32 = observations
            .get_observations()
            .iter()
            .map(|slice| slice.weight_days)
            .sum();
        let index_years = f64::from(window_days) / basis_days;
        let accumulator = observations.accumulator(basis_days, constraints)?;
        Ok(Self {
            facility,
            spec,
            observations,
            accumulator,
            rates,
            application,
            coupon_years,
            index_years,
            prev_growth: 0.0,
        })
    }

    fn advance_to(
        &mut self,
        start: Date,
        through: Date,
        elapsed: f64,
        is_full_single_slice: bool,
    ) -> Result<f64> {
        let mut params = floating_params_at(self.facility, self.spec, start)?;
        if self.application == OvernightIndexConstraintApplication::Daily {
            params.index_floor_bp = None;
            params.index_cap_bp = None;
        }
        let rates = self.rates;
        let spec = self.spec;
        let prefix = self
            .observations
            .advance(&mut self.accumulator, through, |slice| {
                observation(rates, spec, slice.observation_date)
            })?;
        let growth = decimal_to_f64_nearest(prefix.get_monetary_growth()?);
        let delta_g = growth - self.prev_growth;
        self.prev_growth = growth;

        if is_full_single_slice {
            let base = prefix
                .get_base_rate()
                .ok_or_else(|| Error::Validation("missing overnight revolver rate".into()))?;
            return Ok(
                decimal_to_f64_nearest(calculate_floating_rate(base, &params)?) * self.coupon_years,
            );
        }
        if params.all_in_floor_bp.is_some()
            || params.all_in_cap_bp.is_some()
            || params.index_floor_bp.is_some()
            || params.index_cap_bp.is_some()
        {
            return Err(Error::Validation(
                "interior overnight revolver interest requires an earning rule for full-period rate bounds"
                    .into(),
            ));
        }
        let gearing = decimal_to_f64_nearest(params.gearing);
        let spread = decimal_to_f64_nearest(params.spread_bp) * 1e-4;
        let effective_spread = if params.gearing_includes_spread {
            gearing * spread
        } else {
            spread
        };
        Ok(gearing * delta_g * (self.coupon_years / self.index_years) + effective_spread * elapsed)
    }
}
