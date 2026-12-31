//! Monthly prepayment assumptions for credit instruments.

use super::vectors::{check_unit_vector, vector_at};
use crate::builder::credit_rates::{
    PSA_RAMP_MONTHS, abs_to_smm, annual_to_monthly, benchmark_monthly, check_speed,
    check_unit_interval,
};
use finstack_quant_core::{Error, Result};

/// An immutable prepayment assumption. Every parameter is checked at construction
/// and on deserialization, including rates that apply only to future months.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "PrepaymentCurve")]
#[schemars(!try_from)]
pub struct PrepaymentModelSpec(PrepaymentCurve);

/// Curve parameters for inspection and risk transformations.
/// Only a validated [`PrepaymentModelSpec`] can evaluate mortality.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "curve", rename_all = "snake_case", deny_unknown_fields)]
pub enum PrepaymentCurve {
    /// Constant annual CPR.
    Constant {
        /// Annual decimal CPR in [0, 1].
        #[schemars(range(min = 0.0, max = 1.0))]
        cpr: f64,
    },
    /// PSA seasoning ramp to month 30, capped at 100% annual CPR.
    Psa {
        /// Nonnegative speed multiplier (1.0 = 100% PSA).
        #[schemars(range(min = 0.0))]
        speed_multiplier: f64,
    },
    /// Zero prepayment for an initial period, followed by constant CPR.
    Lockout {
        /// Initial number of months with zero prepayment.
        lockout_months: u32,
        /// Annual decimal CPR after lockout, in [0, 1].
        #[schemars(range(min = 0.0, max = 1.0))]
        post_lockout_cpr: f64,
    },
    /// ABS loan-count benchmark indexed by loan age.
    Abs {
        /// Monthly fraction of the original loan count in [0, 1].
        #[schemars(range(min = 0.0, max = 1.0))]
        speed: f64,
    },
    /// Annual CPR by applied month, holding the final entry thereafter.
    Vector {
        /// Annual decimal CPRs, month one first.
        #[schemars(
            length(min = 1, max = 4_294_967_295u32),
            inner(range(min = 0.0, max = 1.0))
        )]
        annual_cpr: Vec<f64>,
    },
}

impl TryFrom<PrepaymentCurve> for PrepaymentModelSpec {
    type Error = Error;

    fn try_from(curve: PrepaymentCurve) -> Result<Self> {
        let model = Self(curve);
        model.validate()?;
        Ok(model)
    }
}

impl PrepaymentModelSpec {
    /// Explicit 100% PSA benchmark for products that select standard PSA.
    pub const PSA_100: Self = Self(PrepaymentCurve::Psa {
        speed_multiplier: 1.0,
    });

    /// Borrow the validated curve parameters for inspection.
    pub fn curve(&self) -> &PrepaymentCurve {
        &self.0
    }

    /// Return the conditional prepayment probability for one applied loan month.
    ///
    /// Annual CPR converts by twelve equal monthly survival steps. PSA uses
    /// `min(speed_multiplier × min(month, 30) / 500, 1)`, preserving positive
    /// survival immediately below the cap. ABS follows [`abs_to_smm`].
    ///
    /// # Arguments
    ///
    /// * `month` - One-based applied loan month after the chosen seasoning origin.
    ///   Products supply this index independently of payment-date adjustments.
    ///
    /// # Errors
    ///
    /// Rejects month zero or a positive rate too small to resolve.
    pub fn smm(&self, month: u32) -> Result<f64> {
        if month == 0 {
            return Err(Error::Validation("month must be >= 1".into()));
        }
        match self.curve() {
            PrepaymentCurve::Psa { speed_multiplier } => {
                benchmark_monthly(*speed_multiplier, month.min(PSA_RAMP_MONTHS), 500)
            }
            PrepaymentCurve::Abs { speed } => abs_to_smm(*speed, month),
            _ => annual_to_monthly(self.annual_cpr(month)?),
        }
    }

    /// Annual CPR before monthly survival conversion, for factor shocks.
    /// Use [`Self::smm`] for an unshocked rate, including the exact PSA cap
    /// boundary. ABS specifies a count speed and has no annual CPR election.
    ///
    /// # Arguments
    ///
    /// * `month` - Positive one-based model month, with the same seasoning
    ///   origin, lockout, vector extension and PSA ramp as [`Self::smm`].
    pub fn annual_cpr(&self, month: u32) -> Result<f64> {
        if month == 0 {
            return Err(Error::Validation("month must be >= 1".into()));
        }
        match self.curve() {
            PrepaymentCurve::Constant { cpr } => Ok(*cpr),
            PrepaymentCurve::Psa { speed_multiplier } => {
                let age = f64::from(month.min(PSA_RAMP_MONTHS));
                if *speed_multiplier >= 500.0 || (-speed_multiplier).mul_add(age, 500.0) <= 0.0 {
                    return Ok(1.0);
                }
                let rate = speed_multiplier * age / 500.0;
                if *speed_multiplier > 0.0 && (rate == 0.0 || rate >= 1.0) {
                    return Err(Error::Computation(
                        "unresolved interior annual PSA rate".into(),
                    ));
                }
                Ok(rate)
            }
            PrepaymentCurve::Lockout {
                lockout_months,
                post_lockout_cpr,
            } => Ok(if month <= *lockout_months {
                0.0
            } else {
                *post_lockout_cpr
            }),
            PrepaymentCurve::Abs { .. } => Err(Error::Validation("ABS has no annual CPR".into())),
            PrepaymentCurve::Vector { annual_cpr } => Ok(vector_at(annual_cpr, month)),
        }
    }

    /// Check every parameter including future vector entries and post-lockout CPR.
    pub fn validate(&self) -> Result<()> {
        match self.curve() {
            PrepaymentCurve::Constant { cpr }
            | PrepaymentCurve::Lockout {
                post_lockout_cpr: cpr,
                ..
            } => check_unit_interval("annual", *cpr),
            PrepaymentCurve::Psa { speed_multiplier } => check_speed("PSA", *speed_multiplier),
            PrepaymentCurve::Abs { speed } => check_unit_interval("abs speed", *speed),
            PrepaymentCurve::Vector { annual_cpr } => check_unit_vector(annual_cpr, "annual_cpr"),
        }
    }

    /// Apply a fixed annual conditional rate at every loan age.
    ///
    /// # Arguments
    ///
    /// * `cpr` - Finite annual decimal probability in [0, 1].
    pub fn constant_cpr(cpr: f64) -> Result<Self> {
        PrepaymentCurve::Constant { cpr }.try_into()
    }

    /// Apply the PSA ramp followed by its month-30 rate.
    ///
    /// # Arguments
    ///
    /// * `speed_multiplier` - Finite nonnegative multiple of standard PSA (1 = 100%).
    pub fn psa(speed_multiplier: f64) -> Result<Self> {
        PrepaymentCurve::Psa { speed_multiplier }.try_into()
    }

    /// Apply an initial period of zero prepayment, followed by constant CPR.
    ///
    /// # Arguments
    ///
    /// * `lockout_months` - Number of initial monthly intervals with zero prepayment.
    /// * `post_lockout_cpr` - Finite annual decimal CPR in [0, 1] after those intervals.
    pub fn lockout(lockout_months: u32, post_lockout_cpr: f64) -> Result<Self> {
        PrepaymentCurve::Lockout {
            lockout_months,
            post_lockout_cpr,
        }
        .try_into()
    }

    /// Apply the ABS loan-count benchmark.
    ///
    /// # Arguments
    ///
    /// * `speed` - Monthly share of the original loan count in [0, 1].
    pub fn abs(speed: f64) -> Result<Self> {
        PrepaymentCurve::Abs { speed }.try_into()
    }

    /// Set annual CPR for each loan month, holding the last rate thereafter.
    ///
    /// # Arguments
    ///
    /// * `annual_cpr` - One to u32::MAX finite annual decimal probabilities in
    ///   [0, 1], in month order starting with month one.
    pub fn vector(annual_cpr: Vec<f64>) -> Result<Self> {
        PrepaymentCurve::Vector { annual_cpr }.try_into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lockout_and_vector_boundaries() -> Result<()> {
        for months in [0, 30, 60, u32::MAX] {
            for cpr in [-0.1, 1.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                assert!(PrepaymentModelSpec::lockout(months, cpr).is_err());
            }
        }
        assert_eq!(PrepaymentModelSpec::lockout(0, 1.)?.smm(1)?, 1.);
        assert_eq!(
            PrepaymentModelSpec::lockout(u32::MAX, 1.)?.smm(u32::MAX)?,
            0.
        );
        for model in [
            PrepaymentModelSpec::constant_cpr(0.)?,
            PrepaymentModelSpec::lockout(12, 0.06)?,
            PrepaymentModelSpec::psa(0.)?,
            PrepaymentModelSpec::abs(0.)?,
            PrepaymentModelSpec::vector(vec![0.0, 0.06])?,
        ] {
            assert!(model.smm(0).is_err());
        }
        let lockout = PrepaymentModelSpec::lockout(12, 0.06)?;
        assert_eq!(lockout.smm(12)?, 0.);
        assert!((lockout.smm(13)? - 0.005143012831822946).abs() < 1e-16);
        let vector = PrepaymentModelSpec::vector(vec![0.0, 0.06])?;
        assert_eq!(vector.smm(1)?, 0.);
        assert!((vector.smm(u32::MAX)? - 0.005143012831822946).abs() < 1e-16);
        Ok(())
    }

    #[test]
    fn restore_rejects_invalid_future_entries_and_obsolete_fields() {
        for wire in [
            r#"{"curve":"vector","annual_cpr":[0,0.2,1.1]}"#,
            r#"{"curve":"vector","monthly_cpr":[0.2]}"#,
            r#"{"curve":"lockout","lockout_months":60,"post_lockout_cpr":-0.1}"#,
            r#"{"curve":"cmbs_lockout","lockout_months":60,"post_lockout_cpr":0.1}"#,
            r#"{"curve":"constant","cpr":0.1,"speed":0.2}"#,
        ] {
            assert!(serde_json::from_str::<PrepaymentModelSpec>(wire).is_err());
        }
    }
}
