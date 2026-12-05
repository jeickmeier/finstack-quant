//! Accrued cash and unposted PIK on the contractual loan timeline.

use finstack_quant_cashflows::builder::{
    CashFlowSchedule, FloatingRateParams, OvernightCoupon, OvernightIndexConstraintApplication,
    OvernightObservationSchedule, OvernightRateConstraints, calculate_floating_rate,
    contractual_accrual, outstanding_on, overnight_day_count_basis,
};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowAccrual};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, calendar_by_id_strict};
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use std::collections::BTreeMap;

/// The actual coupon observations, balances, and posting boundaries of one loan.
pub(crate) struct EarnedCoupons {
    coupons: Vec<CashFlow>,
    overnight: Vec<PreparedOvernight>,
    fixings: BTreeMap<String, BTreeMap<Date, f64>>,
    pub(crate) initial: Money,
}

struct PreparedOvernight {
    parent: OvernightCoupon,
    observations: OvernightObservationSchedule,
    series: String,
    basis: f64,
    coupon_years_per_weight_day: f64,
    constraints: OvernightRateConstraints,
    rate: FloatingRateParams,
}

impl EarnedCoupons {
    pub(crate) fn new(schedule: &CashFlowSchedule, currency: Currency) -> Result<Self> {
        let initial = schedule.get_notional().initial;
        if initial.currency() != currency {
            return Err(Error::CurrencyMismatch {
                expected: currency,
                actual: initial.currency(),
            });
        }
        let coupons: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind().is_coupon() || flow.get_kind() == CFKind::Pik)
            .cloned()
            .collect();
        for flow in &coupons {
            if flow.get_amount().currency() != currency {
                return Err(Error::CurrencyMismatch {
                    expected: currency,
                    actual: flow.get_amount().currency(),
                });
            }
        }
        let mut overnight = Vec::new();
        for parent in &schedule.get_meta().overnight_coupons {
            if parent.currency != currency {
                return Err(Error::CurrencyMismatch {
                    expected: currency,
                    actual: parent.currency,
                });
            }
            let spec = &parent.spec.rate_spec;
            let method = spec.compounding.ok_or_else(|| {
                Error::Validation("overnight exercise parent has no observation convention".into())
            })?;
            let calendar = calendar_by_id_strict(
                spec.fixing_calendar_id
                    .as_deref()
                    .unwrap_or(&parent.spec.schedule.calendar_id),
            )?;
            let basis = overnight_day_count_basis(
                spec.overnight_basis
                    .unwrap_or(parent.spec.schedule.day_count),
            )?;
            let observations = OvernightObservationSchedule::compile(
                parent.accrual.get_start(),
                parent.accrual.get_end(),
                method,
                calendar,
            )?;
            let full_weight: f64 = observations
                .observations()
                .iter()
                .map(|day| f64::from(day.weight_days))
                .sum();
            if full_weight == 0.0 {
                return Err(Error::Validation(
                    "overnight coupon has no observation weight".into(),
                ));
            }
            let coupon_years_per_weight_day = parent.accrual.year_fraction()? / full_weight;
            let rate = FloatingRateParams::try_from(spec)?;
            let constraints = OvernightRateConstraints {
                application: spec.overnight_index_constraints,
                index_floor_bp: rate.index_floor_bp,
                index_cap_bp: rate.index_cap_bp,
            };
            overnight.push(PreparedOvernight {
                parent: parent.clone(),
                observations,
                series: fixing_series_id(spec.index_id.as_str()),
                basis,
                coupon_years_per_weight_day,
                constraints,
                rate,
            });
        }
        let fixings = resolved_fixings(schedule)?;
        Ok(Self {
            coupons,
            overnight,
            fixings,
            initial,
        })
    }

    pub(crate) fn cash(
        schedule: &CashFlowSchedule,
        date: Date,
        currency: Currency,
    ) -> Result<Money> {
        let coupons = Self::new(schedule, currency)?;
        let path = schedule.outstanding_by_date()?;
        let (cash, _) = coupons.at(date, &path)?;
        Money::from_model_value(cash, currency)
    }

    pub(crate) fn at(&self, date: Date, balances: &[(Date, Money)]) -> Result<(f64, f64)> {
        let mut cash = 0.0;
        let mut pik = 0.0;
        for row in &self.coupons {
            // Cash has settled, or PIK has been posted to the economic principal book.
            let is_pik = row.get_kind() == CFKind::Pik;
            let settlement = if is_pik {
                row.get_balance_date().ok_or_else(|| {
                    Error::Validation(
                        "PIK exercise component requires its capitalization date".into(),
                    )
                })?
            } else {
                row.get_date()
            };
            if settlement <= date {
                continue;
            }
            let accrual = row.get_accrual().as_ref().ok_or_else(|| {
                Error::Validation(
                    "loan exercise requires the original coupon accrual context".into(),
                )
            })?;
            if date <= accrual.get_start() {
                continue;
            }
            // Until completion, the original overnight parent owns earnings, including any
            // already completed principal segments of the still-unfinished parent.
            if self.overnight.iter().any(|p| {
                let original = &p.parent.accrual;
                (is_pik || row.get_kind() == CFKind::Floating)
                    && original.get_start() <= accrual.get_start()
                    && accrual.get_end() <= original.get_end()
                    && date < original.get_end()
                    && settlement
                        == if is_pik {
                            original.get_end()
                        } else {
                            p.parent.payment_date
                        }
            }) {
                continue;
            }
            let full = if is_pik {
                row.get_principal_delta()
                    .ok_or_else(|| {
                        Error::Validation(
                            "PIK exercise component requires its capitalization amount".into(),
                        )
                    })?
                    .amount()
            } else {
                row.get_amount().amount()
            };
            let earned = if date >= accrual.get_end() {
                full
            } else if row.get_accrual_factor() > 0.0 {
                full * earned_fraction(accrual, date)? / row.get_accrual_factor()
            } else {
                0.0
            };
            if is_pik {
                pik += earned;
            } else {
                cash += earned;
            }
        }
        for parent in &self.overnight {
            let accrual = &parent.parent.accrual;
            if date <= accrual.get_start() || date >= accrual.get_end() {
                continue;
            }
            let rates = self.fixings.get(&parent.series).ok_or_else(|| {
                Error::Validation(format!(
                    "loan exercise needs observations for {}",
                    parent.series
                ))
            })?;
            let amount = parent.earned(date, balances, self.initial, rates)?;
            let split = parent.parent.spec.coupon_type;
            let cash_share = amount * split.get_cash_fraction().as_f64();
            if date < parent.parent.payment_date {
                cash += cash_share;
            }
            pik += amount - cash_share;
        }
        Ok((cash, pik))
    }
}

pub(crate) fn resolved_fixings(
    schedule: &CashFlowSchedule,
) -> Result<BTreeMap<String, BTreeMap<Date, f64>>> {
    let mut fixings: BTreeMap<String, BTreeMap<Date, f64>> = BTreeMap::new();
    for fixing in &schedule.get_meta().projected_fixings {
        if let Some(value) = fixing.value {
            let replaced = fixings
                .entry(fixing.series_id.clone())
                .or_default()
                .insert(fixing.date, value);
            if replaced
                .is_some_and(|old| old.partial_cmp(&value) != Some(std::cmp::Ordering::Equal))
            {
                return Err(Error::Validation(format!(
                    "conflicting coupon observations for {} on {}",
                    fixing.series_id, fixing.date
                )));
            }
        }
    }
    Ok(fixings)
}

fn earned_fraction(component: &CashFlowAccrual, date: Date) -> Result<f64> {
    let parent = component.get_coupon_period().unwrap_or(component);
    if !parent.get_nominal_dates().is_empty() {
        return parent
            .subperiod(component.get_start(), date)?
            .year_fraction();
    }
    contractual_accrual(
        parent.get_day_count(),
        (parent.get_start(), parent.get_end()),
        component.get_start(),
        date,
        parent.day_count_context()?,
    )
}

impl PreparedOvernight {
    fn earned(
        &self,
        date: Date,
        balances: &[(Date, Money)],
        initial: Money,
        fixings: &BTreeMap<Date, f64>,
    ) -> Result<f64> {
        let period = &self.parent.accrual;
        let start = period.get_start();
        let mut rate = self.rate.clone();
        if rate.all_in_cap_bp.is_some()
            || rate.all_in_floor_bp.is_some()
            || (self.constraints.application == OvernightIndexConstraintApplication::Period
                && (rate.index_cap_bp.is_some() || rate.index_floor_bp.is_some()))
        {
            return Err(Error::Validation("interior overnight loan exercise needs an explicit termination rule for full-period rate bounds".into()));
        }
        rate.index_cap_bp = None;
        rate.index_floor_bp = None;
        let mut state = self
            .observations
            .accumulator(self.basis, self.constraints)?;
        let spread = calculate_floating_rate(0.0, &rate);
        let mut balance = outstanding_on(balances, start, initial.amount());
        let mut previous_growth = 0.0;
        let mut total = 0.0;
        let first = balances.partition_point(|(d, _)| *d <= start);
        let segments = balances[first..]
            .iter()
            .take_while(|(d, _)| *d < date)
            .map(|(d, m)| (*d, Some(*m)))
            .chain(std::iter::once((date, None)));
        for (end, next_balance) in segments {
            let replay = self.observations.advance(&mut state, end, |slice| {
                fixings
                    .get(&slice.observation_date)
                    .copied()
                    .ok_or_else(|| {
                        Error::Validation(format!(
                            "loan exercise requires {} on {}",
                            self.series, slice.observation_date
                        ))
                    })
            })?;
            let elapsed = earned_fraction(period, end)?;
            let weighted = self.coupon_years_per_weight_day * f64::from(replay.weight_days);
            let growth = rate.gearing * replay.constrained_rate * weighted + spread * elapsed;
            total += balance * (growth - previous_growth);
            previous_growth = growth;
            if let Some(next) = next_balance {
                if next.currency() != initial.currency() {
                    return Err(Error::CurrencyMismatch {
                        expected: initial.currency(),
                        actual: next.currency(),
                    });
                }
                balance = next.amount();
            }
        }
        Ok(total)
    }
}
