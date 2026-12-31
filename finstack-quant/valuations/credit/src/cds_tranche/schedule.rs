//! Contractual premium slices for index tranches.
use super::{CdsTranche, TrancheSettlement};
use finstack_quant_cashflows::builder::{SchedulePeriod, period_accrual};
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContextState, adjust, calendar_by_id_strict,
    next_cds_date,
};
use finstack_quant_core::{Error, Result};

/// First protection day and independent settlement terms.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrancheTerms {
    /// First civil day covered through its close.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub first_covered_day: Date,
    /// Authored protection and quote settlement, claims and numerical limits.
    pub settlement: TrancheSettlement,
}

/// One contractual coupon slice, retaining its original day-count inputs.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrancheSlice {
    /// First accrual day, inclusive.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start: Date,
    /// Exclusive accrual endpoint.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end: Date,
    /// Actual payment date, on or after the last accrual day.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub payment: Date,
    /// Convention for daily cumulative accrual.
    pub day_count: DayCount,
    /// Complete coupon day-count context, including original stub references.
    pub context: DayCountContextState,
}

/// Authored premium dates, independent of trade, valuation and quote settlement.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TrancheSchedule {
    /// Quarterly twentieth ACT/360 with Following payments.
    Quarterly {
        /// Inclusive original accrual anchor.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        first_accrual_day: Date,
        /// Explicit registered Following payment calendar.
        calendar_id: String,
    },
    /// Contiguous fully authored coupons.
    Bespoke {
        /// Positive slices ending at maturity plus one day exclusive.
        slices: Vec<TrancheSlice>,
    },
}

impl TrancheSchedule {
    fn first_accrual_day(&self) -> Result<Date> {
        match self {
            TrancheSchedule::Quarterly {
                first_accrual_day, ..
            } => Ok(*first_accrual_day),
            TrancheSchedule::Bespoke { slices } => slices
                .first()
                .map(|p| p.start)
                .ok_or_else(|| Error::Validation("empty tranche coupon schedule".into())),
        }
    }
    fn periods(&self, first_covered_day: Date, maturity: Date) -> Result<Vec<SchedulePeriod>> {
        let mut start = self.first_accrual_day()?;
        if !(start..=maturity).contains(&first_covered_day) {
            return Err(Error::Validation(
                "first covered day must be between accrual start and maturity".into(),
            ));
        }
        let terminal = maturity
            .next_day()
            .ok_or_else(|| Error::Validation("tranche maturity has no following day".into()))?;
        let mut periods = Vec::new();
        match self {
            TrancheSchedule::Quarterly { calendar_id, .. } => {
                let calendar = calendar_by_id_strict(calendar_id)?;
                let mut raw = start;
                while raw < maturity {
                    let roll = next_cds_date(raw)?;
                    if roll >= maturity {
                        break;
                    }
                    let payment = adjust(roll, BusinessDayConvention::Following, calendar)?;
                    periods.push(SchedulePeriod::from_authored(
                        start,
                        payment,
                        payment,
                        DayCount::Act360,
                        &DayCountContextState::default(),
                    )?);
                    start = payment;
                    raw = roll;
                }
                periods.push(SchedulePeriod::from_authored(
                    start,
                    terminal,
                    adjust(maturity, BusinessDayConvention::Following, calendar)?,
                    DayCount::Act360,
                    &DayCountContextState::default(),
                )?);
            }
            TrancheSchedule::Bespoke { slices } => {
                for p in slices {
                    if p.start != start {
                        return Err(Error::Validation(
                            "tranche accrual slices must be contiguous".into(),
                        ));
                    }
                    periods.push(SchedulePeriod::from_authored(
                        p.start,
                        p.end,
                        p.payment,
                        p.day_count,
                        &p.context,
                    )?);
                    start = p.end;
                }
                if start != terminal {
                    return Err(Error::Validation(
                        "final tranche accrual must include exactly the maturity day".into(),
                    ));
                }
            }
        }
        if periods
            .windows(2)
            .any(|w| w[0].get_payment_date() > w[1].get_payment_date())
        {
            return Err(Error::Validation("tranche payments must be ordered".into()));
        }
        Ok(periods)
    }

    /// Check contractual coverage, coupon accrual and payment ordering.
    ///
    /// # Arguments
    ///
    /// * `first_covered_day` - First inclusive civil day of protection.
    /// * `maturity` - Final inclusive civil day of protection and premium accrual.
    pub fn validate(&self, first_covered_day: Date, maturity: Date) -> Result<()> {
        self.periods(first_covered_day, maturity).map(|_| ())
    }
}

impl CdsTranche {
    pub(super) fn calendar_ids(&self) -> Vec<String> {
        let mut ids = match &self.schedule {
            TrancheSchedule::Quarterly { calendar_id, .. } => vec![calendar_id.clone()],
            TrancheSchedule::Bespoke { slices } => slices
                .iter()
                .filter_map(|p| p.context.get_calendar_id().map(str::to_owned))
                .collect(),
        };
        if let super::ProtectionSettlement::BusinessDays { calendar_id, .. } =
            &self.settlement.protection
        {
            ids.push(calendar_id.clone());
        }
        ids
    }

    pub(super) fn first_accrual_day(&self) -> Result<Date> {
        self.schedule.first_accrual_day()
    }
    pub(super) fn coupon_periods(&self) -> Result<Vec<SchedulePeriod>> {
        self.schedule.periods(self.first_covered_day, self.maturity)
    }
    pub(super) fn daily_accrual(&self, period: &SchedulePeriod, day: Date) -> Result<f64> {
        let next = day
            .next_day()
            .ok_or_else(|| Error::Validation("tranche accrual date overflow".into()))?;
        let origin = period.get_accrual_start();
        let before = if origin == day {
            0.0
        } else {
            period_accrual(period, origin, day)?
        };
        let increment = period_accrual(period, origin, next)? - before;
        if !increment.is_finite() || increment < 0.0 {
            return Err(Error::Validation(
                "tranche cumulative accrual must be nondecreasing".into(),
            ));
        }
        Ok(increment)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cds_tranche::TrancheCreditEvent;
    use finstack_quant_core::dates::Tenor;
    use time::macros::date;

    #[test]
    fn one_day_coverage_rolls_payment_but_not_maturity() -> Result<()> {
        let mut tranche = CdsTranche::example()?;
        tranche.first_covered_day = date!(2025 - 09 - 20);
        tranche.maturity = date!(2025 - 09 - 20);
        tranche.schedule = TrancheSchedule::Quarterly {
            first_accrual_day: date!(2025 - 09 - 20),
            calendar_id: "weekends_only".into(),
        };
        tranche.validate()?;
        let periods = tranche.coupon_periods()?;
        assert_eq!(periods.len(), 1);
        assert_eq!(periods[0].get_accrual_end(), date!(2025 - 09 - 21));
        assert_eq!(periods[0].get_payment_date(), date!(2025 - 09 - 22));
        // One contractual ACT/360 day. Bound includes binary representation.
        assert!((periods[0].get_accrual_year_fraction() - 0.002777777777777778).abs() < 1e-17);
        for invalid in [date!(2025 - 09 - 19), date!(2025 - 09 - 21)] {
            tranche.first_covered_day = invalid;
            assert!(tranche.validate().is_err());
        }
        Ok(())
    }

    #[test]
    fn elapsed_accrual_retains_the_leap_year_coupon_after_loss() -> Result<()> {
        let mut tranche = CdsTranche::example()?;
        tranche.first_covered_day = date!(2023 - 12 - 02);
        tranche.maturity = date!(2024 - 02 - 29);
        tranche.credit_events = vec![TrancheCreditEvent {
            date: date!(2023 - 12 - 10),
            loss: 0.015,
            recovered: 0.01,
            exited_issuers: Vec::new(),
        }];
        let mut slice = TrancheSlice {
            start: date!(2023 - 12 - 01),
            end: date!(2024 - 03 - 01),
            payment: date!(2024 - 03 - 01),
            day_count: DayCount::Act365L,
            context: DayCountContextState::default(),
        };
        tranche.schedule = TrancheSchedule::Bespoke {
            slices: vec![slice.clone()],
        };
        assert!(tranche.validate().is_err());
        slice.context = DayCountContextState::new(
            None,
            Some(Tenor::quarterly()),
            None,
            Some((date!(2023 - 12 - 01), date!(2024 - 03 - 01))),
            None,
        )?;
        tranche.schedule = TrancheSchedule::Bespoke {
            slices: vec![slice],
        };
        // Ten full days and ten at half face through 20 December.
        // ACT/365L uses the enclosing coupon's leap year (15/366), even
        // for the December prefix. Allow 2e-16 for subtraction and weighting.
        let earned = tranche.clean_quote_accrual(date!(2023 - 12 - 20))?;
        assert!((earned - 0.04098360655737705).abs() < 2e-16);
        let periods = tranche.coupon_periods()?;
        let increment = tranche.daily_accrual(&periods[0], date!(2023 - 12 - 21))?;
        assert!((increment - 0.00273224043715847).abs() < 2e-16);
        Ok(())
    }

    #[test]
    fn reject_bespoke_gaps_early_or_reversed_payments_and_missing_final_day() {
        let first = TrancheSlice {
            start: date!(2025 - 01 - 01),
            end: date!(2025 - 02 - 01),
            payment: date!(2025 - 02 - 03),
            day_count: DayCount::Act360,
            context: DayCountContextState::default(),
        };
        let last = TrancheSlice {
            start: date!(2025 - 02 - 01),
            end: date!(2025 - 03 - 01),
            payment: date!(2025 - 02 - 28),
            day_count: DayCount::Act360,
            context: DayCountContextState::default(),
        };
        for slices in [
            vec![],
            vec![
                first.clone(),
                TrancheSlice {
                    start: date!(2025 - 02 - 02),
                    ..last.clone()
                },
            ],
            vec![
                first.clone(),
                TrancheSlice {
                    payment: date!(2025 - 02 - 27),
                    ..last.clone()
                },
            ],
            vec![
                TrancheSlice {
                    payment: date!(2025 - 03 - 03),
                    ..first.clone()
                },
                last.clone(),
            ],
            vec![
                first,
                TrancheSlice {
                    end: date!(2025 - 02 - 28),
                    ..last
                },
            ],
        ] {
            assert!(
                TrancheSchedule::Bespoke { slices }
                    .validate(date!(2025 - 01 - 02), date!(2025 - 02 - 28))
                    .is_err()
            );
        }
    }
}
