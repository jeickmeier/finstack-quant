//! Recovery assumptions indexed by economic default vintage.
use super::vectors::{check_unit_vector, vector_at};
use finstack_quant_core::{Error, Result};

/// Primary recovery input and its associated receipt lag.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "curve", rename_all = "snake_case", deny_unknown_fields)]
pub enum RecoveryCurve {
    /// Flat recovery fraction.
    Constant {
        /// Primary recovery fraction in [0, 1].
        #[schemars(range(min = 0.0, max = 1.0))]
        rate: f64,
        /// Unsigned calendar months after default.
        lag_months: u32,
    },
    /// Severity by month of default.
    Vector {
        /// Loss fractions in [0, 1], starting with month one and holding the last value.
        #[schemars(
            length(min = 1, max = 4_294_967_295u32),
            inner(range(min = 0.0, max = 1.0))
        )]
        severity_by_month: Vec<f64>,
        /// Unsigned calendar months after default.
        lag_months: u32,
    },
}

/// Immutable, validated assumptions with exactly one primary credit input.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RecoveryCurve")]
#[schemars(!try_from)]
pub struct RecoveryModelSpec(RecoveryCurve);

impl TryFrom<RecoveryCurve> for RecoveryModelSpec {
    type Error = Error;
    fn try_from(curve: RecoveryCurve) -> Result<Self> {
        let model = Self(curve);
        model.validate()?;
        Ok(model)
    }
}

impl RecoveryModelSpec {
    /// Use the same recovery fraction for all vintages.
    ///
    /// # Arguments
    ///
    /// * `rate` - Finite decimal recovery fraction in [0, 1].
    /// * `lag_months` - Calendar months from default to receipt, including zero.
    pub fn constant(rate: f64, lag_months: u32) -> Result<Self> {
        RecoveryCurve::Constant { rate, lag_months }.try_into()
    }

    /// Supply severity by month of economic default.
    ///
    /// # Arguments
    ///
    /// * `severity_by_month` - Nonempty decimal loss fractions in [0, 1], month one first,
    ///   holding the final entry beyond the table.
    /// * `lag_months` - Calendar months from default to receipt, including zero.
    pub fn vector(severity_by_month: Vec<f64>, lag_months: u32) -> Result<Self> {
        RecoveryCurve::Vector {
            severity_by_month,
            lag_months,
        }
        .try_into()
    }

    /// Recheck the complete primary input across all default vintages.
    pub fn validate(&self) -> Result<()> {
        match &self.0 {
            RecoveryCurve::Constant { rate, .. } => {
                crate::builder::credit_rates::check_unit_interval("recovery rate", *rate)
            }
            RecoveryCurve::Vector {
                severity_by_month, ..
            } => check_unit_vector(severity_by_month, "severity_by_month"),
        }
    }

    /// Borrow the original recovery or severity inputs without complement rounding.
    pub fn curve(&self) -> &RecoveryCurve {
        &self.0
    }

    /// Return the recovery fraction, complementing vector severity only for this view.
    ///
    /// # Arguments
    ///
    /// * `default_month` - Positive economic month of default, independent of cash receipt lag.
    pub fn get_rate(&self, default_month: u32) -> Result<f64> {
        self.fractions(default_month).map(|(rate, _)| rate)
    }

    /// Return the loss fraction, complementing constant recovery only for this view.
    ///
    /// # Arguments
    ///
    /// * `default_month` - Positive economic month of default, independent of cash receipt lag.
    pub fn get_severity(&self, default_month: u32) -> Result<f64> {
        self.fractions(default_month).map(|(_, severity)| severity)
    }

    /// Return the contractual recovery lag in calendar months.
    pub fn get_lag_months(&self) -> u32 {
        match &self.0 {
            RecoveryCurve::Constant { lag_months, .. }
            | RecoveryCurve::Vector { lag_months, .. } => *lag_months,
        }
    }

    fn fractions(&self, default_month: u32) -> Result<(f64, f64)> {
        if default_month == 0 {
            return Err(Error::Validation(
                "recovery default month must be positive".into(),
            ));
        }
        match &self.0 {
            RecoveryCurve::Constant { rate, .. } => Ok((*rate, 1.0 - rate)),
            RecoveryCurve::Vector {
                severity_by_month, ..
            } => {
                let severity = vector_at(severity_by_month, default_month);
                Ok((1.0 - severity, severity))
            }
        }
    }
}
