//! Bermudan swaption-specific risk metrics.
//!
//! Provides bump-and-revalue Greeks and exercise analytics for Bermudan swaptions
//! using Hull-White tree pricing.
//!
//! # Metrics
//!
//! - **Delta**: Parallel rate sensitivity (bump discount curve)
//! - **DV01**: The same sensitivity per basis point
//! - **Vega**: Volatility sensitivity (bump HW sigma)
//! - **Gamma**: Second-order rate sensitivity
//! - **Exercise Probabilities**: Risk-neutral exercise distribution
//!
//! # Methodology
//!
//! Since Bermudan swaptions use numerical pricing (tree-based), Greeks are
//! computed via bump-and-revalue:
//!
//! ```text
//! Delta = (V(r+dr) - V(r-dr)) / (2*dr)
//! Gamma = (V(r+dr) - 2*V(r) + V(r-dr)) / (dr^2)
//! Vega = (V(σ+dσ) - V(σ-dσ)) / (2*dσ) * 0.01
//! ```
//!
//! Delta uses the resolved `rate_bump_bp` (default 1bp); the HW σ vega uses
//! the absolute [`HW_SIGMA_BUMP`](crate::HW_SIGMA_BUMP)
//! step shared with cap/floor `HwSigmaVega`.

use crate::swaption::BermudanSwaption;
use crate::swaption::pricing::BermudanSwaptionTreeValuator;
use finstack_quant_core::Result;
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Default bump size for the second-order (gamma) rate shift (10 basis points).
///
/// Gamma divides by `bump²`; with a ±1bp bump on a recalibrated 50-step tree
/// the exercise-boundary/discretization noise is divided by 1e-8 and dominates
/// the estimate. A 10bp bump trades a small O(bump²) truncation error for a
/// 100× reduction in noise amplification.
pub(crate) const DEFAULT_GAMMA_BUMP_BP: f64 = 10.0;

/// Validates Hull–White parameters used by Bermudan Greek calculators.
///
/// In release builds, invalid parameters must not be silently accepted: tree
/// calibration and finite-difference vega can otherwise produce NaNs or garbage.
fn validate_hw_greek_params(kappa: f64, sigma: f64) -> Result<()> {
    if !sigma.is_finite() || sigma < 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Hull-White volatility (sigma) must be non-negative and finite for Bermudan Greeks"
                .into(),
        ));
    }
    if !kappa.is_finite() || kappa < 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Hull-White mean reversion (kappa) must be non-negative and finite for Bermudan Greeks"
                .into(),
        ));
    }
    Ok(())
}

/// Hull-White parameters shared by the Bermudan bump-and-revalue Greeks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HwGreekParams {
    /// Hull-White mean reversion κ (inverse years).
    pub(crate) kappa: f64,
    /// Hull-White short-rate volatility σ (absolute, annual).
    pub(crate) sigma: f64,
}

impl HwGreekParams {
    fn resolve(swaption: &BermudanSwaption, context: &MetricContext) -> Result<Self> {
        use finstack_quant_valuations_core::instruments::pricing::hw1f_params::resolve_hw1f_params;
        let params = resolve_hw1f_params(
            swaption.get_discount_curve_id().as_str(),
            &swaption.instrument_pricing_overrides.model_config,
            None,
            &format!("BermudanSwaption {}", swaption.id),
            &context.curves,
        )?;
        Ok(Self {
            kappa: params.kappa(),
            sigma: params.get_sigma(0.0)?,
        })
    }
}

/// Price the swaption on the discount curve bumped by `+bump_bp` and `-bump_bp`.
///
/// The Hull-White tree is a single-factor short-rate model that derives all
/// rates from the input discount curve, so only the discount curve is bumped:
/// sensitivity to a separate forward curve (multi-curve basis) is not captured.
fn price_bumped_pair(
    swaption: &BermudanSwaption,
    context: &MetricContext,
    bump_bp: f64,
) -> Result<(f64, f64)> {
    let curve_id = swaption.get_discount_curve_id();
    let mut prices = [0.0; 2];
    for (slot, sign) in prices.iter_mut().zip([1.0, -1.0]) {
        let curves = context
            .curves
            .bump([MarketDataTarget::DiscountCurve(curve_id.clone())
                .into_bump(BumpSpec::parallel_bp(sign * bump_bp))])?;
        *slot = context.reprice_raw(&curves, context.as_of)?;
    }
    Ok((prices[0], prices[1]))
}

/// The two first derivatives share the request's parallel rate bump. Gamma
/// uses a wider, separately configured stencil and never reads this entry.
#[derive(Clone, Copy)]
struct ParallelRateChange {
    difference: f64,
    bump_bp: f64,
}

fn parallel_rate_change(context: &mut MetricContext) -> Result<ParallelRateChange> {
    let bump_bp =
        finstack_quant_valuations_core::metrics::sensitivities::bump_config::resolve(context)?
            .rate_bump_bp;
    if let Some(change) = context.ext::<ParallelRateChange>()
        && change.bump_bp.to_bits() == bump_bp.to_bits()
    {
        return Ok(*change);
    }
    let swaption = context.instrument_as::<BermudanSwaption>()?;
    let (up, down) = price_bumped_pair(swaption, context, bump_bp)?;
    let change = ParallelRateChange {
        difference: up - down,
        bump_bp,
    };
    context.set_ext(change);
    Ok(change)
}

/// Delta calculator for Bermudan swaptions.
///
/// Computes sensitivity to parallel rate shifts via bump-and-revalue, sized by
/// the resolved `rate_bump_bp`.
#[derive(Debug, Clone)]
pub(crate) struct BermudanDeltaCalculator;

impl MetricCalculator for BermudanDeltaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let change = parallel_rate_change(context)?;
        Ok(change.difference / (2.0 * (change.bump_bp / 10000.0)))
    }
}

// Bermudan DV01 Calculator

/// DV01 calculator for Bermudan swaptions.
///
/// Reports the PV change for a one basis point parallel rise in the discount
/// curve, from a central difference sized by the resolved `rate_bump_bp`. The
/// Hull-White parameters are held fixed. This is [`BermudanDeltaCalculator`]
/// expressed per basis point, the unit `dv01` carries on every other rates
/// instrument.
#[derive(Debug, Clone)]
pub(crate) struct BermudanDv01Calculator;

impl MetricCalculator for BermudanDv01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let change = parallel_rate_change(context)?;
        Ok(change.difference / (2.0 * change.bump_bp))
    }
}

// Bermudan Vega Calculator

/// Hull-White σ vega calculator for Bermudan swaptions.
///
/// Shifts the short-rate σ by the absolute
/// [`HW_SIGMA_BUMP`](crate::HW_SIGMA_BUMP) and
/// reports the PV change per 0.01 absolute σ. A forward step replaces the
/// central difference when σ does not exceed the bump.
#[derive(Debug, Clone)]
pub(crate) struct BermudanVegaCalculator;

impl MetricCalculator for BermudanVegaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        use crate::HW_SIGMA_BUMP;
        use finstack_quant_valuations_core::pricer::ModelKey;

        if !matches!(
            context.pricing_model(),
            None | Some(ModelKey::HullWhite1F | ModelKey::MonteCarloHullWhite1F)
        ) {
            return Err(finstack_quant_core::Error::Validation(
                "hw_sigma_vega requires HullWhite1F or MonteCarloHullWhite1F pricing".into(),
            ));
        }

        let swaption = context.instrument_as::<BermudanSwaption>()?;
        let hw = HwGreekParams::resolve(swaption, context)?;

        validate_hw_greek_params(hw.kappa, hw.sigma)?;

        crate::vol_model::hw_sigma_vega_fd(HW_SIGMA_BUMP, hw.sigma >= HW_SIGMA_BUMP, |shift| {
            let mut bumped = swaption.clone();
            bumped
                .instrument_pricing_overrides
                .model_config
                .hw1f_mean_reversion = Some(hw.kappa);
            bumped.instrument_pricing_overrides.model_config.hw1f_sigma = Some(hw.sigma + shift);
            context.reprice_instrument_raw(&bumped, &context.curves, context.as_of)
        })
    }
}

// Bermudan Gamma Calculator

/// Gamma calculator for Bermudan swaptions.
///
/// Computes second-order rate sensitivity via bump-and-revalue.
#[derive(Debug, Clone)]
pub(crate) struct BermudanGammaCalculator {
    /// Rate bump size in basis points
    pub(crate) bump_bp: f64,
}

impl MetricCalculator for BermudanGammaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swaption = context.instrument_as::<BermudanSwaption>()?;

        if swaption.time_to_maturity(context.as_of)? <= 0.0 {
            return Ok(0.0);
        }

        let bump_bp = context
            .get_metric_pricing_overrides()
            .and_then(|o| o.bump_config.rate_bump_bp)
            .unwrap_or(self.bump_bp)
            .abs();
        let bump = bump_bp / 10000.0;
        if bump <= 0.0 {
            return Ok(0.0);
        }

        // Rec 08 / Rec 09 cl. 10: center MUST be a raw reprice, never rounded base_value.
        let base_price = context.reprice_raw(&context.curves, context.as_of)?;
        let (price_up, price_dn) = price_bumped_pair(swaption, context, bump_bp)?;
        Ok((price_up - 2.0 * base_price + price_dn) / (bump * bump))
    }
}

// Exercise Probability

/// Expected exercise time **conditional on exercise**, `E[τ | exercise]`, from
/// the risk-neutral exercise probabilities of a priced tree valuator.
///
/// `E[τ | exercise] = Σ tᵢ·pᵢ / Σ pᵢ`. The unconditional sum `Σ tᵢ·pᵢ` drops
/// the surviving (never-exercised) probability mass and is biased toward 0 for
/// OTM swaptions; normalizing by the total exercise probability removes that
/// bias. If the swaption never exercises on the tree (`Σ pᵢ = 0`) the
/// conditional expectation is undefined and `0.0` is returned.
pub(crate) fn expected_exercise_time(
    valuator: &BermudanSwaptionTreeValuator,
) -> finstack_quant_core::Result<f64> {
    let tree_probs = valuator.exercise_probabilities()?;
    let total_exercise_prob: f64 = tree_probs.iter().map(|(_, p)| p).sum();
    let weighted_time: f64 = tree_probs.iter().map(|(t, p)| t * p).sum();
    Ok(if total_exercise_prob > 1e-12 {
        weighted_time / total_exercise_prob
    } else {
        0.0
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_models::types::OptionType;

    #[test]
    fn validate_hw_greek_params_accepts_typical_values() {
        assert!(validate_hw_greek_params(0.03, 0.01).is_ok());
    }

    #[test]
    fn validate_hw_greek_params_accepts_zero_and_rejects_negative_sigma() {
        assert!(validate_hw_greek_params(0.03, 0.0).is_ok());
        assert!(validate_hw_greek_params(0.03, -0.01).is_err());
        assert!(validate_hw_greek_params(0.03, f64::NAN).is_err());
    }

    #[test]
    fn validate_hw_greek_params_rejects_negative_kappa() {
        assert!(validate_hw_greek_params(-0.01, 0.01).is_err());
        assert!(validate_hw_greek_params(f64::NAN, 0.01).is_err());
    }

    #[test]
    fn expected_exercise_time_from_valuator_is_non_negative() {
        // Integration test: verify from_valuator uses actual tree probabilities
        use crate::swaption::{BermudanSchedule, BermudanSwaption, PreparedHullWhiteModel};
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::Tenor;
        use finstack_quant_core::math::interp::InterpStyle;
        use finstack_quant_core::money::Money;
        use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
        use time::Month;

        // Create test discount curve
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"))
            .knots([
                (0.0, 1.0),
                (0.5, 0.985),
                (1.0, 0.97),
                (2.0, 0.94),
                (5.0, 0.85),
            ])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("Valid curve");

        // Create test Bermudan swaption
        let swap_start = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
        let swap_end = Date::from_calendar_date(2028, Month::January, 1).expect("Valid date");
        let first_exercise = Date::from_calendar_date(2026, Month::January, 1).expect("Valid date");

        let swaption = BermudanSwaption::new(crate::swaption::BermudanSwaptionParams {
            id: "TEST-BERM".into(),
            option_type: OptionType::Call,
            notional: Money::from((10_000_000_i64, Currency::USD)),
            strike: 0.03,
            underlying_start_date: swap_start,
            underlying_maturity: swap_end,
            exercise_schedule: BermudanSchedule::co_terminal(
                first_exercise,
                swap_end,
                Tenor::semi_annual(),
            )
            .expect("valid Bermudan schedule"),
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-OIS".into(),
            vol_surface_id: "USD-VOL".into(),
        })
        .expect("valid Bermudan swaption");

        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
        let ttm = swaption.time_to_maturity(as_of).expect("Valid ttm");

        let model = PreparedHullWhiteModel::prepare(
            HullWhiteCalibrationParams::new(0.03, 0.01).expect("valid HW params"),
            crate::swaption::BermudanSwaptionPricerConfig::DEFAULT_TREE_STEPS,
            &curve,
            as_of,
            ttm,
            &swaption.exercise_times(as_of).expect("exercise times"),
        )
        .expect("Valid model");
        let valuator = BermudanSwaptionTreeValuator::new(&swaption, &model, &curve, as_of)
            .expect("Valid valuator");

        // Expected exercise time should be reasonable.
        assert!(expected_exercise_time(&valuator).expect("exercise time") >= 0.0);
    }
}
