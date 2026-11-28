//! Bermudan swaption pricer implementations.

use super::hw_cashflows::{HwExerciseTerms, HwSwaptionCashflows, value_with_exercise_today};
use super::monte_carlo_lsmc::SwaptionLsmcPricer;
use super::tree_valuator::BermudanSwaptionTreeValuator;
use crate::swaption::{BermudanSwaption, CashSettlementMethod};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::Money;
use finstack_quant_models::rates::clock::ModelDiscountCurve;
use finstack_quant_models::rates::hull_white::{
    HullWhiteCalibrationParams, fd_instantaneous_forward,
};
use finstack_quant_models::trees::hull_white_tree::HullWhiteTree;
use finstack_quant_models::trees::hull_white_tree::HullWhiteTreeConfig;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::hw1f_params::{
    Hw1fParamFamily, resolve_hw1f_params,
};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext,
};
use finstack_quant_valuations_core::results::ValuationResult;
use std::sync::Arc;

use finstack_quant_models::monte_carlo::pricer::basis::PolynomialBasis;
use finstack_quant_models::monte_carlo::process::ou::{
    HullWhite1FProcess, calibrate_theta_from_curve,
};
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_models::rates::hw1f::build_event_aligned_grid;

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
    as_of: Date,
    curve_snapshot: serde_json::Value,
}

impl PreparedHullWhiteModel {
    /// Prepare a dated Hull-White tree from explicit fitted parameters.
    ///
    /// # Arguments
    ///
    /// * `params` - Fitted mean reversion in inverse years and short-rate volatility per square-root year.
    /// * `steps` - Positive tree interval count before mandatory dates are inserted.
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
        let tree = HullWhiteTree::calibrate(config, &discount, ttm, mandatory_times)?;
        Ok(Self {
            tree: Arc::new(tree),
            as_of,
            curve_snapshot: serde_json::to_value(disc).map_err(|e| {
                PricingError::model_failure_with_context(
                    e.to_string(),
                    PricingErrorContext::default(),
                )
            })?,
        })
    }

    pub(crate) fn validate_reuse(
        &self,
        disc: &DiscountCurve,
        as_of: Date,
        horizon: f64,
    ) -> finstack_quant_core::Result<()> {
        let snapshot = serde_json::to_value(disc)
            .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?;
        if as_of != self.as_of || snapshot != self.curve_snapshot {
            return Err(finstack_quant_core::Error::Validation("prepared Hull-White model valuation date or curve content differs from the pricing request".into()));
        }
        if horizon > self.tree.time_at_step(self.tree.num_steps()) + 1e-9 {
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
///
/// # Example
///
/// ```text
/// use finstack_quant_valuations_rates::swaption::BermudanSwaptionPricer;
///
/// // Create tree-based pricer with default parameters
/// let pricer = BermudanSwaptionPricer::tree();
///
/// // Create LSMC pricer
/// let lsmc_pricer = BermudanSwaptionPricer::lsmc();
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
#[derive(Debug, Clone)]
pub struct BermudanSwaptionPricerConfig {
    /// Number of tree steps for Hull-White tree pricing.
    pub tree_steps: usize,
    /// Monte Carlo settings for LSMC pricing: path count (overridable per
    /// instrument via `model_config.mc_paths`), seed, antithetic sampling,
    /// minimum sub-steps between exercise dates and regression basis degree.
    pub mc: Hw1fMcConfig,
    /// Optional number of uniform base intervals for LSMC simulation.
    ///
    /// `Some(n)` requires `n > 0` and builds `n` uniform intervals over the
    /// ACT/365F model horizon, then inserts every contractual exercise time.
    /// The resulting grid can be nonuniform and have more than `n` intervals.
    /// `None` uses the event-aligned grid controlled by
    /// `mc.min_steps_between_events`; that setting is ignored when this field
    /// is `Some`. Hull-White tree pricing does not read this field.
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
    /// Default number of Hull-White tree steps.
    pub const DEFAULT_TREE_STEPS: usize = 100;
    /// Default Monte Carlo settings for LSMC pricing.
    ///
    /// 50,000 independent estimators (100,000 simulated antithetic paths)
    /// balance accuracy and performance for typical Bermudan swaptions
    /// (standard errors of ~0.1-0.5% of option value at 10M notional). For
    /// production pricing requiring tight standard errors (<0.05% of option
    /// value), increase to 250,000 estimators. The regression
    /// uses a cubic polynomial basis with at least two simulation sub-steps
    /// between exercise dates.
    pub const DEFAULT_MC: Hw1fMcConfig = Hw1fMcConfig {
        num_paths: 50_000,
        seed: 42,
        antithetic: true,
        min_steps_between_events: 2,
        basis_degree: 3,
        oos_lsmc: false,
    };

    fn lsmc_grid(
        &self,
        exercise_times: &[f64],
        maturity: f64,
    ) -> finstack_quant_core::Result<(TimeGrid, Vec<usize>)> {
        let Some(base_steps) = self.mc_base_steps else {
            return build_event_aligned_grid(
                exercise_times,
                maturity,
                self.mc.min_steps_between_events,
            );
        };
        if base_steps == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "LSMC mc_base_steps must be greater than zero".into(),
            ));
        }
        let mut previous = 0.0;
        for &time in exercise_times {
            if !time.is_finite() || time <= previous || time > maturity {
                return Err(finstack_quant_core::Error::Validation(
                    "LSMC exercise times must increase strictly within (0, maturity]".into(),
                ));
            }
            previous = time;
        }
        let grid = TimeGrid::uniform_with_required_times(maturity, base_steps, exercise_times)?;
        let exercise_indices = exercise_times
            .iter()
            .map(|&time| grid.get_index(time))
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        Ok((grid, exercise_indices))
    }
}

impl Default for BermudanSwaptionPricerConfig {
    fn default() -> Self {
        Self {
            tree_steps: Self::DEFAULT_TREE_STEPS,
            mc: Self::DEFAULT_MC,
            mc_base_steps: None,
            prepared_model: None,
        }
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
    /// The default config uses 100,000 paths. For 10M notional Bermudan
    /// swaptions, this typically produces standard errors of ~0.1-0.5% of the
    /// option value. Increase to 500,000 paths for production-grade accuracy
    /// (<0.05% SE).
    pub fn lsmc_with_config(config: BermudanSwaptionPricerConfig) -> Self {
        Self {
            method: BermudanPricingMethod::Lsmc,
            config,
            risk_template: None,
        }
    }

    fn effective_tree_steps(&self, swaption: &BermudanSwaption) -> usize {
        swaption
            .instrument_pricing_overrides
            .model_config
            .tree_steps
            .unwrap_or(self.config.tree_steps)
    }

    fn effective_mc_paths(&self, swaption: &BermudanSwaption) -> usize {
        swaption
            .instrument_pricing_overrides
            .model_config
            .mc_paths
            .unwrap_or(self.config.mc.num_paths)
    }

    fn effective_hw_params(
        &self,
        swaption: &BermudanSwaption,
        market: &MarketContext,
    ) -> std::result::Result<HullWhiteCalibrationParams, PricingError> {
        resolve_hw1f_params(
            Hw1fParamFamily::Swaption,
            swaption.get_discount_curve_id().as_str(),
            &swaption.instrument_pricing_overrides.model_config,
            None,
            &format!("BermudanSwaption {}", swaption.id),
            market,
        )
        .map_err(PricingError::from)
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
        require_single_curve(
            "Bermudan tree",
            swaption.get_forward_curve_id(),
            swaption.get_discount_curve_id(),
        )?;
        // Once the last exercise date has passed there is no remaining
        // optionality: the instrument is settled rather than calibrating a
        // tree with an empty exercise grid.
        let Some(LiveBermudan {
            disc,
            time_to_maturity: ttm,
            exercise_times,
        }) = live_bermudan(swaption, market, as_of)?
        else {
            return Ok(settled_result(swaption, as_of));
        };

        // Use a prepared model if available, otherwise prepare a request-local tree.
        let (pv, used_cached_model) = if let Some(ref cached_tree) = self.config.prepared_model {
            let cached_config = cached_tree.tree.config();
            let resolved = resolve_hw1f_params(
                Hw1fParamFamily::Swaption,
                swaption.get_discount_curve_id().as_str(),
                &swaption.instrument_pricing_overrides.model_config,
                Some(HullWhiteCalibrationParams::new(
                    cached_config.kappa,
                    cached_config.sigma,
                )?),
                &format!("BermudanSwaption {}", swaption.id),
                market,
            )?;
            if resolved.kappa.to_bits() != cached_config.kappa.to_bits()
                || resolved.sigma.to_bits() != cached_config.sigma.to_bits()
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
            // Validate and reuse the prepared model.
            let valuator =
                BermudanSwaptionTreeValuator::new(swaption, cached_tree, disc.as_ref(), as_of)?;
            let pv = valuator.price()?;
            (pv, true)
        } else {
            // Prepare a request-local tree (O(Steps × Time) per instrument).
            let hw_params = self.effective_hw_params(swaption, market)?;
            // Thread exercise dates into the tree grid so Bermudan exercise
            // decisions land exactly on grid points.
            let tree_steps = self.effective_tree_steps(swaption);
            let mut mandatory_times = exercise_times;
            let horizon = if let Some(template) = &self.risk_template {
                let elapsed =
                    finstack_quant_models::rates::clock::model_time(template.as_of, as_of);
                mandatory_times.extend(
                    template
                        .tree
                        .time_grid()
                        .iter()
                        .map(|time| time - elapsed)
                        .filter(|time| *time > 0.0),
                );
                (template.tree.time_at_step(template.tree.num_steps()) - elapsed).max(ttm)
            } else {
                ttm
            };
            let model = PreparedHullWhiteModel::prepare(
                hw_params,
                tree_steps,
                disc.as_ref(),
                as_of,
                horizon,
                &mandatory_times,
            )?;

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
            (pv, false)
        };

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
        result.measures.insert(
            finstack_quant_valuations_core::metrics::MetricId::custom("used_cached_model"),
            if used_cached_model { 1.0 } else { 0.0 },
        );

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
        if swaption.bermudan_type == crate::swaption::BermudanType::NonCoTerminal {
            return Err(PricingError::model_failure_with_context(
                "Non-co-terminal Bermudan swaptions are not supported by LSMC; \
                 each exercise date would require a different swap end date. \
                 Use BermudanType::CoTerminal instead.",
                PricingErrorContext::from_instrument(swaption),
            ));
        }
        require_single_curve(
            "Bermudan Hull-White",
            swaption.get_forward_curve_id(),
            swaption.get_discount_curve_id(),
        )?;
        let Some(LiveBermudan {
            disc,
            time_to_maturity: ttm,
            exercise_times,
        }) = live_bermudan(swaption, market, as_of)?
        else {
            return Ok(settled_result(swaption, as_of));
        };

        let hw_params = self.effective_hw_params(swaption, market)?;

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
            .map(|date| {
                HwSwaptionCashflows::new(
                    &swaption.underlying_fixed_leg,
                    &swaption.underlying_float_leg,
                    date,
                    as_of,
                    swaption.settlement,
                    CashSettlementMethod::CollateralizedCashPrice,
                )
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        let terms = HwExerciseTerms {
            strike: swaption.strike_f64()?,
            notional: swaption.notional.amount(),
            option_type: swaption.option_type,
        };

        // Build exercise-aligned time grid
        let (time_grid, exercise_indices) = self.config.lsmc_grid(&valid_exercise_times, ttm)?;

        // Build θ(t) times for calibration (use grid times)
        let theta_times: Vec<f64> = time_grid
            .times()
            .iter()
            .copied()
            .filter(|&t| t <= ttm)
            .collect();

        let model_curve = ModelDiscountCurve::new(disc.as_ref(), as_of)?;
        let discount_fn = FallibleDiscountFn::new(&model_curve);

        // Calibrate Hull-White parameters from discount curve
        let hw_params = calibrate_theta_from_curve(
            hw_params.kappa,
            hw_params.sigma,
            |t| discount_fn.eval(t),
            &theta_times,
        )
        .map_err(|error| {
            if let Some(curve_err) = discount_fn.take_error() {
                PricingError::from_core(curve_err, PricingErrorContext::default())
            } else {
                PricingError::model_failure_with_context(
                    error.to_string(),
                    PricingErrorContext::default(),
                )
            }
        })?;
        if let Some(curve_err) = discount_fn.take_error() {
            return Err(PricingError::from_core(
                curve_err,
                PricingErrorContext::default(),
            ));
        }

        // Initial short rate f(0,0) of the `as_of`-rebased curve: the same
        // estimator the θ fit starts its mean recursion from.
        let initial_rate = match fd_instantaneous_forward(&|t| discount_fn.eval(t), 0.0) {
            Some(rate) => {
                if let Some(curve_err) = discount_fn.take_error() {
                    return Err(PricingError::from_core(
                        curve_err,
                        PricingErrorContext::default(),
                    ));
                }
                rate
            }
            None => {
                if let Some(curve_err) = discount_fn.take_error() {
                    return Err(PricingError::from_core(
                        curve_err,
                        PricingErrorContext::default(),
                    ));
                }
                return Err(PricingError::model_failure_with_context(
                    "discount curve has a non-positive discount factor at the valuation date"
                        .to_string(),
                    PricingErrorContext::default(),
                ));
            }
        };

        // Precompute affine bond reconstruction coefficients (ln A(t, T), B(t, T))
        // and delayed-coupon adjustments once per exercise date instead of on
        // every simulated path.
        let mut prepared_exercises = Vec::with_capacity(exercise_indices.len());
        let mut step_to_slot = vec![None; time_grid.num_steps() + 1];
        for (slot, (&step, cashflows)) in
            exercise_indices.iter().zip(&exercise_cashflows).enumerate()
        {
            let t = time_grid.time(step);
            let sigma = hw_params.sigma_at_time(t)?;
            let prepared =
                cashflows.prepare_affine(t, hw_params.model.kappa, sigma, |u| discount_fn.eval(u));
            if let Some(curve_err) = discount_fn.take_error() {
                return Err(PricingError::from_core(
                    curve_err,
                    PricingErrorContext::default(),
                ));
            }
            prepared_exercises.push(prepared?);
            step_to_slot[step] = Some(slot);
        }

        let exercise_value = |step: usize, short_rate: f64| {
            let slot = step_to_slot.get(step).copied().flatten().ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "LSMC exercise is absent from the prepared schedule".into(),
                )
            })?;
            prepared_exercises[slot].evaluate_rate(short_rate, terms)
        };
        let hw_process = HullWhite1FProcess::new(hw_params);

        let mc_paths = self.effective_mc_paths(swaption);
        let lsmc_config = Hw1fMcConfig {
            num_paths: mc_paths,
            ..self.config.mc
        };

        let lsmc_pricer = SwaptionLsmcPricer::with_config(lsmc_config, hw_process);

        let basis = PolynomialBasis::new(self.config.mc.basis_degree)?;

        let estimate = lsmc_pricer.price_bermudan_with_grid(
            exercise_value,
            initial_rate,
            &time_grid,
            &exercise_indices,
            &basis,
            swaption.notional.currency(),
        )?;

        let mut result = ValuationResult::stamped(swaption.id.as_str(), as_of, estimate.mean);

        result.measures.insert(
            finstack_quant_valuations_core::metrics::MetricId::custom("mc_stderr"),
            estimate.stderr,
        );
        result.measures.insert(
            finstack_quant_valuations_core::metrics::MetricId::custom("lsmc_num_paths"),
            estimate.num_paths as f64,
        );
        result.measures.insert(
            finstack_quant_valuations_core::metrics::MetricId::custom("lsmc_seed"),
            self.config.mc.seed as f64,
        );
        let (ci_low, ci_high) = estimate.ci_95;
        result.measures.insert(
            finstack_quant_valuations_core::metrics::MetricId::custom("lsmc_ci95_low"),
            ci_low.amount(),
        );
        result.measures.insert(
            finstack_quant_valuations_core::metrics::MetricId::custom("lsmc_ci95_high"),
            ci_high.amount(),
        );

        Ok(result)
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
            // No remaining exercise: the tree policy publishes zero.
            if self.method == BermudanPricingMethod::HullWhiteTree
                && metrics.contains(&exercise_metric)
            {
                context.computed.insert(exercise_metric, 0.0);
            }
            return Ok(());
        }
        let cached = self.config.prepared_model.as_ref();
        let fallback = cached
            .map(|model| {
                let cfg = model.tree.config();
                HullWhiteCalibrationParams::new(cfg.kappa, cfg.sigma)
            })
            .transpose()?;
        let params = resolve_hw1f_params(
            Hw1fParamFamily::Swaption,
            swaption.get_discount_curve_id().as_str(),
            &swaption.instrument_pricing_overrides.model_config,
            fallback,
            &format!("BermudanSwaption {}", swaption.id),
            &context.curves,
        )?;
        let steps = cached.map_or_else(
            || self.effective_tree_steps(&swaption),
            |model| model.tree.config().steps,
        );
        let config = &mut swaption.instrument_pricing_overrides.model_config;
        config.hw1f_mean_reversion = Some(params.kappa);
        config.hw1f_sigma = Some(params.sigma);
        config.tree_steps = Some(steps);
        if metrics.contains(&exercise_metric) {
            if self.method != BermudanPricingMethod::HullWhiteTree {
                return Err(finstack_quant_core::Error::Validation(
                    "expected_exercise_time requires the Hull-White tree exercise policy".into(),
                ));
            }
            let disc = context
                .curves
                .get_discount(swaption.get_discount_curve_id().as_str())?;
            let fresh;
            let model = if let Some(model) = cached {
                model
            } else {
                fresh = PreparedHullWhiteModel::prepare(
                    params,
                    steps,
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
            context.computed.insert(exercise_metric, expected);
        }
        context.set_instrument(Arc::new(swaption));
        if let finstack_quant_valuations_core::pricer::PricingDispatch::Registered {
            model,
            registry,
        } = context.clone_pricer_dispatch()
        {
            let mut risk_registry = (*registry).clone();
            let mut config = self.config.clone();
            config.prepared_model = None;
            config.tree_steps = steps;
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

        let mut result = match self.method {
            BermudanPricingMethod::HullWhiteTree => self.price_tree(swaption, market, as_of),
            BermudanPricingMethod::Lsmc => self.price_lsmc(swaption, market, as_of),
        }?;
        apply_exercise_today(swaption, market, as_of, &mut result)?;
        Ok(result)
    }
}

/// Raise an engine result to the value of exercising on `as_of` when that
/// date is a live exercise date (see [`value_with_exercise_today`]).
///
/// # Arguments
///
/// * `swaption` - Bermudan swaption being priced.
/// * `market` - Market holding the swaption's discount curve.
/// * `as_of` - Valuation date.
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
    result: &mut ValuationResult,
) -> std::result::Result<(), PricingError> {
    if !swaption
        .exercise_schedule
        .effective_dates()
        .contains(&as_of)
    {
        return Ok(());
    }
    let discount = require_discount_curve(market, swaption.get_discount_curve_id().as_str())?;
    let value =
        value_with_exercise_today(swaption, discount.as_ref(), as_of, result.value.amount())?;
    result.value = Money::from_model_value(value, swaption.notional.currency())?;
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
) -> std::result::Result<Arc<DiscountCurve>, PricingError> {
    market.get_discount(id).map_err(|e| {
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

/// Adapter bridging a fallible [`ModelDiscountCurve`] into the `Fn(f64) -> f64`
/// discount-factor callbacks expected by Hull-White calibration and bond helpers.
///
/// Latches the first curve evaluation error and returns a non-positive sentinel
/// (`0.0`) so `fd_instantaneous_forward` and `hw_ln_a` abort immediately and
/// callers propagate the original curve error instead of a generic failure.
struct FallibleDiscountFn<'a> {
    curve: &'a ModelDiscountCurve<'a>,
    first_error: std::cell::RefCell<Option<finstack_quant_core::Error>>,
}

impl<'a> FallibleDiscountFn<'a> {
    fn new(curve: &'a ModelDiscountCurve<'a>) -> Self {
        Self {
            curve,
            first_error: std::cell::RefCell::new(None),
        }
    }

    fn eval(&self, t: f64) -> f64 {
        match self.curve.get_df(t) {
            Ok(df) => df,
            Err(err) => {
                let mut slot = self.first_error.borrow_mut();
                if slot.is_none() {
                    *slot = Some(err);
                }
                0.0
            }
        }
    }

    fn take_error(&self) -> Option<finstack_quant_core::Error> {
        self.first_error.borrow_mut().take()
    }
}

/// Inputs of a live Bermudan for the Hull-White tree and LSMC engines.
struct LiveBermudan {
    disc: Arc<DiscountCurve>,
    time_to_maturity: f64,
    exercise_times: Vec<f64>,
}

/// Lifecycle preamble of the Hull-White tree and LSMC engines: `None` once
/// the swap has matured or the last exercise date has passed (the position
/// is settled at zero and needs no market data), else the discount curve,
/// time to maturity and remaining exercise times. The discount curve is
/// read only after the lifecycle checks, so a settled position does not
/// fail on an absent curve.
fn live_bermudan(
    swaption: &BermudanSwaption,
    market: &MarketContext,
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
    let disc = require_discount_curve(market, swaption.get_discount_curve_id().as_str())?;
    Ok(Some(LiveBermudan {
        disc,
        time_to_maturity,
        exercise_times,
    }))
}

#[cfg(test)]
mod lsmc_diagnostics_tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn lsmc_default_grid_preserves_event_interval_policy() {
        let config = BermudanSwaptionPricerConfig::default();
        let times = [1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5];
        let (grid, indices) = config.lsmc_grid(&times, 5.0).expect("default grid");
        let (reference, reference_indices) =
            build_event_aligned_grid(&times, 5.0, config.mc.min_steps_between_events)
                .expect("event-interval reference");
        assert_eq!(config.mc_base_steps, None);
        assert_eq!(grid.times(), reference.times());
        assert_eq!(indices, reference_indices);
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
            assert_eq!(grid.num_steps(), base_steps + 7);
            assert_eq!(grid.time(0), 0.0);
            assert_eq!(grid.time(grid.num_steps()), 5.0);
            assert!(grid.times().windows(2).all(|pair| pair[0] < pair[1]));
            for (&event, &index) in times.iter().zip(&indices) {
                assert_eq!(grid.time(index), event);
            }
            let changed_minimum = BermudanSwaptionPricerConfig {
                mc: Hw1fMcConfig {
                    min_steps_between_events: 1000,
                    ..config.mc
                },
                ..config
            };
            let (same_grid, same_indices) = changed_minimum
                .lsmc_grid(&times, 5.0)
                .expect("base steps own grid density");
            assert_eq!(grid.times(), same_grid.times());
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
        let config = BermudanSwaptionPricerConfig {
            mc_base_steps: Some(64),
            ..Default::default()
        };
        for events in [&[1.0, 0.5][..], &[0.0][..], &[1.0, 1.0][..], &[3.0][..]] {
            assert!(config.lsmc_grid(events, 2.0).is_err());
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
            .try_insert(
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
                            mc: Hw1fMcConfig {
                                // The instrument override supplies the 64 actual streams.
                                num_paths: 16,
                                antithetic,
                                oos_lsmc,
                                seed: 42,
                                ..BermudanSwaptionPricerConfig::DEFAULT_MC
                            },
                            ..Default::default()
                        });
                    let result = pricer.price_dyn(&swaption, &market, as_of).expect("price");
                    let repeat = pricer.price_dyn(&swaption, &market, as_of).expect("repeat");
                    assert_eq!(
                        result.measures["lsmc_num_paths"],
                        if oos_lsmc { 32.0 } else { 64.0 }
                    );
                    assert_eq!(result.value, repeat.value);
                    assert_eq!(result.measures["mc_stderr"], repeat.measures["mc_stderr"]);
                    assert_eq!(
                        result.measures["lsmc_ci95_low"],
                        repeat.measures["lsmc_ci95_low"]
                    );
                    assert_eq!(
                        result.measures["lsmc_ci95_high"],
                        repeat.measures["lsmc_ci95_high"]
                    );
                    assert!(result.measures["lsmc_ci95_low"] <= result.value.amount());
                    assert!(result.measures["lsmc_ci95_high"] >= result.value.amount());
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
        model.mc_paths = Some(32);

        // Curve ends at 1Y with `ExtrapolationPolicy::Error`, well short of the
        // swaption's maturity, so `ModelDiscountCurve::get_df` returns an
        // explicit out-of-range validation error during θ(t) calibration.
        let short_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, (-0.03_f64).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .build()
            .expect("short discount curve");
        let market = MarketContext::new()
            .try_insert(short_curve)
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

    #[test]
    fn fallible_discount_fn_latches_first_curve_error() {
        use finstack_quant_core::market_data::traits::Discounting;
        use finstack_quant_core::types::CurveId;

        struct FailingFutureCurve {
            id: CurveId,
            base_date: Date,
        }

        impl Discounting for FailingFutureCurve {
            fn id(&self) -> &CurveId {
                &self.id
            }

            fn base_date(&self) -> Date {
                self.base_date
            }

            fn df(&self, t: f64) -> finstack_quant_core::Result<f64> {
                if t == 0.0 {
                    Ok(1.0)
                } else {
                    Err(finstack_quant_core::Error::Validation(format!(
                        "synthetic curve failure at t={t}"
                    )))
                }
            }

            fn instantaneous_forward(&self, t: f64) -> finstack_quant_core::Result<f64> {
                Err(finstack_quant_core::Error::Validation(format!(
                    "synthetic forward failure at t={t}"
                )))
            }
        }

        let curve = FailingFutureCurve {
            id: CurveId::new("FAIL-DISC"),
            base_date: date!(2026 - 01 - 15),
        };
        let model_curve = ModelDiscountCurve::new(&curve, curve.base_date).expect("rebased curve");
        let adapter = FallibleDiscountFn::new(&model_curve);

        assert!(fd_instantaneous_forward(&|t| adapter.eval(t), 0.0).is_none());
        let err = adapter
            .take_error()
            .expect("adapter must latch underlying curve error");
        assert!(
            err.to_string().contains("synthetic curve failure"),
            "unexpected latched error: {err}"
        );
        assert!(adapter.take_error().is_none());
    }
}

#[cfg(test)]
#[path = "../../../tests/performance/bermudan.rs"]
mod performance_accuracy;
