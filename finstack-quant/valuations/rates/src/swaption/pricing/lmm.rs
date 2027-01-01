//! Bermudan swaption pricer using LMM/BGM Monte Carlo dynamics.
//!
//! Wraps the standalone `price_bermudan_lmm` engine in the `Pricer` trait
//! so it can be dispatched via the pricing registry under
//! `(BermudanSwaption, LmmMonteCarlo)`.

use super::bermudan::{apply_exercise_today, require_discount_curve, settled_result};
use super::hw_cashflows::exercise_today_value;
use super::lmm_bermudan::{
    LmmBermudanOptions, LmmBermudanSwap, LsmcDateDiagnostic, price_bermudan_lmm_raw_with_options,
};
use crate::swaption::BermudanSwaption;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::dates::{DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_models::monte_carlo::process::lmm::LmmParams;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::SettlementType;
pub use finstack_quant_valuations_core::instruments::pricing_overrides::{
    LmmBermudanConfig, LmmLoadingProfile,
};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Bermudan swaption pricer using LMM/BGM Monte Carlo with LSMC exercise.
///
/// Builds [`LmmParams`] from the swaption's canonical underlying fixed-leg
/// schedule from the earliest future exercise and a single discount curve,
/// then delegates to `price_bermudan_lmm` for
/// LSMC-based Bermudan exercise valuation.
///
/// # Parameter Construction
///
/// Supports physical, co-terminal exercise on tenor start dates, matching fixed
/// and simple floating schedules, zero spread/reset lag, and payments exactly
/// at accrual ends. Projection and both discount curve identifiers must match.
/// Unsupported contracts fail before simulation. A flat 2-factor loading structure is used
/// (a linear-decay proxy for the first two principal components of the
/// forward-rate correlation matrix). The *shape* of the loadings is fixed,
/// and their overall scale comes exclusively from the positive, finite
/// `model_config.lmm_base_vol` input. Calibration is an explicit upstream
/// operation; this pricer never queries a volatility surface.
#[derive(Default)]
pub struct BermudanSwaptionLmmPricer {
    lmm_config: Option<LmmBermudanConfig>,
}

/// Validate the physical co-terminal, single-curve, matching-schedule contract
/// gate required for LMM Bermudan pricing.
///
/// Runs before any valuation-origin (`ttm <= 0` or `exercise_times.is_empty()`)
/// branch so unsupported contracts can never bypass the LMM gate via the
/// exercise-today or settled-result path.
fn validate_contract(swaption: &BermudanSwaption) -> std::result::Result<(), PricingError> {
    let fixed = &swaption.underlying_fixed_leg;
    let float = &swaption.underlying_float_leg;
    let unsupported = |reason: &str| {
        PricingError::model_failure_with_context(
            format!("LMM unsupported contract: {reason}"),
            PricingErrorContext::default(),
        )
    };
    if fixed.discount_curve_id != float.discount_curve_id
        || fixed.discount_curve_id != float.forward_curve_id
    {
        return Err(unsupported(
            "projection and both discount curves must be identical",
        ));
    }
    if swaption.settlement != SettlementType::Physical {
        return Err(unsupported("requires physical co-terminal settlement"));
    }
    if !float.spread_bp.is_zero()
        || float.reset_lag_days != 0
        || float.compounding != FloatingLegCompounding::Simple
    {
        return Err(unsupported(
            "requires zero floating spread, zero reset lag, and simple compounding",
        ));
    }
    if fixed.start != float.start
        || fixed.end != float.end
        || fixed.frequency != float.frequency
        || fixed.day_count != float.day_count
        || fixed.stub != float.stub
        || fixed.end_of_month != float.end_of_month
        || fixed.business_day_convention != float.business_day_convention
        || fixed.calendar_id != float.calendar_id
        || fixed.payment_lag_days != 0
        || float.payment_lag_days != 0
    {
        return Err(unsupported(
            "fixed and floating schedules must match with zero payment lag",
        ));
    }
    let periods = swaption.fixed_schedule_periods().map_err(|e| {
        PricingError::model_failure_with_context(
            format!("LMM tenor schedule construction failed: {e}"),
            PricingErrorContext::default(),
        )
    })?;
    if periods.is_empty() {
        return Err(PricingError::model_failure_with_context(
            "LMM requires at least one fixed-leg schedule period".to_string(),
            PricingErrorContext::default(),
        ));
    }
    if periods
        .iter()
        .any(|period| period.get_payment_date() != period.get_accrual_end())
    {
        return Err(unsupported(
            "payment dates must equal accrual ends without business-day displacement",
        ));
    }
    if swaption
        .exercise_schedule
        .effective_dates()
        .iter()
        .any(|date| {
            !periods
                .iter()
                .any(|period| period.get_accrual_start() == *date)
        })
    {
        return Err(unsupported(
            "exercise dates must equal tenor accrual starts",
        ));
    }
    Ok(())
}

impl BermudanSwaptionLmmPricer {
    /// Create a pricer with an explicit checked [`LmmBermudanConfig`].
    ///
    /// Uses the authored `displacement`, `loading_profile`, disjoint
    /// `train_groups`/`price_groups` budgets, and out-of-sample LSMC policy
    /// directly during [`Pricer::price_dyn`] without curve-derived shift inference.
    ///
    /// # Arguments
    ///
    /// * `lmm_config` - Explicit validated LMM run configuration.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `lmm_config` fails [`LmmBermudanConfig::validate`]
    /// or if `train_groups + price_groups` overflows `usize`.
    pub fn with_lmm_config(lmm_config: LmmBermudanConfig) -> finstack_quant_core::Result<Self> {
        lmm_config.validate()?;
        lmm_config
            .train_groups
            .checked_add(lmm_config.price_groups)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "LMM train_groups + price_groups overflows usize".into(),
                )
            })?;
        Ok(Self {
            lmm_config: Some(lmm_config),
        })
    }

    /// Build LMM parameters with explicit displacement and loading profile,
    /// enforcing the exact shifted-support inequalities across the retained strip.
    ///
    /// # Arguments
    ///
    /// * `swaption` - Physical co-terminal Bermudan contract with matching schedules.
    /// * `disc` - Discount curve used for single-curve forward initialization.
    /// * `as_of` - Valuation date defining ACT/365F model time zero.
    /// * `base_vol` - Positive finite annualized decimal loading scale.
    /// * `displacement` - Explicit finite signed common displacement `d`.
    /// * `loading_profile` - Explicit versioned two-factor loading shape.
    ///
    /// # Errors
    ///
    /// Returns a pricing error for unsupported contractual terms, non-finite
    /// or non-positive scale, non-finite displacement, or any retained period
    /// violating `F_i + d > 0`, `1 + tau_i * F_i > 0`, or `tau_i * d <= 1`.
    pub fn build_lmm_params_checked(
        swaption: &BermudanSwaption,
        disc: &dyn Discounting,
        as_of: finstack_quant_core::dates::Date,
        base_vol: f64,
        displacement: f64,
        loading_profile: LmmLoadingProfile,
    ) -> std::result::Result<LmmParams, PricingError> {
        if !displacement.is_finite() {
            return Err(PricingError::model_failure_with_context(
                format!("LMM displacement must be finite, got {displacement}"),
                PricingErrorContext::default(),
            ));
        }
        Self::build_lmm_params_inner(
            swaption,
            disc,
            as_of,
            base_vol,
            displacement,
            loading_profile,
        )
    }

    fn build_lmm_params_inner(
        swaption: &BermudanSwaption,
        disc: &dyn Discounting,
        as_of: finstack_quant_core::dates::Date,
        base_vol: f64,
        displacement: f64,
        loading_profile: LmmLoadingProfile,
    ) -> std::result::Result<LmmParams, PricingError> {
        if !base_vol.is_finite() || base_vol <= 0.0 {
            return Err(PricingError::model_failure_with_context(
                format!("LMM base_vol must be positive and finite, got {base_vol}"),
                PricingErrorContext::default(),
            ));
        }
        validate_contract(swaption)?;
        let periods = swaption.fixed_schedule_periods().map_err(|e| {
            PricingError::model_failure_with_context(
                format!("LMM tenor schedule construction failed: {e}"),
                PricingErrorContext::default(),
            )
        })?;
        let unsupported = |reason: &str| {
            PricingError::model_failure_with_context(
                format!("LMM unsupported contract: {reason}"),
                PricingErrorContext::default(),
            )
        };
        let next_exercise = swaption
            .exercise_schedule
            .effective_dates()
            .into_iter()
            .find(|date| *date > as_of)
            .ok_or_else(|| unsupported("requires at least one future exercise date"))?;
        let original_num_forwards = periods.len();
        let first_live =
            periods.partition_point(|period| period.get_accrual_start() < next_exercise);
        let periods = &periods[first_live..];
        let mut tenor_dates = Vec::with_capacity(periods.len() + 1);
        tenor_dates.push(next_exercise);
        tenor_dates.extend(periods.iter().map(|period| period.get_accrual_end()));

        let tenors: Vec<f64> = tenor_dates
            .iter()
            .map(|&date| DayCount::Act365F.year_fraction(as_of, date, DayCountContext::default()))
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;

        let num_forwards = tenors.len() - 1;
        if num_forwards == 0 {
            return Err(PricingError::model_failure_with_context(
                "LMM requires at least one forward rate period".to_string(),
                PricingErrorContext::default(),
            ));
        }

        // Contractual accruals come from the canonical fixed-leg schedule and
        // therefore retain its day count, stubs, EOM rule, and calendar policy.
        let accrual_factors = periods
            .iter()
            .map(|period| period.get_accrual_year_fraction())
            .collect::<Vec<_>>();

        // Initialize each LMM tenor forward from its canonical market role.
        let mut initial_forwards: Vec<f64> = Vec::with_capacity(num_forwards);
        for i in 0..num_forwards {
            let tau = accrual_factors[i];
            if !tau.is_finite() || tau <= 0.0 {
                return Err(PricingError::model_failure_with_context(
                    format!("LMM schedule has invalid accrual in period {i}: {tau}"),
                    PricingErrorContext::default(),
                ));
            }
            let fwd = {
                let df_start = disc.df_between_dates(as_of, tenor_dates[i])?;
                let df_end = disc.df_between_dates(as_of, tenor_dates[i + 1])?;
                if !df_start.is_finite() || !df_end.is_finite() || df_start <= 0.0 || df_end <= 0.0
                {
                    return Err(PricingError::model_failure_with_context(
                        format!(
                            "LMM forward bootstrap has invalid discount factors in period {i}: \
                             df_start={df_start}, df_end={df_end}"
                        ),
                        PricingErrorContext::default(),
                    ));
                }
                (df_start.ln() - df_end.ln()).exp_m1() / tau
            };
            if !fwd.is_finite() {
                return Err(PricingError::model_failure_with_context(
                    format!("LMM forward initialization is non-finite in period {i}: {fwd}"),
                    PricingErrorContext::default(),
                ));
            }
            initial_forwards.push(fwd);
        }

        for (i, (&fwd, &tau)) in initial_forwards.iter().zip(&accrual_factors).enumerate() {
            if fwd + displacement <= 0.0 || 1.0 + tau * fwd <= 0.0 || tau * displacement > 1.0 {
                return Err(PricingError::model_failure_with_context(
                    format!(
                        "LMM shifted-support check failed in period {i}: F={fwd}, tau={tau}, d={displacement}"
                    ),
                    PricingErrorContext::default(),
                ));
            }
        }
        let displacements = vec![displacement; num_forwards];

        let loading_shapes: Vec<[f64; 3]> = (0..num_forwards)
            .map(|i| loading_profile.shape(first_live + i, original_num_forwards))
            .collect();

        let vol_row: Vec<[f64; 3]> = loading_shapes
            .iter()
            .map(|g| [base_vol * g[0], base_vol * g[1], base_vol * g[2]])
            .collect();
        let vol_values = vec![vol_row]; // single vol period (no breakpoints)
        let vol_times: Vec<f64> = vec![]; // empty => single period

        let params = LmmParams {
            num_forwards,
            num_factors: 2,
            tenors,
            accrual_factors,
            displacements,
            vol_times,
            vol_values,
            initial_forwards,
        };
        params.validate().map_err(PricingError::from)?;
        Ok(params)
    }
}

/// Raw unrounded LMM simulation output before `Money` rounding or result stamping.
struct RawLmmPrice {
    mean: f64,
    estimate: Option<finstack_quant_models::monte_carlo::estimate::Estimate>,
    observations: Option<Vec<f64>>,
    seed: Option<u64>,
    antithetic: bool,
    time_grid: Vec<f64>,
    train_groups: usize,
    price_groups: usize,
    origin_exercised: Option<bool>,
    date_diagnostics: Vec<LsmcDateDiagnostic>,
}

impl BermudanSwaptionLmmPricer {
    /// Core unrounded `f64` LMM pricing kernel shared by `price_dyn`,
    /// `price_raw_with_currency_dyn`, and `price_group_observations_dyn`.
    fn price_raw_inner(
        &self,
        swaption: &BermudanSwaption,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<RawLmmPrice, PricingError> {
        // Audit #3 / Rec 09 cl. 1: enforce the complete LMM contract gate
        // BEFORE any origin/maturity/empty-future-exercise early return so
        // cash-settled, multi-curve, or mismatched-schedule trades can never
        // bypass the gate via the exercise-today branch.
        validate_contract(swaption)?;

        let disc = require_discount_curve(market, swaption.get_discount_curve_id().as_str())?;

        let ttm = swaption.time_to_maturity(as_of)?;
        if ttm <= 0.0 {
            return Ok(RawLmmPrice {
                mean: 0.0,
                estimate: None,
                observations: None,
                seed: None,
                antithetic: false,
                time_grid: Vec::new(),
                train_groups: 0,
                price_groups: 0,
                origin_exercised: None,
                date_diagnostics: Vec::new(),
            });
        }

        let exercise_times = swaption.exercise_times(as_of)?;
        if exercise_times.is_empty() {
            let value = super::bermudan::apply_exercise_today_raw(swaption, market, as_of, 0.0)?;
            return Ok(RawLmmPrice {
                mean: value,
                estimate: None,
                observations: None,
                seed: None,
                antithetic: false,
                time_grid: Vec::new(),
                train_groups: 0,
                price_groups: 0,
                origin_exercised: if value > 0.0 { Some(true) } else { None },
                date_diagnostics: Vec::new(),
            });
        }

        let base_vol = swaption
            .instrument_pricing_overrides
            .model_config
            .lmm_base_vol
            .filter(|value| value.is_finite() && *value > 0.0)
            .ok_or_else(|| {
                PricingError::model_failure_with_context(
                    format!(
                        "Bermudan swaption '{}' requires positive finite \
                         instrument_pricing_overrides.model_config.lmm_base_vol; calibrate it upstream",
                        swaption.id
                    ),
                    PricingErrorContext::default(),
                )
            })?;
        market.validate_term_projection(swaption.get_forward_curve_id())?;

        // Rec 09 Cl. 3 & 6: require explicit LmmBermudanConfig; remove curve-derived
        // shift inference and implicit Hw1fMcConfig / monthly-floor defaults.
        let lmm_cfg = self
            .lmm_config
            .or(swaption
                .instrument_pricing_overrides
                .model_config
                .lmm_bermudan)
            .ok_or_else(|| {
                PricingError::model_failure_with_context(
                    format!(
                        "Bermudan swaption '{}' requires explicit \
                         instrument_pricing_overrides.model_config.lmm_bermudan \
                         (LmmBermudanConfig) for LmmMonteCarlo pricing",
                        swaption.id
                    ),
                    PricingErrorContext::default(),
                )
            })?;
        lmm_cfg.validate().map_err(PricingError::from)?;
        if let Some(mc_paths) = swaption.instrument_pricing_overrides.model_config.mc_paths {
            return Err(PricingError::model_failure_with_context(
                format!(
                    "Bermudan swaption '{}' specifies model_config.mc_paths={mc_paths}, which conflicts with explicit LmmBermudanConfig ({} train + {} price groups)",
                    swaption.id, lmm_cfg.train_groups, lmm_cfg.price_groups
                ),
                PricingErrorContext::default(),
            ));
        }

        let lmm_params = Self::build_lmm_params_checked(
            swaption,
            disc.as_ref(),
            as_of,
            base_vol,
            lmm_cfg.displacement,
            lmm_cfg.loading_profile,
        )?;

        // Strike and payer/receiver flag
        let strike = swaption.strike_f64()?;
        let is_payer = swaption.option_type == finstack_quant_models::types::OptionType::Call;
        let notional = swaption.notional.amount();
        let currency = swaption.notional.currency();

        // Terminal discount factor P(0, T_N) for the last tenor
        let df_terminal = disc.df_between_dates(as_of, swaption.get_underlying_maturity())?;

        let num_paths = lmm_cfg
            .train_groups
            .checked_add(lmm_cfg.price_groups)
            .ok_or_else(|| {
                PricingError::model_failure_with_context(
                    "LMM train_groups + price_groups overflows usize",
                    PricingErrorContext::default(),
                )
            })?;
        let config = Hw1fMcConfig {
            num_paths,
            seed: lmm_cfg.seed,
            antithetic: lmm_cfg.antithetic,
            min_steps_between_events: lmm_cfg.min_steps_between_events,
            basis_degree: lmm_cfg.basis_degree,
            oos_lsmc: lmm_cfg.oos_lsmc,
        };

        // Origin exercise policy frozen against training continuation inside rollback (Rec 09 Cl. 2, 8).
        let origin_exercise_value = if swaption
            .exercise_schedule
            .effective_dates()
            .contains(&as_of)
        {
            Some(exercise_today_value(swaption, disc.as_ref(), as_of)?)
        } else {
            None
        };

        let out = price_bermudan_lmm_raw_with_options(
            &lmm_params,
            &exercise_times,
            &LmmBermudanSwap {
                strike,
                payer: is_payer,
                notional,
                discount_factor_terminal: df_terminal,
                currency,
            },
            &config,
            LmmBermudanOptions {
                explicit_split: Some((lmm_cfg.train_groups, lmm_cfg.price_groups)),
                origin_exercise_value,
            },
        )?;

        Ok(RawLmmPrice {
            mean: out.mean,
            estimate: out.estimate,
            observations: out.observations,
            seed: Some(lmm_cfg.seed),
            antithetic: lmm_cfg.antithetic,
            time_grid: out.time_grid,
            train_groups: out.train_groups,
            price_groups: out.price_groups,
            origin_exercised: out.origin_exercised,
            date_diagnostics: out.date_diagnostics,
        })
    }

    /// Price the Bermudan swaption under LMM/BGM dynamics and optionally return
    /// per-group held-out PV observations for paired finite-difference Student-t CI.
    pub(crate) fn price_with_observations(
        &self,
        swaption: &BermudanSwaption,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(ValuationResult, Option<Vec<f64>>), PricingError> {
        let raw = self.price_raw_inner(swaption, market, as_of)?;
        let estimate = match raw.estimate {
            Some(raw_estimate) => {
                finstack_quant_models::monte_carlo::results::MoneyEstimate::from_estimate(
                    raw_estimate,
                    swaption.notional.currency(),
                )?
            }
            None if raw.origin_exercised == Some(true) => {
                let value = finstack_quant_core::money::Money::from_model_value(
                    raw.mean,
                    swaption.notional.currency(),
                )?;
                finstack_quant_models::monte_carlo::results::MoneyEstimate::deterministic(value)
            }
            None => {
                let mut result = settled_result(swaption, as_of);
                if raw.mean != 0.0 {
                    apply_exercise_today(swaption, market, as_of, self.key().model, &mut result)?;
                }
                return Ok((result, None));
            }
        };
        let mut result = ValuationResult::stamped(swaption.id.as_str(), as_of, estimate.mean);
        let legs = 1 + usize::from(raw.antithetic);
        if let Some(seed) = raw.seed {
            result = result.with_details(
                finstack_quant_valuations_core::results::ValuationDetails::MonteCarlo(
                    finstack_quant_valuations_core::results::MonteCarloValuationDetails {
                        model_key: ModelKey::LmmMonteCarlo,
                        standard_error: estimate.stderr,
                        training_paths: raw.train_groups,
                        training_simulated_paths: raw.train_groups * legs,
                        make_whole_training_paths: 0,
                        make_whole_training_simulated_paths: 0,
                        estimator_paths: raw.price_groups,
                        simulated_paths: raw.price_groups * legs,
                        seed,
                        time_grid: raw.time_grid,
                        sampling: estimate.sampling.clone(),
                    },
                ),
            );
        }
        finstack_quant_valuations_core::instruments::pricing::monte_carlo::attach_mc_diagnostics(
            &mut result,
            &estimate,
        )?;
        result.set_measure(
            finstack_quant_valuations_core::metrics::MetricId::custom("lmm_train_groups"),
            raw.train_groups as f64,
        )?;
        result.set_measure(
            finstack_quant_valuations_core::metrics::MetricId::custom("lmm_price_groups"),
            raw.price_groups as f64,
        )?;
        if let Some(exercised) = raw.origin_exercised {
            result.set_measure(
                finstack_quant_valuations_core::metrics::MetricId::custom("lmm_origin_exercised"),
                if exercised { 1.0 } else { 0.0 },
            )?;
        }
        for diag in &raw.date_diagnostics {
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
        Ok((result, raw.observations))
    }
}

impl Pricer for BermudanSwaptionLmmPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::BermudanSwaption, ModelKey::LmmMonteCarlo)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let swaption = finstack_quant_valuations_core::pricer::expect_inst::<BermudanSwaption>(
            instrument,
            InstrumentType::BermudanSwaption,
        )?;
        Ok(self.price_with_observations(swaption, market, as_of)?.0)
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
        let raw = self.price_raw_inner(swaption, market, as_of)?;
        Ok((raw.mean, swaption.notional.currency()))
    }

    fn price_group_observations_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<Option<Vec<f64>>, PricingError> {
        let swaption = finstack_quant_valuations_core::pricer::expect_inst::<BermudanSwaption>(
            instrument,
            InstrumentType::BermudanSwaption,
        )?;
        Ok(self.price_raw_inner(swaption, market, as_of)?.observations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::swaption::BermudanSchedule;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, Date, Tenor};
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use rust_decimal::Decimal;
    use time::macros::date;

    // Two-factor terminal-measure LMM, annual ACT/360 accruals. Offline
    // NumPy worksheet with 25,000 Philox antithetic pairs (seed 42),
    // monthly predictor-corrector, pricing directly in terminal bond units.
    // The default sample and the DCF exercise values below are in USD.
    const BASE_VOL: f64 = 0.20;

    fn test_lmm_config(train_groups: usize, price_groups: usize) -> LmmBermudanConfig {
        LmmBermudanConfig {
            displacement: 0.0,
            loading_profile: LmmLoadingProfile::LinearTwoFactorV1,
            train_groups,
            price_groups,
            seed: 42,
            antithetic: true,
            min_steps_between_events: 4,
            basis_degree: 3,
            oos_lsmc: true,
        }
    }

    fn supported_contract() -> (Date, BermudanSwaption, MarketContext) {
        let as_of = date!(2025 - 01 - 02);
        let start = date!(2026 - 01 - 02);
        let end = date!(2031 - 01 - 02);
        let mut option = BermudanSwaption::new(crate::swaption::BermudanSwaptionParams {
            id: "LMM-DOMAIN".into(),
            option_type: OptionType::Call,
            notional: Money::from((10_000_000_i64, Currency::USD)),
            strike: 0.02,
            underlying_start_date: start,
            underlying_maturity: end,
            exercise_schedule: BermudanSchedule::new(vec![start]),
            discount_curve_id: "D".into(),
            forward_curve_id: "D".into(),
            vol_surface_id: "UNUSED".into(),
        })
        .expect("valid contract");
        option.underlying_fixed_leg.frequency = Tenor::annual();
        option.underlying_fixed_leg.day_count = DayCount::Act360;
        option.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        option.underlying_float_leg.frequency = Tenor::annual();
        option.underlying_float_leg.day_count = DayCount::Act360;
        option.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        option
            .instrument_pricing_overrides
            .model_config
            .lmm_base_vol = Some(BASE_VOL);
        option
            .instrument_pricing_overrides
            .model_config
            .lmm_bermudan = Some(test_lmm_config(2_000, 8_000));
        let discount = DiscountCurve::builder("D")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.97), (3.0, 0.88), (7.0, 0.70)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        (
            as_of,
            option,
            MarketContext::new()
                .insert(discount)
                .expect("insert market curve"),
        )
    }

    #[test]
    fn lmm_supported_domain_reproduces_contract_and_terminal_bond() {
        let (as_of, option, market) = supported_contract();
        let discount = market.get_discount("D").expect("discount");
        let params = BermudanSwaptionLmmPricer::build_lmm_params_checked(
            &option,
            discount.as_ref(),
            as_of,
            BASE_VOL,
            0.0,
            LmmLoadingProfile::LinearTwoFactorV1,
        )
        .expect("supported domain");
        // Accrual convention and model clock are independent.
        assert_eq!(params.tenors[0], 1.0);
        assert!((params.accrual_factors[0] - 1.013_888_888_888_888_8).abs() < 1e-14);
        // Independent DCF worksheet (2026-12-16), using the fixture's
        // monotone-convex discount factors. Check each annual ACT/360
        // simple forward, including the final period to the terminal bond.
        let forwards = [
            0.04628076355723506,
            0.05214417743332249,
            0.05419391586160598,
            0.057523428156332324,
            0.05974695705695826,
        ];
        assert_eq!(params.initial_forwards.len(), forwards.len());
        for (actual, expected) in params.initial_forwards.iter().zip(forwards) {
            assert!((actual - expected).abs() < 1e-14);
        }
        // Single exercise: verify analytical Black-76 freezing accuracy within 3 MC standard
        // errors and exact integer seed publication in ValuationDetails::MonteCarlo.
        let pricer = BermudanSwaptionLmmPricer::with_lmm_config(test_lmm_config(2_000, 12_000))
            .expect("explicit LMM config");
        for (option_type, strike, black_analytic) in [
            (OptionType::Call, 2, 1_422_896.557_853_686_4),
            (OptionType::Put, 8, 1_117_749.611_235_397_4),
        ] {
            let mut contract = option.clone();
            contract.option_type = option_type;
            contract.underlying_fixed_leg.rate = Decimal::new(strike, 2);
            let result = pricer
                .price_dyn(&contract, &market, as_of)
                .expect("LMM price");
            let actual = result.value.amount();
            let stderr = result.get_measures()["mc_stderr"];
            assert!(
                (actual - black_analytic).abs() < 3.0 * stderr,
                "{option_type:?}: MC={actual} should match Black-76 analytical={black_analytic} within 3*SE={}",
                3.0 * stderr
            );
            match result.details.as_ref() {
                Some(finstack_quant_valuations_core::results::ValuationDetails::MonteCarlo(mc)) => {
                    assert_eq!(mc.seed, 42_u64);
                    assert_eq!(mc.training_paths, 2_000);
                    assert_eq!(mc.estimator_paths, 12_000);
                }
                other => panic!("expected MonteCarlo details, got {other:?}"),
            }
        }
    }

    /// European swaption on the same underlying, exercisable only at the
    /// Bermudan's first exercise date.
    fn european_at_first_exercise(contract: &BermudanSwaption) -> crate::swaption::Swaption {
        let first_exercise = contract.first_exercise().expect("first exercise");
        let mut fixed = contract.underlying_fixed_leg.clone();
        fixed.start = first_exercise;
        let mut float = contract.underlying_float_leg.clone();
        float.start = first_exercise;
        crate::swaption::Swaption::builder()
            .id(finstack_quant_core::types::InstrumentId::new(format!(
                "{}-EURO",
                contract.id.as_str()
            )))
            .option_type(contract.option_type)
            .notional(contract.notional)
            .expiry(first_exercise)
            .settlement(contract.settlement)
            .cash_settlement_method(crate::swaption::CashSettlementMethod::CollateralizedCashPrice)
            .vol_model(crate::VolatilityModel::Black)
            .vol_surface_id(contract.vol_surface_id.clone())
            .underlying_fixed_leg(fixed)
            .underlying_float_leg(float)
            .build()
            .expect("European contract")
    }

    /// Deterministic limit: with a 1e-10 loading the single-exercise LMM
    /// price is the production zero-volatility European swaption price.
    #[test]
    fn lmm_zero_volatility_limit_matches_the_deterministic_european_price() {
        let (as_of, mut option, market) = supported_contract();
        option
            .instrument_pricing_overrides
            .model_config
            .lmm_base_vol = Some(1e-10);
        let pricer = BermudanSwaptionLmmPricer::with_lmm_config(test_lmm_config(4, 4))
            .expect("explicit LMM config");
        for option_type in [OptionType::Call, OptionType::Put] {
            let mut contract = option.clone();
            contract.option_type = option_type;
            // Keep each side in the money in its own comparison.
            if option_type == OptionType::Put {
                contract.underlying_fixed_leg.rate = Decimal::new(8, 2);
            }
            let actual = pricer
                .price_dyn(&contract, &market, as_of)
                .expect("LMM price")
                .value
                .amount();
            let mut european = european_at_first_exercise(&contract);
            european.instrument_pricing_overrides =
                InstrumentPricingOverrides::default().with_implied_volatility(0.0);
            let expected = european
                .value(&market, as_of)
                .expect("deterministic price")
                .amount();
            assert!(
                (actual - expected).abs() < 0.01,
                "{option_type:?}: actual={actual}, expected={expected}"
            );
        }
    }

    #[test]
    fn default_lmm_rejects_unresolved_antithetic_confidence_interval() {
        // At the original 1e-10 loading, antithetic pairing cancels the
        // leading shock. The remaining positive uncertainty cannot resolve a
        // binary64 endpoint under a large sample count (MODELS-MONTE-CARLO-01 §7).
        let (as_of, mut option, market) = supported_contract();
        option
            .instrument_pricing_overrides
            .model_config
            .lmm_base_vol = Some(1e-10);
        option
            .instrument_pricing_overrides
            .model_config
            .lmm_bermudan = Some(test_lmm_config(12_500, 12_500));
        let error = BermudanSwaptionLmmPricer::default()
            .price_dyn(&option, &market, as_of)
            .expect_err("a positive error must resolve both confidence endpoints");
        assert!(
            error.to_string().contains("interval must strictly bracket"),
            "{error}"
        );
    }

    #[test]
    fn lmm_rejects_missing_explicit_lmm_bermudan_config() {
        let (as_of, mut option, market) = supported_contract();
        option
            .instrument_pricing_overrides
            .model_config
            .lmm_bermudan = None;
        let err = BermudanSwaptionLmmPricer::default()
            .price_dyn(&option, &market, as_of)
            .expect_err("omitting lmm_bermudan must fail");
        assert!(
            err.to_string().contains("lmm_bermudan"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn lmm_seasoned_contract_prices_only_remaining_exercises_and_skips_draws_on_origin_freeze() {
        let (original_as_of, mut option, market) = supported_contract();
        let first = option.get_underlying_start_date();
        let next = date!(2027 - 01 - 02);
        let last = date!(2028 - 01 - 02);
        option.exercise_schedule = BermudanSchedule::new(vec![first, next, last]);
        let discount = market.get_discount("D").expect("discount");
        let original = BermudanSwaptionLmmPricer::build_lmm_params_checked(
            &option,
            discount.as_ref(),
            original_as_of,
            BASE_VOL,
            0.0,
            LmmLoadingProfile::LinearTwoFactorV1,
        )
        .expect("original structure");
        let pricer = BermudanSwaptionLmmPricer::with_lmm_config(test_lmm_config(4_000, 8_000))
            .expect("explicit LMM config");
        for (as_of, first_live, tenor, count, expected, expects_origin_freeze) in [
            (first, 1, 1.0, 4, 1_466_903.667_765_560_6, true),
            (
                date!(2026 - 07 - 02),
                1,
                0.5041095890410959,
                4,
                1_238_148.611_346_517_2,
                false,
            ),
            (next, 2, 1.0, 3, 1_269_278.256_588_930_3, true),
        ] {
            let params = BermudanSwaptionLmmPricer::build_lmm_params_checked(
                &option,
                discount.as_ref(),
                as_of,
                BASE_VOL,
                0.0,
                LmmLoadingProfile::LinearTwoFactorV1,
            )
            .expect("remaining structure");
            assert_eq!(params.tenors[0], tenor);
            assert_eq!(params.num_forwards, count);
            assert_eq!(params.vol_values[0], original.vol_values[0][first_live..]);
            assert!(params.tenors.iter().all(|time| *time > 0.0));

            let res = pricer
                .price_dyn(&option, &market, as_of)
                .expect("seasoned LMM price");
            let actual = res.value.amount();
            if expects_origin_freeze {
                assert!(
                    (actual - expected).abs() < 0.01,
                    "as_of={as_of}: actual={actual}, expected={expected}"
                );
                assert_eq!(res.get_measures()["lmm_origin_exercised"], 1.0);
                // Frozen origin exercise skips held-out pricing draws (Rec 09 Cl. 8).
                assert_eq!(res.get_measures()["lmm_price_groups"], 0.0);
                match res.details.as_ref() {
                    Some(
                        finstack_quant_valuations_core::results::ValuationDetails::MonteCarlo(mc),
                    ) => {
                        assert_eq!(mc.estimator_paths, 0);
                        assert_eq!(mc.simulated_paths, 0);
                        assert_eq!(mc.seed, 42_u64);
                    }
                    other => panic!("expected MonteCarlo details, got {other:?}"),
                }
            } else {
                let se = res.get_measures()["mc_stderr"];
                assert!(
                    (actual - expected).abs() <= 4.0 * se + 1000.0,
                    "as_of={as_of}: actual={actual}, expected={expected} (se={se})"
                );
                assert_eq!(res.get_measures()["lmm_price_groups"], 8_000.0);
                assert!(res.get_measures().contains_key(
                    &finstack_quant_valuations_core::metrics::MetricId::custom(
                        "lsmc_date_0_itm_groups"
                    )
                ));
            }
        }
    }

    #[test]
    fn lmm_without_remaining_exercises_is_zero_without_loading_override() {
        let (_, mut option, market) = supported_contract();
        // The day after the last exercise date: the right is still live on
        // the date itself.
        let as_of = option
            .exercise_schedule
            .exercise_dates
            .last()
            .expect("exercise date")
            .next_day()
            .expect("next day");
        option
            .instrument_pricing_overrides
            .model_config
            .lmm_base_vol = None;
        let result = BermudanSwaptionLmmPricer::default()
            .price_dyn(&option, &market, as_of)
            .expect("expired exercise schedule");
        assert_eq!(result.value.amount(), 0.0);
    }

    #[test]
    fn lmm_rejects_unrepresented_contract_terms_before_simulation() {
        let (as_of, option, market) = supported_contract();
        let discount = market.get_discount("D").expect("discount");
        type ContractMutation = fn(&mut BermudanSwaption);
        let cases: &[(&str, ContractMutation)] = &[
            ("projection", |s| {
                s.underlying_float_leg.forward_curve_id = "F".into()
            }),
            ("spread", |s| {
                s.underlying_float_leg.spread_bp = Decimal::from(100)
            }),
            ("reset", |s| s.underlying_float_leg.reset_lag_days = 2),
            ("compounding", |s| {
                s.underlying_float_leg.compounding =
                    FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
            }),
            ("schedules", |s| {
                s.underlying_float_leg.frequency = Tenor::quarterly()
            }),
            ("schedules", |s| s.underlying_fixed_leg.payment_lag_days = 2),
            ("schedules", |s| s.underlying_float_leg.payment_lag_days = 2),
            ("schedules", |s| {
                s.underlying_float_leg.day_count = DayCount::Act365F
            }),
            ("physical", |s| s.settlement = SettlementType::Cash),
            ("exercise", |s| {
                s.exercise_schedule.exercise_dates[0] += time::Duration::days(1)
            }),
            ("payment dates", |s| {
                s.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Following;
                s.underlying_float_leg.business_day_convention = BusinessDayConvention::Following;
            }),
        ];
        for (message, mutate) in cases {
            let mut invalid = option.clone();
            mutate(&mut invalid);
            let error = BermudanSwaptionLmmPricer::build_lmm_params_checked(
                &invalid,
                discount.as_ref(),
                as_of,
                BASE_VOL,
                0.0,
                LmmLoadingProfile::LinearTwoFactorV1,
            )
            .expect_err("unrepresented contract must fail")
            .to_string();
            assert!(error.contains(message), "expected {message:?} in {error:?}");
        }
    }

    /// `ExpectedExerciseTime` is published by the Hull-White tree pricer's own
    /// exercise policy. Under LMM it must fail clearly rather than silently
    /// calibrate a Hull-White tree for a swaption priced under another model.
    #[test]
    fn expected_exercise_time_is_not_derived_from_a_hw_tree_under_lmm() {
        use crate::RATES;
        use finstack_quant_valuations_core::instruments::PricingOptions;
        use finstack_quant_valuations_core::metrics::MetricId;
        use finstack_quant_valuations_core::pricer::PricerRegistry;
        use std::sync::Arc;

        let (as_of, mut option, market) = supported_contract();
        // Complete HW1F inputs, so a Hull-White tree *could* be built.
        let config = &mut option.instrument_pricing_overrides.model_config;
        config.hw1f_mean_reversion = Some(0.03);
        config.hw1f_sigma = Some(0.01);
        config.tree_steps = Some(100);

        let mut registry = PricerRegistry::new();
        RATES
            .register_pricers(&mut registry)
            .expect("rates pricers");
        let registry = Arc::new(registry);
        let price = |model: ModelKey| {
            option.price_with_metrics(
                &market,
                as_of,
                &[MetricId::ExpectedExerciseTime],
                PricingOptions::default()
                    .with_model(model)
                    .with_registry(Arc::clone(&registry)),
            )
        };

        let error = price(ModelKey::LmmMonteCarlo)
            .expect_err("LMM does not publish an expected exercise time")
            .to_string();
        assert!(
            error.contains("did not produce it"),
            "expected a not-published error, got {error:?}"
        );

        // The Hull-White tree pricer still publishes it from its own policy.
        let tree = price(ModelKey::HullWhite1F).expect("HW tree pricing");
        let value = tree
            .get_measures()
            .get(MetricId::ExpectedExerciseTime.as_str())
            .copied()
            .expect("published expected exercise time");
        assert!(value.is_finite() && value > 0.0, "got {value}");
    }

    #[test]
    fn mc_paths_conflict_and_model_validations_hold() {
        use crate::RATES;
        use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
        use finstack_quant_valuations_core::metrics::MetricId;
        use finstack_quant_valuations_core::pricer::{ModelKey, PricerRegistry};
        use std::sync::Arc;

        let (as_of, option, market) = supported_contract();

        let mut registry = PricerRegistry::new();
        RATES
            .register_pricers(&mut registry)
            .expect("rates pricers");
        let registry = Arc::new(registry);
        let priced = option
            .price_with_metrics(
                &market,
                as_of,
                &[],
                PricingOptions::default()
                    .with_model(ModelKey::LmmMonteCarlo)
                    .with_registry(Arc::clone(&registry)),
            )
            .expect("explicit LMM pricing");
        let stderr = priced.get_measures()["mc_stderr"];
        assert!(
            (priced.value.amount() - 1_422_896.557_853_686_4).abs() < 3.0 * stderr,
            "OOS LMM={} vs analytical=1422896.56 (3*SE={})",
            priced.value.amount(),
            3.0 * stderr
        );

        // Supplying mc_paths alongside explicit lmm_bermudan is rejected as conflicting.
        let mut conflicting = option.clone();
        conflicting
            .instrument_pricing_overrides
            .model_config
            .mc_paths = Some(100);
        let conflict_error = conflicting
            .price_with_metrics(
                &market,
                as_of,
                &[],
                PricingOptions::default()
                    .with_model(ModelKey::LmmMonteCarlo)
                    .with_registry(Arc::clone(&registry)),
            )
            .expect_err("LMM must reject conflicting mc_paths");
        assert!(
            conflict_error
                .to_string()
                .contains("conflicts with explicit LmmBermudanConfig"),
            "{conflict_error}"
        );

        let vega_err = option
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::HwSigmaVega],
                PricingOptions::default()
                    .with_model(ModelKey::LmmMonteCarlo)
                    .with_registry(registry),
            )
            .expect_err("LmmMonteCarlo must reject HwSigmaVega");
        assert!(vega_err.to_string().contains("HullWhite1F"));
    }
}
