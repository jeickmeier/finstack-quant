//! Discrete, equally weighted Asian options under a common lognormal fixing law.

use super::black::black_log_time_value;
use crate::monte_carlo::payoff::asian::AveragingMethod;
use crate::types::OptionType;
use finstack_quant_core::math::stable_positive_log_ratio;
use finstack_quant_core::math::stats::exact::{rational, rational_to_f64, sum};
use finstack_quant_core::math::summation::{NeumaierAccumulator, neumaier_sum};
use finstack_quant_core::validation::{
    validate_f64_finite, validate_f64_non_negative, validate_f64_positive,
};
use finstack_quant_core::{Error, Result};
use num_rational::BigRational;
use num_traits::Signed;

finstack_quant_core::wire_fields! {
    /// One future observation under the pricing measure of the payment.
    #[derive(Debug, Clone, Copy, PartialEq, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct AsianProjection {
        /// Strictly positive time from valuation in model years, no later than payment.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        pub time: f64,
        /// Positive expected fixing level, including carry and contractual scaling.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        pub forward: f64,
    }
    #[serde(remote = "AsianProjection", deny_unknown_fields)]
    struct AsianProjectionWire;
}

finstack_quant_core::wire_fields! {
    /// Prepared inputs for a discrete fixed-strike Asian. Supply at least one fixing in total.
    #[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct AsianPriceParams {
        /// Positive strike in the same units as the observed and projected levels.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        pub strike: f64,
        /// Call on the average or put on the average.
        pub option_type: OptionType,
        /// Arithmetic or geometric average, with equal weight for every supplied slot.
        pub averaging: AveragingMethod,
        /// Annualized relative volatility as a nonnegative decimal, common to all future levels.
        #[schemars(range(min = 0.0))]
        pub volatility: f64,
        /// Nonnegative payment horizon from valuation in the same model years as fixing times.
        #[schemars(range(min = 0.0))]
        pub payment_time: f64,
        /// Positive deterministic discount factor from payment to valuation. May exceed one.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        pub payment_df: f64,
        /// Realized levels, finite for arithmetic averaging and strictly positive for geometric.
        pub observed_fixings: Vec<f64>,
        /// Future observations in nondecreasing time order. Tied times share a Brownian shock.
        pub projected_fixings: Vec<AsianProjection>,
    }
    #[serde(remote = "AsianPriceParams", deny_unknown_fields)]
    struct AsianPriceParamsWire;
}

impl AsianProjection {
    fn validate(&self) -> Result<()> {
        validate_f64_positive(self.time, "projected fixing time")?;
        validate_f64_positive(self.forward, "projected fixing forward")
    }
}

impl AsianPriceParams {
    fn validate(&self) -> Result<()> {
        validate_f64_positive(self.strike, "Asian strike")?;
        validate_f64_non_negative(self.volatility, "Asian volatility")?;
        validate_f64_non_negative(self.payment_time, "Asian payment_time")?;
        validate_f64_positive(self.payment_df, "Asian payment_df")?;
        if self.observed_fixings.is_empty() && self.projected_fixings.is_empty() {
            return Err(Error::Validation(
                "Asian pricing requires at least one fixing".into(),
            ));
        }
        for &level in &self.observed_fixings {
            match self.averaging {
                AveragingMethod::Geometric => {
                    validate_f64_positive(level, "observed geometric fixing")?
                }
                AveragingMethod::Arithmetic => {
                    validate_f64_finite(level, "observed arithmetic fixing")?
                }
            }
        }
        let mut previous = 0.0;
        for row in &self.projected_fixings {
            row.validate()?;
            if row.time < previous || row.time > self.payment_time {
                return Err(Error::Validation(
                    "projected fixing times must be nondecreasing and no later than payment_time"
                        .into(),
                ));
            }
            previous = row.time;
        }
        Ok(())
    }
}

// Serde's default struct visitor also accepts positional sequences. These
// requests require named fields, including the rows nested in the schedule.
macro_rules! read_object {
    ($deserializer:ident, $name:ident, $wire:ident) => {{
        struct Object;
        impl<'de> serde::de::Visitor<'de> for Object {
            type Value = $name;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(concat!(stringify!($name), " object"))
            }

            fn visit_map<M: serde::de::MapAccess<'de>>(
                self,
                map: M,
            ) -> std::result::Result<$name, M::Error> {
                let value = $wire::deserialize(serde::de::value::MapAccessDeserializer::new(map))?;
                value.validate().map_err(serde::de::Error::custom)?;
                Ok(value)
            }
        }
        $deserializer.deserialize_map(Object)
    }};
}

impl serde::Serialize for AsianProjection {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        AsianProjectionWire::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for AsianProjection {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        read_object!(deserializer, AsianProjection, AsianProjectionWire)
    }
}

impl serde::Serialize for AsianPriceParams {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        AsianPriceParamsWire::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for AsianPriceParams {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        read_object!(deserializer, AsianPriceParams, AsianPriceParamsWire)
    }
}

/// Price a European option on equally weighted discrete fixing levels per unit of quantity.
///
/// Each future fixing has law `F_i exp(σ W(t_i) − σ² t_i/2)` for one shared Brownian
/// motion. The geometric law is exact. Arithmetic pricing keeps the known levels
/// fixed and fits a lognormal to the first two moments of the future contribution
/// (the Turnbull–Wakeman baseline). That fit is exact at a single future time.
///
/// # Arguments
///
/// * `params` - Observed levels, positive dated forwards, fixed strike and payoff
///   convention. Supply model years, decimal relative volatility and a separate
///   payment discount factor. The returned price includes this factor once.
///
/// # Errors
///
/// Rejects invalid levels, contract terms or times, an empty schedule and
/// numerical loss of a strictly positive discounted price.
pub fn asian_option_price(params: &AsianPriceParams) -> Result<f64> {
    params.validate()?;
    let n = (params.observed_fixings.len() + params.projected_fixings.len()) as f64;
    match params.averaging {
        AveragingMethod::Arithmetic => arithmetic_price(params, n),
        AveragingMethod::Geometric => geometric_price(params, n),
    }
}

fn unresolved() -> Error {
    Error::Internal("discounted Asian price is outside the positive finite range".into())
}

// Keep the common leg in log space until the discounted payoff is known.
// The undiscounted option, or even the strike times D, may be out of range.
fn lognormal_price(params: &AsianPriceParams, log_strike: f64, m: f64, log_sd: f64) -> Result<f64> {
    let in_money = match params.option_type {
        OptionType::Call => m > 0.0,
        OptionType::Put => m < 0.0,
    };
    let deterministic = log_sd == f64::NEG_INFINITY;
    if deterministic && !in_money {
        return Ok(0.0);
    }
    let distance = m.abs();
    let intrinsic = if in_money { -(-distance).exp_m1() } else { 0.0 };
    let sd = log_sd.exp();
    let time_value = if deterministic || distance.is_infinite() {
        f64::NEG_INFINITY
    } else if distance == 0.0 && sd < 1e-8 {
        // The deviation itself may round to zero before scaling by D*K.
        log_sd - 0.5 * std::f64::consts::TAU.ln()
    } else if (sd * sd).is_infinite() {
        // Both Gaussian tails are beyond binary64 even after discounting.
        -distance
    } else if sd == 0.0 {
        return Err(unresolved());
    } else {
        black_log_time_value(distance, sd)?
    };
    let log_amount =
        params.payment_df.ln() + log_strike + m.max(0.0) + log_add(intrinsic.ln(), time_value);
    let price = log_amount.exp();
    if price.is_finite() && price > 0.0 {
        Ok(price)
    } else {
        Err(unresolved())
    }
}

fn log_add(a: f64, b: f64) -> f64 {
    if a == f64::NEG_INFINITY {
        return b;
    }
    a.max(b) + (-(a - b).abs()).exp().ln_1p()
}

// A product of normalized significands and an exact binary exponent.
// Retain the multiplication residual so e.g. sqrt(64*144) is exactly
// at a strike of 96, even when separately rounded logarithms disagree.
fn scaled_product(levels: impl Iterator<Item = f64>) -> (f64, f64, i64) {
    let (mut hi, mut lo, mut exponent) = (1.0_f64, 0.0, 0_i64);
    for level in levels {
        let (factor, shift) = libm::frexp(level);
        let product = hi * factor;
        let error = hi.mul_add(factor, -product) + lo * factor;
        hi = product + error;
        lo = (product - hi) + error;
        exponent += i64::from(shift);
        if hi < 0.5 {
            hi *= 2.0;
            lo *= 2.0;
            exponent -= 1;
        }
    }
    (hi, lo, exponent)
}

fn geometric_log_ratio(p: &AsianPriceParams, n: f64) -> Result<f64> {
    let levels = p
        .observed_fixings
        .iter()
        .copied()
        .chain(p.projected_fixings.iter().map(|r| r.forward));
    let (a, da, ea) = scaled_product(levels);
    let (b, db, eb) = scaled_product(std::iter::repeat_n(
        p.strike,
        p.observed_fixings.len() + p.projected_fixings.len(),
    ));
    let shift = ea - eb;
    let log_product = if (-1..=1).contains(&shift) {
        let scale = 2.0_f64.powi(shift as i32);
        (((a * scale - b) + (da * scale - db)) / b).ln_1p()
    } else {
        stable_positive_log_ratio(a, b)? + shift as f64 * std::f64::consts::LN_2
    };
    Ok(log_product / n)
}

fn geometric_price(p: &AsianPriceParams, n: f64) -> Result<f64> {
    let mut previous = 0.0;
    let mut variance_time = NeumaierAccumulator::new();
    let mut erosion_time = NeumaierAccumulator::new();
    let horizon = p.projected_fixings.last().map_or(1.0, |r| r.time);
    for (i, row) in p.projected_fixings.iter().enumerate() {
        // Each Brownian increment affects all remaining slots. Counting
        // the complement independently gives exactly zero for a sole fixing.
        let weight = (p.projected_fixings.len() - i) as f64 / n;
        let past = (p.observed_fixings.len() + i) as f64 / n;
        let interval = (row.time - previous) / horizon;
        variance_time.add(interval * weight * weight)?;
        erosion_time.add(interval * weight * past)?;
        previous = row.time;
    }
    let log_scale = p.volatility.ln() + 0.5 * horizon.ln();
    let log_sd = log_scale + 0.5 * variance_time.get_total()?.ln();
    let erosion = (2.0 * log_scale + erosion_time.get_total()?.ln() - std::f64::consts::LN_2).exp();
    let m = geometric_log_ratio(p, n)? - erosion;
    lognormal_price(p, p.strike.ln(), m, log_sd)
}

fn future_sum(rows: &[AsianProjection]) -> Result<BigRational> {
    sum(&rows.iter().map(|row| row.forward).collect::<Vec<_>>())
}

fn arithmetic_price(p: &AsianPriceParams, n: f64) -> Result<f64> {
    let rows = &p.projected_fixings;
    let deterministic = rows.is_empty() || p.volatility == 0.0;
    // Resolve the support boundary N*K - sum(history) on the original binary
    // inputs, before division or cancellation can change its sign.
    let shifted = if deterministic || !p.observed_fixings.is_empty() {
        let count = rational(n)?;
        let strike = rational(p.strike)? * &count - sum(&p.observed_fixings)?;
        if deterministic || !strike.is_positive() {
            let spread = future_sum(rows)? - strike;
            let payoff = match p.option_type {
                OptionType::Call => spread,
                OptionType::Put => -spread,
            };
            if !payoff.is_positive() {
                return Ok(0.0);
            }
            return rational_to_f64(&(payoff * rational(p.payment_df)? / count))
                .map_err(|_| unresolved());
        }
        Some(strike)
    } else {
        None
    };

    let scale = rows.iter().map(|row| row.forward).fold(0.0, f64::max);
    let total = neumaier_sum(rows.iter().map(|row| row.forward / scale))?;
    let mean = scale * (total / n);
    let log_strike = match &shifted {
        None => p.strike.ln(),
        Some(strike) => {
            // The total strike may exceed MAX and its average may underflow.
            // Splitting off a power of two keeps the significand representable.
            let bits = strike.numer().bits() as i32 - strike.denom().bits() as i32;
            let normalized = strike / BigRational::from_integer(2.into()).pow(bits);
            rational_to_f64(&normalized)?.ln() + f64::from(bits) * std::f64::consts::LN_2 - n.ln()
        }
    };
    let mut m = if shifted.is_none() && mean.is_normal() {
        stable_positive_log_ratio(mean, p.strike)?
    } else {
        scale.ln() + (total / n).ln() - log_strike
    };
    // A rounded mean can erase the entire premium near the money. Resolve
    // the relative spread first, except for the common flat unseasoned case.
    if m.abs() < 1e-6
        && (shifted.is_some() || rows.iter().any(|r| r.forward.to_bits() != scale.to_bits()))
    {
        let strike = match shifted {
            Some(strike) => strike,
            None => rational(p.strike)? * rational(n)?,
        };
        m = rational_to_f64(&((future_sum(rows)? - &strike) / strike))?.ln_1p();
    }
    let log_sd = arithmetic_log_deviation(rows, p.volatility, scale, total)?;
    lognormal_price(p, log_strike, m, log_sd)
}

// R = sum_i a_i (a_i + 2 sum_{j>i} a_j) expm1(σ² t_i).
// Sorted times make this a single reverse pass, including exact time ties.
fn arithmetic_log_deviation(
    rows: &[AsianProjection],
    sigma: f64,
    scale: f64,
    total: f64,
) -> Result<f64> {
    let last = rows[rows.len() - 1].time;
    let max_sd = sigma * last.sqrt();
    if rows[0].time.to_bits() == last.to_bits() {
        return Ok(sigma.ln() + 0.5 * last.ln());
    }
    if max_sd * max_sd >= f64::MAX.ln()
        || rows
            .iter()
            .any(|row| (row.forward / scale) / total < f64::MIN_POSITIVE.sqrt())
    {
        return Ok(extreme_log_deviation(rows, sigma, scale.ln() + total.ln()));
    }
    // For σ²T below machine epsilon the first-order covariance is accurate
    // to rounding. Factor out σ√T before taking any squares.
    let tiny = max_sd < f64::EPSILON.sqrt();
    let mut suffix = NeumaierAccumulator::new();
    let mut variance = NeumaierAccumulator::new();
    for row in rows.iter().rev() {
        let a = (row.forward / scale) / total;
        let growth = if tiny {
            row.time / last
        } else {
            let sd = sigma * row.time.sqrt();
            (sd * sd).exp_m1()
        };
        variance.add(a * (a + 2.0 * suffix.get_total()?) * growth)?;
        suffix.add(a)?;
    }
    let r = variance.get_total()?;
    Ok(if tiny {
        sigma.ln() + 0.5 * (last.ln() + r.ln())
    } else {
        0.5 * r.ln_1p().ln()
    })
}

// Extreme relative weights or large growth require the same suffix sum
// in log coordinates. Keep the deviation in log units until pricing.
fn extreme_log_deviation(rows: &[AsianProjection], sigma: f64, log_total: f64) -> f64 {
    let mut suffix = f64::NEG_INFINITY;
    let mut variance = f64::NEG_INFINITY;
    for row in rows.iter().rev() {
        let a = row.forward.ln() - log_total;
        let sd = sigma * row.time.sqrt();
        let x = sd * sd;
        if x.is_infinite() {
            return sd.ln();
        }
        let growth = if x < f64::EPSILON {
            2.0 * sigma.ln() + row.time.ln()
        } else {
            x + (-(-x).exp_m1()).ln()
        };
        let weight = a + log_add(a, suffix + std::f64::consts::LN_2);
        variance = log_add(variance, weight + growth);
        suffix = log_add(suffix, a);
    }
    0.5 * if variance < f64::EPSILON.ln() {
        variance
    } else {
        log_add(0.0, variance).ln()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitted_log_deviation_matches_independent_moments() {
        let rows = [
            AsianProjection {
                time: 0.01,
                forward: 120.0,
            },
            AsianProjection {
                time: 0.7,
                forward: 90.0,
            },
            AsianProjection {
                time: 0.7,
                forward: 80.0,
            },
            AsianProjection {
                time: 2.0,
                forward: 93.0,
            },
        ];
        // 100-digit lognormal second moment with the two coincident
        // observations grouped into one forward of 170. The output is
        // the natural log of fitted lognormal standard deviation. Bounds
        // cover binary64 log-sum rounding in this native unit.
        for (sigma, expected) in [
            (0.05, -3.438_680_104_544_697),
            (0.3, -1.632_542_877_053_764_9),
            (2.0, 0.825_291_124_909_257_2),
        ] {
            let actual =
                arithmetic_log_deviation(&rows, sigma, 120.0, 3.191_666_666_666_667).unwrap();
            assert!((actual - expected).abs() < 4e-15, "{actual} vs {expected}");
        }
    }

    #[test]
    fn validation_survives_nested_wire_round_trips() {
        let json = r#"{"strike":100,"option_type":"put","averaging":"arithmetic","volatility":0.2,"payment_time":1,"payment_df":1,"observed_fixings":[-1],"projected_fixings":[{"time":1,"forward":90}]}"#;
        let mut request: AsianPriceParams = serde_json::from_str(json).unwrap();
        let encoded = serde_json::to_string(&request).unwrap();
        assert_eq!(request, serde_json::from_str(&encoded).unwrap());
        for malformed in [
            json.replace(r#""strike":100"#, r#""strike":100,"strike":101"#),
            json.replace(r#""time":1"#, r#""time":0.5,"time":1"#),
            json.replace(r#"{"time":1,"forward":90}"#, "[1,90]"),
            json.replace("arithmetic", "geometric"),
            json.replace(r#""time":1"#, r#""time":2"#),
            json.replace(r#""strike":100"#, r#""strike":100,"num_fixings":2"#),
        ] {
            assert!(serde_json::from_str::<AsianPriceParams>(&malformed).is_err());
        }
        request.projected_fixings[0].forward = f64::NAN;
        assert!(serde_json::to_string(&request).is_err());
        assert!(serde_json::to_string(&request.projected_fixings[0]).is_err());
    }
}
