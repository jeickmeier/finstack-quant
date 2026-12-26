//! Default model specifications for credit instruments.

use super::vectors::{check_unit_vector, vector_at};
use crate::builder::credit_rates::{check_speed, check_unit_interval};
use finstack_quant_core::math::stats::exact::{rational, rational_to_f64, sum};
use num_bigint::BigInt;
use num_rational::BigRational;

/// Default curve shape.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "curve", rename_all = "snake_case", deny_unknown_fields)]
pub enum DefaultModelSpec {
    /// Constant CDR (no seasoning effect)
    Constant {
        /// Annual decimal CDR in `[0, 1]`.
        cdr: f64,
    },
    /// SDA standard curve: ramps to peak then declines
    Sda {
        /// Speed multiplier (1.0 = 100% SDA)
        speed_multiplier: f64,
    },
    /// Explicit annual CDR for each month of seasoning; the last value is
    /// held for later months.
    Vector {
        /// Annual CDR per month of seasoning as decimals, month 1 first.
        monthly_cdr: Vec<f64>,
    },
    /// Cumulative net loss curve (rating-agency ABS convention): losses as a
    /// percent of the original pool balance by month of seasoning, with a
    /// constant loss severity. Defaults in month `t` are
    /// `Δloss_t / severity` of the original balance; see
    /// [`DefaultModelSpec::mdr_with_survival`] for the conversion to a
    /// monthly rate on the surviving balance. Cumulative defaults may exceed
    /// the original balance after replenishment or par build.
    CumulativeLoss {
        /// Cumulative net loss in percent of the original balance per month
        /// of seasoning (`1.5` = 1.5%), non-decreasing, month 1 first; the
        /// last value is held.
        cumulative_net_loss_pct: Vec<f64>,
        /// Loss severity as a decimal fraction of defaulted par in `(0, 1]`.
        severity: f64,
    },
    /// Rating-agency default timing: a lifetime cumulative default rate
    /// spread over the years of the pool's life. Defaults within a year
    /// accrue linearly by month.
    Timing {
        /// Lifetime defaults as a decimal fraction of the original balance.
        cumulative_default_rate: f64,
        /// Nonnegative relative weights by seasoning year. At least one weight must
        /// be positive. For instance, `[1, 3]` allocates 25% and 75%.
        annual_weights: Vec<f64>,
    },
}

impl DefaultModelSpec {
    /// Calculate MDR (monthly default rate) for the supplied seasoning.
    ///
    /// # Formula
    ///
    /// For the constant curve, the method converts annual CDR to monthly MDR
    /// using:
    ///
    /// `MDR = 1 - (1 - CDR)^(1/12)`
    ///
    /// For the SDA curve, the annual CDR is first derived from seasoning using
    /// the PSA/BMA Standard Default Assumption (100 SDA):
    ///
    /// - months `1..=30`: linear ramp of 0.02% CDR per month to a 0.60% annual
    ///   CDR peak at month 30
    /// - months `31..=60`: flat 0.60% annual CDR plateau
    /// - months `61..=120`: linear decline from 0.60% to a 0.03% terminal
    ///   annual CDR at month 120
    /// - months `> 120`: flat 0.03% annual CDR terminal level
    ///
    /// The `speed_multiplier` scales the resulting annual CDR before conversion
    /// into MDR (e.g. `2.0` = 200 SDA).
    ///
    /// For the vector curve the annual CDR is the entry for the seasoning
    /// month. For the cumulative-loss and timing curves the month's default
    /// share of the original balance is divided by the balance surviving the
    /// curve's own earlier defaults, which is exact for a pool without
    /// amortization or prepayments; engines that track the pool balance use
    /// [`Self::mdr_with_survival`] instead.
    ///
    /// # Arguments
    ///
    /// * `seasoning_months` - Number of months since origination or pool start
    ///   (`>= 1`).
    ///
    /// # Returns
    ///
    /// Monthly default rate as a decimal.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` if:
    /// - `seasoning_months == 0`
    /// - the SDA `speed_multiplier` is non-finite (NaN/∞) or negative
    /// - the scaled annual CDR exceeds 1.0 (e.g. an over-unity multiplier)
    /// - a vector curve is empty or holds an invalid value
    /// - cumulative-loss severity is outside `(0, 1]`, the implied defaults
    ///   are non-finite, or the monthly default share exceeds the surviving balance
    /// - any annual timing weight is invalid, all weights are zero, or the requested
    ///   positive conditional default rate is too small to represent
    ///
    /// Returns `Error::Validation` if the constant `cdr` is negative or
    /// non-finite.
    ///
    /// # References
    ///
    /// - `docs/REFERENCES.md#isda-cds-standard-model`
    /// - `docs/REFERENCES.md#tuckman-serrat-fixed-income`
    pub fn mdr(&self, seasoning_months: u32) -> finstack_quant_core::Result<f64> {
        self.mdr_impl(seasoning_months, None)
    }

    /// Monthly default rate on the balance actually surviving to the month.
    ///
    /// Identical to [`Self::mdr`] for the constant, SDA and vector curves. For
    /// the cumulative-loss and timing curves, which state defaults as a share
    /// of the *original* balance, the month's default share is divided by
    /// `surviving_balance_fraction` so that applying the rate to the current
    /// balance reproduces the curve's defaults regardless of amortization and
    /// prepayments.
    ///
    /// # Arguments
    ///
    /// * `seasoning_months` - Number of months since origination or pool start
    ///   (`>= 1`).
    /// * `surviving_balance_fraction` - Current pool balance divided by the
    ///   balance the curve is expressed against, as a non-negative finite
    ///   decimal (may exceed 1.0 after par build).
    ///
    /// # Returns
    ///
    /// Monthly default rate as a decimal in `[0, 1]`.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` if `seasoning_months == 0`,
    /// `surviving_balance_fraction` is not a finite non-negative number, or
    /// the allocated timing demand exceeds the supplied balance, or the
    /// cumulative-loss curve breaches its balance tolerance of `1e-12`.
    /// The errors of [`Self::mdr`] also apply.
    pub fn mdr_with_survival(
        &self,
        seasoning_months: u32,
        surviving_balance_fraction: f64,
    ) -> finstack_quant_core::Result<f64> {
        if !surviving_balance_fraction.is_finite() || surviving_balance_fraction < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "surviving_balance_fraction ({surviving_balance_fraction}) must be finite and non-negative"
            )));
        }
        self.mdr_impl(seasoning_months, Some(surviving_balance_fraction))
    }

    fn mdr_impl(
        &self,
        seasoning_months: u32,
        surviving_balance_fraction: Option<f64>,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if seasoning_months == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "seasoning_months must be >= 1".to_string(),
            ));
        }
        let cdr = match self {
            DefaultModelSpec::Constant { cdr } => *cdr,
            DefaultModelSpec::Sda { speed_multiplier } => {
                // PSA/BMA 100 SDA: 0.02%/month ramp to 0.60% CDR at month 30,
                // flat plateau through month 60, linear decline to 0.03% by
                // month 120, flat thereafter.
                const PEAK_MONTH: u32 = 30;
                const PLATEAU_END_MONTH: u32 = 60;
                const TERMINAL_MONTH: u32 = 120;
                const PEAK_CDR: f64 = crate::builder::credit_rates::SDA_PEAK_CDR;
                const TERMINAL_CDR: f64 = 0.0003;

                let base = if seasoning_months <= PEAK_MONTH {
                    (f64::from(seasoning_months) / f64::from(PEAK_MONTH)) * PEAK_CDR
                } else if seasoning_months <= PLATEAU_END_MONTH {
                    PEAK_CDR
                } else if seasoning_months < TERMINAL_MONTH {
                    let past_plateau = f64::from(seasoning_months - PLATEAU_END_MONTH);
                    let decline_months = f64::from(TERMINAL_MONTH - PLATEAU_END_MONTH);
                    PEAK_CDR - (past_plateau / decline_months) * (PEAK_CDR - TERMINAL_CDR)
                } else {
                    TERMINAL_CDR
                };
                base * speed_multiplier
            }
            DefaultModelSpec::Vector { monthly_cdr } => vector_at(monthly_cdr, seasoning_months),
            DefaultModelSpec::Timing {
                cumulative_default_rate,
                annual_weights,
            } => {
                let TimingBalances {
                    elapsed,
                    month,
                    original,
                } = TimingBalances::new(
                    *cumulative_default_rate,
                    annual_weights,
                    seasoning_months - 1,
                )?;
                let (demand, capacity) = match surviving_balance_fraction {
                    Some(available) => {
                        let available = rational(available)?;
                        (month * available.denom(), original * available.numer())
                    }
                    None => (month, original - elapsed),
                };
                if demand > capacity {
                    return Err(finstack_quant_core::Error::Validation(
                        "timing default demand exceeds surviving balance".into(),
                    ));
                }
                if demand == BigInt::default() {
                    return Ok(0.0);
                }
                return timing_result(demand, capacity);
            }
            DefaultModelSpec::CumulativeLoss {
                cumulative_net_loss_pct,
                severity,
            } => {
                let len = cumulative_net_loss_pct.len();
                if (seasoning_months as usize) > len {
                    return Ok(0.0);
                }
                let before = if seasoning_months == 1 {
                    0.0
                } else {
                    cumulative_net_loss_pct[(seasoning_months - 2) as usize] / 100.0 / severity
                };
                let after =
                    cumulative_net_loss_pct[(seasoning_months - 1) as usize] / 100.0 / severity;
                let defaulted = (after - before).max(0.0);
                let survival = surviving_balance_fraction.unwrap_or(1.0 - before);
                if defaulted <= 1e-12 {
                    return Ok(0.0);
                }
                if survival <= f64::EPSILON || defaulted > survival + 1e-12 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "monthly default share ({defaulted}) exceeds surviving balance fraction ({survival}) at seasoning month {seasoning_months}"
                    )));
                }
                return Ok((defaulted / survival).min(1.0));
            }
        };

        use crate::builder::credit_rates::annual_to_monthly;
        annual_to_monthly(cdr)
    }

    /// Cumulative defaults through a seasoning month as a decimal fraction of
    /// the original balance, for the cumulative-loss and timing curves.
    ///
    /// # Arguments
    ///
    /// * `seasoning_months` - Number of months since origination; month 0 is
    ///   before any default.
    ///
    /// # Returns
    ///
    /// `Some(fraction)` for [`DefaultModelSpec::CumulativeLoss`] and
    /// [`DefaultModelSpec::Timing`], `None` for rate-based curves. A cumulative-loss
    /// curve may return a fraction above 1.0 when replenishment or par build
    /// makes cumulative defaults larger than the original balance.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when the curve's parameters are invalid
    /// (see [`Self::validate`]).
    pub fn cumulative_default_fraction(
        &self,
        seasoning_months: u32,
    ) -> finstack_quant_core::Result<Option<f64>> {
        self.validate()?;
        match self {
            DefaultModelSpec::CumulativeLoss {
                cumulative_net_loss_pct,
                severity,
            } => {
                if seasoning_months == 0 {
                    return Ok(Some(0.0));
                }
                let index =
                    ((seasoning_months - 1) as usize).min(cumulative_net_loss_pct.len() - 1);
                Ok(Some(cumulative_net_loss_pct[index] / 100.0 / severity))
            }
            DefaultModelSpec::Timing {
                cumulative_default_rate,
                annual_weights,
            } => TimingBalances::new(*cumulative_default_rate, annual_weights, seasoning_months)
                .and_then(|balances| timing_result(balances.elapsed, balances.original))
                .map(Some),
            _ => Ok(None),
        }
    }

    fn checked(self) -> finstack_quant_core::Result<Self> {
        self.validate()?;
        Ok(self)
    }

    /// Validate the curve parameters without evaluating a particular month.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` for a constant CDR outside `[0, 1]`,
    /// an invalid SDA multiplier, an empty vector or an entry outside `[0, 1]`,
    /// or a cumulative-loss curve that is empty,
    /// decreasing, negative, paired with a severity outside `(0, 1]`, or
    /// producing non-finite defaults. A timing curve requires finite nonnegative
    /// weights with a positive total and a lifetime default rate in `[0, 1]`.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let invalid = |msg: String| finstack_quant_core::Error::Validation(msg);
        match self {
            DefaultModelSpec::Vector { monthly_cdr } => {
                check_unit_vector(monthly_cdr, "monthly_cdr")?;
            }
            DefaultModelSpec::CumulativeLoss {
                cumulative_net_loss_pct,
                severity,
            } => {
                validate_non_decreasing_losses(cumulative_net_loss_pct)?;
                if !severity.is_finite() || *severity <= 0.0 || *severity > 1.0 {
                    return Err(invalid(format!(
                        "cumulative-loss severity ({severity}) must be a decimal in (0, 1]"
                    )));
                }
                let Some(&last_loss) = cumulative_net_loss_pct.last() else {
                    return Err(invalid(
                        "cumulative_net_loss_pct must hold at least one value".into(),
                    ));
                };
                if !(last_loss / 100.0 / severity).is_finite() {
                    return Err(invalid(
                        "cumulative-loss defaults (loss / severity) must be finite".into(),
                    ));
                }
            }
            DefaultModelSpec::Timing {
                cumulative_default_rate,
                annual_weights,
            } => {
                if !(0.0..=1.0).contains(cumulative_default_rate) {
                    return Err(invalid(
                        "timing lifetime default rate must be in [0, 1]".into(),
                    ));
                }
                validate_timing_weights(annual_weights)?;
            }
            DefaultModelSpec::Sda { speed_multiplier } => {
                validate_sda(*speed_multiplier)?;
            }
            DefaultModelSpec::Constant { cdr } => {
                check_unit_interval("annual", *cdr)?;
            }
        }
        Ok(())
    }

    /// Constant CDR (no curve).
    ///
    /// # Arguments
    ///
    /// * `cdr` - Annual constant default rate as a decimal share.
    ///
    /// # Returns
    ///
    /// Default model with no seasoning curve.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` if `cdr` is non-finite or outside `[0, 1]`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::DefaultModelSpec;
    ///
    /// let spec = DefaultModelSpec::constant_cdr(0.02)?;
    /// assert!(spec.mdr(12)? > 0.0);
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn constant_cdr(cdr: f64) -> finstack_quant_core::Result<Self> {
        Self::Constant { cdr }.checked()
    }

    /// SDA curve with multiplier (1.0 = 100% SDA).
    ///
    /// Implements the PSA/BMA Standard Default Assumption: annual CDR ramps
    /// 0.02%/month to a 0.60% peak at month 30, stays flat through month 60,
    /// declines linearly to a 0.03% terminal annual CDR at month 120, and is
    /// flat thereafter.
    ///
    /// # Arguments
    ///
    /// * `speed_multiplier` - SDA speed multiplier, where `1.0` means 100% SDA.
    ///
    /// # Returns
    ///
    /// Default model using the SDA seasoning curve.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` if the multiplier is non-finite, negative or
    /// lifts the peak annual CDR above 1.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::DefaultModelSpec;
    ///
    /// let spec = DefaultModelSpec::sda(1.0)?;
    /// assert!(spec.mdr(30)? > spec.mdr(1)?);
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    ///
    /// # References
    ///
    /// - `docs/REFERENCES.md#isda-cds-standard-model`
    /// - `docs/REFERENCES.md#tuckman-serrat-fixed-income`
    pub fn sda(speed_multiplier: f64) -> finstack_quant_core::Result<Self> {
        Self::Sda { speed_multiplier }.checked()
    }

    /// Explicit annual CDR per month of seasoning (the last value is held).
    ///
    /// # Arguments
    ///
    /// * `monthly_cdr` - Annual CDR per seasoning month as decimals in
    ///   `[0, 1]`, month 1 first; must be non-empty.
    ///
    /// # Returns
    ///
    /// Default model using the vector curve.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` if the vector is empty or holds a value outside
    /// `[0, 1]`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::DefaultModelSpec;
    ///
    /// let spec = DefaultModelSpec::vector(vec![0.01, 0.03])?;
    /// assert_eq!(spec.mdr(2)?, spec.mdr(24)?);
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn vector(monthly_cdr: Vec<f64>) -> finstack_quant_core::Result<Self> {
        Self::Vector { monthly_cdr }.checked()
    }

    /// Cumulative net loss curve with a constant severity.
    ///
    /// # Arguments
    ///
    /// * `cumulative_net_loss_pct` - Cumulative net loss in percent of the
    ///   original balance per seasoning month (`1.5` = 1.5%), non-decreasing,
    ///   month 1 first; the last value is held.
    /// * `severity` - Loss severity as a decimal fraction of defaulted par in
    ///   `(0, 1]`; defaults are `loss / severity` and must remain finite.
    ///   Cumulative defaults may exceed the original balance when assets are
    ///   replenished or par is built; use [`Self::mdr_with_survival`] to size
    ///   each month's defaults against the actual surviving balance.
    ///
    /// # Returns
    ///
    /// Default model using the cumulative-loss curve.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` if the curve is empty, negative or decreasing,
    /// `severity` is outside `(0, 1]`, or the implied defaults are not finite.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::DefaultModelSpec;
    ///
    /// // 2% lifetime net loss at 50% severity is a 4% lifetime default rate.
    /// let spec = DefaultModelSpec::cumulative_loss(vec![0.5, 1.0, 1.5, 2.0], 0.5)?;
    /// assert_eq!(spec.cumulative_default_fraction(4)?, Some(0.04));
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn cumulative_loss(
        cumulative_net_loss_pct: Vec<f64>,
        severity: f64,
    ) -> finstack_quant_core::Result<Self> {
        Self::CumulativeLoss {
            cumulative_net_loss_pct,
            severity,
        }
        .checked()
    }

    /// Rating-agency default timing over a lifetime cumulative default rate.
    ///
    /// # Arguments
    ///
    /// * `cumulative_default_rate` - Lifetime defaults as a decimal fraction
    ///   of the original balance in `[0, 1]`.
    /// * `annual_weights` - Nonnegative relative weights for consecutive years of seasoning;
    ///   their sum must be positive. Each year is allocated over twelve months.
    ///
    /// # Returns
    ///
    /// Default model using the timing curve.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` if the lifetime rate is outside `[0, 1]`, or the
    /// weights are negative, non-finite or sum to zero.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::DefaultModelSpec;
    ///
    /// let spec = DefaultModelSpec::timing(0.06, vec![15.0, 30.0, 30.0, 15.0, 10.0])?;
    /// assert_eq!(spec.cumulative_default_fraction(60)?, Some(0.06));
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn timing(
        cumulative_default_rate: f64,
        annual_weights: Vec<f64>,
    ) -> finstack_quant_core::Result<Self> {
        Self::Timing {
            cumulative_default_rate,
            annual_weights,
        }
        .checked()
    }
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

fn validate_sda(speed_multiplier: f64) -> finstack_quant_core::Result<()> {
    check_speed("SDA", speed_multiplier)?;
    let peak_cdr = crate::builder::credit_rates::SDA_PEAK_CDR * speed_multiplier;
    if peak_cdr > 1.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "annual CDR ({peak_cdr}) derived from the default curve exceeds 1.0; \
             check the curve speed_multiplier"
        )));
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

/// Round `numerator / denominator` once.
fn timing_result(numerator: BigInt, denominator: BigInt) -> finstack_quant_core::Result<f64> {
    rational_to_f64(&BigRational::new_raw(numerator, denominator)).map_err(|_| finstack_quant_core::Error::Validation(
        "the requested nonzero default timing result cannot be represented as a finite binary64 value".into(),
    ))
}

/// Balances of a timing curve as exact integers in one common unit.
///
/// Reducing a fraction at every step costs far more than the sums themselves.
struct TimingBalances {
    /// Original balance that has defaulted through `months`.
    elapsed: BigInt,
    /// Original balance that defaults in the month after `months`.
    month: BigInt,
    /// Original balance.
    original: BigInt,
}

impl TimingBalances {
    fn new(lifetime_rate: f64, weights: &[f64], months: u32) -> finstack_quant_core::Result<Self> {
        let year = ((months / 12) as usize).min(weights.len());
        let lifetime = rational(lifetime_rate)?;
        let current = weights.get(year).copied().unwrap_or(0.0);
        let parts = [sum(&weights[..year])?, rational(current)?, sum(weights)?];
        // Every denominator is a power of two, so the largest one is common to all.
        let scale = parts[0].denom().max(parts[1].denom()).max(parts[2].denom());
        let [before, current, total] = parts
            .each_ref()
            .map(|part| part.numer() * (scale / part.denom()));
        Ok(Self {
            elapsed: lifetime.numer() * (before * 12 + &current * (months % 12)),
            month: lifetime.numer() * current,
            original: total * 12 * lifetime.denom(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::DefaultModelSpec;

    #[test]
    fn monthly_rates_check_the_curve_before_the_month() {
        let vector = DefaultModelSpec::Vector {
            monthly_cdr: vec![0.01, 0.0, 1.1, 0.1, f64::NAN],
        };
        let timing = DefaultModelSpec::Timing {
            cumulative_default_rate: 0.05,
            annual_weights: vec![0.0],
        };
        for (curve, expected) in [(vector, "monthly_cdr[2]"), (timing, "positive total")] {
            for rate in [curve.mdr(0), curve.mdr_with_survival(0, 0.5)] {
                let error = rate.expect_err("invalid curve");
                assert!(error.to_string().contains(expected), "{error}");
            }
        }
    }

    #[test]
    fn cumulative_loss_preserves_defaults_after_par_build() {
        let spec = DefaultModelSpec::cumulative_loss(vec![60.0, 70.0], 0.5).expect("valid model");
        spec.validate().expect("finite cumulative-loss curve");

        // Independent 100-par ledger at 50% severity. Defaults of 120 and
        // 20 apply to opening balances of 150 and 30. Allow rate rounding.
        for (month, survival, monthly, cumulative) in
            [(1, 1.5, 0.8, 1.2), (2, 0.3, 0.6666666666666666, 1.4)]
        {
            let rate = spec
                .mdr_with_survival(month, survival)
                .expect("valid survival");
            assert!((rate - monthly).abs() < 1e-14);
            assert_eq!(
                spec.cumulative_default_fraction(month)
                    .expect("valid curve"),
                Some(cumulative)
            );
        }
        assert!(
            spec.mdr_with_survival(1, 0.5).is_err(),
            "monthly defaults exceeding surviving balance must return a validation error"
        );
    }

    #[test]
    fn cumulative_default_fraction_checks_the_entire_curve() {
        for spec in [
            DefaultModelSpec::CumulativeLoss {
                cumulative_net_loss_pct: vec![1.0, 0.5],
                severity: 0.5,
            },
            DefaultModelSpec::CumulativeLoss {
                cumulative_net_loss_pct: Vec::new(),
                severity: 0.5,
            },
            DefaultModelSpec::Timing {
                cumulative_default_rate: 0.1,
                annual_weights: vec![0.0],
            },
        ] {
            for month in [0, 1, 12] {
                assert!(spec.cumulative_default_fraction(month).is_err());
            }
        }
    }

    #[test]
    fn cumulative_loss_rejects_non_finite_implied_defaults() {
        let spec = DefaultModelSpec::CumulativeLoss {
            cumulative_net_loss_pct: vec![100.0],
            severity: f64::from_bits(1),
        };
        assert!(spec.validate().is_err());
        assert!(spec.cumulative_default_fraction(1).is_err());
        assert!(spec.mdr_with_survival(1, 1.5).is_err());
    }
}
