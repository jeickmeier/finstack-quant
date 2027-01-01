//! Bermudan swaption pricer implementations.

use super::hw_cashflows::{HwExerciseTerms, HwSwaptionCashflows, exercise_today_value};
use super::monte_carlo_lsmc::SwaptionLsmcPricer;
use super::tree_valuator::BermudanSwaptionTreeValuator;
use crate::swaption::BermudanSwaption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::Money;
use finstack_quant_models::capture::{
    PricingEvent, path_request, publish_event, tree_window, update_tree,
};
use finstack_quant_models::rates::clock::ModelDiscountCurve;
use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
use finstack_quant_models::trees::hull_white_tree::HullWhiteTree;
use finstack_quant_models::trees::hull_white_tree::HullWhiteTreeConfig;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::hw1f_params::resolve_hw1f_params;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext,
};
use finstack_quant_valuations_core::results::ValuationResult;
use std::sync::Arc;

use finstack_quant_models::monte_carlo::pricer::polynomial::PolynomialDegree;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_models::rates::hw1f::build_event_aligned_grid;
use finstack_quant_models::rates::hw1f::{FittedHullWhite, Hw1fTermForward};

/// Pricing method for Bermudan swaptions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BermudanPricingMethod {
    /// Hull-White trinomial tree (industry standard, faster)
    #[default]
    HullWhiteTree,
    /// Longstaff-Schwartz Monte Carlo (more flexible)
    Lsmc,
}

/// Opaque Hull-White tree prepared from already-fitted model parameters.
#[derive(Debug, Clone)]
pub struct PreparedHullWhiteModel {
    tree: Arc<HullWhiteTree>,
}

impl PreparedHullWhiteModel {
    /// Prepare a dated Hull-White tree from explicit fitted parameters.
    ///
    /// # Arguments
    ///
    /// * `params` - Fitted mean reversion in inverse years and short-rate volatility per square-root year.
    /// * `steps` - Positive minimum interval count. Each segment between mandatory
    ///   times is split evenly at a maximum spacing of `ttm / steps`, subject
    ///   to rounding. Each interior event can add one interval to the tree.
    /// * `disc` - Source discount curve; its full content is retained for reuse validation.
    /// * `as_of` - Valuation date, defining model time zero and discount normalization.
    /// * `ttm` - Positive ACT/365F horizon from `as_of`, covering all contractual cashflows.
    /// * `mandatory_times` - ACT/365F exercise times required exactly on the grid.
    ///
    /// # Errors
    ///
    /// Returns a pricing error for invalid parameters, curve, horizon or mandatory dates.
    pub fn prepare(
        params: HullWhiteCalibrationParams,
        steps: usize,
        disc: &DiscountCurve,
        as_of: Date,
        ttm: f64,
        mandatory_times: &[f64],
    ) -> std::result::Result<Self, PricingError> {
        if steps == 0 {
            return Err(PricingError::model_failure_with_context(
                "Tree steps must be positive".to_string(),
                PricingErrorContext::default(),
            ));
        }
        let config = HullWhiteTreeConfig::new(params.kappa, params.sigma, steps);
        let discount = ModelDiscountCurve::new(disc, as_of)?;
        let grid = bermudan_tree_grid(ttm, steps, mandatory_times)?;
        let tree = HullWhiteTree::calibrate_grid(config, &discount, grid, mandatory_times)?;
        Ok(Self {
            tree: Arc::new(tree),
        })
    }

    pub(crate) fn validate_horizon(&self, horizon: f64) -> finstack_quant_core::Result<()> {
        if horizon > self.tree.time_at_step(self.tree.num_steps())? {
            return Err(finstack_quant_core::Error::Validation(
                "prepared Hull-White model horizon does not cover contractual cashflows".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn tree(&self) -> &Arc<HullWhiteTree> {
        &self.tree
    }
}

// Resolve the owner's maximum interval once. Recalibration on a frozen
// grid passes the realized knots directly to HullWhiteTree::calibrate_grid.
fn bermudan_tree_grid(
    horizon: f64,
    steps: usize,
    mandatory: &[f64],
) -> finstack_quant_core::Result<TimeGrid> {
    use finstack_quant_core::Error;
    // Bound both the event grid and the refined grid, including their widths.
    let bound = steps as u128 + mandatory.len() as u128 + 2;
    if steps == 0 || bound * 4 * size_of::<f64>() as u128 > MAX_WORKSPACE_BYTES as u128 {
        return Err(Error::Validation("invalid Bermudan tree grid size".into()));
    }
    let events = TimeGrid::uniform_with_required_times(horizon, 1, mandatory)?;
    let max_dt = horizon / steps as f64;
    if max_dt <= 0.0 {
        return Err(Error::Validation("Bermudan step size underflowed".into()));
    }
    let mut knots = Vec::with_capacity(bound as usize);
    knots.push(0.0);
    for segment in events.get_times().windows(2) {
        let width = segment[1] - segment[0];
        let n = (width / max_dt).ceil() as usize;
        for i in 1..n {
            knots.push(width.mul_add(i as f64 / n as f64, segment[0]));
        }
        knots.push(segment[1]);
    }
    TimeGrid::from_times(knots)
}

/// Pricer for Bermudan swaptions using Hull-White tree or LSMC.
///
/// # Model Reuse
///
/// For portfolio pricing, prepare the Hull-White tree once and reuse it
/// across multiple instruments by putting the prepared tree on
/// [`BermudanSwaptionPricerConfig`]:
///
/// ```
/// use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
/// use finstack_quant_valuations_rates::swaption::{
///     BermudanSwaption, BermudanSwaptionPricer, BermudanSwaptionPricerConfig,
///     PreparedHullWhiteModel,
/// };
/// use finstack_quant_core::market_data::term_structures::DiscountCurve;
/// use finstack_quant_core::dates::DayCount;
/// use time::macros::date;
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let as_of = date!(2026-01-15);
/// let swaption = BermudanSwaption::example().expect("example");
/// let disc = DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F)?;
/// let model = PreparedHullWhiteModel::prepare(
///     HullWhiteCalibrationParams::default(), 100, &disc, as_of,
///     swaption.time_to_maturity(as_of)?, &swaption.exercise_times(as_of)?,
/// )?;
/// let pricer = BermudanSwaptionPricer::tree_with_config(BermudanSwaptionPricerConfig {
///     prepared_model: Some(model),
///     ..Default::default()
/// });
/// # let _ = pricer;
/// # Ok(())
/// # }
/// ```
pub struct BermudanSwaptionPricer {
    /// Pricing method
    method: BermudanPricingMethod,
    /// Pricer configuration.
    config: BermudanSwaptionPricerConfig,
    /// Original prepared-model grid retained by request-local risk repricing.
    risk_template: Option<PreparedHullWhiteModel>,
}

/// Configuration for Bermudan swaption Hull-White tree and LSMC pricers.
#[derive(Debug, Clone, Default)]
pub struct BermudanSwaptionPricerConfig {
    /// Explicit number of tree steps for Hull-White tree pricing.
    ///
    /// When `None`, the instrument must supply
    /// `instrument_pricing_overrides.model_config.tree_steps` (implicit 100-step
    /// default is retired, Rec 08 Cl. 5).
    pub tree_steps: Option<usize>,
    /// Explicit Monte Carlo settings for LSMC pricing.
    ///
    /// When `None`, the instrument must supply an explicit `mc_paths` budget
    /// (implicit 50,000-path default is retired, Rec 08 Cl. 8).
    pub mc: Option<Hw1fMcConfig>,
    /// Optional number of uniform base intervals for LSMC simulation.
    ///
    /// `Some(n)` requires `n > 0` and builds `n` uniform intervals over the
    /// ACT/365F model horizon, then inserts every contractual exercise time.
    /// The resulting grid can be nonuniform and have more than `n` intervals.
    /// `None` uses only the origin, exercise dates and terminal time.
    /// Hull-White tree pricing does not read this field.
    pub mc_base_steps: Option<usize>,
    /// Prepared Hull-White tree for model reuse.
    ///
    /// When set, the pricer reuses this prepared tree directly. This avoids
    /// repeating O(Steps × Time) deterministic tree preparation per instrument.
    /// Base valuation rejects a changed curve, valuation date, parameter set,
    /// horizon, or unsupported exercise date. Risk calculations rebuild the
    /// tree with the resolved parameters and original grid on each bumped
    /// market; theta translates mandatory model times to its valuation date.
    pub prepared_model: Option<PreparedHullWhiteModel>,
}

impl BermudanSwaptionPricerConfig {
    fn lsmc_grid(
        &self,
        exercise_times: &[f64],
        maturity: f64,
    ) -> finstack_quant_core::Result<(TimeGrid, Vec<usize>)> {
        let mut previous = 0.0;
        for &time in exercise_times {
            if !time.is_finite() || time <= previous || time > maturity {
                return Err(finstack_quant_core::Error::Validation(
                    "LSMC exercise times must increase strictly within (0, maturity]".into(),
                ));
            }
            previous = time;
        }
        let Some(base_steps) = self.mc_base_steps else {
            return build_event_aligned_grid(exercise_times, maturity, &[]);
        };
        let nodes = base_steps as u128 + exercise_times.len() as u128 + 1;
        let bytes = (2 * nodes - 1) * size_of::<f64>() as u128
            + exercise_times.len() as u128 * size_of::<usize>() as u128;
        if base_steps == 0 || bytes > MAX_WORKSPACE_BYTES as u128 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LSMC mc_base_steps must be positive and fit the {MAX_WORKSPACE_BYTES} byte grid budget"
            )));
        }
        let grid = TimeGrid::uniform_with_required_times(maturity, base_steps, exercise_times)?;
        let exercise_indices = exercise_times
            .iter()
            .map(|&time| grid.get_index(time))
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        Ok((grid, exercise_indices))
    }
}

impl BermudanSwaptionPricer {
    /// Create a Hull-White tree pricer with default configuration.
    pub fn tree() -> Self {
        Self::tree_with_config(BermudanSwaptionPricerConfig::default())
    }

    /// Create an LSMC pricer with default configuration.
    pub fn lsmc() -> Self {
        Self::lsmc_with_config(BermudanSwaptionPricerConfig::default())
    }

    /// Create a Hull-White tree pricer with explicit configuration.
    ///
    /// Set `prepared_model` on the config to reuse a prepared
    /// Hull-White tree across a portfolio.
    pub fn tree_with_config(config: BermudanSwaptionPricerConfig) -> Self {
        Self {
            method: BermudanPricingMethod::HullWhiteTree,
            config,
            risk_template: None,
        }
    }

    /// Create an LSMC pricer with explicit configuration.
    ///
    /// The default config uses 50,000 independent estimators (100,000 simulated
    /// antithetic paths). For 10M notional Bermudan swaptions, this typically
    /// produces standard errors of ~0.1-0.5% of the option value. Increase to
    /// 250,000 estimators (500,000 simulated paths) for production-grade
    /// accuracy (<0.05% SE).
    pub fn lsmc_with_config(config: BermudanSwaptionPricerConfig) -> Self {
        Self {
            method: BermudanPricingMethod::Lsmc,
            config,
            risk_template: None,
        }
    }

    fn effective_tree_steps(
        &self,
        swaption: &BermudanSwaption,
    ) -> std::result::Result<usize, PricingError> {
        let steps = swaption
            .instrument_pricing_overrides
            .model_config
            .tree_steps
            .or(self.config.tree_steps)
            .ok_or_else(|| {
                PricingError::model_failure_with_context(
                    format!(
                        "Bermudan swaption '{}' requires explicit tree_steps \
                         (instrument_pricing_overrides.model_config.tree_steps or \
                         BermudanSwaptionPricerConfig::tree_steps); implicit 100-step default is retired",
                        swaption.id
                    ),
                    PricingErrorContext::from_instrument(swaption),
                )
            })?;
        if steps == 0 {
            return Err(PricingError::model_failure_with_context(
                format!(
                    "Bermudan swaption '{}' requires positive tree_steps, got 0",
                    swaption.id
                ),
                PricingErrorContext::from_instrument(swaption),
            ));
        }
        Ok(steps)
    }

    fn effective_mc_config(
        &self,
        swaption: &BermudanSwaption,
    ) -> std::result::Result<Hw1fMcConfig, PricingError> {
        let model_cfg = &swaption.instrument_pricing_overrides.model_config;
        if let Some(mut mc) = self.config.mc {
            if let Some(paths) = model_cfg.mc_paths {
                mc.num_paths = paths;
            }
            if let Some(antithetic) = model_cfg.mc_antithetic {
                mc.antithetic = antithetic;
            }
            if let Some(scenario) = model_cfg.mc_seed_scenario.as_deref() {
                mc.seed =
                    finstack_quant_models::monte_carlo::seed::derive_seed(&swaption.id, scenario);
            }
            return Ok(mc);
        }
        let num_paths = model_cfg.mc_paths.ok_or_else(|| {
            PricingError::model_failure_with_context(
                format!(
                    "Bermudan swaption '{}' requires explicit model_config.mc_paths \
                     (or BermudanSwaptionPricer::lsmc_with_config); implicit 50,000-path default is retired",
                    swaption.id
                ),
                PricingErrorContext::from_instrument(swaption),
            )
        })?;
        let seed = model_cfg
            .mc_seed_scenario
            .as_deref()
            .map_or(42, |scenario| {
                finstack_quant_models::monte_carlo::seed::derive_seed(&swaption.id, scenario)
            });
        Ok(Hw1fMcConfig {
            num_paths,
            seed,
            antithetic: model_cfg.mc_antithetic.unwrap_or(true),
            min_steps_between_events: 2,
            basis_degree: 3,
            oos_lsmc: true,
        })
    }

    fn effective_hw_params(
        &self,
        swaption: &BermudanSwaption,
        market: &MarketContext,
    ) -> std::result::Result<HullWhiteCalibrationParams, PricingError> {
        let params = resolve_hw1f_params(
            swaption.get_discount_curve_id().as_str(),
            &swaption.instrument_pricing_overrides.model_config,
            None,
            &format!("BermudanSwaption {}", swaption.id),
            market,
        )
        .map_err(PricingError::from)?;
        HullWhiteCalibrationParams::new(params.kappa(), params.get_sigma(0.0)?)
            .map_err(PricingError::from)
    }

    fn price_tree_raw(
        &self,
        swaption: &BermudanSwaption,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, bool), PricingError> {
        require_single_curve(
            "Bermudan tree",
            swaption.get_forward_curve_id(),
            swaption.get_discount_curve_id(),
        )?;
        let Some(LiveBermudan {
            time_to_maturity: ttm,
            exercise_times,
        }) = live_bermudan(swaption, as_of)?
        else {
            return Ok((0.0, false));
        };

        let disc = market.get_discount(swaption.get_discount_curve_id())?;
        if let Some(ref cached_tree) = self.config.prepared_model {
            let cached_config = cached_tree.tree.config();
            let resolved = resolve_hw1f_params(
                swaption.get_discount_curve_id().as_str(),
                &swaption.instrument_pricing_overrides.model_config,
                Some(
                    finstack_quant_models::rates::hull_white::HullWhiteParams::constant(
                        cached_config.kappa,
                        cached_config.get_sigma()?,
                    )?,
                ),
                &format!("BermudanSwaption {}", swaption.id),
                market,
            )?;
            if resolved.kappa().to_bits() != cached_config.kappa.to_bits()
                || resolved.get_sigma(0.0)?.to_bits() != cached_config.get_sigma()?.to_bits()
                || swaption
                    .instrument_pricing_overrides
                    .model_config
                    .tree_steps
                    .is_some_and(|steps| steps != cached_config.steps)
            {
                return Err(PricingError::model_failure_with_context(
                    "prepared Hull-White model parameters or tree configuration differ from the pricing request",
                    PricingErrorContext::from_instrument(swaption),
                ));
            }
            let valuator =
                BermudanSwaptionTreeValuator::new(swaption, cached_tree, disc.as_ref(), as_of)?;
            let pv = valuator.price()?;
            Ok((pv, true))
        } else {
            let hw_params = self.effective_hw_params(swaption, market)?;
            let tree_steps = self.effective_tree_steps(swaption)?;
            let model = if let Some(template) = self
                .risk_template
                .as_ref()
                .filter(|t| t.tree.get_origin() == as_of)
            {
                let grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(
                    template.tree.time_grid().to_vec(),
                )?;
                let discount = ModelDiscountCurve::new(disc.as_ref(), as_of)?;
                let config = HullWhiteTreeConfig::new(hw_params.kappa, hw_params.sigma, tree_steps);
                let tree = HullWhiteTree::calibrate_grid(config, &discount, grid, &exercise_times)?;
                PreparedHullWhiteModel {
                    tree: Arc::new(tree),
                }
            } else {
                PreparedHullWhiteModel::prepare(
                    hw_params,
                    tree_steps,
                    disc.as_ref(),
                    as_of,
                    ttm,
                    &exercise_times,
                )?
            };
            let valuator =
                BermudanSwaptionTreeValuator::new(swaption, &model, disc.as_ref(), as_of).map_err(
                    |e| {
                        PricingError::model_failure_with_context(
                            e.to_string(),
                            PricingErrorContext::default(),
                        )
                    },
                )?;
            let pv = valuator.price()?;
            Ok((pv, false))
        }
    }

    /// Price using Hull-White tree.
    ///
    /// If a prepared model is set on the config, it will be used
    /// directly, skipping the calibration step.
    fn price_tree(
        &self,
        swaption: &BermudanSwaption,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let (pv, used_cached_model) = self.price_tree_raw(swaption, market, as_of)?;
        if live_bermudan(swaption, as_of)?.is_none() {
            return Ok(settled_result(swaption, as_of));
        }
        let mut result = ValuationResult::stamped(
            swaption.id.as_str(),
            as_of,
            Money::from_model_value(pv, swaption.notional.currency()).map_err(|error| {
                finstack_quant_valuations_core::pricer::PricingError::from_core(
                    error,
                    finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                        swaption,
                    ),
                )
            })?,
        );

        // Record whether cached model was used (1.0 = true, 0.0 = false)
        result.set_measure(
            finstack_quant_valuations_core::metrics::MetricId::custom("used_cached_model"),
            if used_cached_model { 1.0 } else { 0.0 },
        )?;

        Ok(result)
    }

    /// Price using LSMC (Longstaff-Schwartz Monte Carlo).
    ///
    /// Uses Hull-White 1F simulation with curve-calibrated θ(t) and
    /// Longstaff-Schwartz backward induction for optimal exercise decisions.
    ///
    /// # Features
    ///
    /// - Hull-White 1F short rate simulation with exact discretization
    /// - Curve-derived piecewise θ(t) for initial curve consistency
    /// - Polynomial basis functions for regression
    /// - Antithetic variates for variance reduction
    /// - Standard error estimation in results
    fn price_lsmc(
        &self,
        swaption: &BermudanSwaption,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        Ok(self.price_lsmc_observations(swaption, market, as_of)?.0)
    }

    /// Price via Hull–White 1F LSMC and optionally return per-group held-out PV
    /// observations for paired finite-difference Student-t confidence intervals.
    pub(crate) fn price_lsmc_observations(
        &self,
        swaption: &BermudanSwaption,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(ValuationResult, Option<Vec<f64>>), PricingError> {
        require_single_curve(
            "Bermudan Hull-White",
            swaption.get_forward_curve_id(),
            swaption.get_discount_curve_id(),
        )?;
        let Some(LiveBermudan {
            time_to_maturity: ttm,
            exercise_times,
        }) = live_bermudan(swaption, as_of)?
        else {
            let mut res = settled_result(swaption, as_of);
            apply_exercise_today(swaption, market, as_of, self.key().model, &mut res)?;
            return Ok((res, None));
        };

        let hw_params = self.effective_hw_params(swaption, market)?;

        let disc = require_discount_curve(market, swaption.get_discount_curve_id().as_str())?;
        // Get exercise times in years
        // Filter exercise times to be within [0, ttm]
        let valid_exercise_times: Vec<f64> = exercise_times
            .into_iter()
            .filter(|&t| t > 0.0 && t <= ttm)
            .collect();

        if valid_exercise_times.is_empty() {
            return Err(PricingError::model_failure_with_context(
                "No exercise dates before maturity".to_string(),
                PricingErrorContext::default(),
            ));
        }

        let exercise_cashflows = swaption
            .exercise_schedule
            .effective_dates()
            .into_iter()
            .filter(|date| *date > as_of)
            .map(|date| HwSwaptionCashflows::bermudan(swaption, date, as_of))
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        let terms = HwExerciseTerms {
            strike: swaption.strike_f64()?,
            notional: swaption.notional.amount(),
            option_type: swaption.option_type,
        };

        // Build exercise-aligned time grid
        let (time_grid, exercise_indices) = self.config.lsmc_grid(&valid_exercise_times, ttm)?;

        let forward = Hw1fTermForward::new(hw_params.try_into()?, disc.as_ref(), as_of)?;

        // Precompute affine bond reconstruction coefficients (ln A(t, T), B(t, T))
        // and delayed-coupon adjustments once per exercise date instead of on
        // every simulated path.
        let mut prepared_exercises = Vec::with_capacity(exercise_indices.len());
        let mut step_to_slot = vec![None; time_grid.get_num_steps() + 1];
        for (slot, (&step, cashflows)) in
            exercise_indices.iter().zip(&exercise_cashflows).enumerate()
        {
            let t = time_grid.get_time(step)?;
            prepared_exercises.push(cashflows.prepare_affine(t, hw_params, &forward)?);
            step_to_slot[step] = Some(slot);
        }

        let exercise_value = |step: usize, short_rate: f64| {
            let slot = step_to_slot.get(step).copied().flatten().ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "LSMC exercise is absent from the prepared schedule".into(),
                )
            })?;
            let (swap_rate, _, exercise) =
                prepared_exercises[slot].evaluate_rate(short_rate, terms)?;
            Ok((swap_rate, exercise))
        };

        let lsmc_config = self.effective_mc_config(swaption)?;

        // Origin exercise policy frozen against mean training continuation (Rec 08 Cl. 9).
        let origin_exercise_value = if swaption
            .exercise_schedule
            .effective_dates()
            .contains(&as_of)
        {
            Some(exercise_today_value(swaption, disc.as_ref(), as_of)?)
        } else {
            None
        };

        let model = FittedHullWhite::new(hw_params.try_into()?, disc, as_of)?;
        let mut lsmc_pricer = SwaptionLsmcPricer::with_config(lsmc_config, model);
        if swaption.settlement == finstack_quant_valuations_core::instruments::SettlementType::Cash
            && path_request().is_some_and(|r| r.cashflows)
        {
            let dates = swaption
                .exercise_schedule
                .effective_dates()
                .into_iter()
                .filter(|date| *date > as_of);
            lsmc_pricer = lsmc_pricer.with_cash_dates(exercise_indices.iter().copied().zip(dates));
        }

        let basis = PolynomialDegree::try_from(lsmc_config.basis_degree)?;

        let out = lsmc_pricer.price_bermudan_with_grid_observations(
            exercise_value,
            &time_grid,
            &exercise_indices,
            basis,
            swaption.notional.currency(),
            origin_exercise_value,
        )?;

        let legs = 1 + usize::from(lsmc_config.antithetic);
        let mut result = ValuationResult::stamped(swaption.id.as_str(), as_of, out.estimate.mean)
            .with_details(
                finstack_quant_valuations_core::results::ValuationDetails::MonteCarlo(
                    finstack_quant_valuations_core::results::MonteCarloValuationDetails {
                        model_key: ModelKey::MonteCarloHullWhite1F,
                        standard_error: out.estimate.stderr,
                        training_paths: out.train_groups,
                        training_simulated_paths: out.train_groups * legs,
                        make_whole_training_paths: 0,
                        make_whole_training_simulated_paths: 0,
                        estimator_paths: out.estimate.num_paths,
                        simulated_paths: out.estimate.num_simulated_paths,
                        seed: lsmc_config.seed,
                        time_grid: time_grid.get_times().to_vec(),
                        sampling: out.estimate.sampling.clone(),
                    },
                ),
            );

        finstack_quant_valuations_core::instruments::pricing::monte_carlo::attach_mc_diagnostics(
            &mut result,
            &out.estimate,
        )?;
        if let Some(exercised) = out.origin_exercised {
            result.set_measure(
                finstack_quant_valuations_core::metrics::MetricId::custom("lsmc_origin_exercised"),
                if exercised { 1.0 } else { 0.0 },
            )?;
        }
        for diag in &out.date_diagnostics {
            result.set_measure(
                finstack_quant_valuations_core::metrics::MetricId::custom(format!(
                    "lsmc_date_{}_itm_groups",
                    diag.exercise_index
                )),
                diag.itm_groups as f64,
            )?;
            result.set_measure(
                finstack_quant_valuations_core::metrics::MetricId::custom(format!(
                    "lsmc_date_{}_fitted",
                    diag.exercise_index
                )),
                if diag.fitted { 1.0 } else { 0.0 },
            )?;
        }

        Ok((result, out.observations))
    }
}

impl Default for BermudanSwaptionPricer {
    fn default() -> Self {
        Self::tree()
    }
}

impl Pricer for BermudanSwaptionPricer {
    fn seed_metric_context(
        &self,
        context: &mut finstack_quant_valuations_core::metrics::MetricContext,
        metrics: &[finstack_quant_valuations_core::metrics::MetricId],
    ) -> finstack_quant_core::Result<()> {
        let mut swaption = context.instrument_as::<BermudanSwaption>()?.clone();
        let ttm = swaption.time_to_maturity(context.as_of)?;
        let exercise_metric =
            finstack_quant_valuations_core::metrics::MetricId::ExpectedExerciseTime;
        if ttm <= 0.0 || swaption.exercise_times(context.as_of)?.is_empty() {
            // Origin-only exercise with positive intrinsic has expected exercise time 0.0;
            // zero total exercise mass is unavailable (Rec 08 Cl. 6).
            if self.method == BermudanPricingMethod::HullWhiteTree
                && metrics.contains(&exercise_metric)
            {
                let has_positive_origin = swaption
                    .exercise_schedule
                    .effective_dates()
                    .contains(&context.as_of)
                    && context
                        .curves
                        .get_discount(swaption.get_discount_curve_id().as_str())
                        .ok()
                        .and_then(|disc| {
                            exercise_today_value(&swaption, disc.as_ref(), context.as_of).ok()
                        })
                        .is_some_and(|v| v > 0.0);
                if has_positive_origin {
                    context.insert_computed(exercise_metric, 0.0)?;
                } else {
                    return Err(finstack_quant_core::Error::MetricNotApplicable {
                        metric_id: exercise_metric.to_string(),
                        instrument_type: InstrumentType::BermudanSwaption.to_string(),
                    });
                }
            }
            return Ok(());
        }
        let cached = self.config.prepared_model.as_ref();
        let fallback = cached
            .map(|model| {
                let cfg = model.tree.config();
                finstack_quant_models::rates::hull_white::HullWhiteParams::constant(
                    cfg.kappa,
                    cfg.get_sigma()?,
                )
            })
            .transpose()?;
        let params = resolve_hw1f_params(
            swaption.get_discount_curve_id().as_str(),
            &swaption.instrument_pricing_overrides.model_config,
            fallback,
            &format!("BermudanSwaption {}", swaption.id),
            &context.curves,
        )?;
        let steps = if self.method == BermudanPricingMethod::HullWhiteTree {
            Some(match cached {
                Some(model) => model.tree.config().steps,
                None => self
                    .effective_tree_steps(&swaption)
                    .map_err(finstack_quant_core::Error::from)?,
            })
        } else {
            None
        };
        let config = &mut swaption.instrument_pricing_overrides.model_config;
        config.hw1f_mean_reversion = Some(params.kappa());
        config.hw1f_sigma = Some(params.get_sigma(0.0)?);
        if let Some(tree_steps) = steps {
            config.tree_steps = Some(tree_steps);
        }
        if metrics.contains(&exercise_metric) {
            if self.method != BermudanPricingMethod::HullWhiteTree {
                return Err(finstack_quant_core::Error::Validation(
                    "expected_exercise_time requires the Hull-White tree exercise policy".into(),
                ));
            }
            let tree_steps = steps.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "expected_exercise_time requires explicit tree_steps".into(),
                )
            })?;
            let disc = context
                .curves
                .get_discount(swaption.get_discount_curve_id().as_str())?;
            let fresh;
            let model = if let Some(model) = cached {
                model
            } else {
                fresh = PreparedHullWhiteModel::prepare(
                    HullWhiteCalibrationParams::new(params.kappa(), params.get_sigma(0.0)?)?,
                    tree_steps,
                    disc.as_ref(),
                    context.as_of,
                    ttm,
                    &swaption.exercise_times(context.as_of)?,
                )
                .map_err(finstack_quant_core::Error::from)?;
                &fresh
            };
            let valuator =
                BermudanSwaptionTreeValuator::new(&swaption, model, disc.as_ref(), context.as_of)?;
            let expected =
                crate::swaption::metrics::bermudan_greeks::expected_exercise_time(&valuator)?;
            context.set_instrument(Arc::new(swaption));
            context.insert_computed(exercise_metric, expected)?;
        } else {
            context.set_instrument(Arc::new(swaption));
        }
        if let finstack_quant_valuations_core::pricer::PricingDispatch::Registered {
            model,
            registry,
        } = context.clone_pricer_dispatch()
        {
            let mut risk_registry = (*registry).clone();
            let mut config = self.config.clone();
            config.prepared_model = None;
            if let Some(tree_steps) = steps {
                config.tree_steps = Some(tree_steps);
            }
            risk_registry.replace(Self {
                method: self.method,
                config,
                risk_template: cached.cloned(),
            });
            context.set_pricer_dispatch(
                finstack_quant_valuations_core::pricer::PricingDispatch::registered(
                    model,
                    Arc::new(risk_registry),
                ),
            );
        }
        Ok(())
    }

    fn key(&self) -> PricerKey {
        match self.method {
            BermudanPricingMethod::HullWhiteTree => {
                PricerKey::new(InstrumentType::BermudanSwaption, ModelKey::HullWhite1F)
            }
            BermudanPricingMethod::Lsmc => PricerKey::new(
                InstrumentType::BermudanSwaption,
                ModelKey::MonteCarloHullWhite1F,
            ),
        }
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        // Type-safe downcasting
        let swaption = finstack_quant_valuations_core::pricer::expect_inst::<BermudanSwaption>(
            instrument,
            InstrumentType::BermudanSwaption,
        )?;

        match self.method {
            BermudanPricingMethod::HullWhiteTree => {
                // When future exercises exist, `BermudanSwaptionTreeValuator`
                // handles origin exercise directly at step 0 inside rollback;
                // only origin-only schedules (no live future exercises) need
                // `apply_exercise_today`.
                let mut result = self.price_tree(swaption, market, as_of)?;
                if live_bermudan(swaption, as_of)?.is_none() {
                    apply_exercise_today(swaption, market, as_of, self.key().model, &mut result)?;
                }
                Ok(result)
            }
            // `price_lsmc` freezes origin exercise against training continuation
            // inside rollback (and calls `apply_exercise_today` when origin-only).
            BermudanPricingMethod::Lsmc => self.price_lsmc(swaption, market, as_of),
        }
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let swaption = finstack_quant_valuations_core::pricer::expect_inst::<BermudanSwaption>(
            instrument,
            InstrumentType::BermudanSwaption,
        )?;
        let value = match self.method {
            BermudanPricingMethod::HullWhiteTree => {
                let (pv, _used_cached_model) = self.price_tree_raw(swaption, market, as_of)?;
                if live_bermudan(swaption, as_of)?.is_none() {
                    apply_exercise_today_raw(swaption, market, as_of, pv)?
                } else {
                    pv
                }
            }
            BermudanPricingMethod::Lsmc => {
                // `price_lsmc` returns `MoneyEstimate::mean` stored via `Money::from_model_value`
                // (12-decimal precision, not minor-unit cent rounding) with origin exercise already applied.
                self.price_lsmc(swaption, market, as_of)?.value.amount()
            }
        };
        Ok((value, swaption.notional.currency()))
    }

    fn price_group_observations_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<Option<Vec<f64>>, PricingError> {
        if self.method != BermudanPricingMethod::Lsmc {
            return Ok(None);
        }
        let swaption = finstack_quant_valuations_core::pricer::expect_inst::<BermudanSwaption>(
            instrument,
            InstrumentType::BermudanSwaption,
        )?;
        Ok(self.price_lsmc_observations(swaption, market, as_of)?.1)
    }
}

pub(crate) fn apply_exercise_today_raw(
    swaption: &BermudanSwaption,
    market: &MarketContext,
    as_of: Date,
    continuation: f64,
) -> std::result::Result<f64, PricingError> {
    let exercise_dates = swaption.exercise_schedule.effective_dates();
    if !exercise_dates.contains(&as_of) {
        return Ok(continuation);
    }
    let discount = require_discount_curve(market, swaption.get_discount_curve_id().as_str())?;
    let exercise = exercise_today_value(swaption, discount.as_ref(), as_of)?;
    Ok(continuation.max(exercise))
}

/// Raise an engine result to the value of exercising on `as_of` when that
/// date is a live exercise date (see [`exercise_today_value`]).
///
/// # Arguments
///
/// * `swaption` - Bermudan swaption being priced.
/// * `market` - Market holding the swaption's discount curve.
/// * `as_of` - Valuation date.
/// * `model` - Registered method that produced the continuation, so only an
///   actual Hull–White rollback has its captured root updated.
/// * `result` - Engine result whose present value is updated in place.
///
/// # Errors
///
/// Returns a pricing error when the discount curve is missing or the
/// exercise-today value cannot be computed.
pub(crate) fn apply_exercise_today(
    swaption: &BermudanSwaption,
    market: &MarketContext,
    as_of: Date,
    model: ModelKey,
    result: &mut ValuationResult,
) -> std::result::Result<(), PricingError> {
    let exercise_dates = swaption.exercise_schedule.effective_dates();
    if !exercise_dates.contains(&as_of) {
        return Ok(());
    }
    let discount = require_discount_curve(market, swaption.get_discount_curve_id().as_str())?;
    let continuation = result.value.amount();
    let exercise = exercise_today_value(swaption, discount.as_ref(), as_of)?;
    let value = continuation.max(exercise);
    result.value = Money::from_model_value(value, swaption.notional.currency())?;
    // Time zero is decided against the complete continuation estimate, never
    // against individual trajectories (which may already have been streamed).
    let is_tree = model == ModelKey::HullWhite1F;
    if (is_tree && tree_window().is_some())
        || (!is_tree && path_request().is_some_and(|r| r.events))
    {
        // Rec 08 / Rec 09 cl. 8: strict `>` — equality continues.
        let decision = if exercise > continuation && exercise > 0.0 {
            "exercise"
        } else {
            "hold"
        };
        // On the final date there was no continuation engine. The aggregate
        // decision is complete in its own right and has no lattice to edit.
        let final_date = exercise_dates.last() == Some(&as_of);
        if is_tree && !final_date {
            let mut observed = false;
            update_tree(|tree| {
                observed = true;
                tree.root_value = Some(value);
                if let Some(root) = tree.nodes.first_mut().filter(|node| node.step == 0) {
                    root.continuation = Some(continuation);
                    root.exercise_value = Some(exercise);
                    root.decision = Some(decision.into());
                    root.raw_value = Some(value);
                    root.value = Some(value);
                }
            });
            if !observed {
                // A live rollback outside the requested window is still a
                // missing lattice, even if exercise was available at time zero.
                return Ok(());
            }
        }
        publish_event(PricingEvent {
            step: 0,
            time: 0.0,
            kind: decision.into(),
            value: Some(value),
            continuation: Some(continuation),
            exercise: Some(exercise),
        });
    }
    Ok(())
}

/// Message for a swaption whose forward curve differs from its discount
/// curve, which the Hull-White engines (`engine` names one) cannot price.
pub(crate) fn single_curve_only_message(engine: &str) -> String {
    format!(
        "{engine} pricing is currently single-curve only. \
         Set forward_curve_id equal to discount_curve_id or use a multi-curve-capable engine."
    )
}

/// Reject a multi-curve swaption in a single-curve Hull-White engine.
pub(crate) fn require_single_curve(
    engine: &str,
    forward_curve_id: &finstack_quant_core::types::CurveId,
    discount_curve_id: &finstack_quant_core::types::CurveId,
) -> std::result::Result<(), PricingError> {
    if forward_curve_id != discount_curve_id {
        return Err(PricingError::model_failure_with_context(
            single_curve_only_message(engine),
            PricingErrorContext::default(),
        ));
    }
    Ok(())
}

/// Discount curve `id` from `market`, reporting a miss as missing market data.
pub(crate) fn require_discount_curve(
    market: &MarketContext,
    id: &str,
) -> std::result::Result<Arc<dyn finstack_quant_core::market_data::traits::Discounting>, PricingError>
{
    market.get_discounting(id).map_err(|e| {
        PricingError::missing_market_data_with_context(
            e.to_string(),
            PricingErrorContext::default(),
        )
    })
}

/// Zero-value result for a Bermudan with no remaining optionality.
pub(crate) fn settled_result(swaption: &BermudanSwaption, as_of: Date) -> ValuationResult {
    ValuationResult::stamped(
        swaption.id.as_str(),
        as_of,
        Money::from((0_i64, swaption.notional.currency())),
    )
}

/// Inputs of a live Bermudan for the Hull-White tree and LSMC engines.
struct LiveBermudan {
    time_to_maturity: f64,
    exercise_times: Vec<f64>,
}

/// Lifecycle preamble of the Hull-White tree and LSMC engines: `None` once
/// the swap has matured or the last exercise date has passed (the position
/// is settled at zero and needs no market data), else the time to maturity
/// and remaining exercise times.
fn live_bermudan(
    swaption: &BermudanSwaption,
    as_of: Date,
) -> std::result::Result<Option<LiveBermudan>, PricingError> {
    let time_to_maturity = swaption.time_to_maturity(as_of)?;
    if time_to_maturity <= 0.0 {
        return Ok(None);
    }
    let exercise_times = swaption.exercise_times(as_of)?;
    if exercise_times.is_empty() {
        return Ok(None);
    }
    Ok(Some(LiveBermudan {
        time_to_maturity,
        exercise_times,
    }))
}

#[cfg(test)]
mod lsmc_diagnostics_tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn tree_resolution_bounds_each_interval_between_exact_events() {
        // With an eight-month maximum, the first year and the last
        // year each need two half-year intervals.
        let grid = bermudan_tree_grid(2.0, 3, &[1.0]).expect("grid");
        assert_eq!(grid.get_times(), &[0.0, 0.5, 1.0, 1.5, 2.0]);
        assert!(bermudan_tree_grid(2.0, usize::MAX, &[1.0]).is_err());
        assert!(bermudan_tree_grid(2.0, 3, &[2.1]).is_err());
    }

    #[test]
    fn capture_bermudan_exercise_today_is_one_aggregate_decision() {
        use finstack_quant_models::capture::{
            CaptureRequest, PathRequest, TreeWindow, with_capture,
        };

        let mut swaption = BermudanSwaption::example().expect("swaption");
        let as_of = swaption.exercise_schedule.effective_dates()[0];
        let model = &mut swaption.instrument_pricing_overrides.model_config;
        model.hw1f_mean_reversion = Some(0.03);
        model.hw1f_sigma = Some(0.005);
        model.tree_steps = Some(50);
        model.mc_paths = Some(64);
        let curve = DiscountCurve::flat(
            "USD-OIS",
            as_of,
            0.06,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("curve");
        let exercise = exercise_today_value(&swaption, &curve, as_of).expect("exercise");
        let market = MarketContext::new().insert(curve).expect("market");
        let pricer = BermudanSwaptionPricer::tree();
        let price = || pricer.price_dyn(&swaption, &market, as_of);
        let ordinary = price().expect("ordinary price");
        let mut future_only = swaption.clone();
        future_only
            .exercise_schedule
            .exercise_dates
            .retain(|&d| d > as_of);
        let future = pricer
            .price_tree(&future_only, &market, as_of)
            .expect("future only");
        assert!(exercise > future.value.amount());
        for start_step in [0, 1] {
            let request = CaptureRequest {
                tree: Some(TreeWindow {
                    start_step,
                    ..TreeWindow::default()
                }),
                paths: None,
            };
            let (result, capture) = with_capture(Some(&request), price).expect("captured price");
            assert_eq!(result.value, ordinary.value);
            let capture = capture.expect("capture");
            let tree = capture.tree.expect("tree");
            assert_eq!(tree.root_value, Some(exercise));
            assert_eq!(capture.events.len(), 1);
            let event = &capture.events[0];
            assert_eq!(event.kind, "exercise");
            assert_eq!(event.exercise, Some(exercise));
            assert_eq!(event.continuation, Some(future.value.amount()));
            assert_eq!(event.value, tree.root_value);
            let first = &tree.nodes[0];
            assert_eq!(first.step, start_step);
            if start_step == 0 {
                assert_eq!(first.decision.as_deref(), Some("exercise"));
                assert_eq!(first.exercise_value, event.exercise);
                assert_eq!(first.continuation, event.continuation);
                assert_eq!(first.value, event.value);
            }
        }

        let request = CaptureRequest {
            tree: None,
            paths: Some(PathRequest::sample(3, 7)),
        };
        let lsmc = BermudanSwaptionPricer::lsmc();
        let (_, capture) =
            with_capture(Some(&request), || lsmc.price_dyn(&swaption, &market, as_of))
                .expect("captured LSMC");
        let capture = capture.expect("capture");
        assert_eq!(capture.events.len(), 1);
        assert_eq!(capture.events[0].exercise, Some(exercise));
        assert_eq!(capture.paths.expect("pricing observations").paths.len(), 3);

        let tree_request = CaptureRequest {
            tree: Some(TreeWindow {
                start_step: 10_000,
                ..TreeWindow::default()
            }),
            paths: None,
        };
        let (_, missed) = with_capture(Some(&tree_request), price).expect("outside live tree");
        assert!(missed.unwrap().error.is_some());

        swaption.exercise_schedule.exercise_dates = vec![as_of];
        for (engine, request) in [(&pricer, tree_request), (&lsmc, request)] {
            let (settled, capture) = with_capture(Some(&request), || {
                engine.price_dyn(&swaption, &market, as_of)
            })
            .expect("final exercise");
            let capture = capture.expect("aggregate decision");
            assert_eq!(settled.value.amount(), exercise);
            assert!(capture.tree.is_none() && capture.paths.is_none());
            assert_eq!(capture.streamed_paths, 0);
            assert!(capture.error.is_none());
            assert_eq!(capture.events.len(), 1);
            assert_eq!(capture.events[0].kind, "exercise");
            assert_eq!(capture.events[0].exercise, Some(exercise));
            assert_eq!(capture.events[0].continuation, Some(0.0));
        }
    }

    #[test]
    fn lsmc_default_grid_preserves_event_interval_policy() {
        let config = BermudanSwaptionPricerConfig::default();
        let times = [1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5];
        let (grid, indices) = config.lsmc_grid(&times, 5.0).expect("default grid");
        assert_eq!(config.mc_base_steps, None);
        assert_eq!(
            grid.get_times(),
            &[0.0, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5, 5.0]
        );
        assert_eq!(indices, [1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn lsmc_base_grid_retains_contractual_events() {
        let times = [1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5];
        for base_steps in [64, 128, 256] {
            let config = BermudanSwaptionPricerConfig {
                mc_base_steps: Some(base_steps),
                ..Default::default()
            };
            let (grid, indices) = config.lsmc_grid(&times, 5.0).expect("uniform base grid");
            // 2.5 years is already a uniform node; the seven other events split intervals.
            assert_eq!(grid.get_num_steps(), base_steps + 7);
            assert_eq!(grid.get_time(0).unwrap(), 0.0);
            assert_eq!(grid.get_time(grid.get_num_steps()).unwrap(), 5.0);
            assert!(grid.get_times().windows(2).all(|pair| pair[0] < pair[1]));
            for (&event, &index) in times.iter().zip(&indices) {
                assert_eq!(grid.get_time(index).unwrap(), event);
            }
            let changed_minimum = BermudanSwaptionPricerConfig {
                mc: Some(Hw1fMcConfig {
                    min_steps_between_events: 1000,
                    num_paths: 1_000,
                    seed: 42,
                    antithetic: true,
                    basis_degree: 3,
                    oos_lsmc: true,
                }),
                ..config
            };
            let (same_grid, same_indices) = changed_minimum
                .lsmc_grid(&times, 5.0)
                .expect("base steps own grid density");
            assert_eq!(grid.get_times(), same_grid.get_times());
            assert_eq!(indices, same_indices);
        }
    }

    #[test]
    fn lsmc_base_grid_rejects_zero_steps_and_invalid_events() {
        let zero = BermudanSwaptionPricerConfig {
            mc_base_steps: Some(0),
            ..Default::default()
        };
        assert!(zero.lsmc_grid(&[1.0], 2.0).is_err());
        let oversized = BermudanSwaptionPricerConfig {
            mc_base_steps: Some(usize::MAX),
            ..Default::default()
        };
        assert!(oversized.lsmc_grid(&[1.0], 2.0).is_err());
        let config = BermudanSwaptionPricerConfig {
            mc_base_steps: Some(64),
            ..Default::default()
        };
        for events in [&[1.0, 0.5][..], &[0.0][..], &[1.0, 1.0][..], &[3.0][..]] {
            assert!(config.lsmc_grid(events, 2.0).is_err());
            assert!(
                BermudanSwaptionPricerConfig::default()
                    .lsmc_grid(events, 2.0)
                    .is_err()
            );
        }
    }

    #[test]
    fn capture_hw_cash_payments_reconcile_without_event_or_state_storage() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        use finstack_quant_valuations_core::instruments::SettlementType;
        let as_of = date!(2026 - 01 - 15);
        let mut swaption = BermudanSwaption::example().expect("swaption");
        let model = &mut swaption.instrument_pricing_overrides.model_config;
        model.hw1f_mean_reversion = Some(0.03);
        model.hw1f_sigma = Some(0.005);
        model.mc_paths = Some(64);
        let curve = DiscountCurve::flat(
            "USD-OIS",
            as_of,
            0.06,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("curve");
        let market = MarketContext::new().insert(curve).expect("market");
        let dates = swaption.exercise_schedule.effective_dates();
        let pricer = BermudanSwaptionPricer::lsmc();
        let request = CaptureRequest {
            paths: Some(PathRequest {
                events: false,
                states: false,
                ..PathRequest::all()
            }),
            tree: None,
        };
        for settlement in [SettlementType::Cash, SettlementType::Physical] {
            swaption.settlement = settlement;
            let price = || pricer.price_dyn(&swaption, &market, as_of);
            let ordinary = price().expect("base");
            let (result, capture) = with_capture(Some(&request), price).expect("captured");
            assert_eq!(ordinary.value, result.value);
            let paths = capture.expect("requested").paths.expect("paths").paths;
            assert!(paths.iter().any(|path| path.pv > 0.0));
            for path in paths {
                assert!(path.events.is_empty() && path.times.is_empty());
                if settlement == SettlementType::Physical || path.pv == 0.0 {
                    assert!(path.cashflows.is_empty());
                    continue;
                }
                assert_eq!(path.cashflows.len(), 1);
                let payment = &path.cashflows[0];
                assert!(dates.contains(&payment.payment_date.expect("payment date")));
                assert_eq!(payment.payment_time, Some(path.outcomes["exercise_time"]));
                assert_eq!(payment.component, "cash_settlement");
                assert_eq!(payment.amount.currency(), swaption.notional.currency());
                assert!(
                    (payment.amount.amount() - path.settlement.expect("settlement").amount()).abs()
                        < 1e-8
                );
                assert!(payment.discount_factor.expect("bank discount") > 0.0);
                assert!(path.pv.is_finite() && path.pv > 0.0);
                // The captured path ties its own fields together: the
                // reported PV is the settlement at its bank discount.
                let discounted =
                    payment.amount.amount() * payment.discount_factor.expect("bank discount");
                assert!((discounted - path.pv).abs() <= 1e-12 * path.pv.max(1.0));
            }
        }
    }

    #[test]
    fn public_lsmc_counts_pricing_estimators_and_preserves_seed_determinism() {
        let as_of = date!(2026 - 01 - 15);
        let mut swaption = BermudanSwaption::example().expect("swaption");
        let model = &mut swaption.instrument_pricing_overrides.model_config;
        model.hw1f_mean_reversion = Some(0.03);
        model.hw1f_sigma = Some(0.012);
        model.mc_paths = Some(64);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat(
                    "USD-OIS",
                    as_of,
                    0.03,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("discount curve"),
            )
            .expect("insert market curve");

        for mc_base_steps in [None, Some(64)] {
            for antithetic in [false, true] {
                for oos_lsmc in [false, true] {
                    let pricer =
                        BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
                            mc_base_steps,
                            mc: Some(Hw1fMcConfig {
                                // The instrument override supplies the 64 actual streams.
                                num_paths: 16,
                                antithetic,
                                oos_lsmc,
                                seed: 42,
                                min_steps_between_events: 2,
                                basis_degree: 3,
                            }),
                            ..Default::default()
                        });
                    let result = pricer.price_dyn(&swaption, &market, as_of).expect("price");
                    let repeat = pricer.price_dyn(&swaption, &market, as_of).expect("repeat");
                    assert_eq!(
                        result.get_measures()["mc_num_paths"],
                        if oos_lsmc { 32.0 } else { 64.0 }
                    );
                    assert_eq!(result.value, repeat.value);
                    assert_eq!(
                        result.get_measures()["mc_stderr"],
                        repeat.get_measures()["mc_stderr"]
                    );
                    assert_eq!(
                        result.get_measures()["mc_ci_95_low"],
                        repeat.get_measures()["mc_ci_95_low"]
                    );
                    assert_eq!(
                        result.get_measures()["mc_ci_95_high"],
                        repeat.get_measures()["mc_ci_95_high"]
                    );
                    assert!(result.get_measures()["mc_ci_95_low"] <= result.value.amount());
                    assert!(result.get_measures()["mc_ci_95_high"] >= result.value.amount());
                }
            }
        }
        let invalid = BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
            mc_base_steps: Some(0),
            ..Default::default()
        });
        let error = invalid
            .price_dyn(&swaption, &market, as_of)
            .expect_err("public pricing must reject zero base steps");
        assert!(error.to_string().contains("mc_base_steps"));
    }

    #[test]
    fn lsmc_propagates_discount_curve_error_instead_of_nan() {
        let as_of = date!(2026 - 01 - 15);
        let mut swaption = BermudanSwaption::example().expect("swaption");
        let model = &mut swaption.instrument_pricing_overrides.model_config;
        model.hw1f_mean_reversion = Some(0.03);
        model.hw1f_sigma = Some(0.012);

        // Curve ends at 1Y with `ExtrapolationPolicy::Error`, well short of the
        // swaption's maturity, so `ModelDiscountCurve::get_df` returns an
        // explicit out-of-range validation error during affine bond preparation.
        let short_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.970_445_533_548_508_2)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .build()
            .expect("short discount curve");
        let market = MarketContext::new()
            .insert(short_curve)
            .expect("insert short curve");

        let error = BermudanSwaptionPricer::lsmc()
            .price_dyn(&swaption, &market, as_of)
            .expect_err("short curve with Error extrapolation must fail pricing");
        let msg = error.to_string();
        assert!(
            msg.contains("exceeds maximum knot"),
            "expected underlying curve extrapolation error, got: {msg}"
        );
    }
}

#[cfg(test)]
#[path = "../../../tests/performance/bermudan.rs"]
mod performance_accuracy;
