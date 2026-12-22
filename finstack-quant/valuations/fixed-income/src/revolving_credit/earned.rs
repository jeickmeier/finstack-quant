//! Cash interest earned on a scheduled facility's actual balances and observations.

use super::RevolvingCredit;
use super::schedule_projection::{
    build_reset_dates, fixed_rate_at, floating_fixing_date, floating_params_at,
    resolved_overnight_compounding,
};
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, FloatingLegCompounding, FloatingRateSpec,
    OvernightIndexConstraintApplication, OvernightObservationSchedule, RateSpec, apply_bp_bounds,
    calculate_floating_rate, outstanding_on, overnight_day_count_basis, overnight_index_day_count,
};
use finstack_quant_core::cashflow::CashFlowAccrual;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, calendar_by_id_strict};
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::pricing::overnight::adjust_overnight_accrual_boundaries;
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
    let initial = schedule.get_notional().initial;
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
    let fixings = crate::earned_interest::resolved_fixings(schedule)?;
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
                RateSpec::Fixed { rate } => fixed_rate_at(facility, *rate, start) * elapsed,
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
                        calculate_floating_rate(index, &floating_params_at(facility, spec, start)?)
                            * elapsed
                    }
                }
            };
            let balance = outstanding_on(&balances, start, initial.amount());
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
        let (start, end) = adjust_overnight_accrual_boundaries(
            self.start,
            self.end,
            BusinessDayConvention::ModifiedFollowing,
            calendar,
        )?;
        if end <= start {
            return Ok(calculate_floating_rate(0.0, &params) * elapsed);
        }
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
                let lock_start = end.add_business_days(-days, calendar)?;
                (
                    FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                    Some((lock_start, lock_start.add_business_days(-1, calendar)?)),
                )
            }
            method => (method, None),
        };
        let observations =
            OvernightObservationSchedule::compile(start, end, grid_method, calendar)?;
        let daily = spec.overnight_index_constraints == OvernightIndexConstraintApplication::Daily;
        let (floor, cap) = if daily {
            (params.index_floor_bp.take(), params.index_cap_bp.take())
        } else {
            (None, None)
        };
        // The original compiled grid retains the coupon's lookback, shift and lockout.
        let earned_end = if through == self.end {
            end
        } else {
            through.clamp(start, end)
        };
        let basis_days = overnight_day_count_basis(basis)?;
        // The observation window annualizes the product. A shift can give it a
        // different number of days than the segment.
        let window_days: u32 = observations
            .observations()
            .iter()
            .map(|slice| slice.weight_days)
            .sum();
        let index_years = f64::from(window_days) / basis_days;
        let mut factor = 1.0;
        for slice in observations
            .observations()
            .iter()
            .take_while(|slice| slice.accrual_start < earned_end)
        {
            let fixing = lockout
                .filter(|(start, _)| slice.accrual_start >= *start)
                .map_or(slice.observation_date, |(_, reference)| reference);
            let raw = observation(self.rates, spec, fixing)?;
            let weight = f64::from(slice.through(earned_end).weight_days) / basis_days;
            factor *= 1.0 + apply_bp_bounds(raw, floor, cap) * weight;
        }
        if through == self.end {
            return Ok(
                calculate_floating_rate((factor - 1.0) / index_years, &params) * coupon_years,
            );
        }
        if params.all_in_floor_bp.is_some()
            || params.all_in_cap_bp.is_some()
            || params.index_floor_bp.is_some()
            || params.index_cap_bp.is_some()
        {
            return Err(Error::Validation("interior overnight revolver interest requires an earning rule for full-period rate bounds".into()));
        }
        Ok(params.gearing * (factor - 1.0) * coupon_years / index_years
            + calculate_floating_rate(0.0, &params) * elapsed)
    }
}
