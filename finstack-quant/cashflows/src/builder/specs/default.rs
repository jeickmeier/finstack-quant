//! Default model specifications for credit instruments.

use finstack_quant_core::math::stats::exact::rational_to_f64;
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
        if let DefaultModelSpec::Timing {
            cumulative_default_rate,
            annual_weights,
        } = self
        {
            return eval_timing_mdr(
                *cumulative_default_rate,
                annual_weights,
                seasoning_months,
                None,
            );
        }
        self.validate()?;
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
        if let DefaultModelSpec::Timing {
            cumulative_default_rate,
            annual_weights,
        } = self
        {
            return eval_timing_mdr(
                *cumulative_default_rate,
                annual_weights,
                seasoning_months,
                Some(surviving_balance_fraction),
            );
        }
        self.validate()?;
        self.mdr_impl(seasoning_months, Some(surviving_balance_fraction))
    }

    fn mdr_impl(
        &self,
        seasoning_months: u32,
        surviving_balance_fraction: Option<f64>,
    ) -> finstack_quant_core::Result<f64> {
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
                } else if seasoning_months <= TERMINAL_MONTH {
                    let past_plateau = f64::from(seasoning_months - PLATEAU_END_MONTH);
                    let decline_months = f64::from(TERMINAL_MONTH - PLATEAU_END_MONTH);
                    PEAK_CDR - (past_plateau / decline_months) * (PEAK_CDR - TERMINAL_CDR)
                } else {
                    TERMINAL_CDR
                };
                base * speed_multiplier
            }
            DefaultModelSpec::Vector { monthly_cdr } => {
                let Some(last) = monthly_cdr.len().checked_sub(1) else {
                    return Err(finstack_quant_core::Error::Validation(
                        "monthly_cdr must hold at least one value".into(),
                    ));
                };
                let index = ((seasoning_months - 1) as usize).min(last);
                monthly_cdr[index]
            }
            DefaultModelSpec::Timing {
                cumulative_default_rate,
                annual_weights,
            } => {
                return eval_timing_mdr(
                    *cumulative_default_rate,
                    annual_weights,
                    seasoning_months,
                    surviving_balance_fraction,
                );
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
        match self {
            DefaultModelSpec::CumulativeLoss {
                cumulative_net_loss_pct,
                severity,
            } => {
                self.validate()?;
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
            } => eval_timing_cdf(*cumulative_default_rate, annual_weights, seasoning_months)
                .map(Some),
            _ => Ok(None),
        }
    }

    /// Validate the curve parameters without evaluating a particular month.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` for a non-finite or negative constant CDR,
    /// an invalid SDA multiplier, a vector curve that is empty or holds a
    /// value outside `[0, 1]`, a cumulative-loss curve that is empty,
    /// decreasing, negative, paired with a severity outside `(0, 1]`, or
    /// producing non-finite defaults. A timing curve requires finite nonnegative
    /// weights with a positive total and a lifetime default rate in `[0, 1]`.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let invalid = |msg: String| finstack_quant_core::Error::Validation(msg);
        match self {
            DefaultModelSpec::Vector { monthly_cdr } => {
                validate_unit_slice(monthly_cdr, "monthly_cdr")?;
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
                if !(0.0..=1.0).contains(cdr) {
                    return Err(invalid(format!(
                        "annual must be a decimal in [0,1]; got {cdr}"
                    )));
                }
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
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::DefaultModelSpec;
    ///
    /// let spec = DefaultModelSpec::constant_cdr(0.02);
    /// assert!(spec.mdr(12)? > 0.0);
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn constant_cdr(cdr: f64) -> Self {
        Self::Constant { cdr }
    }

    /// SDA curve with multiplier (1.0 = 100% SDA).
    ///
    /// Implements the PSA/BMA Standard Default Assumption: annual CDR ramps
    /// 0.02%/month to a 0.60% peak at month 30, stays flat through month 60,
    /// declines linearly to a 0.03% terminal annual CDR at month 120, and is
    /// flat thereafter.
    ///
    /// The multiplier is validated at evaluation time:
    /// [`Self::mdr`] rejects non-finite or negative multipliers and any
    /// multiplier large enough to push the scaled annual CDR above 1.0.
    ///
    /// # Arguments
    ///
    /// * `speed_multiplier` - SDA speed multiplier, where `1.0` means 100% SDA.
    ///
    /// # Returns
    ///
    /// Default model using the SDA seasoning curve.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::DefaultModelSpec;
    ///
    /// let spec = DefaultModelSpec::sda(1.0);
    /// assert!(spec.mdr(30)? > spec.mdr(1)?);
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    ///
    /// # References
    ///
    /// - `docs/REFERENCES.md#isda-cds-standard-model`
    /// - `docs/REFERENCES.md#tuckman-serrat-fixed-income`
    pub fn sda(speed_multiplier: f64) -> Self {
        Self::Sda { speed_multiplier }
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
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::DefaultModelSpec;
    ///
    /// let spec = DefaultModelSpec::vector(vec![0.01, 0.03]);
    /// assert_eq!(spec.mdr(2)?, spec.mdr(24)?);
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn vector(monthly_cdr: Vec<f64>) -> Self {
        Self::Vector { monthly_cdr }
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
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::DefaultModelSpec;
    ///
    /// // 2% lifetime net loss at 50% severity is a 4% lifetime default rate.
    /// let spec = DefaultModelSpec::cumulative_loss(vec![0.5, 1.0, 1.5, 2.0], 0.5);
    /// assert_eq!(spec.cumulative_default_fraction(4)?, Some(0.04));
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn cumulative_loss(cumulative_net_loss_pct: Vec<f64>, severity: f64) -> Self {
        Self::CumulativeLoss {
            cumulative_net_loss_pct,
            severity,
        }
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
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::DefaultModelSpec;
    ///
    /// let spec = DefaultModelSpec::timing(0.06, vec![15.0, 30.0, 30.0, 15.0, 10.0]);
    /// assert_eq!(spec.cumulative_default_fraction(60)?, Some(0.06));
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn timing(cumulative_default_rate: f64, annual_weights: Vec<f64>) -> Self {
        Self::Timing {
            cumulative_default_rate,
            annual_weights,
        }
    }
}

#[inline]
fn validate_unit_slice(values: &[f64], name: &str) -> finstack_quant_core::Result<()> {
    let mut ok = true;
    let chunks = values.chunks_exact(4);
    let rem = chunks.remainder();
    for chunk in chunks {
        let b0 = (0.0..=1.0).contains(&chunk[0]);
        let b1 = (0.0..=1.0).contains(&chunk[1]);
        let b2 = (0.0..=1.0).contains(&chunk[2]);
        let b3 = (0.0..=1.0).contains(&chunk[3]);
        ok &= b0 & b1 & b2 & b3;
    }
    for value in rem {
        ok &= (0.0..=1.0).contains(value);
    }
    if !ok {
        return super::check_unit_vector(values, name);
    }
    Ok(())
}

#[inline]
fn validate_non_decreasing_losses(values: &[f64]) -> finstack_quant_core::Result<()> {
    if let Some(&first) = values.first() {
        let last = values[values.len() - 1];
        let mut ok = first >= 0.0 && last < f64::INFINITY;
        for (&prev, &curr) in values.iter().zip(&values[1..]) {
            ok &= curr >= prev;
        }
        if !ok {
            return find_non_decreasing_loss_error(values);
        }
    }
    Ok(())
}

#[cold]
#[inline(never)]
fn find_non_decreasing_loss_error(values: &[f64]) -> finstack_quant_core::Result<()> {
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

#[inline]
fn validate_sda(speed_multiplier: f64) -> finstack_quant_core::Result<()> {
    if !speed_multiplier.is_finite() || speed_multiplier < 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "SDA speed_multiplier ({speed_multiplier}) must be finite and non-negative"
        )));
    }
    let peak_cdr = crate::builder::credit_rates::SDA_PEAK_CDR * speed_multiplier;
    if peak_cdr > 1.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "annual CDR ({peak_cdr}) derived from the default curve exceeds 1.0; \
             check the curve speed_multiplier"
        )));
    }
    Ok(())
}

#[inline]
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

/// Exact mantissa-exponent decomposition of a finite strictly positive `f64`:
/// `value = mantissa * 2^exp` with `mantissa` odd and `1 <= mantissa < 2^53`.
#[inline]
fn decompose_pos_f64(value: f64) -> (u64, i32) {
    let bits = value.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & ((1_u64 << 52) - 1);
    let (mant, exp) = if biased == 0 {
        (frac, -1074)
    } else {
        ((1_u64 << 52) | frac, biased - 1075)
    };
    let tz = mant.trailing_zeros();
    (mant >> tz, exp + tz as i32)
}

#[derive(Clone, Copy)]
struct ScaledTimingU128 {
    total: u128,
    full_sum: u128,
    cur_weight: u128,
}

#[derive(Clone, Copy)]
enum TimingMode {
    Cdf { rem_months: u32 },
    MdrSelf { rem_months: u32 },
    MdrSurviving(f64),
}

/// Validate all timing weights and accumulate `(total, full_sum, cur_weight)`
/// at a common binary exponent `base_exp` in a single pass. Returns `Ok(None)`
/// if the exact sum exceeds `u128` (after still validating all weights).
fn validate_and_accumulate_timing(
    weights: &[f64],
    full_years: usize,
) -> finstack_quant_core::Result<Option<ScaledTimingU128>> {
    if weights.len() > (u32::MAX / 12) as usize {
        return Err(finstack_quant_core::Error::Validation(
            "timing horizon exceeds supported months".into(),
        ));
    }
    let mut has_positive = false;
    let mut overflowed = false;
    let mut base_exp = 0_i32;
    let mut total = 0_u128;
    let mut full_sum = 0_u128;
    let mut cur_weight = 0_u128;

    for (year, &w) in weights.iter().enumerate() {
        if !w.is_finite() || w < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "annual timing weights must be finite and nonnegative".into(),
            ));
        }
        if w == 0.0 {
            continue;
        }
        if !overflowed {
            let (m, e) = decompose_pos_f64(w);
            let m128 = u128::from(m);
            if !has_positive {
                base_exp = e;
                total = m128;
                if year < full_years {
                    full_sum = m128;
                } else if year == full_years {
                    cur_weight = m128;
                }
            } else if e >= base_exp {
                let shift = (e - base_exp) as u32;
                if shift > m128.leading_zeros() {
                    overflowed = true;
                } else {
                    let scaled = m128 << shift;
                    if let Some(next) = total.checked_add(scaled) {
                        total = next;
                        if year < full_years {
                            full_sum += scaled;
                        } else if year == full_years {
                            cur_weight = scaled;
                        }
                    } else {
                        overflowed = true;
                    }
                }
            } else {
                let shift = (base_exp - e) as u32;
                if shift > total.leading_zeros() {
                    overflowed = true;
                } else {
                    total <<= shift;
                    full_sum <<= shift;
                    cur_weight <<= shift;
                    base_exp = e;
                    if let Some(next) = total.checked_add(m128) {
                        total = next;
                        if year < full_years {
                            full_sum += m128;
                        } else if year == full_years {
                            cur_weight = m128;
                        }
                    } else {
                        overflowed = true;
                    }
                }
            }
        }
        has_positive = true;
    }

    if !has_positive {
        return Err(finstack_quant_core::Error::Validation(
            "annual timing weights need a positive total".into(),
        ));
    }
    Ok((!overflowed).then_some(ScaledTimingU128 {
        total,
        full_sum,
        cur_weight,
    }))
}

#[inline]
fn ratio_pow2_gt_one(num: u128, den: u128, exp2: i32) -> bool {
    if exp2 == 0 {
        num > den
    } else if exp2 > 0 {
        let k = exp2 as u32;
        k > num.leading_zeros() || (num << k) > den
    } else {
        let k = (-exp2) as u32;
        k <= den.leading_zeros() && num > (den << k)
    }
}

/// Convert positive rational `(num / den) * 2^exp2` to the nearest IEEE-754
/// binary64 (ties to even), bit-identical to `rational_to_f64`.
fn ratio_pow2_to_f64(mut num: u128, mut den: u128, exp2: i32) -> finstack_quant_core::Result<f64> {
    let orig_num = num;
    let orig_den = den;
    let n_bits = 128 - num.leading_zeros() as i32;
    let d_bits = 128 - den.leading_zeros() as i32;
    let diff = n_bits - d_bits;
    if diff >= 0 {
        den <<= diff as u32;
    } else {
        num <<= (-diff) as u32;
    }
    let e = exp2 + diff;
    let (mut rem, true_exp) = if num >= den {
        (num - den, e)
    } else {
        (num - (den - num), e - 1)
    };
    if !(-1022..=1023).contains(&true_exp) {
        return bigint_ratio_pow2_to_f64(orig_num, orig_den, exp2);
    }
    let mut frac: u64 = 0;
    for i in 0..52_u32 {
        if rem == 0 {
            frac <<= 52 - i;
            break;
        }
        frac <<= 1;
        let d = den - rem;
        if rem >= d {
            rem -= d;
            frac |= 1;
        } else {
            rem <<= 1;
        }
    }
    let sig = (1_u64 << 52) | frac;
    let d = den - rem;
    let round_up = match rem.cmp(&d) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Equal => (sig & 1) != 0,
        std::cmp::Ordering::Less => false,
    };
    let mut rounded_sig = sig + u64::from(round_up);
    let mut final_exp = true_exp;
    if rounded_sig == (1_u64 << 53) {
        rounded_sig >>= 1;
        final_exp += 1;
    }
    if final_exp > 1023 {
        return Err(finstack_quant_core::Error::Validation(
            "the requested nonzero default timing result cannot be represented as a finite binary64 value"
                .into(),
        ));
    }
    let biased = (final_exp + 1023) as u64;
    Ok(f64::from_bits(
        (biased << 52) | (rounded_sig & ((1_u64 << 52) - 1)),
    ))
}

fn eval_timing_cdf(
    lifetime: f64,
    weights: &[f64],
    seasoning_months: u32,
) -> finstack_quant_core::Result<f64> {
    if !(0.0..=1.0).contains(&lifetime) {
        return Err(finstack_quant_core::Error::Validation(
            "timing lifetime default rate must be in [0, 1]".into(),
        ));
    }
    let full_years = (seasoning_months / 12) as usize;
    let rem_months = seasoning_months % 12;
    let scaled = validate_and_accumulate_timing(weights, full_years)?;
    if seasoning_months == 0 || lifetime == 0.0 {
        return Ok(0.0);
    }
    if full_years >= weights.len() {
        return Ok(lifetime);
    }
    if let Some(acc) = scaled {
        let (m_l, e_l) = decompose_pos_f64(lifetime);
        if let Some(full12) = acc.full_sum.checked_mul(12)
            && let Some(rem_w) = acc.cur_weight.checked_mul(u128::from(rem_months))
            && let Some(elapsed) = full12.checked_add(rem_w)
        {
            if elapsed == 0 {
                return Ok(0.0);
            }
            if let Some(num) = u128::from(m_l).checked_mul(elapsed)
                && let Some(den) = acc.total.checked_mul(12)
            {
                return ratio_pow2_to_f64(num, den, e_l);
            }
        }
    }
    timing_bigint_fallback(
        lifetime,
        weights,
        full_years,
        TimingMode::Cdf { rem_months },
    )
}

fn eval_timing_mdr(
    lifetime: f64,
    weights: &[f64],
    seasoning_months: u32,
    surviving_balance_fraction: Option<f64>,
) -> finstack_quant_core::Result<f64> {
    if !(0.0..=1.0).contains(&lifetime) {
        return Err(finstack_quant_core::Error::Validation(
            "timing lifetime default rate must be in [0, 1]".into(),
        ));
    }
    let elapsed_month = seasoning_months.saturating_sub(1);
    let full_years = (elapsed_month / 12) as usize;
    let rem_months = elapsed_month % 12;
    let scaled = validate_and_accumulate_timing(weights, full_years)?;
    if seasoning_months == 0 {
        return Err(finstack_quant_core::Error::Validation(
            "seasoning_months must be >= 1".to_string(),
        ));
    }
    let weight = weights.get(full_years).copied().unwrap_or(0.0);
    if lifetime == 0.0 || weight == 0.0 {
        return Ok(0.0);
    }
    match surviving_balance_fraction {
        Some(available) => {
            if available == 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "timing default demand exceeds surviving balance".into(),
                ));
            }
            if let Some(acc) = scaled {
                let (m_l, e_l) = decompose_pos_f64(lifetime);
                let (m_s, e_s) = decompose_pos_f64(available);
                if let Some(num) = u128::from(m_l).checked_mul(acc.cur_weight)
                    && let Some(total12) = acc.total.checked_mul(12)
                    && let Some(den) = total12.checked_mul(u128::from(m_s))
                {
                    let exp2 = e_l - e_s;
                    if ratio_pow2_gt_one(num, den, exp2) {
                        return Err(finstack_quant_core::Error::Validation(
                            "timing default demand exceeds surviving balance".into(),
                        ));
                    }
                    return ratio_pow2_to_f64(num, den, exp2);
                }
            }
            timing_bigint_fallback(
                lifetime,
                weights,
                full_years,
                TimingMode::MdrSurviving(available),
            )
        }
        None => {
            if let Some(acc) = scaled {
                let (m_l, e_l) = decompose_pos_f64(lifetime);
                let shift_l = (-e_l) as u32;
                if let Some(full12) = acc.full_sum.checked_mul(12)
                    && let Some(rem_w) = acc.cur_weight.checked_mul(u128::from(rem_months))
                    && let Some(prev_elapsed) = full12.checked_add(rem_w)
                    && let Some(total12) = acc.total.checked_mul(12)
                    && shift_l <= total12.leading_zeros()
                    && let Some(prev_used) = u128::from(m_l).checked_mul(prev_elapsed)
                    && let Some(dem) = u128::from(m_l).checked_mul(acc.cur_weight)
                {
                    let total_scaled = total12 << shift_l;
                    let Some(cap) = total_scaled.checked_sub(prev_used) else {
                        return Err(finstack_quant_core::Error::Validation(
                            "timing default demand exceeds surviving balance".into(),
                        ));
                    };
                    if dem > cap {
                        return Err(finstack_quant_core::Error::Validation(
                            "timing default demand exceeds surviving balance".into(),
                        ));
                    }
                    return ratio_pow2_to_f64(dem, cap, 0);
                }
            }
            timing_bigint_fallback(
                lifetime,
                weights,
                full_years,
                TimingMode::MdrSelf { rem_months },
            )
        }
    }
}

fn timing_result(exact: &BigRational) -> finstack_quant_core::Result<f64> {
    rational_to_f64(exact).map_err(|_| finstack_quant_core::Error::Validation(
        "the requested nonzero default timing result cannot be represented as a finite binary64 value".into(),
    ))
}

#[cold]
#[inline(never)]
fn bigint_ratio_pow2_to_f64(num: u128, den: u128, exp2: i32) -> finstack_quant_core::Result<f64> {
    let mut n = BigRational::from_integer(num.into()).into_raw().0;
    let mut d = BigRational::from_integer(den.into()).into_raw().0;
    if exp2 > 0 {
        n <<= exp2 as usize;
    } else if exp2 < 0 {
        d <<= (-exp2) as usize;
    }
    timing_result(&BigRational::new_raw(n, d))
}

#[cold]
#[inline(never)]
fn timing_bigint_fallback(
    lifetime: f64,
    weights: &[f64],
    full_years: usize,
    mode: TimingMode,
) -> finstack_quant_core::Result<f64> {
    let mut min_exp = i32::MAX;
    for &w in weights {
        if w > 0.0 {
            let (_, e) = decompose_pos_f64(w);
            min_exp = min_exp.min(e);
        }
    }
    let mut total = BigRational::from_integer(0_u8.into()).into_raw().0;
    let mut full_sum = BigRational::from_integer(0_u8.into()).into_raw().0;
    let mut cur_weight = BigRational::from_integer(0_u8.into()).into_raw().0;
    for (year, &w) in weights.iter().enumerate() {
        if w == 0.0 {
            continue;
        }
        let (m, e) = decompose_pos_f64(w);
        let shift = (e - min_exp) as usize;
        let mut scaled = BigRational::from_integer(m.into()).into_raw().0;
        if shift > 0 {
            scaled <<= shift;
        }
        if year < full_years {
            full_sum += &scaled;
        } else if year == full_years {
            cur_weight = scaled.clone();
        }
        total += scaled;
    }
    let (m_l, e_l) = decompose_pos_f64(lifetime);
    let m_l_big = BigRational::from_integer(m_l.into()).into_raw().0;
    match mode {
        TimingMode::Cdf { rem_months } => {
            let elapsed = full_sum * 12_u32 + &cur_weight * rem_months;
            if elapsed == BigRational::from_integer(0_u8.into()).into_raw().0 {
                return Ok(0.0);
            }
            let num = m_l_big * elapsed;
            let mut den = total * 12_u32;
            let shift_l = (-e_l) as usize;
            if shift_l > 0 {
                den <<= shift_l;
            }
            timing_result(&BigRational::new_raw(num, den))
        }
        TimingMode::MdrSelf { rem_months } => {
            let prev_elapsed = full_sum * 12_u32 + &cur_weight * rem_months;
            let mut total_scaled = total * 12_u32;
            let shift_l = (-e_l) as usize;
            if shift_l > 0 {
                total_scaled <<= shift_l;
            }
            let prev_used = &m_l_big * prev_elapsed;
            if prev_used >= total_scaled {
                return Err(finstack_quant_core::Error::Validation(
                    "timing default demand exceeds surviving balance".into(),
                ));
            }
            let cap = total_scaled - prev_used;
            let dem = m_l_big * cur_weight;
            if dem > cap {
                return Err(finstack_quant_core::Error::Validation(
                    "timing default demand exceeds surviving balance".into(),
                ));
            }
            timing_result(&BigRational::new_raw(dem, cap))
        }
        TimingMode::MdrSurviving(available) => {
            let (m_s, e_s) = decompose_pos_f64(available);
            let m_s_big = BigRational::from_integer(m_s.into()).into_raw().0;
            let mut num = m_l_big * cur_weight;
            let mut den = total * 12_u32 * m_s_big;
            let exp2 = e_l - e_s;
            if exp2 > 0 {
                num <<= exp2 as usize;
            } else if exp2 < 0 {
                den <<= (-exp2) as usize;
            }
            if num > den {
                return Err(finstack_quant_core::Error::Validation(
                    "timing default demand exceeds surviving balance".into(),
                ));
            }
            timing_result(&BigRational::new_raw(num, den))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DefaultModelSpec;

    #[test]
    fn cumulative_loss_preserves_defaults_after_par_build() {
        let spec = DefaultModelSpec::cumulative_loss(vec![60.0, 70.0], 0.5);
        spec.validate().expect("finite cumulative-loss curve");

        let original_balance = 100.0;
        let mut balance = 150.0;
        let mut loss = 0.0;
        for (month, expected_loss) in [(1, 60.0), (2, 70.0)] {
            let rate = spec
                .mdr_with_survival(month, balance / original_balance)
                .expect("positive surviving balance");
            let defaults = balance * rate;
            balance -= defaults;
            loss += defaults * 0.5;
            assert!((loss - expected_loss).abs() < 1e-12);
        }
        assert!((balance - 10.0).abs() < 1e-12);
        assert_eq!(
            spec.cumulative_default_fraction(2)
                .expect("valid cumulative-loss curve"),
            Some(1.4)
        );
        assert!(
            spec.mdr_with_survival(1, 0.5).is_err(),
            "monthly defaults exceeding surviving balance must return a validation error"
        );
    }

    #[test]
    fn cumulative_default_fraction_checks_the_entire_curve() {
        for spec in [
            DefaultModelSpec::cumulative_loss(vec![1.0, 0.5], 0.5),
            DefaultModelSpec::cumulative_loss(Vec::new(), 0.5),
            DefaultModelSpec::timing(0.1, vec![0.0]),
        ] {
            for month in [0, 1, 12] {
                assert!(spec.cumulative_default_fraction(month).is_err());
            }
        }
    }

    #[test]
    fn cumulative_loss_rejects_non_finite_implied_defaults() {
        let spec = DefaultModelSpec::cumulative_loss(vec![100.0], f64::from_bits(1));
        assert!(spec.validate().is_err());
        assert!(spec.cumulative_default_fraction(1).is_err());
        assert!(spec.mdr_with_survival(1, 1.5).is_err());
    }
}
