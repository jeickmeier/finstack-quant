//! Accrued cash and unposted PIK on the contractual loan timeline.

use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponCalculation, OvernightCoupon, OvernightIndexConstraintApplication,
    OvernightObservationSchedule, OvernightRateConstraints, RateControls, calculate_floating_rate,
    contractual_accrual, overnight_index_basis,
};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, calendar_by_id_strict};
use finstack_quant_core::decimal::decimal_to_f64_nearest;
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use std::collections::BTreeMap;

/// The actual coupon observations, balances, and posting boundaries of one loan.
pub(crate) struct EarnedCoupons<'a> {
    parents: &'a [CouponCalculation],
    unsegmented: Vec<&'a CashFlow>,
    overnight: Vec<PreparedOvernight<'a>>,
    fixings: BTreeMap<String, BTreeMap<Date, f64>>,
    pub(crate) initial: Money,
}

struct PreparedOvernight<'a> {
    parent: &'a OvernightCoupon,
    observations: OvernightObservationSchedule,
    series: String,
    basis: f64,
    coupon_years_per_weight_day: f64,
    constraints: OvernightRateConstraints,
    rate: RateControls,
}

impl<'a> EarnedCoupons<'a> {
    pub(crate) fn new(schedule: &'a CashFlowSchedule, currency: Currency) -> Result<Self> {
        let initial = schedule
            .get_opening()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("tracked principal required".into())
            })?
            .balance;
        if initial.currency() != currency {
            return Err(Error::CurrencyMismatch {
                expected: currency,
                actual: initial.currency(),
            });
        }
        let indices = schedule.get_coupon_parent_indices()?;
        let parents = schedule.get_meta().coupon_calculations.as_slice();
        let mut unsegmented = Vec::new();
        for (flow, owner) in schedule.get_flows().iter().zip(indices) {
            if owner.is_some() || !(flow.get_kind().is_coupon() || flow.get_kind() == CFKind::Pik) {
                continue;
            }
            unsegmented.push(flow);
            if flow.get_amount().currency() != currency {
                return Err(Error::CurrencyMismatch {
                    expected: currency,
                    actual: flow.get_amount().currency(),
                });
            }
        }
        for parent in parents {
            if parent.total.currency() != currency {
                return Err(Error::CurrencyMismatch {
                    expected: currency,
                    actual: parent.total.currency(),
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
            let method = spec.compounding;
            let calendar = calendar_by_id_strict(spec.get_fixing_calendar_id()?)?;
            let basis = overnight_index_basis(spec.index_id.as_str(), spec.overnight_basis)?;
            let observations = OvernightObservationSchedule::compile(
                parent.accrual.get_start(),
                parent.accrual.get_end(),
                method,
                calendar,
            )?;
            let full_weight: u32 = observations
                .get_observations()
                .iter()
                .map(|day| day.weight_days)
                .sum();
            if full_weight == 0 {
                return Err(Error::Validation(
                    "overnight coupon has no observation weight".into(),
                ));
            }
            let coupon_years_per_weight_day =
                parent.accrual.year_fraction()? / f64::from(full_weight);
            let rate = RateControls::try_from(spec)?;
            let constraints = OvernightRateConstraints {
                application: spec.overnight_index_constraints.ok_or_else(|| {
                    Error::Validation(
                        "overnight exercise requires index constraint placement".into(),
                    )
                })?,
                index_floor_bp: rate.index_floor_bp,
                index_cap_bp: rate.index_cap_bp,
            };
            overnight.push(PreparedOvernight {
                parent,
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
            parents,
            unsegmented,
            overnight,
            fixings,
            initial,
        })
    }

    pub(crate) fn cash(
        schedule: &'a CashFlowSchedule,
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
        for parent in self.parents {
            let accrual = &parent.accrual;
            let posting = accrual.get_coupon_period().unwrap_or(accrual).get_end();
            if date <= accrual.get_start() || date >= parent.payment_date.max(posting) {
                continue;
            }
            // Before the end of an overnight accrual only the observed daily
            // path below is admissible. A completed reset earns its own amount
            // even when later resets share its settlement or capitalization.
            let earned = if date >= accrual.get_end() {
                1.0
            } else if parent
                .floating
                .as_ref()
                .is_some_and(|spec| spec.compounding.is_overnight())
            {
                continue;
            } else {
                simple_earned_share(parent, date)?
            };
            if date < parent.payment_date {
                cash += parent.cash.amount() * earned;
            }
            if date < posting {
                pik += parent.pik.amount() * earned;
                if let Some(deferral) = &parent.deferral {
                    pik += deferral.posted.amount() * earned;
                }
            }
        }
        for row in &self.unsegmented {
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
                    "each loan exercise component requires its contractual accrual period".into(),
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
            let cash_share = amount * decimal_to_f64_nearest(split.get_cash_fraction());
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
    let mut insert = |id: &str, date: Date, rate: f64| -> Result<()> {
        if fixings
            .entry(fixing_series_id(id))
            .or_default()
            .insert(date, rate)
            .is_some_and(|old| old.to_bits() != rate.to_bits())
        {
            return Err(Error::Validation(format!(
                "conflicting coupon observations for {id} on {date}"
            )));
        }
        Ok(())
    };
    for fixing in &schedule.get_meta().projected_fixings {
        insert(fixing.index_id(), fixing.date(), fixing.value())?;
    }
    for term in schedule
        .get_meta()
        .coupon_calculations
        .iter()
        .filter_map(|parent| parent.term.as_ref())
    {
        insert(term.index_id.as_str(), term.fixing_date, term.raw_rate)?;
    }
    for parent in &schedule.get_meta().overnight_coupons {
        for row in &parent.observations {
            insert(
                parent.spec.rate_spec.index_id.as_str(),
                row.observation_date,
                row.raw_rate,
            )?;
        }
    }
    Ok(fixings)
}

/// The part of a coupon or PIK row earned by `date`, settled on `date`; `None`
/// when nothing is earned by then or the row has already settled.
pub(crate) fn settle_coupon_on(row: &CashFlow, date: Date) -> Result<Option<CashFlow>> {
    let is_pik = row.get_kind() == CFKind::Pik;
    if row.get_date() <= date {
        return Ok(None);
    }
    let accrual = row.get_accrual().as_ref().ok_or_else(|| {
        Error::Validation("early redemption requires the original coupon accrual context".into())
    })?;
    if date <= accrual.get_start() {
        return Ok(None);
    }
    let (factor, share, accrual) = if date >= accrual.get_end() {
        (row.get_accrual_factor(), 1.0, accrual.clone())
    } else {
        if row.get_accrual_factor() <= 0.0 {
            return Ok(None);
        }
        let factor = earned_fraction(accrual, date)?;
        (
            factor,
            factor / row.get_accrual_factor(),
            accrual.subperiod(accrual.get_start(), date)?,
        )
    };
    let earned =
        |amount: Money| Money::from_model_value(amount.amount() * share, amount.currency());
    let mut settled = CashFlowParams::from(row).with_accrual(accrual);
    settled.date = date;
    settled.amount = earned(row.get_amount())?;
    settled.accrual_factor = factor;
    if is_pik {
        let delta = row.get_principal_delta().ok_or_else(|| {
            Error::Validation("early redemption requires the PIK capitalization amount".into())
        })?;
        settled = settled.with_principal(earned(delta)?, date);
    }
    settled.build().map(Some)
}

// A simple coupon earns at one locked rate on successive balances. Weight each
// interval by its original parent prefix difference. Prorating the settlement
// by elapsed days alone would apply a later sweep retroactively.
fn simple_earned_share(parent: &CouponCalculation, date: Date) -> Result<f64> {
    let cutoff = earned_fraction(&parent.accrual, date)?;
    let mut previous = 0.0;
    let mut full = 0.0;
    let mut earned = 0.0;
    for part in &parent.contributions {
        let prefix = decimal_to_f64_nearest(part.prefix);
        full += part.balance.amount() * (prefix - previous);
        earned += part.balance.amount() * (prefix.min(cutoff) - previous.min(cutoff));
        previous = prefix;
    }
    Ok(if full == 0.0 { 0.0 } else { earned / full })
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

impl PreparedOvernight<'_> {
    fn earned(
        &self,
        date: Date,
        balances: &[(Date, Money)],
        initial: Money,
        fixings: &BTreeMap<Date, f64>,
    ) -> Result<f64> {
        let period = &self.parent.accrual;
        let start = period.get_start();
        let mut rate = self.rate;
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
        let spread = decimal_to_f64_nearest(calculate_floating_rate(0.0, &rate)?);
        let mut balance = crate::balance_path::balance_on(balances, start, initial).amount();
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
            let weighted = self.coupon_years_per_weight_day * self.basis;
            let growth = decimal_to_f64_nearest(rate.gearing)
                * decimal_to_f64_nearest(replay.get_monetary_growth()?)
                * weighted
                + spread * elapsed;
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
