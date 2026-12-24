//! Date-origin-safe calibration inputs for the shared rates-credit lattice.
//!
//! Discount and hazard curves may have different base dates and day-count
//! conventions. The lattice must therefore receive conditional market targets
//! evaluated on calendar dates, rather than applying one elapsed-time scalar to
//! both curves. This module owns that conversion for every valuation caller.

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::capture::TreeDataset;
use finstack_quant_models::trees::two_factor_rates_credit::{
    RatesCreditCalibrationTargets, RatesCreditConfig,
};
use time::Duration;

/// Meaning of the second factor of the rates-credit lattice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CreditFactor {
    /// Default intensity fitted to the hazard curve, with its recovery. It values
    /// an instrument from its curves.
    Default,
    /// Movement of the instrument's own spread around its OAS, with no default.
    ///
    /// An OAS is the whole spread over the risk-free curve, so every promised
    /// payment is made and default losses are not charged again. A default
    /// intensity `h` with recovery `R` costs a holder about `(1 - R) * h` a year,
    /// so the spread moves by `1 - R` times `hazard_sigma`.
    Spread,
}

impl CreditFactor {
    /// Set a lattice up for this use of its second factor.
    ///
    /// The lattice cannot carry a factor below zero. A spread can fall below its
    /// OAS by any amount, so [`Self::Spread`] raises the factor until its lowest
    /// node is zero, and the caller lowers the spread on the short rate to match.
    ///
    /// # Arguments
    ///
    /// * `config` - Lattice settings; [`Self::Spread`] turns the hazard volatility
    ///   into the spread's.
    /// * `targets` - Curve targets of the lattice; [`Self::Spread`] replaces the
    ///   survival targets and sets the recovery to zero.
    ///
    /// # Returns
    ///
    /// The part of the OAS that the factor carries, as a continuously compounded
    /// decimal rate. Zero for [`Self::Default`].
    pub(crate) fn configure(
        self,
        config: &mut RatesCreditConfig,
        targets: &mut RatesCreditCalibrationTargets,
    ) -> f64 {
        if self == Self::Default {
            return 0.0;
        }
        config.hazard_vol *= 1.0 - targets.recovery_rate.clamp(0.0, 1.0);
        targets.recovery_rate = 0.0;
        // The lowest node lies `steps` down moves of `vol * sqrt(dt)` below the
        // start.
        let horizon = targets.times.last().copied().unwrap_or(0.0);
        let raised = config.hazard_vol * (config.steps as f64 * horizon).sqrt();
        for (target, time) in targets
            .survival_probabilities
            .iter_mut()
            .zip(&targets.times)
        {
            *target = (-raised * time).exp();
        }
        raised
    }
}

/// Report a lattice priced under [`CreditFactor::Spread`] without default terms.
///
/// The interval factor of the spread moves into each node's discount factor.
///
/// # Arguments
///
/// * `tree` - Captured lattice whose second factor is a spread.
/// * `rate_spread_factor` - One-step discount factor of the spread on a node's
///   short rate, given that rate, when the captured factors leave it out; one
///   when they contain it.
pub(crate) fn report_spread_factor(
    tree: &mut TreeDataset,
    rate_spread_factor: impl Fn(Option<f64>) -> Option<f64>,
) {
    for node in &mut tree.nodes {
        let spread_factor = node.survival_probability.take();
        node.discount_factor = node
            .discount_factor
            .zip(spread_factor)
            .zip(rate_spread_factor(node.short_rate))
            .map(|((rate, spread), on_rate)| rate * spread * on_rate);
        (node.hazard_rate, node.recovery) = (None, None);
    }
}

/// Exact discounted default-probability weight for one constant-forward step.
///
/// If `discount = exp(-(r + s) * dt)` and `survival = exp(-lambda * dt)`,
/// this returns
/// `lambda * (1 - exp(-(r + s + lambda) * dt)) / (r + s + lambda)`.
/// Expressing the calculation in terms of interval factors makes the result
/// independent of the curve day-count convention and gives deterministic and
/// sampled hazard pricing one recovery convention.
///
/// # Arguments
///
/// * `discount` - Conditional risk-free-plus-OAS discount factor over the
///   interval, strictly positive and finite.
/// * `survival` - Conditional survival probability over the interval, in
///   `(0, 1]`.
///
/// # Errors
///
/// Returns [`Error::Validation`] for an invalid factor.
pub(crate) fn continuous_frp_weight(discount: f64, survival: f64) -> Result<f64> {
    if !discount.is_finite() || discount <= 0.0 {
        return Err(Error::Validation(format!(
            "FRP interval discount factor must be positive and finite, got {discount}"
        )));
    }
    if !survival.is_finite() || survival <= 0.0 || survival > 1.0 + 1.0e-12 {
        return Err(Error::Validation(format!(
            "FRP interval survival probability must be in (0, 1], got {survival}"
        )));
    }
    let survival = survival.min(1.0);
    let integrated_hazard = -survival.ln();
    Ok(frp_from_integrated_hazard(discount.ln(), integrated_hazard))
}

/// Within-interval recovery weight from the owner's local integrated intensity.
///
/// # Arguments
///
/// * `log_discount` - Natural logarithm of the risk-free-plus-OAS relative discount factor.
/// * `integrated_hazard` - Nonnegative integrated intensity over this same interval.
#[inline]
pub(crate) fn frp_from_integrated_hazard(log_discount: f64, integrated_hazard: f64) -> f64 {
    if integrated_hazard == 0.0 {
        return 0.0;
    }
    let total_exponent = integrated_hazard - log_discount;
    let abs_x = total_exponent.abs();
    let exponential_average = if abs_x < 1.0e-8 {
        1.0 - 0.5 * total_exponent + total_exponent * total_exponent / 6.0
    } else if abs_x < 5.0e-3 {
        // Remainder |x|^6 / 5040 <= 3.1e-18 < f64::EPSILON for |x| < 5e-3.
        1.0 + total_exponent
            * (-0.5
                + total_exponent
                    * (1.0 / 6.0
                        + total_exponent
                            * (-1.0 / 24.0
                                + total_exponent * (1.0 / 120.0 - total_exponent / 720.0))))
    } else {
        -(-total_exponent).exp_m1() / total_exponent
    };
    integrated_hazard * exponential_average
}

/// Build conditional targets on the canonical ACT/365F bond exercise grid.
///
/// Every calendar day from `origin` through `horizon_date` is represented. If
/// `minimum_steps` requests a finer grid, one integer number of equal substeps
/// is placed inside every day so that calendar dates remain exact nodes.
///
/// # Arguments
///
/// * `discount` - Risk-free discount curve used to produce conditional
///   `DF(origin, date)` targets.
/// * `hazard` - Issuer hazard curve used to produce conditional survival
///   targets and the recovery-rate assumption.
/// * `origin` - Valuation or settlement date represented by model time zero.
/// * `horizon_date` - Final adjusted bond payment date represented by the last
///   grid node.
/// * `minimum_steps` - Requested minimum grid resolution. Values below one
///   step per calendar day still produce a daily grid.
///
/// # Errors
///
/// Returns [`Error::Validation`] when the date range is empty, the requested
/// step count is zero, the resulting grid overflows, or a curve target is not
/// positive and finite.
pub(crate) struct DailyGridLayout {
    pub(crate) span_days: usize,
    pub(crate) substeps_per_day: usize,
    pub(crate) steps: usize,
    pub(crate) horizon: f64,
}

pub(crate) fn daily_grid_layout(
    origin: Date,
    horizon_date: Date,
    minimum_steps: usize,
) -> Result<DailyGridLayout> {
    if minimum_steps == 0 {
        return Err(Error::Validation(
            "rates-credit calibration requires at least one requested step".to_string(),
        ));
    }
    let span_days_raw = (horizon_date - origin).whole_days();
    if span_days_raw <= 0 {
        return Err(Error::Validation(format!(
            "rates-credit bond horizon date {horizon_date} must be after origin {origin}"
        )));
    }
    let span_days = usize::try_from(span_days_raw).map_err(|_| {
        Error::Validation("rates-credit bond horizon exceeds supported grid size".to_string())
    })?;
    let substeps_per_day = minimum_steps.div_ceil(span_days).max(1);
    let steps = span_days.checked_mul(substeps_per_day).ok_or_else(|| {
        Error::Validation("rates-credit bond grid step count overflow".to_string())
    })?;
    let horizon = span_days_raw as f64 / 365.0;
    Ok(DailyGridLayout {
        span_days,
        substeps_per_day,
        steps,
        horizon,
    })
}

pub(crate) fn build_daily_bond_rates_credit_targets(
    discount: &dyn Discounting,
    hazard: &HazardCurve,
    origin: Date,
    horizon_date: Date,
    minimum_steps: usize,
) -> Result<RatesCreditCalibrationTargets> {
    let layout = daily_grid_layout(origin, horizon_date, minimum_steps)?;
    build_rates_credit_targets(
        discount,
        hazard,
        origin,
        horizon_date,
        layout.horizon,
        layout.steps,
    )
}

/// Build conditional discount and survival targets on a uniform model grid.
///
/// Each grid coordinate is mapped to the same fractional calendar position
/// between `origin` and `horizon_date`. Values between whole dates are
/// log-linearly interpolated. This keeps the two curves on one calendar axis
/// while allowing each curve to apply its own base date and day count.
///
/// # Arguments
///
/// * `discount` - Risk-free discount curve used to produce conditional
///   `DF(origin, date)` targets.
/// * `hazard` - Issuer hazard curve used to produce conditional survival
///   targets and the recovery-rate assumption.
/// * `origin` - Valuation or settlement date represented by model time zero.
/// * `horizon_date` - Calendar date represented by the final lattice step.
/// * `horizon` - Positive model year fraction from `origin` to
///   `horizon_date`, on the consuming valuator's time basis.
/// * `steps` - Positive number of uniform lattice intervals.
///
/// # Errors
///
/// Returns [`Error::Validation`] when the grid is empty or reversed, or when
/// the discount curve gives a non-positive or non-finite factor or local hazard integration fails.
pub(crate) fn build_rates_credit_targets(
    discount: &dyn Discounting,
    hazard: &HazardCurve,
    origin: Date,
    horizon_date: Date,
    horizon: f64,
    steps: usize,
) -> Result<RatesCreditCalibrationTargets> {
    if steps == 0 {
        return Err(Error::Validation(
            "rates-credit calibration requires at least one step".to_string(),
        ));
    }
    if !horizon.is_finite() || horizon <= 0.0 {
        return Err(Error::Validation(format!(
            "rates-credit calibration horizon must be positive and finite, got {horizon}"
        )));
    }
    let span_days = (horizon_date - origin).whole_days();
    if span_days <= 0 {
        return Err(Error::Validation(format!(
            "rates-credit calibration horizon date {horizon_date} must be after origin {origin}"
        )));
    }

    let mut dates = Vec::with_capacity(2 * (steps + 1));
    let mut brackets = Vec::with_capacity(steps + 1);
    for step in 0..=steps {
        let position = step as f64 * span_days as f64 / steps as f64;
        let lower_days = position.floor() as i64;
        let upper_days = position.ceil() as i64;
        let lower = origin + Duration::days(lower_days);
        let upper = origin + Duration::days(upper_days);
        let weight = position - lower_days as f64;
        let lower_index = dates.len();
        dates.push(lower);
        let upper_index = if upper == lower {
            lower_index
        } else {
            let idx = dates.len();
            dates.push(upper);
            idx
        };
        brackets.push((lower_index, upper_index, weight));
    }

    let mut discount_factors = Vec::with_capacity(steps + 1);
    let mut survival_probabilities = Vec::with_capacity(steps + 1);
    let mut cached_lower: Option<(Date, f64, f64)> = None;
    let mut cached_upper: Option<(Date, f64, f64)> = None;
    let mut cached_daily_hazard: Option<(Date, Date, f64)> = None;
    for &(lower_index, upper_index, weight) in &brackets {
        let lower_date = dates[lower_index];
        let (lower_df, lower_hazard) = if let Some((d, df, h)) = cached_lower
            && d == lower_date
        {
            (df, h)
        } else if let Some((d, df, h)) = cached_upper
            && d == lower_date
        {
            (df, h)
        } else {
            let df = discount.df_between_dates(origin, lower_date)?;
            validate_positive_target("discount factor", df)?;
            let h = hazard.integrated_hazard_between_dates(origin, lower_date)?;
            (df, h)
        };
        cached_lower = Some((lower_date, lower_df, lower_hazard));

        if upper_index == lower_index {
            discount_factors.push(lower_df);
            survival_probabilities.push((-lower_hazard).exp());
        } else {
            let upper_date = dates[upper_index];
            let upper_df = if let Some((d, df, _)) = cached_upper
                && d == upper_date
            {
                df
            } else {
                let df = discount.df_between_dates(origin, upper_date)?;
                validate_positive_target("discount factor", df)?;
                df
            };
            let daily_hazard = if let Some((l, u, h)) = cached_daily_hazard
                && l == lower_date
                && u == upper_date
            {
                h
            } else {
                let h = hazard.integrated_hazard_between_dates(lower_date, upper_date)?;
                cached_daily_hazard = Some((lower_date, upper_date, h));
                h
            };
            cached_upper = Some((upper_date, upper_df, lower_hazard + daily_hazard));
            discount_factors.push(log_interpolate(lower_df, upper_df, weight));
            survival_probabilities.push((-(lower_hazard + weight * daily_hazard)).exp());
        }
    }

    // Pin the origin exactly. Besides being the financial definition of a
    // conditional target, this avoids harmless floating-point noise from a
    // curve implementation leaking into the calibration validator.
    discount_factors[0] = 1.0;
    survival_probabilities[0] = 1.0;

    Ok(RatesCreditCalibrationTargets {
        times: (0..=steps)
            .map(|step| step as f64 * horizon / steps as f64)
            .collect(),
        discount_factors,
        survival_probabilities,
        recovery_rate: hazard.recovery_rate(),
    })
}

#[inline]
fn log_interpolate(lower: f64, upper: f64, weight: f64) -> f64 {
    ((1.0 - weight) * lower.ln() + weight * upper.ln()).exp()
}

fn validate_positive_target(label: &str, value: f64) -> Result<()> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(Error::Validation(format!(
            "rates-credit {label} must be positive and finite, got {value}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use time::macros::date;

    #[test]
    fn targets_are_conditional_on_the_requested_origin() {
        let curve_base = date!(2024 - 01 - 01);
        let origin = date!(2025 - 01 - 01);
        let end = date!(2026 - 01 - 01);
        let discount = DiscountCurve::flat(
            "USD-OIS",
            curve_base,
            0.04,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("discount curve");
        let hazard = HazardCurve::flat(
            "ACME-HZD",
            curve_base,
            0.03,
            0.4,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("hazard curve");

        let targets =
            build_rates_credit_targets(&discount, &hazard, origin, end, 1.0, 4).expect("targets");

        assert_eq!(targets.discount_factors[0], 1.0);
        assert_eq!(targets.survival_probabilities[0], 1.0);
        // One ACT/365F year at 4% continuous and 3% constant intensity.
        assert!((targets.discount_factors[4] - 0.960_789_439_152_323_2).abs() < 1e-12);
        assert!((targets.survival_probabilities[4] - 0.970_445_533_548_508_2).abs() < 1e-12);
        assert_eq!(targets.recovery_rate, 0.4);
    }

    #[test]
    fn bond_grid_contains_every_calendar_day_and_rounds_resolution_up() {
        let origin = date!(2024 - 02 - 28);
        let end = date!(2024 - 03 - 02);
        let discount = DiscountCurve::flat(
            "USD-OIS",
            origin,
            0.04,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("discount curve");
        let hazard = HazardCurve::flat(
            "ACME-HZD",
            origin,
            0.03,
            0.4,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("hazard curve");

        let daily = build_daily_bond_rates_credit_targets(&discount, &hazard, origin, end, 2)
            .expect("daily targets");
        assert_eq!(daily.times.len(), 4);
        assert!((daily.times[3] - 0.008_219_178_082_191_78).abs() < 1.0e-15);

        let subdaily = build_daily_bond_rates_credit_targets(&discount, &hazard, origin, end, 4)
            .expect("subdaily targets");
        // ceil(4 / 3) = two steps per day, hence six intervals.
        assert_eq!(subdaily.times.len(), 7);
        assert!((subdaily.times[2] - 0.002_739_726_027_397_26).abs() < 1.0e-15);
    }

    #[test]
    fn continuous_recovery_weight_matches_closed_form_and_stable_limits() {
        // Offline continuous recovery integral, one quarter at 1.5%
        // hazard and rates of -1.5% (removable singularity) and 4%.
        let survival = 0.996_257_022_469_171;
        let at_limit = continuous_frp_weight(1.003_757_040_047_308_4, survival).expect("weight");
        assert!((at_limit - 0.00375).abs() < 1e-12);
        assert_eq!(continuous_frp_weight(0.99, 1.0).expect("zero hazard"), 0.0);
        let positive = continuous_frp_weight(0.990_049_833_749_168_1, survival).expect("weight");
        assert!((positive - 0.003_724_336_508_988).abs() < 1e-12);
    }
}
