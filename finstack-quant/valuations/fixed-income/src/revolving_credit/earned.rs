//! Cash interest earned on a scheduled facility's actual balances and observations.

use super::RevolvingCredit;
use super::schedule_projection::{
    build_reset_dates, fixed_rate_at, floating_fixing_date, floating_params_at,
    resolved_overnight_compounding,
};
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, FloatingLegCompounding, FloatingRateSpec,
    OvernightIndexConstraintApplication, OvernightObservationSchedule, OvernightRateConstraints,
    RateSpec, calculate_floating_rate, overnight_day_count_basis, overnight_index_day_count,
};
use finstack_quant_core::cashflow::CashFlowAccrual;
use finstack_quant_core::dates::{Date, DateExt, calendar_by_id_strict};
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
    let balances = schedule.outstanding_by_date()?;
    let initial = schedule
        .get_opening()
        .ok_or_else(|| finstack_quant_core::Error::Validation("tracked principal required".into()))?
        .balance;
    if initial.currency() != currency {
        return Err(Error::CurrencyMismatch {
            expected: currency,
            actual: initial.currency(),
        });
    }
    let mut splits = facility.step_dates();
    splits.extend(balances.iter().map(|(d, _)| *d));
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
                    let rates = observed.ok_or_else(|| {
                        Error::Validation(format!(
                            "missing revolver observations for {}",
                            spec.index_id
                        ))
                    })?;
                    if let Some(method) = overnight {
                        OvernightSegment {
                            facility,
                            spec,
                            method,
                            start,
                            end,
                            parent,
                            rates,
                        }
                        .earned(through, elapsed)?
                    } else {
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
            let balance = crate::balance_path::balance_on(&balances, start, initial).amount();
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

struct OvernightSegment<'a> {
    facility: &'a RevolvingCredit,
    spec: &'a FloatingRateSpec,
    method: FloatingLegCompounding,
    start: Date,
    end: Date,
    parent: &'a CashFlowAccrual,
    rates: &'a BTreeMap<Date, f64>,
}

impl OvernightSegment<'_> {
    fn earned(&self, through: Date, elapsed: f64) -> Result<f64> {
        let spec = self.spec;
        let facility = self.facility;
        let mut params = floating_params_at(facility, spec, self.start)?;
        let calendar = calendar_by_id_strict(spec.get_fixing_calendar_id()?)?;
        let basis = overnight_index_day_count(spec.index_id.as_str(), spec.overnight_basis)?;
        let coupon_years = facility.day_count.year_fraction(
            self.start,
            self.end,
            self.parent.day_count_context()?,
        )?;
        // A short revolver segment may start inside the contractual lockout.
        // Its carried fixing is the business day before the lockout starts,
        // including when that fixing precedes this balance or margin segment.
        let (grid_method, lockout) = match self.method {
            FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days } if cutoff_days > 0 => {
                let days = i32::try_from(cutoff_days)
                    .map_err(|_| Error::Validation("overnight cutoff exceeds i32 days".into()))?;
                let lock_start = self.end.add_business_days(-days, calendar)?;
                (
                    FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                    Some((lock_start, lock_start.add_business_days(-1, calendar)?)),
                )
            }
            method => (method, None),
        };
        // The segment averages over the days it earns. A fixing that runs past a
        // boundary on a closed day counts only its days inside the segment.
        let observations =
            OvernightObservationSchedule::compile(self.start, self.end, grid_method, calendar)?;
        let application = spec.overnight_index_constraints.ok_or_else(|| {
            Error::Validation("overnight revolver requires index constraint placement".into())
        })?;
        let constraints = OvernightRateConstraints {
            application,
            index_floor_bp: params.index_floor_bp,
            index_cap_bp: params.index_cap_bp,
        };
        if application == OvernightIndexConstraintApplication::Daily {
            params.index_floor_bp = None;
            params.index_cap_bp = None;
        }
        let basis_days = overnight_day_count_basis(basis)?;
        let window_days: u32 = observations
            .get_observations()
            .iter()
            .map(|slice| slice.weight_days)
            .sum();
        let index_years = f64::from(window_days) / basis_days;
        let mut accumulator = observations.accumulator(basis_days, constraints)?;
        let prefix = observations.advance(&mut accumulator, through, |slice| {
            let fixing = lockout
                .filter(|(start, _)| slice.accrual_start >= *start)
                .map_or(slice.observation_date, |(_, reference)| reference);
            observation(self.rates, spec, fixing)
        })?;
        let growth = decimal_to_f64_nearest(prefix.get_monetary_growth()?);
        if through == self.end {
            let base = prefix
                .get_base_rate()
                .ok_or_else(|| Error::Validation("missing overnight revolver rate".into()))?;
            return Ok(
                decimal_to_f64_nearest(calculate_floating_rate(base, &params)?) * coupon_years,
            );
        }
        if params.all_in_floor_bp.is_some()
            || params.all_in_cap_bp.is_some()
            || params.index_floor_bp.is_some()
            || params.index_cap_bp.is_some()
        {
            return Err(Error::Validation("interior overnight revolver interest requires an earning rule for full-period rate bounds".into()));
        }
        Ok(
            decimal_to_f64_nearest(params.gearing) * growth * coupon_years / index_years
                + decimal_to_f64_nearest(calculate_floating_rate(0.0, &params)?) * elapsed,
        )
    }
}
