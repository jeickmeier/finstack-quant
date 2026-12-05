//! Curve validators (discount/forward/hazard/inflation/base-correlation).

use crate::validation::ValidationConfig;
use crate::validation::points::{DF_ARBI_POINTS, DF_BOUNDS_POINTS, DF_MONO_POINTS};
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, DiscountCurve, ForwardCurve, HazardCurve, InflationCurve,
};
use finstack_quant_core::{Error, Result};

/// Core validation trait for term structures.
///
/// Implementations of this trait provide standard financial sanity checks
/// for discount, forward, hazard, and inflation curves. These checks
/// ensure that calibrated curves are economically meaningful and
/// arbitrage-free.
pub trait CurveValidator: Send + Sync {
    /// Validate that the curve satisfies no-arbitrage constraints.
    ///
    /// For discount curves, this verifies forward rate positivity.
    /// For hazard curves, it verifies survival probability consistency.
    fn validate_no_arbitrage(&self, config: &ValidationConfig) -> Result<()>;

    /// Validate monotonicity constraints.
    ///
    /// Ensures discount factors/survival probabilities are monotonically
    /// decreasing with time (in positive rate environments).
    fn validate_monotonicity(&self, config: &ValidationConfig) -> Result<()>;

    /// Validate that all values are within reasonable financial bounds.
    ///
    /// Checks for extreme rates (hyperinflation, deep negative rates)
    /// or non-physical probabilities.
    fn validate_bounds(&self, config: &ValidationConfig) -> Result<()>;

    /// Run all validations defined in this trait.
    fn validate(&self, config: &ValidationConfig) -> Result<()> {
        config.validate()?;
        self.validate_no_arbitrage(config)?;
        self.validate_monotonicity(config)?;
        self.validate_bounds(config)?;
        Ok(())
    }
}

/// Validation for discount curves.
impl CurveValidator for DiscountCurve {
    fn validate_no_arbitrage(&self, config: &ValidationConfig) -> Result<()> {
        if !config.check_arbitrage {
            return Ok(());
        }

        let max_knot_arbi = self.knots().last().copied().unwrap_or(0.0);
        // Include spot and every calibrated knot: a static tenor grid alone
        // omits short curves and can average away violations between pillars.
        let mut points: Vec<f64> = std::iter::once(0.0)
            .chain(self.knots().iter().copied())
            .chain(
                DF_ARBI_POINTS
                    .iter()
                    .copied()
                    .filter(|&time| time < max_knot_arbi),
            )
            .collect();
        points.sort_by(f64::total_cmp);
        points.dedup();

        for segment in points.windows(2) {
            let t1 = segment[0];
            let t2 = segment[1];

            let df1 = self.df(t1)?;
            let df2 = self.df(t2)?;

            // Signed continuously compounded segment forward. Rising discount
            // factors still have to satisfy the configured negative-rate floor.
            // Subtract logarithms to avoid overflow/underflow in df1 / df2.
            if df1.is_finite() && df2.is_finite() && df1 > 0.0 && df2 > 0.0 {
                let fwd_rate = (df1.ln() - df2.ln()) / (t2 - t1);

                // Forward rates should be positive (allowing small negative for technical reasons)
                if fwd_rate < config.min_forward_rate {
                    return Err(Error::Validation(format!(
                        "Negative forward rate {:.4}% between t={} and t={} in {} (limit: {:.2}%)",
                        fwd_rate * 100.0,
                        t1,
                        t2,
                        self.id().as_str(),
                        config.min_forward_rate * 100.0
                    )));
                }

                // Forward rates shouldn't be unreasonably high
                if fwd_rate > config.max_forward_rate {
                    return Err(Error::Validation(format!(
                        "Unreasonably high forward rate {:.2}% between t={} and t={} in {} (limit: {:.2}%)",
                        fwd_rate * 100.0,
                        t1,
                        t2,
                        self.id().as_str(),
                        config.max_forward_rate * 100.0
                    )));
                }
            }
        }

        Ok(())
    }

    fn validate_monotonicity(&self, config: &ValidationConfig) -> Result<()> {
        if !config.check_monotonicity {
            return Ok(());
        }

        // Per-segment monotonicity: rather than a single "skip everything if 3M
        // is negative" heuristic, walk DF_MONO_POINTS and only allow DF to rise
        // (df > prev_df) on segments where the segment's own continuously-
        // compounded forward rate is negative. This correctly handles mixed
        // regimes (e.g., EUR 2017: -0.5% short, +2% long), which the previous
        // single-3M-point check treated as fully relaxed.
        let mut prev_df = 1.0;
        let mut prev_t = 0.0;
        let max_knot = self.knots().last().copied().unwrap_or(0.0);

        for &t in DF_MONO_POINTS {
            if t > max_knot + 0.01 {
                break;
            }
            let df = self.df(t)?;

            // Compute this segment's continuously-compounded forward rate.
            // For t == prev_t (the t=0 point), no segment exists yet.
            let segment_negative = if t > prev_t && prev_df > 0.0 && df > 0.0 {
                let fwd = -(df / prev_df).ln() / (t - prev_t);
                fwd < -config.tolerance
            } else {
                false
            };

            // Allow DF to rise only when (a) caller has opted into negative
            // rates, AND (b) this specific segment's forward rate is genuinely
            // negative. Otherwise enforce monotonic decrease.
            let allow_rise = config.allow_negative_rates && segment_negative;

            if !allow_rise && df > prev_df + config.tolerance {
                return Err(Error::Validation(format!(
                    "Discount factor not monotonically decreasing: DF({})={:.6} > DF(prev)={:.6} in {} \
                    (segment forward rate is non-negative; set allow_negative_rates=true and \
                    ensure the segment forward is genuinely negative if this is intentional)",
                    t,
                    df,
                    prev_df,
                    self.id().as_str()
                )));
            }

            prev_df = df;
            prev_t = t;
        }

        Ok(())
    }

    fn validate_bounds(&self, config: &ValidationConfig) -> Result<()> {
        // Check that discount factors are in (0, max_df]
        // For negative rate environments, DF can exceed 1.0 at short end
        let max_df = if config.allow_negative_rates {
            1.5
        } else {
            1.0
        };

        let max_knot_bounds = self.knots().last().copied().unwrap_or(0.0);

        for &t in DF_BOUNDS_POINTS {
            if t > max_knot_bounds + 0.01 {
                break;
            }
            let df = self.df(t)?;

            if df <= 0.0 {
                return Err(Error::Validation(format!(
                    "Non-positive discount factor {:.6} at t={} in {}",
                    df,
                    t,
                    self.id().as_str()
                )));
            }

            if df > max_df {
                return Err(Error::Validation(format!(
                    "Discount factor {:.6} exceeds {:.1} at t={} in {} (max DF for {} rate environment)",
                    df,
                    max_df,
                    t,
                    self.id().as_str(),
                    if config.allow_negative_rates {
                        "negative"
                    } else {
                        "positive"
                    }
                )));
            }
        }

        for &t in DF_BOUNDS_POINTS {
            if t > max_knot_bounds + 0.01 {
                break;
            }
            let rate = self.zero_rate(t, finstack_quant_core::math::Compounding::Continuous)?;

            // Allow slightly negative rates but not too extreme
            if rate < config.min_forward_rate * 5.0 {
                // e.g. -5% if min_forward is -1%
                return Err(Error::Validation(format!(
                    "Zero rate {:.2}% too negative at t={} in {}",
                    rate * 100.0,
                    t,
                    self.id().as_str()
                )));
            }

            // Cap at reasonable maximum
            if rate > config.max_forward_rate {
                return Err(Error::Validation(format!(
                    "Zero rate {:.2}% too high at t={} in {}",
                    rate * 100.0,
                    t,
                    self.id().as_str()
                )));
            }
        }

        Ok(())
    }
}

/// Validation for forward curves.
impl CurveValidator for ForwardCurve {
    fn validate_no_arbitrage(&self, _config: &ValidationConfig) -> Result<()> {
        if self.df(0.0)? != 1.0 {
            return Err(Error::Validation(format!(
                "Projection curve {} must have unit origin factor",
                self.id()
            )));
        }
        Ok(())
    }

    fn validate_monotonicity(&self, _config: &ValidationConfig) -> Result<()> {
        // Positive projection factors may rise in a negative-rate environment.
        Ok(())
    }

    fn validate_bounds(&self, _config: &ValidationConfig) -> Result<()> {
        // A simple index forward requires contractual dates and accrual. The
        // forward calibration target checks all repriced index observations.
        for &time in self.knots() {
            let factor = self.df(time)?;
            if !factor.is_finite() || factor <= 0.0 {
                return Err(Error::Validation(format!(
                    "Projection factor {factor} at t={time} in {} must be finite and positive",
                    self.id()
                )));
            }
        }
        Ok(())
    }
}

/// Validation for hazard curves.
impl CurveValidator for HazardCurve {
    fn validate_no_arbitrage(&self, config: &ValidationConfig) -> Result<()> {
        for (end, intensity) in self.iter_knots() {
            if !intensity.is_finite() || intensity < 0.0 {
                return Err(Error::Validation(format!(
                    "Invalid annual hazard intensity {intensity} on segment ending at {end} in {}",
                    self.id()
                )));
            }
            if let Some(cap) = config.max_hazard_rate
                && intensity > cap
            {
                return Err(Error::Validation(format!(
                    "Annual hazard intensity {intensity} exceeds cap {cap} on segment ending at {end} in {}",
                    self.id()
                )));
            }
        }
        Ok(())
    }

    fn validate_monotonicity(&self, _config: &ValidationConfig) -> Result<()> {
        // Nonnegative piecewise constant intensities imply nonincreasing survival.
        Ok(())
    }

    fn validate_bounds(&self, _config: &ValidationConfig) -> Result<()> {
        let recovery = self.recovery_rate();
        if !(0.0..=1.0).contains(&recovery) {
            return Err(Error::Validation(format!(
                "Recovery rate {recovery} outside [0, 1] in {}",
                self.id()
            )));
        }
        Ok(())
    }
}

/// Validation for inflation curves.
impl CurveValidator for InflationCurve {
    fn validate_no_arbitrage(&self, config: &ValidationConfig) -> Result<()> {
        if !config.check_arbitrage {
            return Ok(());
        }

        // CPI levels should be positive
        for &t in self.knots() {
            let cpi = self.cpi(t)?;

            if !cpi.is_finite() || cpi <= 0.0 {
                return Err(Error::Validation(format!(
                    "Non-positive CPI level {:.2} at t={} in {}",
                    cpi,
                    t,
                    self.id().as_str()
                )));
            }
        }

        Ok(())
    }

    fn validate_monotonicity(&self, config: &ValidationConfig) -> Result<()> {
        if !config.check_monotonicity {
            return Ok(());
        }

        // CPI doesn't need to be strictly monotonic (deflation is possible)
        // but check for reasonable growth rates
        for &t in self.knots().iter().filter(|&&t| t > 0.0) {
            let annual_inflation = self.inflation_rate(0.0, t)?;

            // Check for extreme deflation (< -10% annual)
            if annual_inflation < config.min_cpi_growth {
                return Err(Error::Validation(format!(
                    "Extreme deflation {:.2}% per year over {} years in {} (limit: {:.2}%)",
                    annual_inflation * 100.0,
                    t,
                    self.id().as_str(),
                    config.min_cpi_growth * 100.0
                )));
            }

            // Check for hyperinflation (> 50% annual)
            if annual_inflation > config.max_cpi_growth {
                return Err(Error::Validation(format!(
                    "Hyperinflation {:.2}% per year over {} years in {} (limit: {:.2}%)",
                    annual_inflation * 100.0,
                    t,
                    self.id().as_str(),
                    config.max_cpi_growth * 100.0
                )));
            }
        }

        Ok(())
    }

    fn validate_bounds(&self, config: &ValidationConfig) -> Result<()> {
        let check_interval = |start, end| {
            let growth = self.inflation_rate(start, end)?;
            if !(config.min_fwd_inflation..=config.max_fwd_inflation).contains(&growth) {
                return Err(Error::Validation(format!(
                    "Forward inflation {:.2}% outside [{:.2}%, {:.2}%] on [{start}, {end}] in {}",
                    growth * 100.0,
                    config.min_fwd_inflation * 100.0,
                    config.max_fwd_inflation * 100.0,
                    self.id()
                )));
            }
            Ok(())
        };
        for segment in self.knots().windows(2) {
            let (start, end) = (segment[0], segment[1]);
            check_interval(start, end)?;
            // Include a complete source-clock year at each end of a long
            // segment. For shorter segments the actual stub is the full scope.
            if end - start > 1.0 {
                check_interval(start, start + 1.0)?;
                check_interval(end - 1.0, end)?;
            }
        }
        Ok(())
    }
}

/// Validation for base correlation curves.
impl CurveValidator for BaseCorrelationCurve {
    fn validate_no_arbitrage(&self, config: &ValidationConfig) -> Result<()> {
        if !config.check_arbitrage {
            return Ok(());
        }

        // Base correlations should be monotonically increasing with detachment
        let detachment_points = self.detachment_points();
        let correlations = self.correlations();

        if detachment_points.len() != correlations.len() {
            return Err(Error::Validation(format!(
                "Detachment points and correlations length mismatch in {}",
                self.id().as_str()
            )));
        }

        for i in 1..correlations.len() {
            if correlations[i] < correlations[i - 1] - config.tolerance {
                return Err(Error::Validation(format!(
                    "Base correlation not monotonically increasing: corr({:.1}%)={:.2}% < corr({:.1}%)={:.2}% in {}",
                    detachment_points[i],
                    correlations[i] * 100.0,
                    detachment_points[i - 1],
                    correlations[i - 1] * 100.0,
                    self.id().as_str()
                )));
            }
        }

        Ok(())
    }

    fn validate_monotonicity(&self, _config: &ValidationConfig) -> Result<()> {
        // Already checked in validate_no_arbitrage
        Ok(())
    }

    fn validate_bounds(&self, _config: &ValidationConfig) -> Result<()> {
        // Correlations must be in [0, 1]
        for (detach, corr) in self
            .detachment_points()
            .iter()
            .zip(self.correlations().iter())
        {
            if *corr < 0.0 || *corr > 1.0 {
                return Err(Error::Validation(format!(
                    "Base correlation {:.2}% at {:.1}% detachment outside [0, 100%] range in {}",
                    corr * 100.0,
                    detach,
                    self.id().as_str()
                )));
            }
        }

        Ok(())
    }
}
