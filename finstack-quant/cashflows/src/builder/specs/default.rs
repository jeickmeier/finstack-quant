//! Default model specifications for credit instruments.

use super::vectors::{check_unit_vector, vector_at};
use crate::builder::credit_rates::{check_speed, check_unit_interval};
use finstack_quant_core::math::stats::exact::{rational, rational_to_f64, sum};
use finstack_quant_core::{Error, Result};
use num_bigint::BigInt;
use num_rational::BigRational;

/// Default curve shape.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "curve", rename_all = "snake_case", deny_unknown_fields)]
pub enum DefaultCurve {
    /// Constant CDR (no seasoning effect)
    Constant {
        /// Annual decimal CDR in `[0, 1]`.
        #[schemars(range(min = 0.0, max = 1.0))]
        cdr: f64,
    },
    /// SDA age profile only, excluding maturity and liquidation rules.
    SdaAge {
        /// Speed multiplier (1.0 = 100% SDA)
        #[schemars(range(min = 0.0, max = 166.66666666666666))]
        speed_multiplier: f64,
    },
    /// Explicit annual CDR for each month of seasoning; the last value is
    /// held for later months.
    Vector {
        /// Annual CDR per month of seasoning as decimals, month 1 first.
        #[schemars(
            length(min = 1, max = 4_294_967_295u32),
            inner(range(min = 0.0, max = 1.0))
        )]
        annual_cdr: Vec<f64>,
    },
    /// Cumulative net loss curve: losses as a
    /// percent of the original pool balance by month of seasoning, with a
    /// constant loss severity. Defaults in month `t` are
    /// `Δloss_t / severity` of the original balance; see
    /// [`DefaultModelSpec::mdr`] for the conversion to a
    /// monthly rate on the surviving balance. Cumulative defaults may exceed
    /// the original balance after replenishment or par build.
    CumulativeLoss {
        /// Cumulative net loss in percent of the original balance per month
        /// of seasoning (`1.5` = 1.5%), non-decreasing, month 1 first; the
        /// last value is held.
        #[schemars(length(min = 1, max = 4_294_967_295u32), inner(range(min = 0.0)))]
        cumulative_net_loss_pct: Vec<f64>,
        /// Loss severity as a decimal fraction of defaulted par in `(0, 1]`.
        #[schemars(range(min = 5e-324, max = 1.0))]
        severity: f64,
    },
    /// Default timing: a lifetime cumulative default rate
    /// spread over the years of the pool's life. Defaults within a year
    /// accrue linearly by month.
    Timing {
        /// Lifetime defaults as a decimal fraction of the original balance.
        #[schemars(range(min = 0.0, max = 1.0))]
        cumulative_default_rate: f64,
        /// Nonnegative relative weights by seasoning year. At least one weight must
        /// be positive. For instance, `[1, 3]` allocates 25% and 75%.
        #[schemars(length(min = 1, max = 357_913_941u32), inner(range(min = 0.0)))]
        annual_weights: Vec<f64>,
    },
}

/// Immutable default assumptions, checked across the entire model horizon.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct DefaultModelSpec {
    curve: DefaultCurve,
    // Normalize only after combining all factors for the requested output.
    #[serde(skip)]
    timing_total: Option<BigRational>,
}

impl<'de> serde::Deserialize<'de> for DefaultModelSpec {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        Self::try_from(DefaultCurve::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl TryFrom<DefaultCurve> for DefaultModelSpec {
    type Error = Error;
    fn try_from(curve: DefaultCurve) -> Result<Self> {
        let timing_total = curve.checked_total()?;
        Ok(Self {
            curve,
            timing_total,
        })
    }
}
impl DefaultCurve {
    fn checked_total(&self) -> Result<Option<BigRational>> {
        Ok(match self {
            DefaultCurve::Constant { cdr } => {
                check_unit_interval("annual", *cdr)?;
                None
            }
            DefaultCurve::Vector { annual_cdr } => {
                check_unit_vector(annual_cdr, "annual_cdr")?;
                None
            }
            DefaultCurve::SdaAge { speed_multiplier } => {
                check_speed("SDA", *speed_multiplier)?;
                if speed_multiplier.mul_add(3.0, -500.0) > 0.0 {
                    return Err(Error::Validation(
                        "SDA annual CDR exceeds 1.0 at peak (speed_multiplier exceeds 500/3)"
                            .into(),
                    ));
                }
                None
            }
            DefaultCurve::CumulativeLoss {
                cumulative_net_loss_pct,
                severity,
            } => {
                if cumulative_net_loss_pct.is_empty()
                    || u32::try_from(cumulative_net_loss_pct.len()).is_err()
                {
                    return Err(Error::Validation(
                        "cumulative_net_loss_pct requires 1..=u32::MAX months".into(),
                    ));
                }
                validate_non_decreasing_losses(cumulative_net_loss_pct)?;
                if !(*severity > 0.0 && *severity <= 1.0) {
                    return Err(Error::Validation(
                        "cumulative-loss severity must be a decimal in (0, 1]".into(),
                    ));
                }
                None
            }
            DefaultCurve::Timing {
                cumulative_default_rate,
                annual_weights,
            } => {
                check_unit_interval("timing lifetime default rate", *cumulative_default_rate)?;
                validate_timing_weights(annual_weights)?;
                Some(sum(annual_weights)?)
            }
        })
    }
}

impl DefaultModelSpec {
    /// Flat 2% annual conditional rate used by the stochastic model preset.
    pub const CDR_2_PERCENT: Self = Self {
        curve: DefaultCurve::Constant { cdr: 0.02 },
        timing_total: None,
    };

    /// Recheck all input months and annual weights explicitly.
    pub fn validate(&self) -> Result<()> {
        self.curve.checked_total().map(|_| ())
    }

    /// Borrow the original validated inputs.
    pub fn curve(&self) -> &DefaultCurve {
        &self.curve
    }

    /// Whether monthly conversion requires a fixed-reference exposure fraction.
    pub fn is_target(&self) -> bool {
        matches!(
            self.curve,
            DefaultCurve::CumulativeLoss { .. } | DefaultCurve::Timing { .. }
        )
    }

    /// Use a flat annual conditional default rate.
    ///
    /// # Arguments
    ///
    /// * `cdr` - Annual decimal CDR in [0, 1].
    pub fn constant_cdr(cdr: f64) -> Result<Self> {
        DefaultCurve::Constant { cdr }.try_into()
    }

    /// Use the age component of SDA without collateral or liquidation-window rules.
    ///
    /// # Arguments
    ///
    /// * `speed_multiplier` - Multiple of the annual profile in [0, 500/3], where 1 is 100 SDA.
    pub fn sda_age(speed_multiplier: f64) -> Result<Self> {
        DefaultCurve::SdaAge { speed_multiplier }.try_into()
    }

    /// Select annual conditional default rates by applied month.
    ///
    /// # Arguments
    ///
    /// * `annual_cdr` - Nonempty annual decimal rates in [0, 1], month one first, last held.
    pub fn vector(annual_cdr: Vec<f64>) -> Result<Self> {
        DefaultCurve::Vector { annual_cdr }.try_into()
    }

    /// Convert cumulative loss percentages to gross default targets.
    ///
    /// # Arguments
    ///
    /// * `cumulative_net_loss_pct` - Nonempty nonnegative nondecreasing percentages of original par,
    ///   month one first, last held. A value of 1.5 means 1.5%.
    /// * `severity` - Reference loss fraction in (0, 1], independent of actual recoveries.
    pub fn cumulative_loss(cumulative_net_loss_pct: Vec<f64>, severity: f64) -> Result<Self> {
        DefaultCurve::CumulativeLoss {
            cumulative_net_loss_pct,
            severity,
        }
        .try_into()
    }

    /// Allocate lifetime defaults over relatively weighted years with twelve equal monthly shares.
    ///
    /// # Arguments
    ///
    /// * `cumulative_default_rate` - Lifetime default fraction of original par in [0, 1].
    /// * `annual_weights` - Finite nonnegative relative weights starting at model year one,
    ///   with positive total and at most u32::MAX / 12 years.
    pub fn timing(cumulative_default_rate: f64, annual_weights: Vec<f64>) -> Result<Self> {
        DefaultCurve::Timing {
            cumulative_default_rate,
            annual_weights,
        }
        .try_into()
    }

    /// Evaluate the monthly default probability on eligible exposure.
    ///
    /// # Arguments
    ///
    /// * `month` - Positive applied model month, starting at one.
    /// * `available_fraction` - None for conditional CDRs. For targets supply actual eligible
    ///   exposure divided by the positive original reference, a finite nonnegative ratio
    ///   that can exceed one after replenishment.
    ///
    /// # Errors
    ///
    /// Rejects invalid months or context, infeasible demand and unrepresentable nonzero rates.
    pub fn mdr(&self, month: u32, available_fraction: Option<f64>) -> Result<f64> {
        if month == 0 {
            return Err(Error::Validation("default month must be positive".into()));
        }
        use crate::builder::credit_rates::{annual_to_monthly, benchmark_monthly};
        match (&self.curve, available_fraction) {
            (DefaultCurve::Constant { cdr }, None) => annual_to_monthly(*cdr),
            (DefaultCurve::Vector { annual_cdr }, None) => annual_to_monthly(vector_at(annual_cdr, month)),
            (DefaultCurve::SdaAge { speed_multiplier }, None) => {
                let (numerator, denominator) = match month {
                    1..=29 => (month, 5000),
                    // Identical rational inputs at both joins keep the plateaux bit-stable.
                    30..=60 => (3, 500),
                    61..=119 => (2340 - 19 * month, 200000),
                    _ => (3, 10000),
                };
                benchmark_monthly(*speed_multiplier, numerator, denominator)
            }
            (_, Some(available)) if self.is_target() && available.is_finite() && available >= 0.0 => {
                let demand = self.target_share(month, false)?;
                let capacity = rational(available)?;
                if demand > capacity {
                    return Err(Error::Validation(format!(
                        "infeasible default target in month {month}: demand exceeds available_fraction {available}"
                    )));
                }
                if available == 0.0 {
                    return Ok(0.0);
                }
                checked_result(&(demand / capacity))
            }
            _ => Err(Error::Validation(
                "available_fraction must be absent for conditional rates and finite nonnegative for targets".into(),
            )),
        }
    }

    /// Return the cumulative gross target on original par, or None for conditional curves.
    ///
    /// # Arguments
    ///
    /// * `month` - Model endpoint, including zero for the origin. Last target is held.
    ///
    /// # Errors
    ///
    /// Rejects a requested target outside the finite nonzero binary64 range.
    pub fn get_target(&self, month: u32) -> Result<Option<f64>> {
        if !self.is_target() {
            return Ok(None);
        }
        if month == 0 {
            return Ok(Some(0.0));
        }
        checked_result(&self.target_share(month, true)?).map(Some)
    }

    // Differences are taken on exact input percentages. Timing weights are never
    // rounded to normalized shares before the final division by capacity.
    fn target_share(&self, month: u32, cumulative: bool) -> Result<BigRational> {
        match &self.curve {
            DefaultCurve::CumulativeLoss {
                cumulative_net_loss_pct: loss,
                severity,
            } => {
                let mut amount = rational(vector_at(loss, month))?;
                if !cumulative && month > 1 {
                    amount -= rational(vector_at(loss, month - 1))?
                }
                Ok(amount / (rational(*severity)? * BigInt::from(100)))
            }
            DefaultCurve::Timing {
                cumulative_default_rate,
                annual_weights: weights,
            } => {
                let year = ((month - 1) / 12) as usize;
                let Some(&weight) = weights.get(year) else {
                    return rational(if cumulative {
                        *cumulative_default_rate
                    } else {
                        0.0
                    });
                };
                let weighted_months = if cumulative {
                    sum(&weights[..year])? * BigInt::from(12)
                        + rational(weight)? * BigInt::from((month - 1) % 12 + 1)
                } else {
                    rational(weight)?
                };
                let total = self
                    .timing_total
                    .as_ref()
                    .ok_or_else(|| Error::Internal("missing timing total".into()))?;
                Ok(rational(*cumulative_default_rate)? * weighted_months
                    / (total * BigInt::from(12)))
            }
            _ => Err(Error::Internal(
                "conditional curve has no default target".into(),
            )),
        }
    }
}

fn checked_result(value: &BigRational) -> Result<f64> {
    rational_to_f64(value).map_err(|_| {
        Error::Validation(
            "the requested nonzero default result cannot be represented as a finite binary64 value"
                .into(),
        )
    })
}

fn validate_non_decreasing_losses(values: &[f64]) -> finstack_quant_core::Result<()> {
    let mut previous = 0.0_f64;
    for (index, loss) in values.iter().enumerate() {
        if !loss.is_finite() || *loss < previous {
            return Err(finstack_quant_core::Error::Validation(format!(
                "cumulative_net_loss_pct[{index}] ({loss}) must be finite and non-decreasing"
            )));
        }
        previous = *loss;
    }
    Ok(())
}

fn validate_timing_weights(weights: &[f64]) -> finstack_quant_core::Result<()> {
    if weights.len() > (u32::MAX / 12) as usize {
        return Err(finstack_quant_core::Error::Validation(
            "timing horizon exceeds supported months".into(),
        ));
    }
    let mut has_positive = false;
    for &w in weights {
        if !w.is_finite() || w < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "annual timing weights must be finite and nonnegative".into(),
            ));
        }
        has_positive |= w > 0.0;
    }
    if !has_positive {
        return Err(finstack_quant_core::Error::Validation(
            "annual timing weights need a positive total".into(),
        ));
    }
    Ok(())
}
