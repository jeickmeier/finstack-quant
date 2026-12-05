//! Contractual pool history and dependence model for an index tranche.
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::correlation::CopulaSpec;

/// Recognized principal loss and recovery at the close of one credit event date.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TrancheCreditEvent {
    /// Recognition date. The change affects opening outstanding the following day.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub date: Date,
    /// Original-roster issuer IDs exiting a named pool on this date. Empty for a homogeneous pool.
    pub exited_issuers: Vec<String>,
    /// Incremental recognized loss as a fraction of original pool principal.
    pub loss: f64,
    /// Incremental recovered principal as a fraction of original pool principal.
    pub recovered: f64,
}

/// Explicit source of the copula used by a tranche and its risk calculations.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
                    || (100.0 * fit.attachment - tranche.attach_pct).abs() > 1e-12
                    || (100.0 * fit.detachment - tranche.detach_pct).abs() > 1e-12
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

pub(super) fn accrued_outstanding(
    events: &[TrancheCreditEvent],
    a: f64,
    d: f64,
    day_count: DayCount,
    start: Date,
    end: Date,
) -> Result<f64> {
    let mut anchor = start;
    let mut loss: f64 = 0.0;
    let mut recovery: f64 = 0.0;
    let mut accrued = 0.0;
    let outstanding = |l: f64, r: f64| (d.min(1.0 - r) - a.max(l)).max(0.0) / (d - a);
    for event in events.iter().filter(|event| event.date < end) {
        let effective = event
            .date
            .next_day()
            .ok_or_else(|| Error::Validation("tranche event date out of range".into()))?;
        if effective > anchor {
            accrued += outstanding(loss, recovery)
                * day_count.year_fraction(anchor, effective, DayCountContext::default())?;
            anchor = effective;
        }
        loss += event.loss;
        recovery += event.recovered;
    }
    Ok(accrued
        + outstanding(loss, recovery)
            * day_count.year_fraction(anchor, end, DayCountContext::default())?)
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
            0.03,
            0.07,
            DayCount::Act360,
            date!(2025 - 01 - 01),
            date!(2025 - 01 - 31),
        )
        .expect("earned coupon");
        let tranche_face = 4_000_000.0;
        assert!((tranche_face * accrual - 250_000.0).abs() < 1e-8);
        assert!((tranche_face * (-0.025 - 0.05 * accrual) + 112_500.0).abs() < 1e-8);
    }
}
