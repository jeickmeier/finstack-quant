//! Validated piecewise-constant numeric curves.
//!
//! The curve is right-continuous: the value at `times[i]` applies on
//! `[times[i], times[i + 1])`, with the final value extrapolated flat.

use crate::math::interp::exact_f64_eq;

use crate::{Error, Result};

/// A finite, right-continuous piecewise-constant curve.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawPiecewiseConstantCurve")]
pub struct PiecewiseConstantCurve {
    /// Knot times in years, strictly increasing and starting at exactly zero.
    /// Each entry is the left edge of the interval its value applies to.
    #[schemars(length(min = 1), inner(range(min = 0.0)))]
    times: Vec<f64>,
    /// Curve value on each interval, finite and non-negative. Same length as
    /// `times`; `values[i]` applies over `[times[i], times[i + 1])`.
    #[schemars(length(min = 1), inner(range(min = 0.0)))]
    values: Vec<f64>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawPiecewiseConstantCurve {
    #[schemars(length(min = 1), inner(range(min = 0.0)))]
    times: Vec<f64>,
    #[schemars(length(min = 1), inner(range(min = 0.0)))]
    values: Vec<f64>,
}

impl TryFrom<RawPiecewiseConstantCurve> for PiecewiseConstantCurve {
    type Error = Error;

    fn try_from(raw: RawPiecewiseConstantCurve) -> Result<Self> {
        Self::new(raw.times, raw.values)
    }
}

impl PiecewiseConstantCurve {
    /// Create a validated right-continuous curve.
    ///
    /// The first knot must be exactly zero, knots must be strictly increasing,
    /// and all values must be finite and non-negative.
    ///
    /// # Arguments
    ///
    /// * `times` - Segment starts in model years, ascending from zero.
    /// * `values` - Finite nonnegative coefficients beginning at the corresponding knots.
    pub fn new(mut times: Vec<f64>, mut values: Vec<f64>) -> Result<Self> {
        if times.is_empty() || values.is_empty() || times.len() != values.len() {
            return Err(Error::Validation(
                "piecewise curve requires equally sized, non-empty times and values".into(),
            ));
        }
        if times[0] != 0.0 {
            return Err(Error::Validation(format!(
                "piecewise curve first knot must be 0.0, got {}",
                times[0]
            )));
        }
        for (index, (&time, &value)) in times.iter().zip(&values).enumerate() {
            if !time.is_finite() || time < 0.0 {
                return Err(Error::Validation(format!(
                    "piecewise curve time at index {index} must be finite and non-negative, got {time}"
                )));
            }
            if !value.is_finite() || value < 0.0 {
                return Err(Error::Validation(format!(
                    "piecewise curve value at index {index} must be non-negative and finite, got {value}"
                )));
            }
            if index > 0 && time <= times[index - 1] {
                return Err(Error::Validation(format!(
                    "piecewise curve times must be strictly increasing: {} follows {}",
                    time,
                    times[index - 1]
                )));
            }
        }
        times[0] = 0.0;
        for value in &mut values {
            if *value == 0.0 {
                *value = 0.0;
            }
        }
        Ok(Self { times, values })
    }

    /// Construct a constant curve beginning at time zero.
    ///
    /// # Arguments
    ///
    /// * `value` - Finite nonnegative coefficient applying at every model time.
    pub fn constant(value: f64) -> Result<Self> {
        Self::new(vec![0.0], vec![value])
    }

    /// Right-continuous value at `time`, with flat final extrapolation.
    ///
    /// # Arguments
    ///
    /// * `time` - Finite nonnegative model time in years.
    pub fn get_value(&self, time: f64) -> Result<f64> {
        if !time.is_finite() || time < 0.0 {
            return Err(Error::Validation(
                "piecewise lookup requires finite nonnegative time".into(),
            ));
        }
        let index = self.times.partition_point(|knot| *knot <= time);
        Ok(self.values[index - 1])
    }

    /// Segment start times.
    #[must_use]
    pub fn get_times(&self) -> &[f64] {
        &self.times
    }

    /// Segment values.
    #[must_use]
    pub fn get_values(&self) -> &[f64] {
        &self.values
    }

    /// Integrate `σ(u)² exp(-2κ(anchor - u))` on `[start, end]`.
    ///
    /// This is the variance kernel used by one-factor Hull-White state and
    /// bond-option formulas. `anchor` must be at or after `end`.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Finite signed exponential decay rate in inverse years.
    /// * `anchor` - Finite reference time in years, at or beyond the integration end.
    /// * `start` - Nonnegative lower integration time in years.
    /// * `end` - Finite upper integration time in years, at or beyond the start.
    pub fn integrate(&self, kappa: f64, anchor: f64, start: f64, end: f64) -> Result<f64> {
        let Some(log) = self.integrate_log2(kappa, anchor, start, end)? else {
            return Ok(0.0);
        };
        let value = log.exp2();
        if value.is_finite() && value > 0.0 {
            Ok(value)
        } else {
            Err(Error::Computation(
                "positive weighted piecewise integral exceeds numerical range".into(),
            ))
        }
    }

    /// Base-two logarithm of the weighted integral in [`Self::integrate`].
    ///
    /// Returns `None` only for an exact zero. This lets callers take a square
    /// root or combine a decay factor before rounding to the requested units.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Finite signed decay rate per year in the kernel `exp(-2κ(anchor-u))`.
    /// * `anchor` - Finite reference time in years, at or beyond the integration end.
    /// * `start` - Nonnegative lower integration time in years.
    /// * `end` - Finite upper integration time in years, at or beyond the start.
    pub fn integrate_log2(
        &self,
        kappa: f64,
        anchor: f64,
        start: f64,
        end: f64,
    ) -> Result<Option<f64>> {
        if !kappa.is_finite()
            || !anchor.is_finite()
            || !start.is_finite()
            || !end.is_finite()
            || start < 0.0
            || end < start
            || anchor < end
        {
            return Err(Error::Validation(format!(
                "invalid weighted piecewise integral: kappa={kappa}, anchor={anchor}, start={start}, end={end}"
            )));
        }
        if exact_f64_eq(start, end) {
            return Ok(None);
        }
        let first = self.times.partition_point(|&knot| knot <= start) - 1;
        let abs_kappa = kappa.abs();
        let log2_abs_kappa = if kappa == 0.0 { 0.0 } else { abs_kappa.log2() };
        let mut logs = smallvec::SmallVec::<[f64; 32]>::new();
        let mut largest = f64::NEG_INFINITY;
        for (offset, &knot) in self.times[first..].iter().enumerate() {
            if knot >= end {
                break;
            }
            let i = first + offset;
            let sigma = self.values[i];
            if sigma == 0.0 {
                continue;
            }
            let left = start.max(knot);
            let right = self.times.get(i + 1).copied().unwrap_or(end).min(end);
            let log = segment_log2(sigma, kappa, abs_kappa, log2_abs_kappa, anchor, left, right);
            if log > largest {
                largest = log;
            }
            logs.push(log);
        }
        if logs.is_empty() {
            return Ok(None);
        }
        if !largest.is_finite() {
            return Err(Error::Computation(
                "logarithm of weighted piecewise integral exceeds numerical range".into(),
            ));
        }
        if logs.len() == 1 {
            return Ok(Some(largest));
        }
        let sum =
            crate::math::summation::neumaier_sum(logs.iter().map(|&log| (log - largest).exp2()))?;
        Ok(Some(largest + sum.log2()))
    }
}

// Work in log2 so a squared coefficient, segment or damping factor need not
// be individually representable. Choose the hotter endpoint for either sign.
#[inline]
fn segment_log2(
    sigma: f64,
    kappa: f64,
    abs_kappa: f64,
    log2_abs_kappa: f64,
    anchor: f64,
    left: f64,
    right: f64,
) -> f64 {
    let d = right - left;
    let scale = 2.0 * sigma.log2();
    if kappa == 0.0 {
        return scale + d.log2();
    }
    let hot = if kappa > 0.0 { right } else { left };
    let damping = -2.0 * (kappa * (anchor - hot));
    let x = 2.0 * (abs_kappa * d);
    let log_length = if x == 0.0 {
        d.log2()
    } else if x < 1.0 {
        d.log2() + (-(-x).exp_m1() / x).log2()
    } else {
        (-(-x).exp_m1()).log2() - 1.0 - log2_abs_kappa
    };
    damping.mul_add(std::f64::consts::LOG2_E, scale + log_length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piecewise_constant_integrates_exp_weight_across_knots() {
        let curve = PiecewiseConstantCurve::new(vec![0.0, 1.0], vec![0.01, 0.02])
            .expect("valid volatility schedule");

        let integral = curve.integrate(0.05, 2.0, 0.0, 2.0).expect("integral");

        // Two one-year exponential antiderivatives evaluated at 75 decimal
        // digits. Allow for the binary64 logarithmic representation.
        assert!((integral - 0.0004667569928141394).abs() < 1e-17);
    }

    #[test]
    fn one_segment_matches_its_antiderivative_over_a_long_period() {
        let curve = PiecewiseConstantCurve::constant(0.015).expect("constant volatility");
        let integral = curve.integrate(0.05, 10.0, 0.0, 10.0).expect("integral");
        // 0.015^2 (1 - exp(-1)) / 0.1 at 60 decimal digits. Here the exponent
        // 2 * kappa * length reaches one, where the evaluation changes form.
        assert!((integral - 0.0014222712573642546).abs() < 1e-17);
    }

    #[test]
    fn weighted_variance_retains_accuracy_near_zero_mean_reversion() {
        let curve =
            PiecewiseConstantCurve::new(vec![0.0, 1.0], vec![0.01, 0.025]).expect("schedule");
        let value = curve.integrate(1e-12, 2.0, 0.0, 2.0).expect("integral");
        // The 75-digit antiderivative retains the 9.25e-16 correction
        // relative to zero reversion, well above the rounding allowance.
        assert!((value - 0.000724999999999075).abs() < 1e-17);
    }
}

#[cfg(test)]
mod boundary_tests {
    use super::*;

    #[test]
    fn right_continuous_query_and_extreme_variance() -> Result<()> {
        let c = PiecewiseConstantCurve::new(vec![-0.0, 1.0], vec![1.0, 2.0])?;
        assert_eq!(c.get_times()[0].to_bits(), 0);
        for t in [-1.0, f64::NAN, f64::INFINITY] {
            assert!(c.get_value(t).is_err());
        }
        assert_eq!(c.get_value(1.0)?, 2.0);
        // Exact binary powers 2^-50 and 2^50 keep the damping product at one.
        let v = c.integrate(8.881784197001252e-16, 1_125_899_906_842_624.0, 0.0, 1.0)?;
        assert!((v - 0.1353352832366128).abs() < 5e-16);
        assert_eq!(
            PiecewiseConstantCurve::constant(1_125_899_906_842_624.0)?.integrate(
                0.0,
                1.0,
                0.0,
                7.888609052210118e-31
            )?,
            1.0
        );
        // Constant 2^-537 gives one least subnormal in total variance.
        let tiny = PiecewiseConstantCurve::new(
            vec![0.0, 0.25, 0.5, 0.75],
            vec![2.2227587494850775e-162; 4],
        )?;
        assert_eq!(tiny.integrate(0.0, 1.0, 0.0, 1.0)?.to_bits(), 1);
        assert!(c.integrate(-f64::MAX, 1.0, 0.0, 1.0).is_err());
        Ok(())
    }

    #[test]
    fn signed_damping_and_range_limits() -> Result<()> {
        let curve = PiecewiseConstantCurve::new(vec![0.0, 1.0], vec![1.0, 2.0])?;
        // Two one-unit panels. The integrals for kappa ±1/2 simplify
        // to 4-3/e-1/e² and e²+3e-4 (100-digit Decimal references).
        assert!((curve.integrate(0.5, 2., 0., 2.)? - 2.76102639324906).abs() < 2e-15);
        assert!((curve.integrate(-0.5, 2., 0., 2.)? - 11.543901584307786).abs() < 1e-14);
        // (2^600)^2 * 2^-700 and its reciprocal. Neither intermediate
        // square fits in binary64, while the exact integrals are 2^±500.
        for (sigma, length, reference) in [
            (
                4.149515568880993e180,
                1.90109156629516e-211,
                3.273390607896142e150,
            ),
            (
                2.409919865102884e-181,
                5.260135901548374e210,
                3.054936363499605e-151,
            ),
        ] {
            let constant = PiecewiseConstantCurve::constant(sigma)?;
            assert_eq!(constant.integrate(0., length, 0., length)?, reference);
            assert!(matches!(
                constant.integrate(0., 1., 0., 1.),
                Err(Error::Computation(_))
            ));
        }
        let zero = PiecewiseConstantCurve::constant(0.)?;
        assert_eq!(zero.integrate(-f64::MAX, 1., 0., 1.)?, 0.);
        assert!(matches!(
            zero.integrate(f64::NAN, 1., 1., 1.),
            Err(Error::Validation(_))
        ));
        assert!(matches!(
            zero.integrate(0., 0., 1., 1.),
            Err(Error::Validation(_))
        ));
        Ok(())
    }
}
