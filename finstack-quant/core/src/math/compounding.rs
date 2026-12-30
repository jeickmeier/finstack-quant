//! Compounding convention definitions for interest rate calculations.
//!
//! This module defines the [`Compounding`] enum which specifies how interest rates
//! should be quoted or converted. Different markets and instruments use different
//! compounding conventions, and this enum provides a unified way to specify the
//! desired convention.
//!
//! # Market Conventions
//!
//! | Convention | Common Usage | Formula (rate from DF) |
//! |------------|--------------|------------------------|
//! | Continuous | Internal calculations, curve construction | r = -ln(DF) / t |
//! | Semi-Annual | US Treasury, corporate bonds | r = 2 × (DF^(-1/(2t)) - 1) |
//! | Quarterly | Some floating rate notes | r = 4 × (DF^(-1/(4t)) - 1) |
//! | Simple | Money market (< 1Y), deposits | r = (1/DF - 1) / t |
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_core::math::Compounding;
//! use std::num::NonZeroU32;
//!
//! // Continuous compounding (most common for quant calculations)
//! let cont = Compounding::Continuous;
//!
//! // Semi-annual compounding (US Treasury convention)
//! let semi = Compounding::SEMI_ANNUAL;
//!
//! // Custom periodic compounding
//! let monthly = Compounding::Periodic(NonZeroU32::new(12).unwrap());
//!
//! // Simple interest (money market)
//! let simple = Compounding::Simple;
//! ```
//!
//! # References
//!
//! - Hull, J. C. (2018). *Options, Futures, and Other Derivatives* (10th ed.).
//!   Pearson. Chapter 4 (Interest Rates). `docs/REFERENCES.md#hull-options-futures`
//! - Brigo, D., & Mercurio, F. (2006). *Interest Rate Models - Theory and Practice*
//!   (2nd ed.). Springer. Chapter 1 (Definitions and Notation). `docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models`

use super::elementary::{exp, expm1, log, log1p};
use super::log_ratio::scale_mul_exp;
use crate::Error;
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;

/// Compounding convention for interest rates.
///
/// Used to specify how interest rates should be quoted or converted.
/// All variants produce mathematically equivalent discount factors when
/// applied consistently.
///
/// # Relationship Between Conventions
///
/// For a given discount factor DF at time t, the rates under different
/// conventions are related by:
///
/// ```text
/// DF = e^(-r_cc × t)                    [Continuous]
///    = (1 + r_ann)^(-t)                 [Periodic(1)]
///    = (1 + r_per/n)^(-n×t)             [Periodic(n)]
///    = 1 / (1 + r_simple × t)           [Simple]
/// ```
///
/// # Ordering of Rates
///
/// For a common discount factor below one, annual and simple rates both exceed
/// the continuous rate. Their ordering depends on the maturity `t` in years:
/// `r_annual > r_simple` for `0 < t < 1`, they agree at `t = 1`, and
/// `r_simple > r_annual` for `t > 1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Compounding {
    /// Continuous compounding: r = -ln(DF) / t
    ///
    /// Most common for internal calculations, curve construction, and
    /// quantitative finance models. Provides the simplest mathematical
    /// properties (additive over time).
    Continuous,

    /// Periodic compounding with n periods per year: r = n × (DF^(-1/(n×t)) - 1)
    ///
    /// Common values:
    /// - n=1: Annual (UK gilts, European government bonds and annual zero rates)
    /// - n=2: Semi-annual (US Treasury, corporate bonds)
    /// - n=4: Quarterly (some FRNs)
    /// - n=12: Monthly (rare, some retail products)
    ///
    /// Note: Uses [`NonZeroU32`] to prevent division by zero at compile time.
    Periodic(NonZeroU32),

    /// Simple interest (no compounding): r = (1/DF - 1) / t
    ///
    /// Used for money market instruments with maturity < 1 year, including:
    /// - Interbank deposits
    /// - T-bills and commercial paper
    /// - SOFR, SONIA, €STR fixings
    ///
    /// Typically paired with ACT/360 (USD, EUR) or ACT/365F (GBP) day counts.
    Simple,
}

impl Compounding {
    /// Annual compounding (n=1) for effective annual rates.
    pub const ANNUAL: Self = Compounding::Periodic(NonZeroU32::MIN);

    /// Semi-annual compounding (n=2).
    ///
    /// Standard for US Treasury bonds and most US corporate bonds.
    pub const SEMI_ANNUAL: Self =
        Compounding::Periodic(NonZeroU32::new(2).expect("nonzero frequency"));

    /// Quarterly compounding (n=4).
    ///
    /// Used for some floating rate notes and quarterly-paying bonds.
    pub const QUARTERLY: Self =
        Compounding::Periodic(NonZeroU32::new(4).expect("nonzero frequency"));

    /// Monthly compounding (n=12).
    ///
    /// Relatively rare in wholesale markets; more common in retail products.
    pub const MONTHLY: Self =
        Compounding::Periodic(NonZeroU32::new(12).expect("nonzero frequency"));

    /// Returns the number of compounding periods per year, if applicable.
    ///
    /// - `Periodic(n)` returns `Some(n)`
    /// - `Continuous` and `Simple` return `None`
    #[must_use]
    pub fn periods_per_year(&self) -> Option<u32> {
        match self {
            Compounding::Periodic(n) => Some(n.get()),
            Compounding::Continuous | Compounding::Simple => None,
        }
    }

    /// Convert an interest rate to a discount factor for time `t` (in years).
    ///
    /// Uses the compounding convention of `self`:
    ///
    /// ```text
    /// Continuous:   DF = exp(-r × t)
    /// Periodic(n):  DF = (1 + r/n)^(-n × t)
    /// Simple:       DF = 1 / (1 + r × t)
    /// ```
    ///
    /// # Arguments
    ///
    /// * `rate` - Annualized interest rate as a decimal (`0.05` = 5%) quoted in `self`.
    /// * `t` - Non-negative maturity in years on the curve day-count clock.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when `rate` or `t`
    /// is non-finite, `t < 0.0`, or `rate` violates the convention domain even at
    /// `t == 0.0` (`r <= -n` for `Periodic(n)`, `1 + r × t <= 0` for `Simple`).
    /// Returns [`Error::Computation`] for numerical range failures, including
    /// a discount factor underflowing to zero.
    ///
    /// # References
    ///
    /// Hull, J. C. (2018). *Options, Futures, and Other Derivatives* (10th ed.),
    /// Chapter 4 — Interest Rates. `docs/REFERENCES.md#hull-options-futures`
    #[inline]
    pub fn df_from_rate(&self, rate: f64, t: f64) -> crate::Result<f64> {
        if !rate.is_finite() || !t.is_finite() || t < 0.0 {
            return Err(Error::Validation(format!(
                "df_from_rate requires finite rate and non-negative finite t (got rate={rate}, t={t})"
            )));
        }
        self.validate_domain(rate, t)?;
        if rate == 0.0 || t == 0.0 {
            return Ok(1.0);
        }
        let df = match self {
            Compounding::Continuous => exp(-rate * t),
            Compounding::Periodic(n) => exp(-periodic_to_continuous(rate, *n)? * t),
            Compounding::Simple => 1.0 / rate.mul_add(t, 1.0),
        };
        if !df.is_finite() || df <= 0.0 {
            return Err(Error::Computation(format!(
                "df_from_rate overflowed or underflowed to non-positive/non-finite DF ({df}) for {self}, rate={rate}, t={t}"
            )));
        }
        Ok(df)
    }

    /// Convert a discount factor to an interest rate for time `t` (in years).
    ///
    /// Inverts the discount-factor formula for the compounding convention of `self`:
    ///
    /// ```text
    /// Continuous: r = -ln(DF) / t
    /// Periodic(n): r = n × (DF^(-1/(n×t)) - 1)
    /// Simple: r = (1/DF - 1) / t
    /// ```
    ///
    /// # Arguments
    ///
    /// * `df` - Strictly positive, finite discount factor.
    /// * `t` - Strictly positive, finite maturity in years on the curve day-count clock.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when `df <= 0.0` or
    /// non-finite, or when `t <= 0.0` or non-finite. Returns [`Error::Computation`]
    /// if the inverse rate is unrepresentable, including loss of a nonzero
    /// rate or rounding onto an excluded domain boundary.
    ///
    /// # References
    ///
    /// Hull, J. C. (2018). *Options, Futures, and Other Derivatives* (10th ed.),
    /// Chapter 4 — Interest Rates. `docs/REFERENCES.md#hull-options-futures`
    #[inline]
    pub fn rate_from_df(&self, df: f64, t: f64) -> crate::Result<f64> {
        if !df.is_finite() || df <= 0.0 || !t.is_finite() || t <= 0.0 {
            return Err(Error::Validation(format!(
                "rate_from_df requires finite positive df and strictly positive finite t (got df={df}, t={t})"
            )));
        }
        if df.to_bits() == 1.0_f64.to_bits() {
            return Ok(0.0);
        }
        let rate = match self {
            Compounding::Simple => {
                let denom = df * t;
                let r = if denom.is_finite() && denom > 0.0 {
                    (1.0 - df) / denom
                } else {
                    (1.0 / df - 1.0) / t
                };
                if r.mul_add(t, 1.0) <= 0.0 {
                    return Err(Error::Computation(format!(
                        "rate_from_df inverse rounded onto invalid simple denominator for df={df}, t={t}"
                    )));
                }
                r
            }
            Compounding::Continuous => -log_factor(df) / t,
            Compounding::Periodic(n) => {
                let r = continuous_to_periodic(-log_factor(df) / t, *n)?;
                if r <= -f64::from(n.get()) {
                    return Err(Error::Computation(format!(
                        "rate_from_df inverse rounded onto invalid periodic boundary for {self}, df={df}, t={t}"
                    )));
                }
                r
            }
        };
        if !rate.is_finite() || rate == 0.0 {
            return Err(Error::Computation(format!(
                "rate_from_df overflowed or underflowed to zero for non-unit df={df}, t={t}"
            )));
        }
        Ok(rate)
    }

    // Validate only the source domain before exact same-basis and zero-time
    // identities. Neither requires a representable intermediate rate.
    fn validate_domain(&self, rate: f64, t: f64) -> crate::Result<()> {
        match self {
            Self::Periodic(n) if rate <= -f64::from(n.get()) => Err(Error::Validation(format!(
                "periodic rate must exceed -{n} (got {rate})"
            ))),
            Self::Simple if rate.mul_add(t, 1.0) <= 0.0 => Err(Error::Validation(format!(
                "simple compounding denominator must be positive for rate={rate}, t={t}"
            ))),
            _ => Ok(()),
        }
    }

    /// Continuous-rate shift produced by adding `spread` to a rate quoted
    /// under `self`.
    ///
    /// A spread quoted on a compounding basis is added to the base rate on
    /// that same basis, so the equivalent continuous shift depends on the
    /// level of the base rate:
    ///
    /// ```text
    /// Periodic(n): shift = n × ln(1 + (spread / n) × exp(-c / n))
    /// Continuous:  shift = spread
    /// ```
    ///
    /// This is how a bond-equivalent (semiannual) option-adjusted spread is
    /// applied to each short rate of a lattice built on a semiannual curve.
    /// It is an instantaneous (`t → 0`) quote restatement, not a finite-tenor
    /// `Simple` zero-spread shift.
    ///
    /// # Arguments
    ///
    /// * `continuous_rate` - Base rate as a continuously compounded decimal
    ///   annual rate (0.04 = 4%).
    /// * `spread` - Spread as a decimal on the `self` compounding basis
    ///   (0.01 = 100 bp), added to the base rate restated on that basis.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when `continuous_rate`
    /// or `spread` is non-finite, when the shifted periodic base `exp(c/n) + spread/n`
    /// is non-positive. Returns [`Error::Computation`] for numerical range failures,
    /// including a nonzero shift lost to zero or an overflowing shifted rate.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_core::math::Compounding;
    ///
    /// let base = 0.04_f64;
    /// assert_eq!(Compounding::Continuous.continuous_spread_shift(base, 0.01).unwrap(), 0.01);
    ///
    /// // Semiannual: (1 + (z + s)/2) per half year, not (1 + z/2)(1 + s/2).
    /// let shift = Compounding::SEMI_ANNUAL.continuous_spread_shift(base, 0.01).unwrap();
    /// // Independent 65-digit Decimal semiannual conversion.
    /// let expected = 0.009778045190119131;
    /// assert!((shift - expected).abs() < 1e-15);
    /// ```
    #[inline]
    pub fn continuous_spread_shift(&self, continuous_rate: f64, spread: f64) -> crate::Result<f64> {
        if !continuous_rate.is_finite() || !spread.is_finite() {
            return Err(Error::Validation(format!(
                "continuous_spread_shift requires finite inputs (got continuous_rate={continuous_rate}, spread={spread})"
            )));
        }
        if spread == 0.0 {
            return Ok(0.0);
        }
        let shift = match self {
            Compounding::Continuous | Compounding::Simple => spread,
            Compounding::Periodic(n) => {
                let n = f64::from(n.get());
                let u = continuous_rate / n;
                // When exp(-u) is outside normal range, scale the spread
                // first. For very large positive ratios use the shifted
                // base directly, avoiding overflow of the ratio itself.
                let ratio = if u.abs() < 700.0 && (spread / n).is_normal() {
                    (spread / n) * exp(-u)
                } else {
                    exp(log(spread.abs()) - log(n) - u).copysign(spread)
                };
                if ratio <= -1.0 {
                    return Err(Error::Validation(format!(
                        "continuous_spread_shift shifted periodic base is non-positive for c={continuous_rate}, spread={spread}, n={n}"
                    )));
                }
                if ratio.is_infinite() {
                    n * (log(spread) - log(n)) - continuous_rate
                } else if ratio.abs() < f64::MIN_POSITIVE {
                    // Below normal range log1p(x) rounds to x. Apply n
                    // before rounding to preserve subnormal shifts.
                    scale_mul_exp(spread.abs(), -u)
                        .map_err(|_| Error::Computation("periodic shift out of range".into()))?
                        .copysign(spread)
                } else {
                    n * log1p(ratio)
                }
            }
        };
        if !shift.is_finite() || shift == 0.0 || !(continuous_rate + shift).is_finite() {
            return Err(Error::Computation(format!(
                "continuous_spread_shift overflowed or underflowed to zero for c={continuous_rate}, spread={spread}, compounding={self}"
            )));
        }
        Ok(shift)
    }

    /// Convert a rate quoted under `self` to the equivalent rate under `to`.
    ///
    /// Routes through the equivalent continuous log-rate without materializing
    /// an intermediate `DF(t)`, avoiding `exp(-r × t)` underflow/overflow at
    /// long maturities and cancellation at tiny tenors.
    ///
    /// When `t == 0.0`, returns the `t → 0` limit of the conversion.
    ///
    /// # Arguments
    ///
    /// * `rate` - Annualized interest rate as a decimal (`0.05` = 5%) quoted in `self`.
    /// * `t` - Non-negative maturity in years on the curve day-count clock.
    /// * `to` - Target compounding convention for the converted rate.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when `rate` or `t`
    /// is non-finite, `t < 0.0`, `rate` violates the domain of `self`
    /// (`r <= -n` for `Periodic(n)` or `1 + r × t <= 0` for `Simple`).
    /// Returns [`Error::Computation`] if the converted rate overflows,
    /// underflows a non-zero input to zero, or hits
    /// an invalid target domain boundary.
    ///
    /// # References
    ///
    /// Hull, J. C. (2018). *Options, Futures, and Other Derivatives* (10th ed.),
    /// Chapter 4 — Interest Rates. `docs/REFERENCES.md#hull-options-futures`
    #[inline]
    pub fn convert_rate(&self, rate: f64, t: f64, to: &Compounding) -> crate::Result<f64> {
        if !rate.is_finite() || !t.is_finite() || t < 0.0 {
            return Err(Error::Validation(format!(
                "convert_rate requires finite rate and non-negative finite t (got rate={rate}, t={t})"
            )));
        }
        self.validate_domain(rate, t)?;
        if rate == 0.0 {
            return Ok(0.0);
        }
        if self == to {
            return Ok(rate);
        }
        let continuous = match self {
            Self::Continuous => rate,
            Self::Periodic(n) => periodic_to_continuous(rate, *n)?,
            Self::Simple if t == 0.0 => rate,
            Self::Simple => {
                let rt = rate * t;
                // Near -1, rounding the product first can erase even the sign
                // of the denominator. Near zero, preserve the increment.
                let growth = if rt < -0.5 {
                    log(rate.mul_add(t, 1.0))
                } else {
                    log1p(rt)
                };
                growth / t
            }
        };
        let out = match to {
            Self::Continuous => continuous,
            Self::Periodic(n) => continuous_to_periodic(continuous, *n)?,
            Self::Simple if t == 0.0 => continuous,
            Self::Simple => expm1(continuous * t) / t,
        };
        if !continuous.is_finite()
            || !out.is_finite()
            || out == 0.0
            || to.validate_domain(out, t).is_err()
        {
            return Err(Error::Computation(format!(
                "convert_rate target rate unrepresentable for {self} -> {to}, rate={rate}, t={t}"
            )));
        }
        Ok(out)
    }

    /// Apply an additive zero-rate spread in this explicit quote convention.
    ///
    /// Periodic quotes use [`z_spread_discount_factor`]. Continuous quotes
    /// multiply the factor by `exp(-z*t)`. For finite-horizon Simple quotes
    /// the shifted factor is `1/(1/df_base + z*t)`.
    ///
    /// # Arguments
    ///
    /// * `df_base` - Positive finite base discount factor, exactly one at time zero.
    /// * `t` - Nonnegative finite years on the base factor's clock.
    /// * `z` - Finite annual decimal spread in this quote convention (0.01 is 100 bp).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for invalid inputs or nonpositive shifted
    /// bases and [`Error::Computation`] for numerical range failures.
    pub fn spread_discount_factor(&self, df_base: f64, t: f64, z: f64) -> crate::Result<f64> {
        if let Self::Periodic(m) = self {
            return z_spread_discount_factor(df_base, t, z, *m);
        }
        validate_spread(df_base, t, z)?;
        if z == 0.0 || t == 0.0 {
            return Ok(df_base);
        }
        if *self == Self::Continuous {
            return shifted_factor(df_base, -z * t);
        }
        let denominator = z.mul_add(t, df_base.recip());
        if denominator <= 0.0 {
            return Err(Error::Validation("non-positive shifted simple base".into()));
        }
        let df = denominator.recip();
        if !df.is_finite() || df <= 0.0 {
            return Err(Error::Computation(
                "unrepresentable shifted simple factor".into(),
            ));
        }
        Ok(df)
    }
}

impl std::str::FromStr for Compounding {
    type Err = crate::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "continuous" => Ok(Self::Continuous),
            "simple" => Ok(Self::Simple),
            "semi_annual" => Ok(Self::SEMI_ANNUAL),
            "quarterly" => Ok(Self::QUARTERLY),
            "monthly" => Ok(Self::MONTHLY),
            other => other
                .strip_prefix("periodic(")
                .and_then(|rest| rest.strip_suffix(')'))
                .filter(|digits| {
                    !digits.is_empty()
                        && !digits.starts_with('0')
                        && digits.bytes().all(|b| b.is_ascii_digit())
                })
                .and_then(|digits| digits.parse::<u32>().ok())
                .and_then(|n| std::num::NonZeroU32::new(n).map(Self::Periodic))
                .ok_or_else(|| {
                    Error::Validation(format!(
                        "unknown compounding {other:?}; expected one of continuous, simple, \
                         semi_annual, quarterly, monthly or periodic(n)"
                    ))
                }),
        }
    }
}

impl std::fmt::Display for Compounding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Compounding::Continuous => write!(f, "continuous"),
            Compounding::Periodic(n) => match n.get() {
                2 => write!(f, "semi_annual"),
                4 => write!(f, "quarterly"),
                12 => write!(f, "monthly"),
                other => write!(f, "periodic({})", other),
            },
            Compounding::Simple => write!(f, "simple"),
        }
    }
}

// The subtraction is exact near one. For small factors use log directly
// since subtracting one can erase the entire positive factor.
#[inline]
fn log_factor(df: f64) -> f64 {
    if (df - 1.0).abs() < 0.5 {
        log1p(df - 1.0)
    } else {
        log(df)
    }
}

fn periodic_to_continuous(rate: f64, n: NonZeroU32) -> crate::Result<f64> {
    let n = f64::from(n.get());
    let x = rate / n;
    if x == 0.0 {
        return Err(Error::Computation(
            "periodic rate scaling underflowed".into(),
        ));
    }
    // Subtract in rate units before division near the lower boundary.
    Ok(n * if x < -0.5 {
        log((n + rate) / n)
    } else {
        log1p(x)
    })
}

fn continuous_to_periodic(c: f64, n: NonZeroU32) -> crate::Result<f64> {
    let n = f64::from(n.get());
    let x = c / n;
    if x == 0.0 {
        return Err(Error::Computation(
            "continuous rate scaling underflowed".into(),
        ));
    }
    Ok(n * expm1(x))
}

fn validate_spread(df_base: f64, t: f64, z: f64) -> crate::Result<()> {
    if !df_base.is_finite() || df_base <= 0.0 || !t.is_finite() || t < 0.0 || !z.is_finite() {
        return Err(Error::Validation(format!(
            "spread requires finite positive factor, nonnegative time and finite spread (df={df_base}, t={t}, z={z})"
        )));
    }
    if t == 0.0 && df_base.to_bits() != 1.0_f64.to_bits() {
        return Err(Error::Validation(
            "spread requires unit factor at zero time".into(),
        ));
    }
    Ok(())
}

fn shifted_factor(df_base: f64, log_increment: f64) -> crate::Result<f64> {
    scale_mul_exp(df_base, log_increment)
        .map_err(|_| Error::Computation("unrepresentable spread discount factor".into()))
}

/// Discount a payment after adding a spread to its nominal periodic zero rate.
///
/// # Arguments
///
/// * `df_base` - Positive finite unshifted factor, exactly one at zero time.
/// * `t` - Nonnegative finite years on the base factor's clock.
/// * `z` - Finite additive annual decimal spread (0.01 is 100 bp).
/// * `m` - Positive quote periods per year, independent of payment frequency.
///
/// # Errors
///
/// Returns [`Error::Validation`] for invalid inputs or a nonpositive shifted
/// periodic base and [`Error::Computation`] for numerical range failures.
pub fn z_spread_discount_factor(df_base: f64, t: f64, z: f64, m: NonZeroU32) -> crate::Result<f64> {
    validate_spread(df_base, t, z)?;
    if t == 0.0 || z == 0.0 {
        return Ok(df_base);
    }
    let c = Compounding::Continuous.rate_from_df(df_base, t)?;
    // Here t < 1 since -ln(df_base) <= 745. Even for the largest possible
    // spread, |z| * exp(-c/m) < 4e-18, below half a unit of factor resolution.
    if c / f64::from(m.get()) > 750.0 {
        return Ok(df_base);
    }
    let shift = Compounding::Periodic(m).continuous_spread_shift(c, z)?;
    shifted_factor(df_base, -shift * t)
}
