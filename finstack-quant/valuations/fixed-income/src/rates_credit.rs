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
    ///   integrated-hazard targets and sets the recovery to zero.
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
        targets
            .integrated_hazards
            .fill(raised * (horizon / config.steps as f64));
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

/// Fractional recovery of eligible par paid at default. The inputs are
/// interval exponents before rounding discount and survival probabilities.
pub(crate) fn recovery_pv(
    log_discount: f64,
    integrated: f64,
    par: f64,
    fraction: f64,
) -> Result<f64> {
    use finstack_quant_core::math::scaled::ScaledFloat;
    if !log_discount.is_finite()
        || !integrated.is_finite()
        || integrated < 0.0
        || !par.is_finite()
        || par < 0.0
        || !(0.0..=1.0).contains(&fraction)
    {
        return Err(Error::Validation(
            "invalid local recovery exposure, fraction or interval terms".into(),
        ));
    }
    if integrated == 0.0 || par == 0.0 || fraction == 0.0 {
        return Ok(0.0);
    }
    let total = integrated - log_discount;
    let base = ScaledFloat::new(par)
        .mul_scaled(ScaledFloat::new(fraction))
        .mul_scaled(ScaledFloat::new(integrated));
    if total == 0.0 {
        return base.checked_value();
    }
    if total < -700.0 {
        // The exponential term dominates the subtraction by over 300 orders.
        let log_pv = par.ln() + fraction.ln() + integrated.ln() - (-total).ln() - total;
        let pv = log_pv.exp();
        if pv.is_finite() && pv > 0.0 {
            return Ok(pv);
        }
        return Err(Error::Computation(
            "local recovery is outside binary64 range".into(),
        ));
    }
    let denominator = ScaledFloat::new(integrated).add_scaled(ScaledFloat::new(-log_discount));
    base.mul_scaled(ScaledFloat::new(-(-total).exp_m1()))
        .div_scaled(denominator)
        .checked_value()
}

pub(crate) struct DailyGridLayout {
    pub(crate) span_days: usize,
    pub(crate) substeps_per_day: usize,
    pub(crate) steps: usize,
    pub(crate) horizon: f64,
}

/// Compute the grid layout for an explicit number of subdivisions per civil day.
///
/// # Arguments
///
/// * `origin` - Valuation or settlement date represented by model time zero.
/// * `horizon_date` - Final date represented by the last lattice node.
/// * `substeps_per_day` - Positive explicit number `m` of equal intervals inside
///   each civil day.
///
/// # Errors
///
/// Returns [`Error::Validation`] when `substeps_per_day` is zero, the date
/// range is non-positive, or the total interval count overflows.
#[cfg(test)]
pub(crate) fn daily_grid_layout_with_substeps(
    origin: Date,
    horizon_date: Date,
    substeps_per_day: usize,
) -> Result<DailyGridLayout> {
    if substeps_per_day == 0 {
        return Err(Error::Validation(
            "rates-credit grid requires at least one subdivision per civil day".to_string(),
        ));
    }
    let span_days_raw = (horizon_date - origin).whole_days();
    if span_days_raw <= 0 {
        return Err(Error::Validation(format!(
            "rates-credit horizon date {horizon_date} must be after origin {origin}"
        )));
    }
    let span_days = usize::try_from(span_days_raw).map_err(|_| {
        Error::Validation("rates-credit horizon exceeds supported grid size".to_string())
    })?;
    let steps = span_days
        .checked_mul(substeps_per_day)
        .ok_or_else(|| Error::Validation("rates-credit grid step count overflow".to_string()))?;
    let horizon = span_days_raw as f64 / 365.0;
    Ok(DailyGridLayout {
        span_days,
        substeps_per_day,
        steps,
        horizon,
    })
}

/// Build conditional targets on an ACT/365F dated grid with explicit
/// subdivisions `m` per civil day.
///
/// Every civil day `k` from `origin` through `horizon_date` lands exactly on
/// node `k * m`, with horizon `d / 365` and width `(d / 365) / (d * m)`.
///
/// # Arguments
///
/// * `discount` - Risk-free discount curve evaluated on its own native clock.
/// * `hazard` - Issuer hazard curve evaluated on its own native clock.
/// * `origin` - Valuation or settlement date represented by model time zero.
/// * `horizon_date` - Final date represented by the last lattice node.
/// * `substeps_per_day` - Positive explicit number `m` of equal subdivisions
///   per civil day.
///
/// # Errors
///
/// Returns [`Error::Validation`] when `substeps_per_day` is zero, the date
/// range is non-positive, the grid overflows, or any curve target is invalid.
#[cfg(test)]
pub(crate) fn build_subdaily_rates_credit_targets(
    discount: &dyn Discounting,
    hazard: &HazardCurve,
    origin: Date,
    horizon_date: Date,
    substeps_per_day: usize,
) -> Result<RatesCreditCalibrationTargets> {
    let layout = daily_grid_layout_with_substeps(origin, horizon_date, substeps_per_day)?;
    build_rates_credit_targets(
        discount,
        hazard,
        origin,
        horizon_date,
        layout.horizon,
        layout.steps,
    )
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
/// * `hazard` - Issuer hazard curve used to produce local integrated hazards
///   and the recovery-rate assumption.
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

/// Build conditional discounts and local integrated hazards on a uniform grid.
///
/// Each grid coordinate is mapped to the same fractional calendar position
/// between `origin` and `horizon_date`. Within a day, discount factors are
/// log-linearly interpolated and the day's integrated hazard is allocated
/// proportionally. Whole-day hazard spans integrate on the native curve.
///
/// # Arguments
///
/// * `discount` - Risk-free discount curve used to produce conditional
///   `DF(origin, date)` targets.
/// * `hazard` - Issuer hazard curve used to produce local integrated hazards
///   and the recovery-rate assumption.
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

    let nodes = steps
        .checked_add(1)
        .ok_or_else(|| Error::Validation("rates-credit grid step count overflow".to_string()))?;
    let mut discount_factors = Vec::with_capacity(nodes);
    let mut integrated_hazards = Vec::with_capacity(steps);

    let disc_dc = discount.day_count();
    let disc_ctx = discount.day_count_context();
    let disc_source_base = discount.source_base_date();
    let disc_source_offset =
        disc_dc.signed_year_fraction(disc_source_base, discount.base_date(), disc_ctx)?;
    let anchor_df = discount.df_on_date(origin)?;
    validate_positive_target("discount factor", anchor_df)?;
    let disc_coord = |date: Date| -> Result<f64> {
        disc_dc.signed_year_fraction(disc_source_base, date, disc_ctx)
    };

    let haz_dc = hazard.day_count();
    let haz_ctx = hazard.day_count_context();
    let haz_source_base = hazard.source_base_date();
    let haz_coord =
        |date: Date| -> Result<f64> { haz_dc.signed_year_fraction(haz_source_base, date, haz_ctx) };

    let mut prev_h_coord = haz_coord(origin)?;
    let mut cached_disc_bracket: Option<(Date, f64, f64)> = None;
    let mut cached_haz_bracket: Option<(Date, f64, f64)> = None;
    let mut cached_whole_df: Option<(Date, f64)> = Some((origin, 1.0));
    discount_factors.push(1.0);

    for step in 1..=steps {
        // Integer division keeps actual calendar dates exactly on their nodes.
        let position = step as u128 * span_days as u128;
        let denominator = steps as u128;
        let lower = origin + Duration::days((position / denominator) as i64);
        let fraction = (position % denominator) as usize;
        let weight = fraction as f64 / steps as f64;

        // Native-clock fractional-day coordinate mapping for hazard intensity.
        let curr_h_coord = if fraction == 0 {
            haz_coord(lower)?
        } else {
            let (h_left, h_right) = match cached_haz_bracket {
                Some((cached_lower, left, right)) if cached_lower == lower => (left, right),
                _ => {
                    let upper = lower.next_day().ok_or_else(|| {
                        Error::Validation("rates-credit hazard date bracket overflow".to_string())
                    })?;
                    let left = haz_coord(lower)?;
                    let right = haz_coord(upper)?;
                    if right < left {
                        return Err(Error::Validation(format!(
                            "hazard curve clock decreases over [{lower}, {upper}]"
                        )));
                    }
                    cached_haz_bracket = Some((lower, left, right));
                    (left, right)
                }
            };
            h_left + weight * (h_right - h_left)
        };
        if curr_h_coord < prev_h_coord {
            return Err(Error::Validation(format!(
                "hazard curve clock decreases at step {step}"
            )));
        }
        let integrated = hazard.integrated_hazard_on_source(prev_h_coord, curr_h_coord)?;
        if !integrated.is_finite() || integrated < 0.0 {
            return Err(Error::Validation(format!(
                "rates-credit hazard target for interval {} is not representable",
                step - 1
            )));
        }
        integrated_hazards.push(integrated);
        prev_h_coord = curr_h_coord;

        // Native-clock fractional-day coordinate mapping for discount factors.
        let df = if fraction == 0 {
            match cached_whole_df {
                Some((cached_date, cached_val)) if cached_date == lower => cached_val,
                _ => {
                    let val = discount.df_between_dates(origin, lower)?;
                    cached_whole_df = Some((lower, val));
                    val
                }
            }
        } else {
            let (d_left, d_right) = match cached_disc_bracket {
                Some((cached_lower, left, right)) if cached_lower == lower => (left, right),
                _ => {
                    let upper = lower.next_day().ok_or_else(|| {
                        Error::Validation("rates-credit discount date bracket overflow".to_string())
                    })?;
                    let left = disc_coord(lower)?;
                    let right = disc_coord(upper)?;
                    if right < left {
                        return Err(Error::Validation(format!(
                            "discount curve clock decreases over [{lower}, {upper}]"
                        )));
                    }
                    cached_disc_bracket = Some((lower, left, right));
                    (left, right)
                }
            };
            let mapped = d_left + weight * (d_right - d_left);
            let abs_df = discount.df(mapped - disc_source_offset)?;
            validate_positive_target("discount factor", abs_df)?;
            abs_df / anchor_df
        };
        validate_positive_target("discount factor", df)?;
        discount_factors.push(df);
    }

    Ok(RatesCreditCalibrationTargets {
        times: (0..=steps)
            .map(|step| horizon * (step as f64 / steps as f64))
            .collect(),
        discount_factors,
        integrated_hazards,
        recovery_rate: hazard.recovery_rate(),
    })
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
        // One ACT/365F year at 4% continuous and 3% constant intensity.
        assert!((targets.discount_factors[4] - 0.960_789_439_152_323_2).abs() < 1e-12);
        for integrated in targets.integrated_hazards {
            assert!((integrated - 0.0075).abs() < 1e-12);
        }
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
        for integrated in subdaily.integrated_hazards {
            // Half an ACT/365F day at 3% continuous intensity.
            assert!((integrated - 0.000_041_095_890_410_958_904).abs() < 1e-18);
        }
    }

    #[test]
    fn prepares_local_targets_after_the_unconditional_survival_has_underflowed() {
        use finstack_quant_core::dates::DayCount;
        let base = date!(2025 - 01 - 01);
        let origin = date!(2026 - 01 - 01);
        let end = date!(2027 - 01 - 01);
        let discount =
            DiscountCurve::flat("USD-OIS", base, 0.02, DayCount::Act365F).expect("discount curve");
        let hazard = HazardCurve::builder("ACME-HZD")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.4)
            .knots([(1.0, 1000.0), (2.0, 0.02)])
            .build()
            .expect("hazard curve");
        let targets = build_rates_credit_targets(&discount, &hazard, origin, end, 1.0, 1)
            .expect("conditional targets");
        assert_eq!(targets.integrated_hazards, vec![0.02]);
    }

    #[test]
    fn continuous_recovery_weight_matches_closed_form_and_stable_limits() {
        assert!(recovery_pv(0.0, 0.0, 1.0, 1.1).is_err());
        assert!(recovery_pv(0.0, 0.0, -1.0, 0.1).is_err());
        assert_eq!(recovery_pv(0.0, 1e-20, 1e20, 1.0).unwrap(), 1.0);
        // Offline continuous recovery integral, one quarter at 1.5%
        // hazard and rates of -1.5% (removable singularity) and 4%.

        let at_limit = recovery_pv(0.00375, 0.00375, 1.0, 1.0).expect("weight");
        assert!((at_limit - 0.00375).abs() < 1e-12);
        assert_eq!(recovery_pv(-0.01, 0.0, 1.0, 1.0).expect("zero hazard"), 0.0);
        let positive = recovery_pv(-0.01, 0.00375, 1.0, 1.0).expect("weight");
        assert!((positive - 0.003_724_336_508_988).abs() < 1e-12);
    }

    #[test]
    fn fractional_day_uses_native_linear_df_and_half_day_intensity() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::math::interp::InterpStyle;

        // Record 05 independent review evidence:
        // From 2024-02-28 to 2024-03-02 with m = 2 subdivisions per day -> 6 intervals,
        // whole-date indices 0, 2, 4, 6 and horizon 3/365.
        let origin = date!(2024 - 02 - 28);
        let end = date!(2024 - 03 - 02);
        // Linear DF from 1.02 at origin (2024-02-28) to 1.00 at day 1 (2024-02-29),
        // anchored at 2024-02-27 with DF = 1.0 so conditioning uses the real
        // DiscountCurve builder and tests base_date < origin.
        let t_day = 1.0 / 360.0;
        let discount = DiscountCurve::builder("USD-LIN")
            .base_date(date!(2024 - 02 - 27))
            .day_count(DayCount::Act360)
            .interp(InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .knots([
                (0.0, 1.0),
                (t_day, 1.02),
                (2.0 * t_day, 1.00),
                (4.0 * t_day, 0.96),
            ])
            .build()
            .expect("linear discount curve");

        // Half-day intensity jump on ACT/360: 0.01 for first half day, 0.03 for second half day.
        let hazard = HazardCurve::builder("ACME-HALF")
            .base_date(origin)
            .day_count(DayCount::Act360)
            .recovery_rate(0.4)
            .knots([
                (0.5 / 360.0, 0.01),
                (1.0 / 360.0, 0.03),
                (3.0 / 360.0, 0.03),
            ])
            .build()
            .expect("half-day hazard curve");

        let targets = build_subdaily_rates_credit_targets(&discount, &hazard, origin, end, 2)
            .expect("subdaily native-clock targets");
        assert_eq!(targets.times.len(), 7);
        assert!((targets.times[6] - 3.0 / 365.0).abs() < 1e-15);
        // Midpoint of Linear DF(1.02, 1.00) relative to anchor 1.02 is 1.01 / 1.02,
        // NOT log-interpolated 0.99014754297667.
        assert!(
            (targets.discount_factors[1] - 1.01 / 1.02).abs() < 1e-14,
            "got {}, expected {}",
            targets.discount_factors[1],
            1.01 / 1.02
        );
        // First half-day local hazard is 0.01 / 720, second half-day is 0.03 / 720.
        assert!(
            (targets.integrated_hazards[0] - 0.01 / 720.0).abs() < 1e-15,
            "got {}, expected {}",
            targets.integrated_hazards[0],
            0.01 / 720.0
        );
        assert!(
            (targets.integrated_hazards[1] - 0.03 / 720.0).abs() < 1e-15,
            "got {}, expected {}",
            targets.integrated_hazards[1],
            0.03 / 720.0
        );

        // With m = 4 subdivisions per day, first-quarter local hazard is 0.01 / 1440.
        let quarter = build_subdaily_rates_credit_targets(&discount, &hazard, origin, end, 4)
            .expect("quarter-day targets");
        assert_eq!(quarter.times.len(), 13);
        assert!(
            (quarter.integrated_hazards[0] - 0.01 / 1440.0).abs() < 1e-15,
            "got {}, expected {}",
            quarter.integrated_hazards[0],
            0.01 / 1440.0
        );
        assert!(daily_grid_layout_with_substeps(origin, end, 0).is_err());
    }
}
