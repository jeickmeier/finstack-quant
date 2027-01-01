//! Monte Carlo Option-Adjusted Spread (OAS) and deterministic frozen-strip
//! Z-spread companion for agency MBS (Rec 14 §§2–9; Decision #17A).
//!
//! # Key Guarantees
//!
//! - **Prepayment law (§2)**: Survival-exponent law
//!   `H = -log1p(-m)`, `H_shocked = H * exp(-β Δq)`, `m_shocked = -expm1(-H_shocked)`
//!   with no `0.9999` cap.
//! - **Refinance proxy (§3)**: Dated fixed-tenor conditional forward proxy
//!   `q(d) = -log P_R(d, T | x_d) / ACT365F(d, T)` using Hull-White conditional
//!   discount bonds `Hw1fTermForward::bond_coeffs` and an optional distinct
//!   refinance curve basis ratio.
//! - **Fitted Hull-White (§6)**: Supports both scalar `hw1f_sigma` and
//!   piecewise `hw1f_sigma_schedule`, plus an exact zero-volatility no-draw
//!   deterministic branch (`actual_trajectories = 0`). No hardcoded
//!   `HW(0.05, 0.01)`, `512` paths, or implicit `"base"` seed defaults.
//! - **OAS clock & solver (§7)**: Uses ACT/365F from settlement `S` for
//!   `spread_times`, preserves Decision #17A `Compounding::SEMI_ANNUAL` default,
//!   separates immediate settlement cash, checks strict ordered bracket with
//!   `solve_in_bracket`, and enforces an explicit absolute settlement-currency
//!   repricing residual gate.
//! - **Sampling & diagnostics (§9)**: Antithetic pairing (`+z`/`-z`), bounded
//!   `2..=5_000_000` independent groups, descriptive fitting-sample complete-group
//!   price SE, and fixed-spread/holdout 95% Student-t price CI.
//! - **Frozen-strip Z-spread (§8)**: Explicit deterministic companion on native
//!   discount factors and native curve clock (never invoked as OAS fallback).

use super::duration::survival_exponent_smm;
use crate::mbs_passthrough::pricer::{
    AGENCY_MONTHLY_ACCRUAL_FRACTION, first_unpaid_accrual_start, pool_month_step, quote_basis_pool,
    settlement_accrued_interest, validate_projection_horizon,
};
use crate::mbs_passthrough::{AgencyMbsPassthrough, PrepaymentResponseSpec};
use finstack_quant_core::dates::{Date, DateExt, calendar_by_id_strict};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::special_functions::student_t_inv_cdf;
use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use finstack_quant_models::rates::clock::model_time;
use finstack_quant_models::rates::hull_white::HullWhiteParams;
use finstack_quant_models::rates::hw1f::{FittedHullWhite, FittedHullWhiteStep, Hw1fTermForward};

/// Minimum independent group count for a simulated MBS OAS run (Rec 14 §9).
const MIN_MC_GROUPS: usize = 2;

/// Maximum independent group count for a simulated MBS OAS run (Rec 14 §9).
const MAX_MC_GROUPS: usize = 5_000_000;

/// Maximum number of contiguous group blocks for bounded scratch storage.
const MAX_BLOCKS: usize = 32;

/// Explicit root-finding controls for MBS OAS and frozen-strip Z-spread (Rec 14 §§7–8).
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct McOasSolverControls {
    /// Strictly ordered finite spread search bracket `(lower, upper)` in annual
    /// decimal units. Must bracket zero (`PV(lower) >= target >= PV(upper)`);
    /// no hidden bracket widening is performed.
    pub bracket: (f64, f64),
    /// Positive finite Brent coordinate tolerance in annual decimal spread units.
    pub spread_tolerance: f64,
    /// Positive maximum Brent iteration limit.
    pub max_iterations: usize,
    /// Positive finite absolute settlement-currency repricing residual tolerance.
    pub price_residual_tolerance: f64,
}

impl McOasSolverControls {
    /// Construct validated solver controls.
    ///
    /// # Arguments
    ///
    /// * `lower` - Lower finite spread bracket bound in annual decimal units.
    /// * `upper` - Upper finite spread bracket bound (`> lower`) in annual decimal units.
    /// * `spread_tolerance` - Positive finite spread tolerance in annual decimal units.
    /// * `max_iterations` - Positive maximum Brent iterations.
    /// * `price_residual_tolerance` - Positive finite absolute currency tolerance
    ///   for the repricing residual gate `|PV(s) - target| <= tol`.
    pub fn new(
        lower: f64,
        upper: f64,
        spread_tolerance: f64,
        max_iterations: usize,
        price_residual_tolerance: f64,
    ) -> Result<Self> {
        let controls = Self {
            bracket: (lower, upper),
            spread_tolerance,
            max_iterations,
            price_residual_tolerance,
        };
        controls.validate()?;
        Ok(controls)
    }

    /// Standard explicit controls scaled to a pool's settlement face for
    /// registry-dispatched `MetricId::Oas` calls.
    ///
    /// # Arguments
    ///
    /// * `current_face` - Positive pool current face in native currency used to
    ///   scale the absolute currency repricing tolerance (`1e-6 * face`).
    pub fn for_face(current_face: f64) -> Result<Self> {
        if !current_face.is_finite() || current_face <= 0.0 {
            return Err(Error::Validation(format!(
                "MBS OAS solver controls require positive finite current_face, got {current_face}"
            )));
        }
        Self::new(-0.10, 0.20, 1e-9, 200, 1e-6 * current_face.max(1.0))
    }

    /// Validate bracket ordering, finiteness, tolerances, and iteration cap.
    pub fn validate(&self) -> Result<()> {
        let (lower, upper) = self.bracket;
        if !lower.is_finite() || !upper.is_finite() || lower >= upper {
            return Err(Error::Validation(format!(
                "MBS spread solver requires finite ordered bracket (lower < upper), got ({lower}, {upper})"
            )));
        }
        if !self.spread_tolerance.is_finite() || self.spread_tolerance <= 0.0 {
            return Err(Error::Validation(format!(
                "MBS spread solver spread_tolerance must be finite and positive, got {}",
                self.spread_tolerance
            )));
        }
        if self.max_iterations == 0 {
            return Err(Error::Validation(
                "MBS spread solver max_iterations must be positive".into(),
            ));
        }
        if !self.price_residual_tolerance.is_finite() || self.price_residual_tolerance <= 0.0 {
            return Err(Error::Validation(format!(
                "MBS spread solver price_residual_tolerance must be finite and positive, got {}",
                self.price_residual_tolerance
            )));
        }
        Ok(())
    }
}

/// Monte Carlo OAS sampling, Hull-White model, and solver configuration (Rec 14 §§6–9).
#[derive(Debug, Clone)]
pub struct McOasConfig {
    /// Number of independent estimator groups (`2..=5_000_000` for simulated
    /// runs; `0` permitted for the exact zero-volatility deterministic branch).
    pub num_groups: usize,
    /// Fitted Hull-White 1F parameters (mean reversion `κ >= 0` and scalar or
    /// piecewise-constant short-rate volatility schedule `σ(t)`).
    pub hw1f_params: HullWhiteParams,
    /// Root Philox RNG seed for independent groups.
    pub seed: u64,
    /// Whether each independent group averages an antithetic `(+z, -z)` pair.
    pub antithetic: bool,
    /// Compounding convention of the OAS (defaults to [`Compounding::SEMI_ANNUAL`]
    /// per Decision #17A).
    pub oas_compounding: Compounding,
    /// Explicit root-finding bracket, tolerances, and residual gate.
    pub solver: McOasSolverControls,
    /// Optional buyer settlement date `S >= as_of` for original-origin OAS
    /// solving (Rec 14 §7). `None` sets `S = as_of` with unit financing.
    pub settlement_date: Option<Date>,
    /// Optional unspread financing discount curve for `F(V, S)` when `S > V`.
    /// When `None`, uses `mbs.discount_curve_id`.
    pub financing_curve_id: Option<CurveId>,
    /// Optional fixed-sample 95% Student-t CI half-width gate for
    /// [`evaluate_mc_oas_price`].
    pub target_ci_half_width: Option<f64>,
}

impl McOasConfig {
    /// Returns `true` when all segments of `hw1f_params` have literal zero volatility.
    #[must_use]
    pub fn is_zero_vol(&self) -> bool {
        self.hw1f_params.get_values().iter().all(|&s| s == 0.0)
    }

    /// Resolve an explicit [`McOasConfig`] from `mbs.instrument_pricing_overrides.model_config`
    /// and any pre-fitted `SwaptionHullWhiteModel` in `market`.
    ///
    /// Retires hardcoded `HW(0.05, 0.01)`, `512` paths, and implicit `"base"`
    /// seed defaults (Rec 14 §§6, 9), while preserving Decision #17A's
    /// [`Compounding::SEMI_ANNUAL`] OAS compounding default.
    ///
    /// # Arguments
    ///
    /// * `mbs` - Pool supplying `model_config`, `discount_curve_id`, and `current_face`.
    /// * `market` - Market context consulted for a pre-fitted `SwaptionHullWhiteModel`
    ///   only when `model_config` supplies neither scalar nor schedule HW1F parameters.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if HW1F parameters are missing/partial/conflicting,
    /// if a simulated run omits `mc_paths`, `mc_seed_scenario`, or `mc_antithetic`,
    /// if `mc_paths` is outside `2..=5_000_000`, or if `oas_quote_compounding` is simple.
    pub fn resolve(mbs: &AgencyMbsPassthrough, market: &MarketContext) -> Result<Self> {
        let model = &mbs.instrument_pricing_overrides.model_config;
        let hw1f_params = match (
            model.hw1f_mean_reversion,
            model.hw1f_sigma,
            &model.hw1f_sigma_schedule,
        ) {
            (Some(kappa), Some(sigma), None) => HullWhiteParams::constant(kappa, sigma)?,
            (Some(kappa), None, Some(schedule)) => HullWhiteParams::new(kappa, schedule.clone())?,
            (_, Some(_), Some(_)) => {
                return Err(Error::Validation(format!(
                    "MBS '{}' supplies both hw1f_sigma and hw1f_sigma_schedule; supply only one",
                    mbs.id
                )));
            }
            (None, None, None) => {
                let fitted = market
                    .get_swaption_hw1f(mbs.discount_curve_id.as_str())
                    .map_err(|_| {
                        Error::Validation(format!(
                            "MBS '{}': explicit Hull-White parameters are required (supply \
                             hw1f_mean_reversion with hw1f_sigma or hw1f_sigma_schedule, or \
                             install SwaptionHullWhiteModel for '{}'; hardcoded HW(0.05, 0.01) \
                             default is retired per Rec 14 §6)",
                            mbs.id, mbs.discount_curve_id
                        ))
                    })?;
                HullWhiteParams::constant(fitted.kappa, fitted.sigma)?
            }
            _ => {
                return Err(Error::Validation(format!(
                    "MBS '{}' requires hw1f_mean_reversion together with either hw1f_sigma or hw1f_sigma_schedule",
                    mbs.id
                )));
            }
        };

        let is_zero_vol = hw1f_params.get_values().iter().all(|&s| s == 0.0);
        let (num_groups, seed, antithetic) = if is_zero_vol {
            let seed = model.mc_seed_scenario.as_deref().map_or(0, |label| {
                finstack_quant_models::monte_carlo::seed::derive_seed(&mbs.id, label)
            });
            (0, seed, model.mc_antithetic.unwrap_or(false))
        } else {
            let num_groups = model.mc_paths.ok_or_else(|| {
                Error::Validation(format!(
                    "MBS '{}': explicit model_config.mc_paths in {MIN_MC_GROUPS}..={MAX_MC_GROUPS} \
                     is required for simulated MC-OAS (default 512 paths retired per Rec 14 §9)",
                    mbs.id
                ))
            })?;
            if !(MIN_MC_GROUPS..=MAX_MC_GROUPS).contains(&num_groups) {
                return Err(Error::Validation(format!(
                    "MBS '{}': mc_paths must be in {MIN_MC_GROUPS}..={MAX_MC_GROUPS}, got {num_groups}",
                    mbs.id
                )));
            }
            let scenario = model.mc_seed_scenario.as_deref().ok_or_else(|| {
                Error::Validation(format!(
                    "MBS '{}': explicit model_config.mc_seed_scenario is required for simulated \
                     MC-OAS (implicit 'base' seed retired per Rec 14 §9)",
                    mbs.id
                ))
            })?;
            let antithetic = model.mc_antithetic.ok_or_else(|| {
                Error::Validation(format!(
                    "MBS '{}': explicit model_config.mc_antithetic is required for simulated \
                     MC-OAS (pairing election must be explicit per Rec 14 §9)",
                    mbs.id
                ))
            })?;
            let seed = finstack_quant_models::monte_carlo::seed::derive_seed(&mbs.id, scenario);
            (num_groups, seed, antithetic)
        };

        let oas_compounding = model.oas_compounding(Compounding::SEMI_ANNUAL)?;
        let solver = McOasSolverControls::for_face(mbs.current_face.amount())?;

        Ok(Self {
            num_groups,
            hw1f_params,
            seed,
            antithetic,
            oas_compounding,
            solver,
            settlement_date: None,
            financing_curve_id: None,
            target_ci_half_width: model.mc_target_ci_half_width,
        })
    }

    /// Validate all fields of this configuration.
    pub fn validate(&self) -> Result<()> {
        self.solver.validate()?;
        if self.oas_compounding == Compounding::Simple {
            return Err(Error::Validation(
                "MBS MC-OAS requires continuous or periodic compounding, not Simple".into(),
            ));
        }
        if !self.is_zero_vol() && !(MIN_MC_GROUPS..=MAX_MC_GROUPS).contains(&self.num_groups) {
            return Err(Error::Validation(format!(
                "MBS MC-OAS requires num_groups in {MIN_MC_GROUPS}..={MAX_MC_GROUPS} for positive volatility, got {}",
                self.num_groups
            )));
        }
        if let Some(hw) = self.target_ci_half_width
            && (!hw.is_finite() || hw <= 0.0)
        {
            return Err(Error::Validation(format!(
                "MBS MC-OAS target_ci_half_width must be finite and positive, got {hw}"
            )));
        }
        Ok(())
    }
}

/// Complete diagnostic result of a Monte Carlo OAS fit (Rec 14 §§7, 9).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McOasResult {
    /// Solved OAS in annual decimal units on [`Self::compounding`].
    pub oas: f64,
    /// Compounding convention of [`Self::oas`].
    pub compounding: Compounding,
    /// Dirty settlement price target in native currency.
    pub dirty_target: f64,
    /// Settlement model price at [`Self::oas`] in native currency.
    pub model_price: f64,
    /// Signed repricing residual `model_price - dirty_target` in native currency.
    pub price_residual: f64,
    /// Ordered spread bracket `(lower, upper)` used for root finding.
    pub bracket: (f64, f64),
    /// Number of independent estimator groups (`0` on the exact zero-vol branch).
    pub num_groups: usize,
    /// Total simulated trajectories (`0` on zero-vol, `num_groups` unpaired,
    /// `2 * num_groups` antithetic).
    pub actual_trajectories: usize,
    /// Whether antithetic pairing was enabled.
    pub antithetic: bool,
    /// Root Philox RNG seed used.
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub seed: u64,
    /// Descriptive fitting-sample standard error of complete-group settlement PV
    /// at [`Self::oas`] (`None` on the exact zero-vol deterministic branch).
    pub fitting_sample_price_std_error: Option<f64>,
}

/// Fixed-spread or independent-holdout price estimate with 95% Student-t CI (Rec 14 §9).
#[derive(Debug, Clone, PartialEq)]
pub struct McOasPriceEstimate {
    /// Estimated settlement dirty price in native currency at the held spread.
    pub mean_price: f64,
    /// Standard error of the complete-group price estimator (`0.0` on exact zero-vol).
    pub price_std_error: f64,
    /// Fixed-sample 95% Student-t price confidence interval `(lower, upper)` in
    /// native currency (`None` on the exact zero-vol deterministic branch).
    pub price_ci_95: Option<(f64, f64)>,
    /// Number of independent estimator groups evaluated.
    pub num_groups: usize,
    /// Total simulated trajectories evaluated.
    pub actual_trajectories: usize,
}

/// Result of a deterministic frozen-strip Z-spread solve (Rec 14 §8).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FrozenStripZSpreadResult {
    /// Solved continuous Z-spread on the native discount curve clock, in annual
    /// decimal units.
    pub z_spread: f64,
    /// Dirty settlement price target in native currency.
    pub dirty_target: f64,
    /// Repriced settlement value at [`Self::z_spread`] in native currency.
    pub model_price: f64,
    /// Signed repricing residual `model_price - dirty_target` in native currency.
    pub price_residual: f64,
    /// Ordered spread bracket `(lower, upper)` used for root finding.
    pub bracket: (f64, f64),
}

/// Precomputed dated conditional-bond refinance proxy coefficients for one step.
#[derive(Debug, Clone, Copy)]
struct RefiProxyStep {
    /// Affine conditional bond log-intercept `ln A(t_d, t_T)`.
    ln_a: f64,
    /// Affine conditional bond short-rate loading `B(t_d, t_T)`.
    b: f64,
    /// Basis shift `ln P_R(d, T) - ln P_D(d, T)` (`0.0` when shared curve).
    basis_log: f64,
    /// Frozen unshocked reference proxy rate `q_ref(d)`.
    q_ref: f64,
    /// Positive ACT/365F tenor `ACT365F(d, T)`.
    tau: f64,
}

/// Per-step accrual, payment, spread clock, and refinance proxy schedule.
struct McStepSchedule {
    payment_dates: Vec<Date>,
    reset_times: Vec<f64>,
    payment_times: Vec<f64>,
    /// ACT/365F spread times measured from settlement `S` (Rec 14 §7).
    spread_times: Vec<f64>,
    base_smms: Vec<f64>,
    /// Optional per-step conditional forward refinance proxy coefficients (`None` when frozen).
    refi_proxy: Option<Vec<RefiProxyStep>>,
    /// Non-negative refinancing sensitivity `β` (`0.0` when frozen).
    sensitivity: f64,
}

impl McStepSchedule {
    fn len(&self) -> usize {
        self.payment_times.len()
    }
}

/// Precomputed Hull-White simulation grid and index lookups shared across paths.
struct PreparedHwGrid {
    intervals: Vec<FittedHullWhiteStep>,
    resets: Vec<usize>,
    payments: Vec<usize>,
    initial_rate: f64,
}

/// Reusable per-worker scratch buffers for single-path Hull-White simulation.
struct PathScratch<'a> {
    normals: &'a mut [[f64; 2]],
    rates: &'a mut [f64],
    discounts: &'a mut [f64],
    path_rates: &'a mut [f64],
    path_discounts: &'a mut [f64],
}

fn prepare_hw_grid(model: &FittedHullWhite, steps: &McStepSchedule) -> Result<PreparedHwGrid> {
    let mut times = vec![0.0];
    times.extend_from_slice(&steps.reset_times);
    times.extend_from_slice(&steps.payment_times);
    times.sort_unstable_by(f64::total_cmp);
    times.dedup();
    let grid = TimeGrid::from_times(times)?;
    let intervals = model.prepare_grid(&grid)?;
    let indices = |ts: &[f64]| {
        ts.iter()
            .map(|&t| grid.get_index(t))
            .collect::<Result<Vec<_>>>()
    };
    let resets = indices(&steps.reset_times)?;
    let payments = indices(&steps.payment_times)?;
    let initial_rate = model.get_initial_rate()?;
    Ok(PreparedHwGrid {
        intervals,
        resets,
        payments,
        initial_rate,
    })
}

fn draw_group_normals(
    base_rng: &PhiloxRng,
    group_id: usize,
    normals: &mut [[f64; 2]],
) -> Result<()> {
    let mut rng = base_rng.substream(group_id as u64);
    for pair in normals.iter_mut() {
        rng.fill_std_normals(pair)?;
    }
    Ok(())
}

fn evaluate_hw_leg(
    prepared: &PreparedHwGrid,
    sign: f64,
    scratch: &mut PathScratch<'_>,
) -> Result<()> {
    let mut x = 0.0;
    let mut log_bank = 0.0;
    scratch.rates[0] = prepared.initial_rate;
    scratch.discounts[0] = 1.0;
    for (i, (step, z)) in prepared
        .intervals
        .iter()
        .zip(scratch.normals.iter())
        .enumerate()
    {
        let (next, increment) = step.advance(x, sign * z[0], sign * z[1])?;
        x = next;
        log_bank += increment;
        scratch.rates[i + 1] = step.short_rate(x);
        scratch.discounts[i + 1] = (-log_bank).exp();
        if !scratch.rates[i + 1].is_finite()
            || !scratch.discounts[i + 1].is_finite()
            || scratch.discounts[i + 1] <= 0.0
        {
            return Err(Error::Internal(
                "MBS Hull-White path output out of range".into(),
            ));
        }
    }
    for (dst, &idx) in scratch.path_rates.iter_mut().zip(&prepared.resets) {
        *dst = scratch.rates[idx];
    }
    for (dst, &idx) in scratch.path_discounts.iter_mut().zip(&prepared.payments) {
        *dst = scratch.discounts[idx];
    }
    Ok(())
}

fn build_mc_step_schedule(
    mbs: &AgencyMbsPassthrough,
    as_of: Date,
    settlement: Date,
    market: &MarketContext,
    discount_curve: &dyn Discounting,
    hw1f_params: &HullWhiteParams,
) -> Result<McStepSchedule> {
    let calendar = calendar_by_id_strict(&mbs.payment_rule.calendar_id)?;
    let start_month = first_unpaid_accrual_start(mbs, settlement)?;
    let num_steps = validate_projection_horizon(mbs, start_month, calendar)? as usize;

    let mut period_starts = Vec::with_capacity(num_steps);
    let mut payment_dates = Vec::with_capacity(num_steps);
    let mut reset_times = Vec::with_capacity(num_steps);
    let mut payment_times = Vec::with_capacity(num_steps);
    let mut spread_times = Vec::with_capacity(num_steps);
    let mut base_smms = Vec::with_capacity(num_steps);

    let terminal_rule = mbs.terminal_principal_rule;
    for m in 0..num_steps {
        let period_start = start_month.add_months(m as i32)?;
        let period_end = period_start.end_of_month();
        let accrual_end = period_start.add_months(1)?;
        let payment_date = if let Some(rule) = terminal_rule
            && period_end == rule.final_accrual_month_end
        {
            rule.payment_date
        } else {
            mbs.payment_date_on(period_start, calendar)?
        };
        if payment_date < settlement {
            return Err(Error::Validation(format!(
                "MBS '{}' buyer payment date ({payment_date}) precedes settlement ({settlement})",
                mbs.id
            )));
        }
        let decision_date = period_start.max(as_of);
        period_starts.push(period_start);
        reset_times.push(model_time(as_of, decision_date));
        payment_dates.push(payment_date);
        payment_times.push(model_time(as_of, payment_date));
        // Rec 14 §7: spread times are ACT/365F measured from settlement S.
        spread_times.push(model_time(settlement, payment_date));
        base_smms.push(mbs.smm(accrual_end)?);
    }

    let has_interior_smm = base_smms.iter().any(|&m| m > 0.0 && m < 1.0);
    let (refi_proxy, sensitivity) = match &mbs.prepayment_response {
        Some(PrepaymentResponseSpec::Frozen) => (None, 0.0),
        None if !has_interior_smm => (None, 0.0),
        None => {
            return Err(Error::Validation(format!(
                "MBS '{}': explicit prepayment_response (Frozen or Responsive) is required for \
                 MC-OAS when live interior prepayment is present (Rec 14 §2)",
                mbs.id
            )));
        }
        Some(PrepaymentResponseSpec::Responsive {
            sensitivity,
            proxy_tenor_months,
            refinance_curve_id,
        }) => {
            if !has_interior_smm || *sensitivity == 0.0 {
                (None, 0.0)
            } else {
                let term_fwd = Hw1fTermForward::new(hw1f_params.clone(), discount_curve, as_of)?;
                let distinct_refi = match refinance_curve_id {
                    Some(id) if *id != mbs.discount_curve_id => Some(market.get_discount(id)?),
                    _ => None,
                };
                let tenor_i32 = i32::try_from(*proxy_tenor_months).map_err(|_| {
                    Error::Validation(
                        "MBS refinance proxy_tenor_months exceeds calendar range".into(),
                    )
                })?;
                let mut proxy_steps = Vec::with_capacity(num_steps);
                for (&p_start, &t_d) in period_starts.iter().zip(&reset_times) {
                    let decision_date = p_start.max(as_of);
                    let end_date = decision_date.add_months(tenor_i32)?;
                    let t_end = model_time(as_of, end_date);
                    let tau = t_end - t_d;
                    if !tau.is_finite() || tau <= 0.0 {
                        return Err(Error::Validation(format!(
                            "MBS refinance proxy requires positive ACT/365F span from {decision_date} to {end_date}"
                        )));
                    }
                    let (ln_a, b) = term_fwd.bond_coeffs(t_d, t_end)?;
                    let df_d0 = discount_curve.df_between_dates(decision_date, end_date)?;
                    if !df_d0.is_finite() || df_d0 <= 0.0 {
                        return Err(Error::Validation(format!(
                            "MBS non-positive discount factor on [{decision_date}, {end_date}]"
                        )));
                    }
                    let ln_p_d0 = df_d0.ln();
                    let (ln_p_r0, basis_log) = if let Some(refi_curve) = &distinct_refi {
                        let df_r0 = refi_curve.df_between_dates(decision_date, end_date)?;
                        if !df_r0.is_finite() || df_r0 <= 0.0 {
                            return Err(Error::Validation(format!(
                                "MBS non-positive refinance discount factor on [{decision_date}, {end_date}]"
                            )));
                        }
                        let ln_r = df_r0.ln();
                        (ln_r, ln_r - ln_p_d0)
                    } else {
                        (ln_p_d0, 0.0)
                    };
                    let q_ref = -ln_p_r0 / tau;
                    proxy_steps.push(RefiProxyStep {
                        ln_a,
                        b,
                        basis_log,
                        q_ref,
                        tau,
                    });
                }
                (Some(proxy_steps), *sensitivity)
            }
        }
    };

    Ok(McStepSchedule {
        payment_dates,
        reset_times,
        payment_times,
        spread_times,
        base_smms,
        refi_proxy,
        sensitivity,
    })
}

/// Evaluate one path leg's zero-OAS discounted monthly cashflows into `out_cfs`.
fn project_leg_zero_oas(
    mbs: &AgencyMbsPassthrough,
    rates: &[f64],
    payment_discounts: &[f64],
    steps: &McStepSchedule,
    out_cfs: &mut [f64],
) -> Result<()> {
    out_cfs.fill(0.0);
    let mut balance = mbs.current_face.amount();
    let num_steps = steps.len().min(rates.len()).min(payment_discounts.len());
    let terminal_rule = mbs.terminal_principal_rule;
    let start_month = steps
        .payment_dates
        .first()
        .copied()
        .unwrap_or(mbs.issue_date);
    let _ = start_month;

    for month in 0..num_steps {
        if balance <= 0.0 {
            break;
        }
        let base_smm = steps.base_smms[month];
        let smm = if let Some(proxies) = &steps.refi_proxy {
            let p = proxies[month];
            let ln_p_r_live = p.b.mul_add(-rates[month], p.ln_a) + p.basis_log;
            let q_live = -ln_p_r_live / p.tau;
            let delta_q = q_live - p.q_ref;
            survival_exponent_smm(base_smm, delta_q, steps.sensitivity)?
        } else {
            base_smm
        };

        let is_authorized_terminal = terminal_rule.is_some() && month + 1 == num_steps;
        let remaining_months = if is_authorized_terminal {
            1
        } else {
            mbs.wam_months.saturating_sub(month as u32)
        };
        let step = pool_month_step(
            balance,
            remaining_months,
            mbs.wac,
            smm,
            mbs.coupon,
            AGENCY_MONTHLY_ACCRUAL_FRACTION,
        );
        let total_cf = step.scheduled_principal + step.prepayment + step.interest;
        out_cfs[month] = total_cf * payment_discounts[month];
        balance = step.ending_balance;
    }
    Ok(())
}

/// Deterministic zero-volatility branch (Rec 14 §6): uses checked dated curve
/// discount factors and base prepayment with zero simulated trajectories.
fn zero_vol_coefficients(
    mbs: &AgencyMbsPassthrough,
    as_of: Date,
    discount_curve: &dyn Discounting,
    steps: &McStepSchedule,
) -> Result<Vec<f64>> {
    let mut payment_discounts = Vec::with_capacity(steps.len());
    for &pay_date in &steps.payment_dates {
        let df = if pay_date == as_of {
            1.0
        } else {
            discount_curve.df_between_dates(as_of, pay_date)?
        };
        payment_discounts.push(df);
    }
    let mut coeffs = vec![0.0; steps.len()];
    let mut balance = mbs.current_face.amount();
    let num_steps = steps.len();
    let terminal_rule = mbs.terminal_principal_rule;
    for month in 0..num_steps {
        if balance <= 0.0 {
            break;
        }
        let is_authorized_terminal = terminal_rule.is_some() && month + 1 == num_steps;
        let remaining_months = if is_authorized_terminal {
            1
        } else {
            mbs.wam_months.saturating_sub(month as u32)
        };
        let step = pool_month_step(
            balance,
            remaining_months,
            mbs.wac,
            steps.base_smms[month],
            mbs.coupon,
            AGENCY_MONTHLY_ACCRUAL_FRACTION,
        );
        coeffs[month] =
            (step.scheduled_principal + step.prepayment + step.interest) * payment_discounts[month];
        balance = step.ending_balance;
    }
    Ok(coeffs)
}

/// Simulate independent groups in bounded blocks and return mean monthly
/// zero-OAS discounted cashflow coefficients `A_j = mean_g(C_{g,j} * D_path(V, T_j))`.
fn mean_zero_oas_coefficients(
    mbs: &AgencyMbsPassthrough,
    prepared: &PreparedHwGrid,
    steps: &McStepSchedule,
    config: &McOasConfig,
) -> Result<Vec<f64>> {
    let num_groups = config.num_groups;
    let base_rng = PhiloxRng::with_stream(config.seed, 0);
    let block_len = num_groups.div_ceil(MAX_BLOCKS).max(1);
    let num_blocks = num_groups.div_ceil(block_len);

    let blocks = finstack_quant_core::parallel::try_map_ordered(
        0..num_blocks,
        |block_idx| -> Result<Vec<f64>> {
            let start = block_idx * block_len;
            let end = (start + block_len).min(num_groups);
            let mut normals = vec![[0.0; 2]; prepared.intervals.len()];
            let mut rates = vec![prepared.initial_rate; prepared.intervals.len() + 1];
            let mut discounts = vec![1.0; prepared.intervals.len() + 1];
            let mut path_rates = vec![0.0; prepared.resets.len()];
            let mut path_discounts = vec![0.0; prepared.payments.len()];
            let mut leg_pos = vec![0.0; steps.len()];
            let mut leg_neg = vec![0.0; steps.len()];
            let mut block_sum = vec![0.0; steps.len()];

            for group_id in start..end {
                draw_group_normals(&base_rng, group_id, &mut normals)?;
                {
                    let mut scratch = PathScratch {
                        normals: &mut normals,
                        rates: &mut rates,
                        discounts: &mut discounts,
                        path_rates: &mut path_rates,
                        path_discounts: &mut path_discounts,
                    };
                    evaluate_hw_leg(prepared, 1.0, &mut scratch)?;
                }
                project_leg_zero_oas(mbs, &path_rates, &path_discounts, steps, &mut leg_pos)?;

                if config.antithetic {
                    {
                        let mut scratch = PathScratch {
                            normals: &mut normals,
                            rates: &mut rates,
                            discounts: &mut discounts,
                            path_rates: &mut path_rates,
                            path_discounts: &mut path_discounts,
                        };
                        evaluate_hw_leg(prepared, -1.0, &mut scratch)?;
                    }
                    project_leg_zero_oas(mbs, &path_rates, &path_discounts, steps, &mut leg_neg)?;
                    for ((dst, &p), &n) in block_sum.iter_mut().zip(&leg_pos).zip(&leg_neg) {
                        *dst += 0.5 * (p + n);
                    }
                } else {
                    for (dst, &p) in block_sum.iter_mut().zip(&leg_pos) {
                        *dst += p;
                    }
                }
            }
            Ok(block_sum)
        },
    )?;

    let mut coefficients = vec![0.0; steps.len()];
    for block in blocks {
        for (dst, val) in coefficients.iter_mut().zip(block) {
            *dst += val;
        }
    }
    for coeff in &mut coefficients {
        *coeff /= num_groups as f64;
    }
    Ok(coefficients)
}

/// Continuously compounded zero rates from settlement `S` to each payment on
/// the ACT/365F spread clock (Rec 14 §7 + 2026-12-22 amendment).
fn settlement_zero_rates(
    discount: &dyn Discounting,
    settlement: Date,
    steps: &McStepSchedule,
) -> Result<Vec<f64>> {
    steps
        .payment_dates
        .iter()
        .zip(&steps.spread_times)
        .map(|(&date, &time)| {
            if time > 0.0 {
                Ok(-discount.df_between_dates(settlement, date)?.ln() / time)
            } else {
                Ok(0.0)
            }
        })
        .collect()
}

/// Precompute spread discount multipliers `exp(-shift_j * spread_time_j)` per step.
fn spread_multipliers(
    spread_times: &[f64],
    zero_rates: &[f64],
    compounding: Compounding,
    oas: f64,
) -> Result<Vec<f64>> {
    spread_times
        .iter()
        .zip(zero_rates)
        .map(|(&time, &zero_rate)| {
            if time <= 0.0 {
                Ok(1.0)
            } else {
                let shift = compounding.continuous_spread_shift(zero_rate, oas)?;
                let factor = (-shift * time).exp();
                if !factor.is_finite() || factor <= 0.0 {
                    return Err(Error::Validation(format!(
                        "MBS spread multiplier out of range at spread={oas}, t={time}"
                    )));
                }
                Ok(factor)
            }
        })
        .collect()
}

/// Value of monthly coefficients divided by financing factor `F(V, S)` at `oas`.
fn spread_settlement_value(
    coefficients: &[f64],
    spread_times: &[f64],
    zero_rates: &[f64],
    compounding: Compounding,
    oas: f64,
    financing_df: f64,
) -> Result<f64> {
    let mut value = NeumaierAccumulator::default();
    for ((&coefficient, &time), &zero_rate) in coefficients.iter().zip(spread_times).zip(zero_rates)
    {
        if coefficient == 0.0 {
            continue;
        }
        if time <= 0.0 {
            value.add(coefficient)?;
        } else {
            let shift = compounding.continuous_spread_shift(zero_rate, oas)?;
            value.add(coefficient * (-shift * time).exp())?;
        }
    }
    Ok(value.get_total()? / financing_df)
}

/// Compute exact complete-group settlement PV mean and standard error at a
/// fixed spread `oas` via bounded-memory block replay (Rec 14 §9).
fn replay_group_price_stats(
    mbs: &AgencyMbsPassthrough,
    prepared: &PreparedHwGrid,
    steps: &McStepSchedule,
    multipliers: &[f64],
    financing_df: f64,
    config: &McOasConfig,
) -> Result<(f64, f64)> {
    let num_groups = config.num_groups;
    let base_rng = PhiloxRng::with_stream(config.seed, 0);
    let block_len = num_groups.div_ceil(MAX_BLOCKS).max(1);
    let num_blocks = num_groups.div_ceil(block_len);

    let block_group_pvs = finstack_quant_core::parallel::try_map_ordered(
        0..num_blocks,
        |block_idx| -> Result<Vec<f64>> {
            let start = block_idx * block_len;
            let end = (start + block_len).min(num_groups);
            let mut normals = vec![[0.0; 2]; prepared.intervals.len()];
            let mut rates = vec![prepared.initial_rate; prepared.intervals.len() + 1];
            let mut discounts = vec![1.0; prepared.intervals.len() + 1];
            let mut path_rates = vec![0.0; prepared.resets.len()];
            let mut path_discounts = vec![0.0; prepared.payments.len()];
            let mut leg_pos = vec![0.0; steps.len()];
            let mut leg_neg = vec![0.0; steps.len()];
            let mut pvs = Vec::with_capacity(end - start);

            let dot = |cfs: &[f64]| -> Result<f64> {
                let mut acc = NeumaierAccumulator::default();
                for (&cf, &m) in cfs.iter().zip(multipliers) {
                    if cf != 0.0 {
                        acc.add(cf * m)?;
                    }
                }
                Ok(acc.get_total()? / financing_df)
            };

            for group_id in start..end {
                draw_group_normals(&base_rng, group_id, &mut normals)?;
                {
                    let mut scratch = PathScratch {
                        normals: &mut normals,
                        rates: &mut rates,
                        discounts: &mut discounts,
                        path_rates: &mut path_rates,
                        path_discounts: &mut path_discounts,
                    };
                    evaluate_hw_leg(prepared, 1.0, &mut scratch)?;
                }
                project_leg_zero_oas(mbs, &path_rates, &path_discounts, steps, &mut leg_pos)?;
                let pv_pos = dot(&leg_pos)?;
                let group_pv = if config.antithetic {
                    {
                        let mut scratch = PathScratch {
                            normals: &mut normals,
                            rates: &mut rates,
                            discounts: &mut discounts,
                            path_rates: &mut path_rates,
                            path_discounts: &mut path_discounts,
                        };
                        evaluate_hw_leg(prepared, -1.0, &mut scratch)?;
                    }
                    project_leg_zero_oas(mbs, &path_rates, &path_discounts, steps, &mut leg_neg)?;
                    let pv_neg = dot(&leg_neg)?;
                    0.5 * (pv_pos + pv_neg)
                } else {
                    pv_pos
                };
                pvs.push(group_pv);
            }
            Ok(pvs)
        },
    )?;

    let mut stats = OnlineStats::new();
    for block in block_group_pvs {
        for pv in block {
            stats.update(pv)?;
        }
    }
    let mean = stats
        .get_mean()?
        .ok_or_else(|| Error::Internal("empty MC group stats".into()))?;
    let se = stats
        .get_stderr()?
        .ok_or_else(|| Error::Internal("insufficient groups for MC price SE".into()))?;
    Ok((mean, se))
}

/// Resolve settlement date `S >= as_of` and positive unspread financing factor `F(V, S)`.
fn resolve_settlement_and_financing(
    mbs: &AgencyMbsPassthrough,
    market: &MarketContext,
    as_of: Date,
    config: &McOasConfig,
) -> Result<(Date, f64)> {
    let settlement = config.settlement_date.unwrap_or(as_of);
    if settlement < as_of {
        return Err(Error::Validation(format!(
            "MBS '{}' MC-OAS settlement date ({settlement}) cannot precede valuation date ({as_of})",
            mbs.id
        )));
    }
    let financing_df = if settlement == as_of {
        1.0
    } else {
        let fin_id = config
            .financing_curve_id
            .as_ref()
            .unwrap_or(&mbs.discount_curve_id);
        let fin_curve = market.get_discount(fin_id)?;
        let df = fin_curve.df_between_dates(as_of, settlement)?;
        if !df.is_finite() || df <= 0.0 {
            return Err(Error::Validation(format!(
                "MBS '{}' MC-OAS requires positive finite financing factor F({as_of}, {settlement}), got {df}",
                mbs.id
            )));
        }
        df
    };
    Ok((settlement, financing_df))
}

/// Calculate Monte Carlo OAS with full solver and sampling diagnostics (Rec 14 §§6–9).
///
/// # Arguments
///
/// * `mbs` - Agency MBS passthrough instrument.
/// * `market_price_pct` - Clean market quote as a percentage of current face
///   (for example `98.5`); SIFMA 30/360 settlement accrued interest is added to
///   form the dirty target on the buyer claim (`quote_basis_pool`).
/// * `market` - Market context supplying discount, optional refinance, and
///   optional financing curves.
/// * `as_of` - Valuation date `V` (origin of Hull-White dynamics).
/// * `config` - Explicit [`McOasConfig`] carrying Hull-White parameters,
///   independent group count, seed, pairing election, OAS compounding, and
///   explicit solver controls.
pub fn calculate_mc_oas_detailed(
    mbs: &AgencyMbsPassthrough,
    market_price_pct: f64,
    market: &MarketContext,
    as_of: Date,
    config: &McOasConfig,
) -> Result<McOasResult> {
    config.validate()?;
    if !market_price_pct.is_finite() || market_price_pct <= 0.0 {
        return Err(Error::Validation(format!(
            "MBS '{}' clean market quote must be finite and positive, got {market_price_pct}",
            mbs.id
        )));
    }

    let (settlement, financing_df) = resolve_settlement_and_financing(mbs, market, as_of, config)?;
    let quote_pool = quote_basis_pool(mbs, settlement)?;
    let mbs = &quote_pool;
    let dirty_target = market_price_pct / 100.0 * mbs.current_face.amount()
        + settlement_accrued_interest(mbs, settlement)?;

    let discount_curve = market.get_discount(&mbs.discount_curve_id)?;
    let steps = build_mc_step_schedule(
        mbs,
        as_of,
        settlement,
        market,
        discount_curve.as_ref(),
        &config.hw1f_params,
    )?;
    let zero_rates = settlement_zero_rates(discount_curve.as_ref(), settlement, &steps)?;

    let is_zero_vol = config.is_zero_vol();
    let (coefficients, prepared_opt, actual_trajectories) = if is_zero_vol {
        let coeffs = zero_vol_coefficients(mbs, as_of, discount_curve.as_ref(), &steps)?;
        (coeffs, None, 0)
    } else {
        let model = FittedHullWhite::new(config.hw1f_params.clone(), discount_curve, as_of)?;
        let prepared = prepare_hw_grid(&model, &steps)?;
        let coeffs = mean_zero_oas_coefficients(mbs, &prepared, &steps, config)?;
        let trajectories = if config.antithetic {
            config
                .num_groups
                .checked_mul(2)
                .ok_or_else(|| Error::Validation("MBS MC-OAS trajectory count overflow".into()))?
        } else {
            config.num_groups
        };
        (coeffs, Some(prepared), trajectories)
    };

    // Separate constant settlement cash (spread_time == 0) from exposed cash (spread_time > 0).
    let mut constant_cash = 0.0;
    let mut has_positive_exposed = false;
    for (&coeff, &t) in coefficients.iter().zip(&steps.spread_times) {
        if coeff < 0.0 || !coeff.is_finite() {
            return Err(Error::Validation(format!(
                "MBS '{}' MC-OAS requires nonnegative finite buyer cashflow coefficients, got {coeff}",
                mbs.id
            )));
        }
        if t <= 0.0 {
            constant_cash += coeff / financing_df;
        } else if coeff > 0.0 {
            has_positive_exposed = true;
        }
    }
    if !has_positive_exposed {
        return Err(Error::Validation(format!(
            "MBS '{}' MC-OAS has no positive spread-exposed cashflow after settlement {settlement}",
            mbs.id
        )));
    }
    if dirty_target <= constant_cash {
        return Err(Error::Validation(format!(
            "MBS '{}' dirty target ({dirty_target}) must exceed constant settlement-day cash ({constant_cash})",
            mbs.id
        )));
    }

    let (lower, upper) = config.solver.bracket;
    let objective = |oas: f64| -> Result<f64> {
        Ok(spread_settlement_value(
            &coefficients,
            &steps.spread_times,
            &zero_rates,
            config.oas_compounding,
            oas,
            financing_df,
        )? - dirty_target)
    };

    // Strict ordered bracket validation — no hidden widening (Rec 14 §7).
    let f_lower = objective(lower)?;
    let f_upper = objective(upper)?;
    if !f_lower.is_finite() || !f_upper.is_finite() {
        return Err(Error::Validation(format!(
            "MBS '{}' MC-OAS bracket [{lower}, {upper}] produced non-finite objective values ({f_lower}, {f_upper})",
            mbs.id
        )));
    }
    if f_lower < 0.0 || f_upper > 0.0 {
        return Err(Error::Validation(format!(
            "MBS '{}' MC-OAS target dirty price {dirty_target} is outside bracket [{lower}, {upper}] \
             (PV(lower) - target = {f_lower}, PV(upper) - target = {f_upper})",
            mbs.id
        )));
    }

    let solver = BrentSolver::new(config.solver.spread_tolerance, config.solver.max_iterations)?;
    let oas = solver
        .solve_in_bracket(objective, lower, upper)
        .map_err(|e| {
            Error::Validation(format!(
                "MBS '{}' MC-OAS Brent solver failed inside bracket [{lower}, {upper}]: {e}",
                mbs.id
            ))
        })?;

    let model_price = spread_settlement_value(
        &coefficients,
        &steps.spread_times,
        &zero_rates,
        config.oas_compounding,
        oas,
        financing_df,
    )?;
    let price_residual = model_price - dirty_target;
    if !price_residual.is_finite() || price_residual.abs() > config.solver.price_residual_tolerance
    {
        return Err(Error::Validation(format!(
            "MBS '{}' MC-OAS {oas} failed repricing residual gate: |PV - target| = {} > {}",
            mbs.id,
            price_residual.abs(),
            config.solver.price_residual_tolerance
        )));
    }

    let fitting_sample_price_std_error = if let Some(prepared) = &prepared_opt {
        let mults = spread_multipliers(
            &steps.spread_times,
            &zero_rates,
            config.oas_compounding,
            oas,
        )?;
        let (_mean, se) =
            replay_group_price_stats(mbs, prepared, &steps, &mults, financing_df, config)?;
        Some(se)
    } else {
        None
    };

    Ok(McOasResult {
        oas,
        compounding: config.oas_compounding,
        dirty_target,
        model_price,
        price_residual,
        bracket: (lower, upper),
        num_groups: if is_zero_vol { 0 } else { config.num_groups },
        actual_trajectories,
        antithetic: config.antithetic,
        seed: config.seed,
        fitting_sample_price_std_error,
    })
}

/// Evaluate the buyer settlement dirty price at a fixed or independently
/// held-out spread `oas`, returning the fixed-sample 95% Student-t price
/// confidence interval (Rec 14 §9).
///
/// # Arguments
///
/// * `mbs` - Agency MBS passthrough instrument.
/// * `oas` - Fixed annual decimal spread on `config.oas_compounding`.
/// * `market` - Market context supplying discount, optional refinance, and
///   optional financing curves.
/// * `as_of` - Valuation date `V`.
/// * `config` - Explicit [`McOasConfig`] (for holdout validation, supply an
///   independent seed from the fitting run).
pub fn evaluate_mc_oas_price(
    mbs: &AgencyMbsPassthrough,
    oas: f64,
    market: &MarketContext,
    as_of: Date,
    config: &McOasConfig,
) -> Result<McOasPriceEstimate> {
    config.validate()?;
    if !oas.is_finite() {
        return Err(Error::Validation(format!(
            "MBS '{}' fixed OAS must be finite, got {oas}",
            mbs.id
        )));
    }

    let (settlement, financing_df) = resolve_settlement_and_financing(mbs, market, as_of, config)?;
    let quote_pool = quote_basis_pool(mbs, settlement)?;
    let mbs = &quote_pool;

    let discount_curve = market.get_discount(&mbs.discount_curve_id)?;
    let steps = build_mc_step_schedule(
        mbs,
        as_of,
        settlement,
        market,
        discount_curve.as_ref(),
        &config.hw1f_params,
    )?;
    let zero_rates = settlement_zero_rates(discount_curve.as_ref(), settlement, &steps)?;

    if config.is_zero_vol() {
        let coeffs = zero_vol_coefficients(mbs, as_of, discount_curve.as_ref(), &steps)?;
        let mean_price = spread_settlement_value(
            &coeffs,
            &steps.spread_times,
            &zero_rates,
            config.oas_compounding,
            oas,
            financing_df,
        )?;
        return Ok(McOasPriceEstimate {
            mean_price,
            price_std_error: 0.0,
            price_ci_95: None,
            num_groups: 0,
            actual_trajectories: 0,
        });
    }

    let model = FittedHullWhite::new(config.hw1f_params.clone(), discount_curve, as_of)?;
    let prepared = prepare_hw_grid(&model, &steps)?;
    let mults = spread_multipliers(
        &steps.spread_times,
        &zero_rates,
        config.oas_compounding,
        oas,
    )?;
    let (mean_price, price_std_error) =
        replay_group_price_stats(mbs, &prepared, &steps, &mults, financing_df, config)?;

    let df = (config.num_groups - 1) as f64;
    let t_crit = student_t_inv_cdf(0.975, df)?;
    let half_width = t_crit * price_std_error;
    if let Some(target_hw) = config.target_ci_half_width
        && half_width > target_hw
    {
        return Err(Error::Validation(format!(
            "MBS '{}' MC-OAS 95% price CI half-width ({half_width}) exceeds target ({target_hw})",
            mbs.id
        )));
    }
    let actual_trajectories = if config.antithetic {
        config
            .num_groups
            .checked_mul(2)
            .ok_or_else(|| Error::Validation("MBS MC-OAS trajectory count overflow".into()))?
    } else {
        config.num_groups
    };
    Ok(McOasPriceEstimate {
        mean_price,
        price_std_error,
        price_ci_95: Some((mean_price - half_width, mean_price + half_width)),
        num_groups: config.num_groups,
        actual_trajectories,
    })
}

/// Calculate scalar Monte Carlo OAS (decimal on `config.oas_compounding`).
pub(crate) fn calculate_mc_oas(
    mbs: &AgencyMbsPassthrough,
    market_price_pct: f64,
    market: &MarketContext,
    as_of: Date,
    config: &McOasConfig,
) -> Result<f64> {
    Ok(calculate_mc_oas_detailed(mbs, market_price_pct, market, as_of, config)?.oas)
}

/// Deterministic frozen-strip Z-spread companion (Rec 14 §8).
///
/// Freezes the pool's deterministic prepayment projection on `quote_basis_pool(mbs, settlement)`,
/// discounts each cashflow by `D(S, T) * exp(-z * t)` using the discount curve's
/// native day-count coordinate `t = c(T) - c(S)`, and solves against `dirty_target`
/// inside `controls.bracket` with an absolute currency residual check.
///
/// Never invoked automatically as a fallback when MC-OAS fails.
///
/// # Arguments
///
/// * `mbs` - Agency MBS passthrough instrument.
/// * `dirty_target` - Authorized settlement dirty price target in native currency.
/// * `market` - Market context supplying `mbs.discount_curve_id`.
/// * `settlement` - Buyer settlement date `S`.
/// * `controls` - Explicit ordered bracket, tolerance, iteration limit, and
///   absolute currency residual gate.
pub fn frozen_strip_z_spread(
    mbs: &AgencyMbsPassthrough,
    dirty_target: f64,
    market: &MarketContext,
    settlement: Date,
    controls: &McOasSolverControls,
) -> Result<FrozenStripZSpreadResult> {
    controls.validate()?;
    if !dirty_target.is_finite() || dirty_target <= 0.0 {
        return Err(Error::Validation(format!(
            "MBS '{}' frozen-strip Z-spread dirty_target must be finite and positive, got {dirty_target}",
            mbs.id
        )));
    }
    let buyer_pool = quote_basis_pool(mbs, settlement)?;
    let flows = crate::mbs_passthrough::pricer::generate_cashflows(&buyer_pool, settlement, None)?;
    let discount_curve = market.get_discount(&buyer_pool.discount_curve_id)?;
    let curve_day_count = discount_curve.day_count();
    let curve_dc_ctx = discount_curve.day_count_context();

    let mut immediate_cash = 0.0;
    let mut buckets: Vec<(f64, f64)> = Vec::with_capacity(flows.len());
    for cf in &flows {
        if cf.payment_date < settlement {
            return Err(Error::Validation(format!(
                "MBS '{}' buyer payment date ({}) precedes settlement ({settlement})",
                buyer_pool.id, cf.payment_date
            )));
        }
        if cf.total <= 0.0 {
            continue;
        }
        if cf.payment_date == settlement {
            immediate_cash += cf.total;
        } else {
            let df = discount_curve.df_between_dates(settlement, cf.payment_date)?;
            let t = curve_day_count.year_fraction(settlement, cf.payment_date, curve_dc_ctx)?;
            if t <= 0.0 {
                immediate_cash += cf.total * df;
            } else {
                buckets.push((cf.total * df, t));
            }
        }
    }

    if buckets.is_empty() {
        return Err(Error::Validation(format!(
            "MBS '{}' frozen-strip Z-spread has no positive exposed cashflow after {settlement}",
            buyer_pool.id
        )));
    }
    if dirty_target <= immediate_cash {
        return Err(Error::Validation(format!(
            "MBS '{}' frozen-strip Z-spread dirty target ({dirty_target}) must exceed immediate cash ({immediate_cash})",
            buyer_pool.id
        )));
    }

    let pv_at = |z: f64| -> Result<f64> {
        let mut acc = NeumaierAccumulator::default();
        acc.add(immediate_cash)?;
        for &(base_pv, t) in &buckets {
            acc.add(base_pv * (-z * t).exp())?;
        }
        acc.get_total()
    };

    let (lower, upper) = controls.bracket;
    let f_lower = pv_at(lower)? - dirty_target;
    let f_upper = pv_at(upper)? - dirty_target;
    if !f_lower.is_finite() || !f_upper.is_finite() || f_lower < 0.0 || f_upper > 0.0 {
        return Err(Error::Validation(format!(
            "MBS '{}' frozen-strip Z-spread target {dirty_target} is not bracketed by [{lower}, {upper}] \
             (residuals {f_lower}, {f_upper})",
            buyer_pool.id
        )));
    }

    let solver = BrentSolver::new(controls.spread_tolerance, controls.max_iterations)?;
    let z_spread = solver.solve_in_bracket(|z| Ok(pv_at(z)? - dirty_target), lower, upper)?;
    let model_price = pv_at(z_spread)?;
    let price_residual = model_price - dirty_target;
    if !price_residual.is_finite() || price_residual.abs() > controls.price_residual_tolerance {
        return Err(Error::Validation(format!(
            "MBS '{}' frozen-strip Z-spread {z_spread} failed residual check: |PV - target| = {} > {}",
            buyer_pool.id,
            price_residual.abs(),
            controls.price_residual_tolerance
        )));
    }

    Ok(FrozenStripZSpreadResult {
        z_spread,
        dirty_target,
        model_price,
        price_residual,
        bracket: (lower, upper),
    })
}

/// Convenience wrapper for [`frozen_strip_z_spread`] taking a clean quote per
/// 100 current face and adding SIFMA 30/360 settlement accrued interest.
///
/// # Arguments
///
/// * `mbs` - Agency MBS passthrough instrument.
/// * `clean_price_pct` - Clean quote as a percentage of current face (for example `98.5`).
/// * `market` - Market context supplying `mbs.discount_curve_id`.
/// * `settlement` - Buyer settlement date `S`.
/// * `controls` - Explicit solver controls.
pub fn frozen_strip_z_spread_from_clean(
    mbs: &AgencyMbsPassthrough,
    clean_price_pct: f64,
    market: &MarketContext,
    settlement: Date,
    controls: &McOasSolverControls,
) -> Result<FrozenStripZSpreadResult> {
    if !clean_price_pct.is_finite() || clean_price_pct <= 0.0 {
        return Err(Error::Validation(format!(
            "MBS '{}' clean quote must be finite and positive, got {clean_price_pct}",
            mbs.id
        )));
    }
    let dirty_target = clean_price_pct / 100.0 * mbs.current_face.amount()
        + settlement_accrued_interest(mbs, settlement)?;
    frozen_strip_z_spread(mbs, dirty_target, market, settlement, controls)
}

#[cfg(test)]
#[path = "tests/mc_oas.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/performance/mc_oas.rs"]
mod mbs_oas_performance_accuracy;
