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

/// Helper const fn to create `NonZeroU32` in const context.
///
/// The fallback branch is only present to satisfy const evaluation without
/// introducing `panic!` in production code; all current call sites pass
/// non-zero compile-time literals.
const fn nonzero_u32(n: u32) -> NonZeroU32 {
    match NonZeroU32::new(n) {
        Some(v) => v,
        None => NonZeroU32::MIN,
    }
}

impl Compounding {
    /// Annual compounding (n=1) for effective annual rates.
    pub const ANNUAL: Self = Compounding::Periodic(NonZeroU32::MIN);

    /// Semi-annual compounding (n=2).
    ///
    /// Standard for US Treasury bonds and most US corporate bonds.
    pub const SEMI_ANNUAL: Self = Compounding::Periodic(nonzero_u32(2));

    /// Quarterly compounding (n=4).
    ///
    /// Used for some floating rate notes and quarterly-paying bonds.
    pub const QUARTERLY: Self = Compounding::Periodic(nonzero_u32(4));

    /// Monthly compounding (n=12).
    ///
    /// Relatively rare in wholesale markets; more common in retail products.
    pub const MONTHLY: Self = Compounding::Periodic(nonzero_u32(12));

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
    /// Returns [`Error::Validation`](crate::Error::Validation) when `rate` or `t`
    /// is non-finite, `t < 0.0`, `rate` violates the convention domain even at
    /// `t == 0.0` (`1 + r/n <= 0` for `Periodic(n)`, `1 + r × t <= 0` for `Simple`),
    /// required intermediate scaling underflows a non-zero rate, or the computed
    /// discount factor is non-finite or underflows to `<= 0.0`.
    ///
    /// # References
    ///
    /// Hull, J. C. (2018). *Options, Futures, and Other Derivatives* (10th ed.),
    /// Chapter 4 — Interest Rates. `docs/REFERENCES.md#hull-options-futures`
    #[inline]
    pub fn df_from_rate(&self, rate: f64, t: f64) -> crate::Result<f64> {
        if !rate.is_finite() || !t.is_finite() || t < 0.0 {
            return Err(crate::Error::Validation(format!(
                "df_from_rate requires finite rate and non-negative finite t (got rate={rate}, t={t})"
            )));
        }
        let df = match self {
            Compounding::Continuous => {
                if t == 0.0 || rate == 0.0 {
                    return Ok(1.0);
                }
                exp(-rate * t)
            }
            Compounding::Periodic(_) => {
                let c = self.instantaneous_rate(rate)?;
                if t == 0.0 || rate == 0.0 {
                    return Ok(1.0);
                }
                exp(-c * t)
            }
            Compounding::Simple => {
                let denominator = rate.mul_add(t, 1.0);
                if !denominator.is_finite() || denominator <= 0.0 {
                    return Err(crate::Error::Validation(format!(
                        "simple compounding denominator 1 + rate * t must be strictly positive (got {denominator} for rate={rate}, t={t})"
                    )));
                }
                if t == 0.0 || rate == 0.0 {
                    return Ok(1.0);
                }
                1.0 / denominator
            }
        };
        if !df.is_finite() || df <= 0.0 {
            return Err(crate::Error::Validation(format!(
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
    /// Returns [`Error::Validation`](crate::Error::Validation) when `df <= 0.0` or
    /// non-finite, when `t <= 0.0` or non-finite, or when the converted rate is
    /// non-finite or underflows a non-unit factor (`df != 1.0`) to zero.
    ///
    /// # References
    ///
    /// Hull, J. C. (2018). *Options, Futures, and Other Derivatives* (10th ed.),
    /// Chapter 4 — Interest Rates. `docs/REFERENCES.md#hull-options-futures`
    #[inline]
    pub fn rate_from_df(&self, df: f64, t: f64) -> crate::Result<f64> {
        if !df.is_finite() || df <= 0.0 || !t.is_finite() || t <= 0.0 {
            return Err(crate::Error::Validation(format!(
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
                    return Err(crate::Error::Validation(format!(
                        "rate_from_df inverse rounded onto invalid simple denominator for df={df}, t={t}"
                    )));
                }
                r
            }
            Compounding::Continuous | Compounding::Periodic(_) => {
                let ln_df = if (df - 1.0).abs() < 0.5 {
                    log1p(df - 1.0)
                } else {
                    log(df)
                };
                if !ln_df.is_finite() {
                    return Err(crate::Error::Validation(format!(
                        "rate_from_df failed to compute finite log discount factor for df={df}"
                    )));
                }
                match self {
                    Compounding::Continuous => -ln_df / t,
                    Compounding::Periodic(n) => {
                        let n = f64::from(n.get());
                        let c = -ln_df / t;
                        if !c.is_finite() {
                            return Err(crate::Error::Validation(format!(
                                "rate_from_df continuous equivalent overflowed for df={df}, t={t}"
                            )));
                        }
                        let x = c / n;
                        if c != 0.0 && x == 0.0 {
                            return Err(crate::Error::Validation(format!(
                                "rate_from_df intermediate scaling c/n underflowed for {self}, df={df}, t={t}"
                            )));
                        }
                        let r = n * expm1(x);
                        if r / n <= -1.0 {
                            return Err(crate::Error::Validation(format!(
                                "rate_from_df inverse rounded onto invalid periodic boundary -n for {self}, df={df}, t={t}"
                            )));
                        }
                        r
                    }
                    Compounding::Simple => 0.0,
                }
            }
        };
        if !rate.is_finite() || rate == 0.0 {
            return Err(crate::Error::Validation(format!(
                "rate_from_df overflowed or underflowed to zero for non-unit df={df}, t={t}"
            )));
        }
        Ok(rate)
    }

    /// Continuous-equivalent (instantaneous) rate of `rate` quoted under `self`.
    #[inline]
    fn instantaneous_rate(&self, rate: f64) -> crate::Result<f64> {
        match self {
            Compounding::Continuous | Compounding::Simple => {
                if !rate.is_finite() {
                    return Err(crate::Error::Validation(format!(
                        "rate must be finite (got {rate})"
                    )));
                }
                Ok(if rate == 0.0 { 0.0 } else { rate })
            }
            Compounding::Periodic(n) => {
                let n = f64::from(n.get());
                let x = rate / n;
                if !x.is_finite() || x <= -1.0 {
                    return Err(crate::Error::Validation(format!(
                        "periodic compounding factor 1 + rate/n must be positive and finite (got rate={rate}, n={n})"
                    )));
                }
                if rate == 0.0 {
                    return Ok(0.0);
                }
                if x == 0.0 {
                    return Err(crate::Error::Validation(format!(
                        "periodic rate/n underflowed non-zero rate ({rate}) for n={n}"
                    )));
                }
                let c = n * log1p(x);
                if !c.is_finite() || c == 0.0 {
                    return Err(crate::Error::Validation(format!(
                        "instantaneous continuous rate overflowed or underflowed for rate={rate}, n={n}"
                    )));
                }
                Ok(c)
            }
        }
    }

    /// Rate quoted under `self` equivalent to the continuous rate `c` as `t → 0`.
    #[inline]
    fn rate_from_instantaneous(&self, c: f64) -> crate::Result<f64> {
        if !c.is_finite() {
            return Err(crate::Error::Validation(format!(
                "continuous rate must be finite (got {c})"
            )));
        }
        if c == 0.0 {
            return Ok(0.0);
        }
        match self {
            Compounding::Continuous | Compounding::Simple => Ok(c),
            Compounding::Periodic(n) => {
                let n = f64::from(n.get());
                let x = c / n;
                if x == 0.0 {
                    return Err(crate::Error::Validation(format!(
                        "periodic c/n underflowed non-zero continuous rate ({c}) for n={n}"
                    )));
                }
                let r = n * expm1(x);
                if !r.is_finite() || r == 0.0 || r / n <= -1.0 {
                    return Err(crate::Error::Validation(format!(
                        "periodic inverse rate overflowed or underflowed for c={c}, n={n}"
                    )));
                }
                Ok(r)
            }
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
    /// Returns [`Error::Validation`](crate::Error::Validation) when `continuous_rate`
    /// or `spread` is non-finite, when the shifted periodic base `exp(c/n) + spread/n`
    /// is non-positive or non-finite, or when a non-zero `spread` underflows to zero
    /// or produces a non-finite shift.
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
            return Err(crate::Error::Validation(format!(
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
                let c_n = continuous_rate / n;
                if c_n >= -500.0 {
                    let ratio = (spread / n) * exp(-c_n);
                    if !ratio.is_finite() || ratio <= -1.0 {
                        return Err(crate::Error::Validation(format!(
                            "continuous_spread_shift shifted periodic base is non-positive or non-finite for c={continuous_rate}, spread={spread}, n={n}"
                        )));
                    }
                    n * log1p(ratio)
                } else {
                    let base = exp(c_n) + spread / n;
                    if !base.is_finite() || base <= 0.0 {
                        return Err(crate::Error::Validation(format!(
                            "continuous_spread_shift shifted periodic base is non-positive for c={continuous_rate}, spread={spread}, n={n}"
                        )));
                    }
                    n * log(base) - continuous_rate
                }
            }
        };
        if !shift.is_finite() || shift == 0.0 {
            return Err(crate::Error::Validation(format!(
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
    /// Returns [`Error::Validation`](crate::Error::Validation) when `rate` or `t`
    /// is non-finite, `t < 0.0`, `rate` violates the domain of `self`
    /// (`1 + r/n <= 0` for `Periodic(n)` or `1 + r × t <= 0` for `Simple`), or the
    /// converted rate overflows, underflows a non-zero input to zero, or hits
    /// an invalid target domain boundary.
    ///
    /// # References
    ///
    /// Hull, J. C. (2018). *Options, Futures, and Other Derivatives* (10th ed.),
    /// Chapter 4 — Interest Rates. `docs/REFERENCES.md#hull-options-futures`
    #[inline]
    pub fn convert_rate(&self, rate: f64, t: f64, to: &Compounding) -> crate::Result<f64> {
        if !rate.is_finite() || !t.is_finite() || t < 0.0 {
            return Err(crate::Error::Validation(format!(
                "convert_rate requires finite rate and non-negative finite t (got rate={rate}, t={t})"
            )));
        }
        let continuous = match self {
            Compounding::Continuous => {
                if rate == 0.0 {
                    0.0
                } else {
                    rate
                }
            }
            Compounding::Periodic(_) => self.instantaneous_rate(rate)?,
            Compounding::Simple => {
                if t == 0.0 {
                    if rate == 0.0 { 0.0 } else { rate }
                } else {
                    let rt = rate * t;
                    if !rt.is_finite() || rt <= -1.0 {
                        return Err(crate::Error::Validation(format!(
                            "convert_rate simple source rate domain violated (1 + r*t = {}) for rate={rate}, t={t}",
                            1.0 + rt
                        )));
                    }
                    if rate == 0.0 {
                        0.0
                    } else if rt == 0.0 {
                        return Err(crate::Error::Validation(format!(
                            "convert_rate intermediate product rate*t underflowed for rate={rate}, t={t}"
                        )));
                    } else {
                        let c = log1p(rt) / t;
                        if !c.is_finite() || c == 0.0 {
                            return Err(crate::Error::Validation(format!(
                                "convert_rate continuous equivalent overflowed or underflowed for rate={rate}, t={t}"
                            )));
                        }
                        c
                    }
                }
            }
        };
        if self == to {
            return Ok(if rate == 0.0 { 0.0 } else { rate });
        }
        if rate == 0.0 {
            return Ok(0.0);
        }
        if t == 0.0 {
            return to.rate_from_instantaneous(continuous);
        }
        let out = match to {
            Compounding::Continuous => continuous,
            Compounding::Periodic(_) => return to.rate_from_instantaneous(continuous),
            Compounding::Simple => {
                let ct = continuous * t;
                if ct == 0.0 {
                    return Err(crate::Error::Validation(format!(
                        "convert_rate intermediate product c*t underflowed for rate={rate}, t={t}"
                    )));
                }
                let r = expm1(ct) / t;
                if r.mul_add(t, 1.0) <= 0.0 {
                    return Err(crate::Error::Validation(format!(
                        "convert_rate target simple denominator collapsed to non-positive for rate={rate}, t={t}"
                    )));
                }
                r
            }
        };
        if !out.is_finite() || out == 0.0 {
            return Err(crate::Error::Validation(format!(
                "convert_rate target rate overflowed or underflowed to zero for {self} -> {to}, rate={rate}, t={t}"
            )));
        }
        Ok(out)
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
                    crate::Error::Validation(format!(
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

/// Discount factor of one cashflow under a zero rate shifted by an additive
/// z-spread in an explicitly selected quote compounding.
///
/// Shifts the zero rate implied by `df_base` in `compounding` by `z` without
/// materializing unstable intermediate periodic rates at short tenors. The
/// compounding is the instrument's quote convention, never derived from its
/// payment frequency (record CORE-CONVENTIONS-007 #9).
///
/// # Arguments
///
/// * `df_base` - Positive, finite base-curve discount factor for the cashflow.
///   Must equal `1.0` when `t == 0.0`.
/// * `t` - Non-negative cashflow time in years on the discount curve clock.
/// * `z` - Additive decimal spread on the zero rate in `compounding`.
/// * `compounding` - Quote compounding of the zero rate and its spread.
///
/// # Errors
///
/// Returns `Error::Validation` when `df_base` is non-finite or non-positive
/// (a curve-data error), when `t` or `z` is non-finite, when `t < 0.0`, when
/// `t == 0.0` and `df_base != 1.0`, or when the shifted rate has no
/// valid discount factor in `compounding` (a periodic base
/// `1 + (rate + z) / m` or simple base `1 + (rate + z) t` that is not
/// positive), which only happens for spreads too negative to be meaningful.
pub fn z_spread_discount_factor(
    df_base: f64,
    t: f64,
    z: f64,
    compounding: Compounding,
) -> crate::Result<f64> {
    if !df_base.is_finite() || df_base <= 0.0 {
        return Err(crate::Error::Validation(format!(
            "z_spread_discount_factor: non-positive or non-finite base discount factor ({df_base}); \
             this is a curve-data error"
        )));
    }
    if !t.is_finite() || !z.is_finite() {
        return Err(crate::Error::Validation(format!(
            "z_spread_discount_factor: non-finite input (t={t}, z={z})"
        )));
    }
    if t < 0.0 {
        return Err(crate::Error::Validation(format!(
            "z_spread_discount_factor: cashflow time t must be non-negative (got {t})"
        )));
    }
    if t == 0.0 {
        if df_base.to_bits() != 1.0_f64.to_bits() {
            return Err(crate::Error::Validation(format!(
                "z_spread_discount_factor: df_base must equal 1.0 at t == 0.0 (got {df_base})"
            )));
        }
        return Ok(1.0);
    }
    if z == 0.0 {
        return Ok(df_base);
    }

    let df = match compounding {
        Compounding::Continuous => scale_mul_exp(df_base, -z * t).map_err(|_| {
            crate::Error::Validation(format!(
                "z_spread_discount_factor: spread {z:.6e} gives no finite positive discount factor \
                     in {compounding:?}"
            ))
        })?,
        Compounding::Periodic(m) => {
            let m_f = f64::from(m.get());
            let ln_df_base = log(df_base);
            let u = -ln_df_base / (m_f * t);
            let ln_df = if u >= -500.0 {
                // Covers all df_base <= 1.0 (including tiny tenors where u >> 709)
                // and moderate negative-rate curves without exp(u) overflow.
                let ratio = (z / m_f) * exp(-u);
                if !ratio.is_finite() || ratio <= -1.0 {
                    return Err(crate::Error::Validation(format!(
                        "z_spread_discount_factor: non-positive periodic compounding factor \
                         (1 + (z/m)*exp(-u) = {}) for z={z:.6e}, t={t:.6e} in {compounding:?}; \
                         spread is too negative for this cashflow",
                        1.0 + ratio
                    )));
                }
                ln_df_base - (m_f * t) * log1p(ratio)
            } else {
                // Extreme df_base > 1.0 at tiny tenors: u < -500 so exp(u) < 1e-217.
                let base = exp(u) + z / m_f;
                if !base.is_finite() || base <= 0.0 {
                    return Err(crate::Error::Validation(format!(
                        "z_spread_discount_factor: non-positive periodic compounding base ({base}) \
                         for z={z:.6e}, t={t:.6e} in {compounding:?}; \
                         spread is too negative for this cashflow"
                    )));
                }
                -(m_f * t) * log(base)
            };
            exp(ln_df)
        }
        Compounding::Simple => {
            let inv_df_base = 1.0 / df_base;
            let shifted_base = z.mul_add(t, inv_df_base);
            if !inv_df_base.is_finite() || !shifted_base.is_finite() || shifted_base <= 0.0 {
                return Err(crate::Error::Validation(format!(
                    "z_spread_discount_factor: non-positive simple compounding base ({shifted_base}) \
                     for z={z:.6e}, t={t:.6e} in {compounding:?}; \
                     spread is too negative for this cashflow"
                )));
            }
            1.0 / shifted_base
        }
    };

    if !df.is_finite() || df <= 0.0 {
        return Err(crate::Error::Validation(format!(
            "z_spread_discount_factor: spread {z:.6e} gives no finite positive discount factor \
             in {compounding:?}"
        )));
    }
    Ok(df)
}
