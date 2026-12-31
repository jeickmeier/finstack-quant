//! Contractual pool history and dependence model for an index tranche.
use finstack_quant_cashflows::builder::{SchedulePeriod, period_accrual};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::{TrancheInterval, TrancheStrike};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::correlation::CopulaSpec;

/// Recognized principal loss and recovery at the close of one credit event date.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrancheCreditEvent {
    /// Recognition date. The change affects opening outstanding the following day.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Original-roster issuer IDs exiting a named pool on this date. Empty for a homogeneous pool.
    pub exited_issuers: Vec<String>,
    /// Incremental recognized loss as a fraction of original pool principal.
    pub loss: f64,
    /// Incremental recovered principal as a fraction of original pool principal.
    pub recovered: f64,
}

/// Explicit source of the copula used by a tranche and its risk calculations.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TrancheCopula {
    /// Use the authored copula with the market's qualified base correlation.
    Explicit {
        /// Fully specified dependence law.
        spec: CopulaSpec,
    },
    /// Use the fitted Student-t degrees of freedom and its fixed correlation basis.
    FittedStudentT {
        /// Authored ID of the fitted Student-t law, fixed correlation and tranche identity.
        fit_id: String,
    },
}

impl TrancheCopula {
    /// Select the one-factor Gaussian copula with the traded correlation curve.
    pub fn gaussian() -> Self {
        Self::Explicit {
            spec: CopulaSpec::Gaussian,
        }
    }

    pub(super) fn validate(&self) -> Result<()> {
        match self {
            Self::Explicit { spec } => spec
                .validate()
                .map_err(|e| Error::Validation(e.to_string())),
            Self::FittedStudentT { fit_id } if fit_id.trim().is_empty() => Err(Error::Validation(
                "tranche Student-t fit ID is empty".into(),
            )),
            Self::FittedStudentT { .. } => Ok(()),
        }
    }

    pub(super) fn resolve(
        &self,
        market: &MarketContext,
        tranche: &super::CdsTranche,
    ) -> Result<(CopulaSpec, Option<f64>)> {
        match self {
            Self::Explicit { spec } => Ok((spec.clone(), None)),
            Self::FittedStudentT { fit_id } => {
                let fit = market.get_student_t_fit(fit_id)?;
                if fit.index_id != tranche.credit_index_id.as_str()
                    || fit.series != tranche.series
                    || fit.index_version != tranche.index_version
                    || fit.maturity != tranche.maturity
                    || fit.discount_curve_id != tranche.discount_curve_id
                    || TrancheStrike::from_fraction(fit.attachment)?
                        != TrancheStrike::from_percent(tranche.attach_pct)?
                    || TrancheStrike::from_fraction(fit.detachment)?
                        != TrancheStrike::from_percent(tranche.detach_pct)?
                {
                    return Err(Error::Validation(format!(
                        "Student-t fit {fit_id} is bound to a different index, tranche or discount source"
                    )));
                }
                Ok((
                    CopulaSpec::student_t(fit.degrees_of_freedom)
                        .map_err(|e| Error::Validation(e.to_string()))?,
                    Some(fit.correlation),
                ))
            }
        }
    }
}

pub(super) fn validate_events(events: &[TrancheCreditEvent]) -> Result<()> {
    let mut gross = 0.0;
    let mut previous = None;
    for event in events {
        if previous.is_some_and(|date| date >= event.date)
            || !event.loss.is_finite()
            || !event.recovered.is_finite()
            || event.loss < 0.0
            || event.recovered < 0.0
        {
            return Err(Error::Validation("tranche credit events require increasing recognition dates and nonnegative finite increments".into()));
        }
        gross += event.loss + event.recovered;
        previous = Some(event.date);
    }
    if gross > 1.0 {
        return Err(Error::Validation(
            "tranche recognized loss and recovery exceed original pool principal".into(),
        ));
    }
    Ok(())
}

/// Recovery consumes the tranche from its detachment downwards. Reflect
/// whichever operand is nearer one to retain the small distance to the cap.
pub(super) fn recovery_hit_pct(recovered: f64, detach_pct: f64) -> f64 {
    if detach_pct <= 50.0 {
        (1.0 - recovered).mul_add(-100.0, detach_pct)
    } else {
        recovered.mul_add(100.0, detach_pct - 100.0)
    }
}

/// Loss consumes the band from below and recovered principal from above.
/// Both prior shares and outstanding are relative to original tranche face.
#[derive(Clone, Copy)]
pub(super) struct Erosion {
    pub(super) interval: TrancheInterval,
    pub(super) prior_loss: f64,
    pub(super) prior_wd: f64,
    pub(super) outstanding: f64,
    pub(super) pool_factor: f64,
    pub(super) remaining_attach_pct: f64,
    pub(super) remaining_detach_pct: f64,
    pub(super) eff_attach: f64,
    pub(super) eff_detach: f64,
}

impl Erosion {
    pub(super) fn new(interval: TrancheInterval, loss: f64, recovered: f64) -> Result<Self> {
        let live = (1.0 - loss.max(recovered)) - loss.min(recovered);
        Self::from_pool(interval, loss, recovered, live)
    }

    pub(super) fn from_pool(
        interval: TrancheInterval,
        loss: f64,
        recovered: f64,
        pool_factor: f64,
    ) -> Result<Self> {
        // Work in the quoted coordinates until after netting. Rounding
        // two fractional strikes first can change the payoff by an entire
        // default state on a band a few floating-point steps wide.
        let a = interval.attachment_pct();
        let d = interval.detachment_pct();
        let width = d - a;
        let loss_hit = loss.mul_add(100.0, -a);
        let recovery_hit = recovery_hit_pct(recovered, d);
        let prior_loss = (loss_hit / width).clamp(0.0, 1.0);
        let exhausted = loss_hit >= width || recovery_hit >= width || pool_factor == 0.0;
        let prior_wd = if exhausted {
            1.0 - prior_loss
        } else {
            recovery_hit.max(0.0) / width
        };
        let outstanding = 1.0 - prior_loss - prior_wd;
        let remaining_attach_pct = (-loss_hit).max(0.0);
        let remaining_detach_pct = loss.mul_add(-100.0, d).min(100.0 * pool_factor).max(0.0);
        let (eff_attach, eff_detach) = if exhausted {
            (0.0, 0.0)
        } else {
            let lower = (remaining_attach_pct / 100.0) / pool_factor;
            let upper = ((remaining_detach_pct / 100.0) / pool_factor).min(1.0);
            if pool_factor <= 0.0 || lower >= upper || outstanding <= 0.0 {
                return Err(Error::Validation(
                    "positive tranche interval cannot be resolved after loss and recovery".into(),
                ));
            }
            (lower, upper)
        };
        Ok(Self {
            interval,
            prior_loss,
            prior_wd,
            outstanding,
            pool_factor,
            remaining_attach_pct,
            remaining_detach_pct,
            eff_attach,
            eff_detach,
        })
    }

    pub(super) fn exhausted(self) -> bool {
        self.outstanding == 0.0
    }
}

pub(super) fn accrued_outstanding(
    events: &[TrancheCreditEvent],
    interval: TrancheInterval,
    period: &SchedulePeriod,
    end: Date,
) -> Result<f64> {
    let mut anchor = period.get_accrual_start();
    let mut loss: f64 = 0.0;
    let mut recovery: f64 = 0.0;
    let mut accrued = 0.0;
    for event in events.iter().filter(|event| event.date < end) {
        let effective = event
            .date
            .next_day()
            .ok_or_else(|| Error::Validation("tranche event date out of range".into()))?;
        if effective > anchor {
            accrued += Erosion::new(interval, loss, recovery)?.outstanding
                * period_accrual(period, anchor, effective)?;
            anchor = effective;
        }
        loss += event.loss;
        recovery += event.recovered;
    }
    Ok(accrued
        + Erosion::new(interval, loss, recovery)?.outstanding
            * period_accrual(period, anchor, end)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn accrued_cash_uses_dated_outstanding_and_the_original_quote_denominator() {
        let events = [TrancheCreditEvent {
            date: date!(2025 - 01 - 10),
            exited_issuers: Vec::new(),
            loss: 0.045,
            recovered: 0.015,
        }];
        let accrual = accrued_outstanding(
            &events,
            TrancheInterval::from_percent(3.0, 7.0).expect("valid strikes"),
            &SchedulePeriod::from_authored(
                date!(2025 - 01 - 01),
                date!(2025 - 01 - 31),
                date!(2025 - 01 - 31),
                finstack_quant_core::dates::DayCount::Act360,
                &Default::default(),
            )
            .expect("authored period"),
            date!(2025 - 01 - 31),
        )
        .expect("earned coupon");
        // Ten full days followed by twenty at 62.5% outstanding, ACT/360.
        // The tolerance corresponds to USD 1e-8 on USD 4m original face.
        assert!((accrual - 0.0625).abs() < 2.5e-15);
    }
}
