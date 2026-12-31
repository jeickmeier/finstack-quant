//! Conditional lognormal pricer for CMS spread options.
//!
//! Each live CMS rate has a lognormal payment-measure marginal whose mean uses
//! the dated flat-yield first-order CMS convexity approximation (Rec 11) and
//! whose volatility comes from a strike-flat unshifted Black source verified
//! exactly across all strike nodes (no tolerance or flooring).
//!
//! The two Gaussian drivers are coupled with latent correlation `rho in [-1, 1]`.
//! Exact degenerate cases (deterministic, single-stochastic, zero-strike
//! exchange, and `rho = +1` equal-width lognormal) bypass quadrature. The
//! remaining one-dimensional expectation uses fallible adaptive 16-node
//! Gauss–Legendre quadrature on explicit finite bounds `[lower, upper]` with
//! interior threshold (`h = 0`), endpoint stationary-point (`rho = +1`), and
//! bracketed exercise-crossing (`rho = +/-1`) panel splitting, plus a separate
//! conservative Gaussian tail bound.
//!
//! Note: Wave 4 registers this pricer under `ModelKey::CmsSpreadLognormal`
//! (`"cms_spread_lognormal"`). In this Wave 3 slice, `key()` stays on
//! `ModelKey::StaticReplication` because `valuations/core` and `family.rs`
//! are unchanged until Wave 4.

use crate::cms_spread_option::CmsSpreadOption;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::VolSurfaceAxis;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::integration::gauss_legendre_adaptive_components;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::special_functions::{norm_cdf, norm_pdf};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::black76_price;
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::{VolBoundary, VolPoint, VolSource, VolatilityConvention};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Explicit numerical controls for adaptive 16-node Gauss–Legendre CMS spread
/// integration and separate omitted-tail qualification.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CmsSpreadIntegrationControls {
    /// Finite lower integration bound in standard-normal units (`lower < upper`).
    pub lower: f64,
    /// Finite upper integration bound in standard-normal units (`lower < upper`).
    pub upper: f64,
    /// Absolute quadrature error estimator budget in undiscounted unit payoff.
    pub quad_tol: f64,
    /// Absolute upper bound allowed for the omitted Gaussian tail in undiscounted unit payoff.
    pub tail_tol: f64,
    /// Maximum panel subdivision depth per split interval.
    pub max_depth: usize,
    /// Single total callback evaluation cap across all split panels.
    pub max_evals: usize,
    /// Coordinate tolerance for locating endpoint exercise crossings via Brent.
    pub root_tol: f64,
    /// Iteration cap for endpoint exercise crossing root solves.
    pub root_max_iters: usize,
}

impl Default for CmsSpreadIntegrationControls {
    fn default() -> Self {
        Self {
            lower: -9.0,
            upper: 9.0,
            quad_tol: 1.0e-11,
            tail_tol: 1.0e-11,
            max_depth: 16,
            max_evals: 200_000,
            root_tol: 1.0e-13,
            root_max_iters: 100,
        }
    }
}

impl CmsSpreadIntegrationControls {
    /// Validate integration bounds, tolerances, depth, evaluation, and root-solver limits.
    pub fn validate(&self) -> Result<()> {
        if !self.lower.is_finite() || !self.upper.is_finite() || self.lower >= self.upper {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CmsSpreadIntegrationControls requires finite lower < upper, got [{}, {}]",
                self.lower, self.upper
            )));
        }
        if !self.quad_tol.is_finite() || self.quad_tol < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CmsSpreadIntegrationControls quad_tol must be finite and nonnegative, got {}",
                self.quad_tol
            )));
        }
        if !self.tail_tol.is_finite() || self.tail_tol < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CmsSpreadIntegrationControls tail_tol must be finite and nonnegative, got {}",
                self.tail_tol
            )));
        }
        if self.max_evals == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "CmsSpreadIntegrationControls max_evals must be positive".into(),
            ));
        }
        if !self.root_tol.is_finite() || self.root_tol <= 0.0 || self.root_max_iters == 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CmsSpreadIntegrationControls requires positive finite root_tol and root_max_iters, got tol={}, iters={}",
                self.root_tol, self.root_max_iters
            )));
        }
        Ok(())
    }
}

/// Numerical qualification report returned by the adaptive spread integrator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CmsSpreadIntegrationReport {
    /// Undiscounted expected unit payoff.
    pub expected_payoff: f64,
    /// Conservative upper bound on the omitted Gaussian tail.
    pub tail_bound: f64,
    /// Summed adaptive Gauss–Legendre error estimate across all panels.
    pub quad_error_estimate: f64,
    /// Actual total integrand callback evaluations across all panels.
    pub evaluations: usize,
    /// Number of split panels integrated.
    pub panels: usize,
    /// True when the payoff resolved via an exact closed-form/degenerate law.
    pub used_closed_form: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct CmsSpreadLeg {
    pub(super) forward_rate: f64,
    pub(super) adjusted_forward_rate: f64,
    pub(super) convexity_adjustment: f64,
    pub(super) atm_volatility: f64,
    pub(super) time_to_expiry: f64,
    pub(super) is_observed: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct CmsSpreadPricingData {
    pub(super) long_leg: CmsSpreadLeg,
    pub(super) short_leg: CmsSpreadLeg,
    pub(super) discount_factor: f64,
    pub(super) expected_payoff: f64,
    pub(super) settled: bool,
    pub(super) both_observed: bool,
}

/// Conditional lognormal pricer for CMS spread options.
///
/// Ready for Wave 4 registration under `ModelKey::CmsSpreadLognormal`
/// (`"cms_spread_lognormal"`). Currently exposes `ModelKey::StaticReplication`
/// because `valuations/core` and `family.rs` remain unchanged in Wave 3.
#[derive(Debug, Clone)]
pub struct CmsSpreadOptionPricer {
    controls: CmsSpreadIntegrationControls,
}

impl CmsSpreadOptionPricer {
    /// Pending canonical model key name to wire up in Wave 4.
    pub const PENDING_MODEL_KEY_NAME: &'static str = "cms_spread_lognormal";

    /// Create a pricer with default validated adaptive Gauss–Legendre controls.
    pub fn new() -> Self {
        Self {
            controls: CmsSpreadIntegrationControls::default(),
        }
    }

    /// Create a pricer with explicit validated adaptive integration controls.
    ///
    /// # Arguments
    ///
    /// * `controls` - Finite bounds, separate tail and quadrature budgets,
    ///   max depth, total evaluation cap, and endpoint root-solver limits.
    ///
    /// # Errors
    ///
    /// Returns a validation error if any control violates its domain.
    pub fn with_controls(controls: CmsSpreadIntegrationControls) -> Result<Self> {
        controls.validate()?;
        Ok(Self { controls })
    }

    /// Access the active integration controls.
    pub fn controls(&self) -> CmsSpreadIntegrationControls {
        self.controls
    }

    pub(super) fn price_data(
        &self,
        inst: &CmsSpreadOption,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<CmsSpreadPricingData> {
        inst.validate()?;
        self.controls.validate()?;
        if inst.payment_date <= as_of {
            return Ok(CmsSpreadPricingData {
                long_leg: CmsSpreadLeg::zero(),
                short_leg: CmsSpreadLeg::zero(),
                discount_factor: 0.0,
                expected_payoff: 0.0,
                settled: true,
                both_observed: false,
            });
        }

        let discount_curve = market.get_discount(inst.discount_curve_id.as_ref())?;
        let discount_factor = discount_curve
            .as_ref()
            .df_between_dates(as_of, inst.payment_date)?;

        let long_published = crate::cms_common::cms_fixing_published(
            market,
            as_of,
            inst.expiry,
            inst.long_cms_fixing_index_id.as_ref(),
        );
        let short_published = crate::cms_common::cms_fixing_published(
            market,
            as_of,
            inst.expiry,
            inst.short_cms_fixing_index_id.as_ref(),
        );

        // Both fixings published: literal signed payoff with no vol or correlation lookup.
        if long_published && short_published {
            let long_obs = crate::cms_common::historical_cms_fixing(
                market,
                inst.long_cms_fixing_index_id.as_ref(),
                &inst.forward_curve_id,
                inst.index_id.as_ref(),
                inst.expiry,
            )?;
            let short_obs = crate::cms_common::historical_cms_fixing(
                market,
                inst.short_cms_fixing_index_id.as_ref(),
                &inst.forward_curve_id,
                inst.index_id.as_ref(),
                inst.expiry,
            )?;
            let expected_payoff =
                cms_spread_payoff(long_obs, short_obs, inst.strike_rate(), inst.option_type);
            return Ok(CmsSpreadPricingData {
                long_leg: CmsSpreadLeg::observed(long_obs),
                short_leg: CmsSpreadLeg::observed(short_obs),
                discount_factor,
                expected_payoff,
                settled: false,
                both_observed: true,
            });
        }

        let time_to_expiry = if inst.expiry <= as_of {
            0.0
        } else {
            DayCount::Act365F.year_fraction(as_of, inst.expiry, DayCountContext::default())?
        };
        if time_to_expiry <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Unpublished CMS spread fixing on {} has non-positive time to expiry {time_to_expiry}",
                inst.expiry
            )));
        }

        let long_leg = self.resolve_leg(
            inst,
            market,
            as_of,
            CmsSpreadLegRequest {
                tenor: inst.long_cms_tenor,
                fixing_index_id: inst.long_cms_fixing_index_id.as_ref(),
                published: long_published,
                time_to_expiry,
                surface_id: inst.long_vol_surface_id.as_str(),
            },
        )?;
        let short_leg = self.resolve_leg(
            inst,
            market,
            as_of,
            CmsSpreadLegRequest {
                tenor: inst.short_cms_tenor,
                fixing_index_id: inst.short_cms_fixing_index_id.as_ref(),
                published: short_published,
                time_to_expiry,
                surface_id: inst.short_vol_surface_id.as_str(),
            },
        )?;

        let report = evaluate_spread_expectation(CmsSpreadExpectationParams {
            mean_long: long_leg.adjusted_forward_rate,
            width_long: long_leg.atm_volatility * long_leg.time_to_expiry.sqrt(),
            mean_short: short_leg.adjusted_forward_rate,
            width_short: short_leg.atm_volatility * short_leg.time_to_expiry.sqrt(),
            rho: inst.correlation,
            strike: inst.strike_rate(),
            option_type: inst.option_type,
            controls: self.controls,
        })?;

        Ok(CmsSpreadPricingData {
            long_leg,
            short_leg,
            discount_factor,
            expected_payoff: report.expected_payoff,
            settled: false,
            both_observed: false,
        })
    }

    fn resolve_leg(
        &self,
        inst: &CmsSpreadOption,
        market: &MarketContext,
        as_of: Date,
        leg: CmsSpreadLegRequest<'_>,
    ) -> Result<CmsSpreadLeg> {
        if leg.published {
            let observed = crate::cms_common::historical_cms_fixing(
                market,
                leg.fixing_index_id,
                &inst.forward_curve_id,
                inst.index_id.as_ref(),
                inst.expiry,
            )?;
            return Ok(CmsSpreadLeg::observed(observed));
        }

        let tenor = leg.tenor;
        let time_to_expiry = leg.time_to_expiry;
        let tenor_years = tenor.to_years_approx();
        let tenor_months = crate::cms_common::cms_tenor_months(tenor, "CmsSpreadOption tenor")?;
        let reference_swap = inst.reference_swap();
        let (swap_start, forward_rate) =
            reference_swap.forward_at_fixing(market, as_of, inst.expiry, tenor_months)?;
        if !forward_rate.is_finite() || forward_rate <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CmsSpreadOption forward CMS rate must be positive and finite, got {forward_rate}"
            )));
        }

        let source = VolSource::Surface(market.get_surface(leg.surface_id)?);
        let atm_volatility = clean_volatility(&source, time_to_expiry, tenor_years, forward_rate)?;
        validate_flat_marginal(&source, time_to_expiry, tenor_years, atm_volatility)?;

        let (_, fixed_schedule) = reference_swap.fixed_schedule_times(inst.expiry, tenor_months)?;
        let payment_delay =
            crate::cms_common::signed_act365f_year_fraction(swap_start, inst.payment_date)?;
        let dated = crate::cms_common::dated_flat_annuity(
            forward_rate,
            reference_swap.payments_per_year()?,
            &fixed_schedule,
            payment_delay,
        )?;
        let convexity = dated.log_deriv
            * forward_rate
            * forward_rate
            * atm_volatility
            * atm_volatility
            * time_to_expiry;
        let adjusted_forward_rate = forward_rate + convexity;
        if !adjusted_forward_rate.is_finite() || adjusted_forward_rate <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CmsSpreadOption convexity-adjusted CMS rate must be positive and finite, got {adjusted_forward_rate}"
            )));
        }

        Ok(CmsSpreadLeg {
            forward_rate,
            adjusted_forward_rate,
            convexity_adjustment: convexity,
            atm_volatility,
            time_to_expiry,
            is_observed: false,
        })
    }

    pub(crate) fn price_internal(
        &self,
        inst: &CmsSpreadOption,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        let pv = self.price_internal_raw(inst, market, as_of)?;
        Money::from_model_value(pv, inst.notional.currency())
    }

    pub(crate) fn price_internal_raw(
        &self,
        inst: &CmsSpreadOption,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        let data = self.price_data(inst, market, as_of)?;
        Ok(data.expected_payoff * data.discount_factor * inst.notional.amount())
    }
}

struct CmsSpreadLegRequest<'a> {
    tenor: Tenor,
    fixing_index_id: Option<&'a finstack_quant_core::types::IndexId>,
    published: bool,
    time_to_expiry: f64,
    surface_id: &'a str,
}

impl Default for CmsSpreadOptionPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl CmsSpreadLeg {
    fn zero() -> Self {
        Self {
            forward_rate: 0.0,
            adjusted_forward_rate: 0.0,
            convexity_adjustment: 0.0,
            atm_volatility: 0.0,
            time_to_expiry: 0.0,
            is_observed: false,
        }
    }

    fn observed(rate: f64) -> Self {
        Self {
            forward_rate: rate,
            adjusted_forward_rate: rate,
            convexity_adjustment: 0.0,
            atm_volatility: 0.0,
            time_to_expiry: 0.0,
            is_observed: true,
        }
    }
}

impl Pricer for CmsSpreadOptionPricer {
    fn key(&self) -> PricerKey {
        // Wave 4 will switch this to ModelKey::CmsSpreadLognormal.
        PricerKey::new(InstrumentType::CmsSpreadOption, ModelKey::StaticReplication)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let option = finstack_quant_valuations_core::pricer::expect_inst::<CmsSpreadOption>(
            instrument,
            InstrumentType::CmsSpreadOption,
        )?;
        let data = self.price_data(option, market, as_of).map_err(|e| {
            PricingError::model_failure_with_context(
                e.to_string(),
                PricingErrorContext::from_instrument(instrument)
                    .model(ModelKey::StaticReplication)
                    .curve_ids([
                        option.discount_curve_id.as_str().to_string(),
                        option.forward_curve_id.as_str().to_string(),
                        option.long_vol_surface_id.as_str().to_string(),
                        option.short_vol_surface_id.as_str().to_string(),
                    ]),
            )
        })?;

        let value = Money::from_model_value(
            data.expected_payoff * data.discount_factor * option.notional.amount(),
            option.notional.currency(),
        )
        .map_err(|error| {
            PricingError::from_core(error, PricingErrorContext::from_instrument(instrument))
        })?;
        let mut result = ValuationResult::stamped(option.id.as_str(), as_of, value);
        if !data.settled {
            result.set_measure(
                MetricId::custom("long_cms_forward"),
                data.long_leg.forward_rate,
            )?;
            result.set_measure(
                MetricId::custom("short_cms_forward"),
                data.short_leg.forward_rate,
            )?;
            result.set_measure(
                MetricId::custom("long_cms_convexity_adjustment"),
                data.long_leg.convexity_adjustment,
            )?;
            result.set_measure(
                MetricId::custom("short_cms_convexity_adjustment"),
                data.short_leg.convexity_adjustment,
            )?;
            result.set_measure(
                MetricId::custom("cms_spread_forward"),
                data.long_leg.adjusted_forward_rate - data.short_leg.adjusted_forward_rate,
            )?;
            if !data.long_leg.is_observed && !data.short_leg.is_observed {
                result.set_measure(
                    MetricId::custom("cms_spread_correlation"),
                    option.correlation,
                )?;
            }
        }
        Ok(result)
    }

    fn price_raw_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<f64, PricingError> {
        let option = finstack_quant_valuations_core::pricer::expect_inst::<CmsSpreadOption>(
            instrument,
            InstrumentType::CmsSpreadOption,
        )?;
        self.price_internal_raw(option, market, as_of).map_err(|e| {
            PricingError::model_failure_with_context(
                e.to_string(),
                PricingErrorContext::from_instrument(instrument).model(ModelKey::StaticReplication),
            )
        })
    }
}

/// Parameters for evaluating a single CMS spread option expectation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CmsSpreadExpectationParams {
    /// Payment-measure mean of the long CMS rate (positive if stochastic).
    pub mean_long: f64,
    /// Total lognormal standard deviation `s_L >= 0` of the long rate.
    pub width_long: f64,
    /// Payment-measure mean of the short CMS rate (positive if stochastic).
    pub mean_short: f64,
    /// Total lognormal standard deviation `s_S >= 0` of the short rate.
    pub width_short: f64,
    /// Latent Gaussian correlation in `[-1, 1]`.
    pub rho: f64,
    /// Decimal spread strike `K`.
    pub strike: f64,
    /// Call (`max(L - S - K, 0)`) or Put (`max(K - (L - S), 0)`).
    pub option_type: OptionType,
    /// Explicit finite bounds, separate tail and quadrature budgets,
    /// depth, evaluation cap, and endpoint root-solver limits.
    pub controls: CmsSpreadIntegrationControls,
}

/// Evaluate the undiscounted unit CMS spread option expectation under two
/// conditionally lognormal payment-measure marginals using exact closed forms
/// for degenerate/exchange cases and fallible adaptive 16-node Gauss–Legendre
/// quadrature with a separate conservative Gaussian tail bound otherwise.
///
/// # Arguments
///
/// * `params` - Marginal means/widths, latent correlation, strike, option type,
///   and explicit integration controls.
///
/// # Errors
///
/// Returns a validation error for invalid inputs, violated tail or quadrature
/// tolerances, exhausted work limits, unresolved roots, or payoff-bound failure.
pub fn evaluate_spread_expectation(
    params: CmsSpreadExpectationParams,
) -> Result<CmsSpreadIntegrationReport> {
    let CmsSpreadExpectationParams {
        mean_long,
        width_long,
        mean_short,
        width_short,
        rho,
        strike,
        option_type,
        controls,
    } = params;
    controls.validate()?;
    if !mean_long.is_finite()
        || !mean_short.is_finite()
        || !width_long.is_finite()
        || width_long < 0.0
        || !width_short.is_finite()
        || width_short < 0.0
        || !(-1.0..=1.0).contains(&rho)
        || !strike.is_finite()
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Invalid CMS spread distribution inputs: mL={mean_long}, sL={width_long}, \
             mS={mean_short}, sS={width_short}, rho={rho}, K={strike}"
        )));
    }

    // 1. Both deterministic.
    if width_long == 0.0 && width_short == 0.0 {
        return Ok(CmsSpreadIntegrationReport {
            expected_payoff: cms_spread_payoff(mean_long, mean_short, strike, option_type),
            tail_bound: 0.0,
            quad_error_estimate: 0.0,
            evaluations: 0,
            panels: 0,
            used_closed_form: true,
        });
    }

    // 2. Only long rate stochastic.
    if width_long > 0.0 && width_short == 0.0 {
        if mean_long <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Stochastic long CMS rate requires positive mean, got {mean_long}"
            )));
        }
        let eff_strike = strike + mean_short;
        let payoff = if eff_strike <= 0.0 {
            match option_type {
                OptionType::Call => mean_long - eff_strike,
                OptionType::Put => 0.0,
            }
        } else {
            black76_price(mean_long, eff_strike, width_long, 1.0, option_type)?
        };
        return Ok(CmsSpreadIntegrationReport {
            expected_payoff: payoff,
            tail_bound: 0.0,
            quad_error_estimate: 0.0,
            evaluations: 0,
            panels: 0,
            used_closed_form: true,
        });
    }

    // 3. Only short rate stochastic.
    if width_long == 0.0 && width_short > 0.0 {
        if mean_short <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Stochastic short CMS rate requires positive mean, got {mean_short}"
            )));
        }
        let payoff =
            conditional_spread_payoff(mean_short, mean_long - strike, width_short, option_type)?;
        return Ok(CmsSpreadIntegrationReport {
            expected_payoff: payoff,
            tail_bound: 0.0,
            quad_error_estimate: 0.0,
            evaluations: 0,
            panels: 0,
            used_closed_form: true,
        });
    }

    // Both rates stochastic: require positive means.
    if mean_long <= 0.0 || mean_short <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Stochastic CMS spread marginals require positive means, got mL={mean_long}, mS={mean_short}"
        )));
    }

    let one_minus_rho_sq = (1.0 - rho) * (1.0 + rho);
    let cond_width = width_short * one_minus_rho_sq.max(0.0).sqrt();

    // 4. Exact zero-strike exchange formula (Carmona-Durrleman / Margrabe).
    if strike == 0.0 {
        let exchange_width = (width_long - rho * width_short).hypot(cond_width);
        let payoff = if exchange_width == 0.0 {
            cms_spread_payoff(mean_long, mean_short, 0.0, option_type)
        } else {
            black76_price(mean_long, mean_short, exchange_width, 1.0, option_type)?
        };
        return Ok(CmsSpreadIntegrationReport {
            expected_payoff: payoff,
            tail_bound: 0.0,
            quad_error_estimate: 0.0,
            evaluations: 0,
            panels: 0,
            used_closed_form: true,
        });
    }

    // 5. Exact rho = +1 equal-width single lognormal (or constant).
    if rho.to_bits() == 1.0_f64.to_bits() && (width_long - width_short) == 0.0 {
        let diff = mean_long - mean_short;
        let payoff = if diff == 0.0 {
            match option_type {
                OptionType::Call => (-strike).max(0.0),
                OptionType::Put => strike.max(0.0),
            }
        } else if diff > 0.0 {
            if strike <= 0.0 {
                match option_type {
                    OptionType::Call => diff - strike,
                    OptionType::Put => 0.0,
                }
            } else {
                black76_price(diff, strike, width_long, 1.0, option_type)?
            }
        } else {
            // Spread = -d * X with d = mean_short - mean_long > 0.
            let d = -diff;
            if strike >= 0.0 {
                match option_type {
                    OptionType::Call => 0.0,
                    OptionType::Put => d + strike,
                }
            } else {
                let side = match option_type {
                    OptionType::Call => OptionType::Put,
                    OptionType::Put => OptionType::Call,
                };
                black76_price(d, -strike, width_long, 1.0, side)?
            }
        };
        return Ok(CmsSpreadIntegrationReport {
            expected_payoff: payoff,
            tail_bound: 0.0,
            quad_error_estimate: 0.0,
            evaluations: 0,
            panels: 0,
            used_closed_form: true,
        });
    }

    // 6. Separate conservative Gaussian tail bound (Rec 17 clause 7).
    let a = controls.lower;
    let b = controls.upper;
    let tail = |u: f64| -> Result<f64> {
        let left = norm_cdf(a - u)?;
        let right = norm_cdf(u - b)?;
        let raw = left + right;
        if !raw.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "CMS spread tail bound is non-finite".into(),
            ));
        }
        Ok(raw.next_up() * (1.0 + 4.0 * f64::EPSILON))
    };
    let tail_bound = match option_type {
        OptionType::Call => mean_long * tail(width_long)? + (-strike).max(0.0) * tail(0.0)?,
        OptionType::Put => mean_short * tail(rho * width_short)? + strike.max(0.0) * tail(0.0)?,
    };
    if !tail_bound.is_finite() || tail_bound > controls.tail_tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS spread omitted Gaussian tail bound {tail_bound:.3e} exceeds tail_tol {:.3e} \
             on [{a}, {b}]",
            controls.tail_tol
        )));
    }

    // 7. Split panels at interior threshold h = 0 and endpoint stationary/crossing points.
    let long_at =
        |z: f64| -> f64 { mean_long * (width_long * z - 0.5 * width_long * width_long).exp() };
    let short_mean_at = |z: f64| -> f64 {
        let r = rho * width_short;
        mean_short * (r * z - 0.5 * r * r).exp()
    };
    let mut splits = vec![a, b];
    if strike > 0.0 {
        let z_h = ((strike / mean_long).ln() + 0.5 * width_long * width_long) / width_long;
        if z_h.is_finite() && z_h > a && z_h < b {
            splits.push(z_h);
        }
    }
    if rho.to_bits() == (-1.0_f64).to_bits() {
        let spread_minus_k = |z: f64| Ok(long_at(z) - short_mean_at(z) - strike);
        let fa = spread_minus_k(a)?;
        let fb = spread_minus_k(b)?;
        if fa.is_finite() && fb.is_finite() && fa * fb < 0.0 {
            let root = BrentSolver::new(controls.root_tol, controls.root_max_iters)?
                .solve_in_bracket(spread_minus_k, a, b)?;
            if root > a && root < b {
                splits.push(root);
            }
        }
    } else if rho.to_bits() == 1.0_f64.to_bits() && (width_long - width_short) != 0.0 {
        let z_star = 0.5 * (width_long + width_short)
            - ((width_long * mean_long) / (width_short * mean_short)).ln()
                / (width_long - width_short);
        let mut mono_pts = vec![a, b];
        if z_star.is_finite() && z_star > a && z_star < b {
            splits.push(z_star);
            mono_pts.push(z_star);
        }
        mono_pts.sort_by(f64::total_cmp);
        let spread_minus_k = |z: f64| Ok(long_at(z) - short_mean_at(z) - strike);
        for seg in mono_pts.windows(2) {
            let fa = spread_minus_k(seg[0])?;
            let fb = spread_minus_k(seg[1])?;
            if fa.is_finite() && fb.is_finite() && fa * fb < 0.0 {
                let root = BrentSolver::new(controls.root_tol, controls.root_max_iters)?
                    .solve_in_bracket(spread_minus_k, seg[0], seg[1])?;
                if root > seg[0] && root < seg[1] {
                    splits.push(root);
                }
            }
        }
    }
    splits.sort_by(f64::total_cmp);
    splits.dedup();
    let n_panels = splits.len() - 1;
    let panel_tol = controls.quad_tol / (n_panels as f64);

    // 8. Adaptive 16-node Gauss–Legendre integration across all panels.
    let mut remaining_evals = controls.max_evals;
    let mut total_evals = 0usize;
    let mut value_acc = NeumaierAccumulator::new();
    let mut err_acc = NeumaierAccumulator::new();
    for seg in splits.windows(2) {
        if remaining_evals == 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS spread quadrature exhausted evaluation budget {}",
                controls.max_evals
            )));
        }
        let est = gauss_legendre_adaptive_components::<1, _>(
            |z| {
                let phi = norm_pdf(z)?;
                let long_rate = long_at(z);
                let short_mean = short_mean_at(z);
                let inner = conditional_spread_payoff(
                    short_mean,
                    long_rate - strike,
                    cond_width,
                    option_type,
                )?;
                let val = phi * inner;
                if !val.is_finite() || val < 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CMS spread integrand invalid at z={z}: {val}"
                    )));
                }
                // Subnormal integrand values (< 2.2e-308) would underflow when
                // multiplied by open-node Gauss-Legendre weights; treat them
                // as exact 0.0 (290+ orders below any representable tolerance).
                let safe_val = if val < f64::MIN_POSITIVE { 0.0 } else { val };
                Ok([safe_val])
            },
            seg[0],
            seg[1],
            16,
            panel_tol,
            controls.max_depth,
            remaining_evals,
        )?;
        total_evals = total_evals.saturating_add(est.evaluations);
        remaining_evals = remaining_evals.saturating_sub(est.evaluations);
        value_acc.add(est.values[0])?;
        err_acc.add(est.errors[0])?;
    }

    let expected_payoff = value_acc.get_total()?;
    let quad_error_estimate = err_acc.get_total()?;
    if !expected_payoff.is_finite() || expected_payoff < 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS spread expected payoff is invalid: {expected_payoff}"
        )));
    }
    if !quad_error_estimate.is_finite() || quad_error_estimate > controls.quad_tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS spread quadrature error estimate {quad_error_estimate:.3e} exceeds quad_tol {:.3e}",
            controls.quad_tol
        )));
    }
    // Check payoff upper bounds and strict positivity on full-support interior correlation.
    let upper_bound = match option_type {
        OptionType::Call => mean_long + (-strike).max(0.0),
        OptionType::Put => mean_short + strike.max(0.0),
    };
    let bound_tol = 64.0 * f64::EPSILON * upper_bound.max(1.0);
    if expected_payoff > upper_bound + bound_tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS spread expected payoff {expected_payoff} exceeds upper bound {upper_bound}"
        )));
    }
    if rho.abs() < 1.0 && expected_payoff == 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "CMS spread sampled zero payoff despite strictly positive full-support distribution"
                .into(),
        ));
    }

    Ok(CmsSpreadIntegrationReport {
        expected_payoff,
        tail_bound,
        quad_error_estimate,
        evaluations: total_evals,
        panels: n_panels,
        used_closed_form: false,
    })
}

pub(super) fn cms_spread_payoff(
    long_rate: f64,
    short_rate: f64,
    strike: f64,
    option_type: OptionType,
) -> f64 {
    let spread = long_rate - short_rate;
    match option_type {
        OptionType::Call => (spread - strike).max(0.0),
        OptionType::Put => (strike - spread).max(0.0),
    }
}

fn conditional_spread_payoff(
    short_mean: f64,
    long_less_strike: f64,
    short_stddev: f64,
    option_type: OptionType,
) -> Result<f64> {
    if long_less_strike <= 0.0 {
        return Ok(match option_type {
            OptionType::Call => 0.0,
            OptionType::Put => short_mean - long_less_strike,
        });
    }
    if short_stddev == 0.0 {
        return Ok(match option_type {
            OptionType::Call => (long_less_strike - short_mean).max(0.0),
            OptionType::Put => (short_mean - long_less_strike).max(0.0),
        });
    }
    // A spread call is a put on the conditional short rate and vice versa.
    let side = match option_type {
        OptionType::Call => OptionType::Put,
        OptionType::Put => OptionType::Call,
    };
    match black76_price(short_mean, long_less_strike, short_stddev, 1.0, side) {
        Ok(val) => Ok(val),
        Err(err) => {
            // Near rho = +/-1 or deep Gaussian tails, the conditional OTM
            // time value can underflow binary64 subnormals (< 1e-316). Accept
            // exact intrinsic only when |d1| strictly confirms subnormal
            // underflow; propagate every other error loudly.
            let (d1, d2) = finstack_quant_models::closed_form::d1_d2_black76(
                short_mean,
                long_less_strike,
                short_stddev,
                1.0,
            )?;
            if d1.is_finite()
                && d2.is_finite()
                && ((side == OptionType::Call && d1 < -38.0)
                    || (side == OptionType::Put && d1 > 38.0))
            {
                Ok(0.0)
            } else if d1.is_finite()
                && d2.is_finite()
                && ((side == OptionType::Call && d2 > 38.0)
                    || (side == OptionType::Put && d2 < -38.0))
            {
                Ok(match side {
                    OptionType::Call => short_mean - long_less_strike,
                    OptionType::Put => long_less_strike - short_mean,
                })
            } else {
                Err(err)
            }
        }
    }
}

fn validate_flat_marginal(
    provider: &VolSource,
    expiry: f64,
    tenor: f64,
    atm_volatility: f64,
) -> Result<()> {
    let unsupported = || {
        finstack_quant_core::Error::Validation(format!(
            "CmsSpreadOption requires an exact strike-flat Black volatility surface; source {} has a non-flat smile (SABR/payment-measure smile mapping is not implemented)",
            provider.get_id()
        ))
    };
    let VolSource::Surface(surface) = provider else {
        return Err(unsupported());
    };
    // Exact strike-flatness verification (no tolerance): every knot at the
    // requested expiry must equal the evaluated ATM volatility identically.
    if surface.secondary_axis() == VolSurfaceAxis::Strike {
        let norm_zero = |v: f64| if v == 0.0 { 0.0 } else { v };
        let atm_bits = norm_zero(atm_volatility).to_bits();
        for &strike in surface.secondary_values() {
            let vol = clean_volatility(provider, expiry, tenor, strike)?;
            if norm_zero(vol).to_bits() != atm_bits {
                return Err(unsupported());
            }
        }
    }
    Ok(())
}

fn clean_volatility(vol_provider: &VolSource, expiry: f64, tenor: f64, strike: f64) -> Result<f64> {
    let VolSource::Surface(surface) = vol_provider else {
        return Err(finstack_quant_core::Error::Validation(
            "CmsSpreadOption requires a strike-flat Black volatility surface".into(),
        ));
    };
    let point = match surface.secondary_axis() {
        VolSurfaceAxis::Strike => VolPoint::Strike { expiry, strike },
        VolSurfaceAxis::Tenor => VolPoint::Tenor { expiry, tenor },
    };
    let quote = vol_provider.quote(point, VolBoundary::Strict)?;
    if quote.convention != VolatilityConvention::Lognormal {
        return Err(finstack_quant_core::Error::Validation(
            "CmsSpreadOption requires unshifted Black volatility quotes".into(),
        ));
    }
    let vol = quote.sigma;
    if !vol.is_finite() || vol < 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CmsSpreadOption volatility source {} returned invalid vol {vol}",
            vol_provider.get_id()
        )));
    }
    Ok(vol)
}

#[cfg(test)]
mod tests {
    use finstack_quant_valuations_test_support::date as date_support;
    use finstack_quant_valuations_test_support::discount_forward_curves as discount_forward_curve_support;

    use super::*;
    use date_support::date;
    use discount_forward_curve_support::flat_discount_with_tenor;
    use finstack_quant_core::market_data::fixings::fixing_series_id;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface,
    };
    use finstack_quant_core::types::CurveId;

    fn flat_vol_surface(id: &str, vol: f64) -> VolSurface {
        let strikes = vec![0.005, 0.02, 0.04, 0.08];
        let expiries = vec![0.25, 1.0, 5.0, 10.0];
        let mut builder = VolSurface::builder(CurveId::new(id))
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&expiries)
            .secondary_values(&strikes);
        for _ in 0..expiries.len() {
            builder = builder.row(&vec![vol; strikes.len()]);
        }
        builder.build().expect("vol surface")
    }

    #[test]
    fn seasoned_spread_option_uses_recorded_fixings_with_no_vol_lookup() {
        let expiry = date(2024, 12, 1);
        let as_of = date(2025, 1, 1);
        let payment = date(2025, 3, 1);

        let mut inst = CmsSpreadOption::example().expect("example");
        inst.expiry = expiry;
        inst.payment_date = payment;
        inst.strike = rust_decimal::Decimal::ZERO;
        inst.option_type = OptionType::Call;

        let market = MarketContext::new()
            .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 1.0))
            .expect("insert market curve");

        let err = CmsSpreadOptionPricer::new()
            .price_internal(&inst, &market, as_of)
            .expect_err("missing CMS fixing series must be a hard error");
        assert!(err.to_string().contains("FIXING:USD-SOFR-CMS-10Y"), "{err}");

        let market = market
            .insert_series(
                ScalarTimeSeries::new(
                    fixing_series_id("USD-SOFR-CMS-10Y"),
                    vec![(expiry, 0.045)],
                    None,
                    SeriesInterpolation::Step,
                    SeriesExtrapolation::Error,
                )
                .expect("long fixing series"),
            )
            .insert_series(
                ScalarTimeSeries::new(
                    fixing_series_id("USD-SOFR-CMS-2Y"),
                    vec![(expiry, 0.040)],
                    None,
                    SeriesInterpolation::Step,
                    SeriesExtrapolation::Error,
                )
                .expect("short fixing series"),
            );

        let pv = CmsSpreadOptionPricer::new()
            .price_internal(&inst, &market, as_of)
            .expect("seasoned spread option PV")
            .amount();
        let expected = 49_758.121_193_843_82;
        assert!(
            (pv - expected).abs() < 0.01,
            "expected {expected}, got {pv}"
        );
    }

    #[test]
    fn rec17_independent_references_exchange_equal_width_and_interior() {
        let ctrl = CmsSpreadIntegrationControls::default();
        let eval = |mean_long, width_long, mean_short, width_short, rho, strike, option_type| {
            evaluate_spread_expectation(CmsSpreadExpectationParams {
                mean_long,
                width_long,
                mean_short,
                width_short,
                rho,
                strike,
                option_type,
                controls: ctrl,
            })
        };

        // Exchange case: mL=0.04, mS=0.03, sL=0.30, sS=0.20, rho=0.40, K=0.0.
        let c_ex =
            eval(0.04, 0.30, 0.03, 0.20, 0.40, 0.0, OptionType::Call).expect("exchange call");
        let p_ex = eval(0.04, 0.30, 0.03, 0.20, 0.40, 0.0, OptionType::Put).expect("exchange put");
        assert!(c_ex.used_closed_form && p_ex.used_closed_form);
        assert!((c_ex.expected_payoff - 0.010_813_884_002_153_1).abs() < 1e-14);
        assert!((p_ex.expected_payoff - 0.000_813_884_002_153_1).abs() < 1e-14);

        // Equal-width rho = +1: mL=0.04, mS=0.02, sL=sS=0.25, rho=1.0, K=0.02.
        let c_eq =
            eval(0.04, 0.25, 0.02, 0.25, 1.0, 0.02, OptionType::Call).expect("equal width call");
        assert!(c_eq.used_closed_form);
        assert!(
            (c_eq.expected_payoff - 0.001_989_528_993_204_514).abs() < 1e-15,
            "got {}",
            c_eq.expected_payoff
        );

        // General interior: mL=0.04, mS=0.025, sL=0.30, sS=0.20, rho=0.40, K=0.01.
        let c_int =
            eval(0.04, 0.30, 0.025, 0.20, 0.40, 0.01, OptionType::Call).expect("interior call");
        let p_int =
            eval(0.04, 0.30, 0.025, 0.20, 0.40, 0.01, OptionType::Put).expect("interior put");
        assert!(
            (c_int.expected_payoff - 0.007_084_295_948_685_16).abs() < 1e-11,
            "got {}",
            c_int.expected_payoff
        );
        assert!(
            (p_int.expected_payoff - 0.002_084_295_948_685_16).abs() < 1e-11,
            "got {}",
            p_int.expected_payoff
        );
        assert!((c_int.expected_payoff - p_int.expected_payoff - 0.005).abs() < 1e-11);
        assert!(c_int.tail_bound <= ctrl.tail_tol);
        assert!(c_int.quad_error_estimate <= ctrl.quad_tol);

        // Near-endpoint rho = 0.999999.
        let c_near =
            eval(0.04, 0.30, 0.025, 0.20, 0.999_999, 0.01, OptionType::Call).expect("near +1 call");
        let p_near =
            eval(0.04, 0.30, 0.025, 0.20, 0.999_999, 0.01, OptionType::Put).expect("near +1 put");
        assert!(
            (c_near.expected_payoff - 0.005_677_869_229_403_47).abs() < 1e-10,
            "got {}",
            c_near.expected_payoff
        );
        assert!(
            (p_near.expected_payoff - 0.000_677_869_229_403_47).abs() < 1e-10,
            "got {}",
            p_near.expected_payoff
        );
    }

    #[test]
    fn exact_strike_flatness_rejects_even_sub_picobp_skew() {
        let strikes = vec![0.005, 0.02, 0.04, 0.08];
        let expiries = vec![0.25, 1.0, 5.0];
        let surface = VolSurface::builder(CurveId::new("TINY-SKEW"))
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&expiries)
            .secondary_values(&strikes)
            .row(&[0.20, 0.20, 0.20, 0.20 + 1.0e-13])
            .row(&[0.20, 0.20, 0.20, 0.20 + 1.0e-13])
            .row(&[0.20, 0.20, 0.20, 0.20 + 1.0e-13])
            .build()
            .expect("surface");
        let source = VolSource::Surface(std::sync::Arc::new(surface));
        let atm = clean_volatility(&source, 1.0, 10.0, 0.04).expect("atm");
        assert!(validate_flat_marginal(&source, 1.0, 10.0, atm).is_err());

        let flat = VolSource::Surface(std::sync::Arc::new(flat_vol_surface("EXACT-FLAT", 0.20)));
        let flat_atm = clean_volatility(&flat, 1.0, 10.0, 0.04).expect("flat atm");
        validate_flat_marginal(&flat, 1.0, 10.0, flat_atm).expect("exact flat passes");
    }

    #[test]
    fn single_stochastic_short_and_zero_vol_and_tight_tail_gate() {
        let ctrl = CmsSpreadIntegrationControls::default();
        let eval =
            |mean_long, width_long, mean_short, width_short, rho, strike, option_type, controls| {
                evaluate_spread_expectation(CmsSpreadExpectationParams {
                    mean_long,
                    width_long,
                    mean_short,
                    width_short,
                    rho,
                    strike,
                    option_type,
                    controls,
                })
            };
        // Rec 17: long observed at 0.03, K=0.01, short m=0.02, s=0.2, N=1e6, df=0.97 -> 1545.32008635.
        let r = eval(0.03, 0.0, 0.02, 0.20, 0.5, 0.01, OptionType::Call, ctrl)
            .expect("short stochastic");
        assert!(r.used_closed_form);
        assert!((r.expected_payoff * 1_000_000.0 * 0.97 - 1_545.320_086_35).abs() < 1e-6);

        // Long observed at 0.01, K=0.015 -> call exact 0, put PV 24,250.
        let c = eval(0.01, 0.0, 0.02, 0.20, 0.5, 0.015, OptionType::Call, ctrl).expect("call");
        let p = eval(0.01, 0.0, 0.02, 0.20, 0.5, 0.015, OptionType::Put, ctrl).expect("put");
        assert_eq!(c.expected_payoff, 0.0);
        assert!((p.expected_payoff * 1_000_000.0 * 0.97 - 24_250.0).abs() < 1e-9);

        // Tight tail bound on narrow [-2, 2] must fail explicitly.
        let narrow = CmsSpreadIntegrationControls {
            lower: -2.0,
            upper: 2.0,
            tail_tol: 1.0e-12,
            ..ctrl
        };
        assert!(
            eval(
                0.04,
                0.30,
                0.025,
                0.20,
                0.40,
                0.01,
                OptionType::Call,
                narrow
            )
            .is_err()
        );
    }

    #[test]
    fn identical_perfectly_correlated_legs_have_no_spread_option_value() {
        let ctrl = CmsSpreadIntegrationControls::default();
        for option_type in [OptionType::Call, OptionType::Put] {
            let r = evaluate_spread_expectation(CmsSpreadExpectationParams {
                mean_long: 0.041,
                width_long: 0.30,
                mean_short: 0.041,
                width_short: 0.30,
                rho: 1.0,
                strike: 0.0,
                option_type,
                controls: ctrl,
            })
            .expect("identical legs");
            assert_eq!(r.expected_payoff, 0.0);
            assert!(r.used_closed_form);
        }
    }

    #[test]
    fn conditional_payoff_handles_nonpositive_threshold_and_zero_variance() {
        for (threshold, call_target, put_target) in [
            (-0.02, 0.0, 0.06),
            (0.0, 0.0, 0.04),
            (0.02, 0.0, 0.02),
            (0.06, 0.019_999_999_999_999_997, 0.0),
        ] {
            let mean = 0.04;
            let call = conditional_spread_payoff(mean, threshold, 0.0, OptionType::Call)
                .expect("conditional price");
            let put = conditional_spread_payoff(mean, threshold, 0.0, OptionType::Put)
                .expect("conditional price");
            assert_eq!(call, call_target);
            assert_eq!(put, put_target);
        }
    }
}
