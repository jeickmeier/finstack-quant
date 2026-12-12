use super::{MertonMcResult, MertonMcRun, PathStatistics};
use crate::{BarrierCrossing, MertonMcConfig, PikMode, PikSchedule};
use finstack_quant_core::Result;
use finstack_quant_core::math::random::Pcg64Rng;
use finstack_quant_core::math::stats::{self, exact};
use finstack_quant_models::credit::CreditState;
use finstack_quant_models::credit::{AssetDynamics, MertonBarrierType};
use smallvec::SmallVec;

/// Contractual terms of the bond leg simulated by [`MertonMcEngine`].
///
/// Times are on the bond model clock (years from the valuation date under the
/// bond coupon day count). Every remaining coupon is paid in full, so the
/// simulated PV is a DIRTY value; `accrued` converts it to clean.
#[derive(Debug, Clone)]
pub(crate) struct MertonBondTerms {
    /// Initial face amount in currency units.
    pub(crate) notional: f64,
    /// Horizon (final redemption) time in years; strictly positive.
    pub(crate) maturity_years: f64,
    /// Remaining coupons as `(payment time, accrual year fraction, coupon rate)`,
    /// ascending, with every payment time in `(0, maturity_years]`.
    pub(crate) coupons: Vec<(f64, f64, f64)>,
    /// Accrued interest at the valuation date in currency units.
    pub(crate) accrued: f64,
}

/// Discounted no-default coupon and redemption amounts on the simulation clock.
struct Benchmark {
    payments: Vec<(f64, f64)>,
    pv: f64,
}

/// Merton Monte Carlo pricing engine for PIK bonds.
pub struct MertonMcEngine;

impl MertonMcEngine {
    /// Price a bond with structural credit model via Monte Carlo.
    ///
    /// Asset paths evolve under the risk-neutral measure using the Merton
    /// model's `risk_free_rate` as drift (GBM only). Cashflows are discounted
    /// using `config.cashflow_dfs` when available, falling back to
    /// `exp(-discount_rate * t)`. The same factors discount the no-default
    /// benchmark. Without explicit benchmark elections for toggle coupons,
    /// expected loss, tail loss and effective spread are unavailable.
    ///
    /// Per-coupon PIK behavior is controlled by `config.pik_schedule`:
    /// - `PikMode::Cash` → coupon paid in cash
    /// - `PikMode::Pik` → coupon accreted to notional
    /// - `PikMode::Split` → coupon split between cash and PIK
    /// - `PikMode::Toggle` → deferred to `config.toggle_model`
    ///
    /// Coupons sit on a regular grid anchored backward from maturity. When
    /// `maturity_years` is not a whole number of periods the valuation date
    /// falls inside the first period: that coupon is paid in full, so
    /// `dirty_price_pct` is the simulated PV and `clean_price_pct` subtracts
    /// the accrued interest for the elapsed part of the period.
    ///
    /// # Arguments
    ///
    /// * `notional` - Bond face amount in major currency units used as the repayment basis
    /// * `coupon_rate` - Annual coupon rate as a decimal (for example 0.08 for 8%)
    /// * `maturity_years` - Time to maturity in years under the pricing day-count;
    ///   must be positive
    /// * `coupon_frequency` - Number of coupon periods per year (for example 2 for
    ///   semi-annual); must be at least 1
    /// * `config` - Structural model, PIK schedule, recovery and time grid
    /// * `run` - Independent-estimator count, root seed and antithetic flag
    /// * `discount_rate` - Annual continuous decimal rate used to discount
    ///   cash flows when `cashflow_dfs` is absent.
    ///
    /// # Errors
    ///
    /// Returns an error if the configuration is invalid (e.g., non-GBM
    /// dynamics, invalid PIK split fractions).
    pub fn price(
        notional: f64,
        coupon_rate: f64,
        maturity_years: f64,
        coupon_frequency: usize,
        config: &MertonMcConfig,
        run: &MertonMcRun,
        discount_rate: f64,
    ) -> Result<MertonMcResult> {
        if coupon_frequency == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "Merton MC requires coupon_frequency >= 1".to_string(),
            ));
        }
        let coupon_schedule = Self::coupon_schedule(maturity_years, coupon_frequency);
        let period = 1.0 / coupon_frequency as f64;
        let elapsed = coupon_schedule
            .first()
            .map_or(0.0, |&(t_first, _)| (period - t_first).max(0.0));
        let coupons = coupon_schedule
            .into_iter()
            .map(|(t, accrual)| (t, accrual, coupon_rate))
            .collect();
        let terms = MertonBondTerms {
            notional,
            maturity_years,
            coupons,
            accrued: notional * coupon_rate * elapsed,
        };
        Self::price_terms(&terms, config, run, discount_rate)
    }

    /// Price explicit bond terms (coupon grid, horizon and accrued).
    ///
    /// This is the engine behind [`MertonMcEngine::price`] and
    /// `Bond::price_merton_mc`; see [`MertonBondTerms`] for the inputs.
    pub(crate) fn price_terms(
        terms: &MertonBondTerms,
        config: &MertonMcConfig,
        run: &MertonMcRun,
        discount_rate: f64,
    ) -> Result<MertonMcResult> {
        let (notional, maturity_years) = (terms.notional, terms.maturity_years);
        if !matches!(config.merton.dynamics(), AssetDynamics::GeometricBrownian) {
            return Err(finstack_quant_core::Error::Validation(
                "Merton MC engine requires geometric Brownian asset dynamics".to_string(),
            ));
        }
        config.validate()?;
        Self::validate_pik_schedule(&config.pik_schedule)?;
        // A single estimator has no variance estimate (division by n-1 = 0)
        // and no meaningful MC statistics.
        if run.num_paths < 2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton MC requires instrument_pricing_overrides.model_config.mc_paths >= 2 \
                 independent estimators (got {}); a single estimator has no variance estimate",
                run.num_paths
            )));
        }
        // A non-positive maturity yields `dt = maturity_years / total_steps <= 0`
        // (with `total_steps` floored at 1), so `sqrt_dt` becomes 0 or NaN and the
        // simulation degenerates into zero-variance paths with a divide-by-zero in
        // the Brownian-bridge crossing probability — returning a garbage price
        // rather than an error. Expired / same-day bonds must be rejected here (the
        // calibration path already guards this); price them as PV = 0 upstream.
        if !maturity_years.is_finite() || maturity_years <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton MC requires maturity_years > 0 (got {maturity_years}); \
                 an expired or same-day bond has PV = 0 and cannot be simulated"
            )));
        }
        if !notional.is_finite() || notional <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton MC requires a positive finite notional (got {notional})"
            )));
        }

        let num_paths = run.num_paths;
        // Size the grid so it ends EXACTLY at maturity: rounding the step
        // count against a fixed dt = 1/steps_per_year left stub maturities
        // with a horizon ≠ maturity (coupons placed beyond the simulated
        // horizon, first-passage defaults triggering after maturity).
        let total_steps = (maturity_years * config.steps_per_year as f64)
            .ceil()
            .max(1.0) as usize;
        let dt = maturity_years / total_steps as f64;
        let sqrt_dt = dt.sqrt();
        let sigma = config.merton.asset_vol();
        let r = config.merton.risk_free_rate();
        let mu = r - config.merton.payout_rate() - 0.5 * sigma * sigma;

        // Remaining coupon grid, shared with the risk-free leg.
        let coupon_schedule = terms.coupons.as_slice();
        let num_coupons = coupon_schedule.len();

        let dfs_ref = config.cashflow_dfs.as_deref();
        let benchmark = Self::benchmark_payments(terms, config, discount_rate)?;

        // Barrier parameters
        let debt_barrier = config.merton.debt_barrier();
        let (barrier_type, barrier_growth_rate) = match config.merton.barrier_type() {
            MertonBarrierType::FirstPassage {
                barrier_growth_rate,
            } => (
                MertonBarrierType::FirstPassage {
                    barrier_growth_rate: *barrier_growth_rate,
                },
                *barrier_growth_rate,
            ),
            MertonBarrierType::Terminal => (MertonBarrierType::Terminal, 0.0),
        };

        // One base path (RNG stream) per independent estimator; antithetic
        // sampling adds its sign-flipped mirror.
        let n_base = num_paths;
        let signs: &[f64] = if run.antithetic { &[1.0, -1.0] } else { &[1.0] };

        let mut path_pvs: Vec<f64> = Vec::with_capacity(num_paths * signs.len());

        // Accumulators for statistics
        let mut total_defaults: usize = 0;
        let mut total_default_time: f64 = 0.0;
        let mut total_terminal_notional: f64 = 0.0;
        let mut total_recovery_rate: f64 = 0.0;
        let mut total_pik_elections: usize = 0;
        let mut total_coupon_periods: usize = 0;
        let mut surviving_paths: usize = 0;

        // Random-draw buffers are created once per worker thread inside the
        // parallel `map_init` below and reused across the paths that thread
        // handles, so there is still no per-path buffer allocation.

        // First-passage barriers depend only on the time step (deterministic in
        // `t`), so precompute them once rather than evaluating two `exp()` per step
        // per path. Empty for `Terminal`, which uses the flat `debt_barrier`.
        let first_passage_barriers: Vec<f64> = match barrier_type {
            MertonBarrierType::FirstPassage { .. } => (0..=total_steps)
                .map(|i| debt_barrier * (barrier_growth_rate * (i as f64 * dt)).exp())
                .collect(),
            MertonBarrierType::Terminal => Vec::new(),
        };

        // The base-path loop is embarrassingly parallel: every path draws from
        // a distinct per-path RNG stream (`Pcg64Rng::new(seed, path_idx)`).
        // We simulate the paths concurrently and collect one small vector of
        // per-leg outcomes per base path. `into_par_iter` over a range is
        // order-preserving, and the outcomes are folded back into the running
        // accumulators on a single thread in the exact serial order below — so
        // every statistic, including the path-PV sum that sets the price, stays
        // bit-identical to the serial implementation regardless of thread count.
        #[derive(Default)]
        struct LegOutcome {
            pv: f64,
            defaulted_at: Option<f64>,
            recovery_rate: f64,
            survived: bool,
            terminal_notional: f64,
            pik_elections: usize,
            coupon_periods: usize,
        }

        let init_bufs = || {
            (
                vec![0.0f64; total_steps],
                vec![0.0f64; total_steps],
                vec![0.0f64; num_coupons],
            )
        };
        let simulate_base =
            |(normals, uniforms, toggle_uniforms): &mut (Vec<f64>, Vec<f64>, Vec<f64>),
             path_idx| {
                // Per-path RNG for determinism
                let mut rng = Pcg64Rng::new(run.seed, path_idx as u64);

                // Fill per-thread buffers with random draws so that antithetic
                // pairs share identical randomness (normals are sign-flipped;
                // uniforms are reused).
                for n in normals.iter_mut() {
                    *n = rng.normal(0.0, 1.0)?;
                }
                // Brownian-bridge crossing checks
                for u in uniforms.iter_mut() {
                    *u = rng.uniform();
                }
                // Toggle decision draws — one per coupon date, shared across the
                // antithetic pair to preserve variance-reduction symmetry.
                for tu in toggle_uniforms.iter_mut() {
                    *tu = rng.uniform();
                }

                let mut legs: SmallVec<[LegOutcome; 2]> = SmallVec::new();
                for &sign in signs {
                    let mut leg = LegOutcome::default();
                    let mut v = config.merton.asset_value();
                    let mut n_current = notional;
                    let mut defaulted = false;
                    let mut path_pv = 0.0;
                    let mut path_pik_elections: usize = 0;
                    let mut path_coupon_periods: usize = 0;
                    let mut coupon_idx: usize = 0;

                    for (step, &normal_draw) in normals.iter().enumerate().take(total_steps) {
                        let t = (step + 1) as f64 * dt;
                        let z = normal_draw * sign;
                        // For the antithetic path (sign = -1) the trajectory is
                        // sign-flipped, so the crossing probability `p` is
                        // different.  Proper antithetic variance reduction requires
                        // the complementary uniform `1 - u` so that the two path
                        // legs remain negatively correlated and the variance
                        // reduction is not partially defeated by correlated
                        // default decisions.
                        let u = if sign < 0.0 {
                            1.0 - uniforms[step]
                        } else {
                            uniforms[step]
                        };

                        let v_prev = v;
                        let barrier_prev = match barrier_type {
                            MertonBarrierType::FirstPassage { .. } => first_passage_barriers[step],
                            MertonBarrierType::Terminal => debt_barrier,
                        };

                        // 1. Evolve asset value (GBM)
                        v *= (mu * dt + sigma * sqrt_dt * z).exp();

                        // 2. Check default
                        match barrier_type {
                            MertonBarrierType::Terminal => {
                                let is_final_step = step + 1 == total_steps;
                                if is_final_step && v < debt_barrier {
                                    let recovery_rate = config
                                        .dynamic_recovery
                                        .as_ref()
                                        .map_or(config.recovery_rate, |dr| {
                                            dr.recovery_at_notional(n_current)
                                        });
                                    let recovery_cashflow = recovery_rate * n_current;
                                    let df = Self::df_at_time(dfs_ref, t, discount_rate);
                                    path_pv += recovery_cashflow * df;
                                    defaulted = true;
                                    leg.defaulted_at = Some(t);
                                    leg.recovery_rate = recovery_rate;
                                    break;
                                }
                            }
                            MertonBarrierType::FirstPassage { .. } => {
                                let barrier = first_passage_barriers[step + 1];
                                let crossed = if v < barrier {
                                    true
                                } else if matches!(
                                    config.barrier_crossing,
                                    BarrierCrossing::BrownianBridge
                                ) && sigma > 0.0
                                    && dt > 0.0
                                {
                                    let barrier_now = barrier;
                                    let x0 = (v_prev / barrier_prev).ln();
                                    let x1 = (v / barrier_now).ln();
                                    if x0 > 0.0 && x1 > 0.0 {
                                        let denom = sigma * sigma * dt;
                                        let p = (-2.0 * x0 * x1 / denom).exp();
                                        u < p
                                    } else {
                                        true
                                    }
                                } else {
                                    false
                                };

                                if crossed {
                                    let recovery_rate = config
                                        .dynamic_recovery
                                        .as_ref()
                                        .map_or(config.recovery_rate, |dr| {
                                            dr.recovery_at_notional(n_current)
                                        });
                                    let recovery_cashflow = recovery_rate * n_current;
                                    let df = Self::df_at_time(dfs_ref, t, discount_rate);
                                    path_pv += recovery_cashflow * df;
                                    defaulted = true;
                                    leg.defaulted_at = Some(t);
                                    leg.recovery_rate = recovery_rate;
                                    break;
                                }
                            }
                        }

                        // 3. At coupon dates (using pre-computed schedule)
                        while coupon_idx < coupon_schedule.len()
                            && t >= coupon_schedule[coupon_idx].0 - dt * 0.5
                        {
                            let (coupon_t, accrual, coupon_rate) = coupon_schedule[coupon_idx];
                            let coupon_amount = n_current * coupon_rate * accrual;
                            path_coupon_periods += 1;
                            let df = Self::df_at_time(dfs_ref, coupon_t, discount_rate);

                            match config.pik_schedule.mode_at(coupon_t) {
                                PikMode::Cash => {
                                    path_pv += coupon_amount * df;
                                }
                                PikMode::Pik => {
                                    n_current += coupon_amount;
                                    path_pik_elections += 1;
                                }
                                PikMode::Split {
                                    cash_fraction,
                                    pik_fraction,
                                } => {
                                    path_pv += coupon_amount * cash_fraction * df;
                                    n_current += coupon_amount * pik_fraction;
                                    if pik_fraction > 0.0 {
                                        path_pik_elections += 1;
                                    }
                                }
                                PikMode::Toggle => {
                                    if let Some(ref toggle) = config.toggle_model {
                                        let leverage = n_current / v;
                                        let hazard_rate = if let Some(eh) =
                                            config.endogenous_hazard.as_ref()
                                        {
                                            eh.hazard_at_leverage(leverage)
                                        } else if coupon_t > 0.0 {
                                            let pd = config.merton.default_probability(coupon_t)?;
                                            -(-pd).ln_1p() / coupon_t
                                        } else {
                                            0.0
                                        };
                                        let remaining = maturity_years - coupon_t;
                                        let dd = if sigma > 0.0 && remaining > 0.0 {
                                            let sqrt_remaining = remaining.sqrt();
                                            ((v / n_current).ln()
                                                + (r - config.merton.payout_rate()
                                                    - 0.5 * sigma * sigma)
                                                    * remaining)
                                                / (sigma * sqrt_remaining)
                                        } else {
                                            0.0
                                        };

                                        let state = CreditState {
                                            hazard_rate,
                                            distance_to_default: Some(dd),
                                            leverage,
                                            accreted_notional: n_current,
                                            coupon_due: coupon_amount,
                                            asset_value: Some(v),
                                        };

                                        let tu =
                                            toggle_uniforms.get(coupon_idx).copied().unwrap_or(0.5);
                                        if toggle.should_pik(&state, tu)? {
                                            n_current += coupon_amount;
                                            path_pik_elections += 1;
                                        } else {
                                            path_pv += coupon_amount * df;
                                        }
                                    } else {
                                        path_pv += coupon_amount * df;
                                    }
                                }
                            }

                            coupon_idx += 1;
                        }
                    }

                    // 4. Terminal payment (if survived)
                    if !defaulted {
                        let df = Self::df_at_time(dfs_ref, maturity_years, discount_rate);
                        path_pv += n_current * df;
                        leg.survived = true;
                        leg.terminal_notional = n_current;
                    }

                    leg.pik_elections = path_pik_elections;
                    leg.coupon_periods = path_coupon_periods;
                    leg.pv = path_pv;
                    legs.push(leg);
                }
                Ok(legs)
            };

        #[cfg(not(target_arch = "wasm32"))]
        let outcomes: Vec<SmallVec<[LegOutcome; 2]>> = {
            use rayon::prelude::*;
            (0..n_base)
                .into_par_iter()
                .map_init(init_bufs, simulate_base)
                .collect::<Result<_>>()?
        };

        #[cfg(target_arch = "wasm32")]
        let outcomes: Vec<SmallVec<[LegOutcome; 2]>> = {
            let mut bufs = init_bufs();
            (0..n_base)
                .map(|path_idx| simulate_base(&mut bufs, path_idx))
                .collect::<Result<_>>()?
        };

        // Serial, order-preserving fold into the running accumulators. This
        // reproduces the exact serial accumulation sequence (base path, then
        // leg, then statistic), so every aggregate — including the path-PV sum
        // and the default-time / recovery statistics — is bit-identical.
        for legs in outcomes {
            for leg in legs {
                if let Some(t) = leg.defaulted_at {
                    total_defaults += 1;
                    total_default_time += t;
                    total_recovery_rate += leg.recovery_rate;
                }
                if leg.survived {
                    surviving_paths += 1;
                    total_terminal_notional += leg.terminal_notional;
                }
                total_pik_elections += leg.pik_elections;
                total_coupon_periods += leg.coupon_periods;
                path_pvs.push(leg.pv);
            }
        }

        // Physical-leg dispersion and estimator uncertainty use different samples.
        let actual_paths = path_pvs.len() as f64;
        let missing_sample = || {
            finstack_quant_core::Error::Internal(
                "Merton simulation returned fewer than two observations".into(),
            )
        };
        let mean_pv = stats::mean(&path_pvs)?.ok_or_else(missing_sample)?;
        let dirty_price_pct = mean_pv / notional * 100.0;
        let clean_price_pct = dirty_price_pct - terms.accrued / notional * 100.0;
        let std_dev = stats::std_dev(&path_pvs)?.ok_or_else(missing_sample)?;
        let path_pv_dispersion_fraction = std_dev / notional;
        let estimator_std = if run.antithetic {
            let pairs: Vec<_> = path_pvs
                .chunks_exact(2)
                .map(|pair| pair[0].midpoint(pair[1]))
                .collect();
            stats::std_dev(&pairs)?.ok_or_else(missing_sample)?
        } else {
            std_dev
        };
        let standard_error = estimator_std / (num_paths as f64).sqrt() / notional * 100.0;
        if [
            dirty_price_pct,
            clean_price_pct,
            path_pv_dispersion_fraction,
            standard_error,
        ]
        .iter()
        .any(|x| !x.is_finite())
        {
            return Err(finstack_quant_core::Error::Internal(
                "Merton price or dispersion is outside the finite binary64 range".into(),
            ));
        }

        // Tail selection may permute legs, so it follows all paired calculations.
        let (expected_loss, expected_shortfall_95, effective_spread_bp) =
            if let Some(reference) = benchmark {
                let pv = exact::rational(reference.pv)?;
                let relative = exact::rational_to_f64(&((&pv - exact::rational(mean_pv)?) / pv))?;
                let tail = Self::tail_loss_95(&mut path_pvs, reference.pv, notional)?;
                let spread = Self::solve_effective_spread(terms, mean_pv, &reference);
                (Some(relative), Some(tail), Some(spread))
            } else {
                (None, None, None)
            };

        // Average PIK fraction
        let average_pik_fraction = if total_coupon_periods > 0 {
            total_pik_elections as f64 / total_coupon_periods as f64
        } else {
            0.0
        };

        // Path statistics
        let default_rate = total_defaults as f64 / actual_paths;
        let avg_default_time = if total_defaults > 0 {
            total_default_time / total_defaults as f64
        } else {
            0.0
        };
        let avg_terminal_notional = if surviving_paths > 0 {
            total_terminal_notional / surviving_paths as f64
        } else {
            notional
        };
        let avg_recovery_rate = if total_defaults > 0 {
            total_recovery_rate / total_defaults as f64
        } else {
            0.0
        };
        let pik_exercise_rate = average_pik_fraction;

        Ok(MertonMcResult {
            clean_price_pct,
            dirty_price_pct,
            expected_loss,
            path_pv_dispersion_fraction,
            expected_shortfall_95,
            average_pik_fraction,
            effective_spread_bp,
            path_statistics: PathStatistics {
                default_rate,
                avg_default_time,
                avg_terminal_notional,
                avg_recovery_rate,
                pik_exercise_rate,
            },
            num_paths,
            standard_error,
        })
    }

    /// Validate PIK split fractions (non-negative, summing to 1) and, for
    /// `Stepped` schedules, that step times are finite and strictly
    /// ascending — `mode_at` does a linear scan that silently returns the
    /// wrong mode for out-of-order entries.
    fn validate_pik_schedule(schedule: &PikSchedule) -> Result<()> {
        let check = |mode: &PikMode| -> Result<()> {
            if let PikMode::Split {
                cash_fraction,
                pik_fraction,
            } = mode
                && (!cash_fraction.is_finite()
                    || !pik_fraction.is_finite()
                    || *cash_fraction < 0.0
                    || *pik_fraction < 0.0
                    || (*cash_fraction + *pik_fraction - 1.0).abs() > 1e-10)
            {
                return Err(finstack_quant_core::Error::Validation(
                    "cash and PIK fractions must be non-negative and sum to one".to_string(),
                ));
            }
            Ok(())
        };
        match schedule {
            PikSchedule::Uniform(mode) => check(mode)?,
            PikSchedule::Stepped(steps) => {
                let mut prev_t = f64::NEG_INFINITY;
                for &(t, ref mode) in steps {
                    if !t.is_finite() || t <= prev_t {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "PikSchedule::Stepped times must be finite and strictly \
                             ascending; entry at t = {t} follows t = {prev_t}"
                        )));
                    }
                    prev_t = t;
                    check(mode)?;
                }
            }
        }
        Ok(())
    }

    /// Log-linear interpolation of discount factors with flat-rate fallback.
    fn df_at_time(cashflow_dfs: Option<&[(f64, f64)]>, t: f64, flat_rate: f64) -> f64 {
        let Some(dfs) = cashflow_dfs.filter(|d| !d.is_empty()) else {
            return (-flat_rate * t).exp();
        };
        if t <= 0.0 {
            return 1.0;
        }
        if t <= dfs[0].0 {
            let (t0, df0) = dfs[0];
            if t0 > 0.0 {
                let r0 = -df0.ln() / t0;
                return (-r0 * t).exp();
            }
            return (-flat_rate * t).exp();
        }
        let last = dfs.len() - 1;
        if t >= dfs[last].0 {
            let (tn, dfn) = dfs[last];
            if tn > 0.0 {
                let rn = -dfn.ln() / tn;
                return (-rn * t).exp();
            }
            return (-flat_rate * t).exp();
        }
        let idx = dfs.partition_point(|&(ti, _)| ti < t);
        let (t0, df0) = dfs[idx - 1];
        let (t1, df1) = dfs[idx];
        if (t1 - t0).abs() < 1e-15 {
            return df0;
        }
        let w = (t - t0) / (t1 - t0);
        (df0.ln() * (1.0 - w) + df1.ln() * w).exp()
    }

    /// Regular coupon grid anchored backward from maturity for the synthetic
    /// [`MertonMcEngine::price`] entry point.
    ///
    /// Returns `(time, accrual)` pairs with `accrual = 1 / coupon_frequency`
    /// for every coupon. `maturity_years` is read as the remaining life of a
    /// bond on a regular schedule, so when it is not a whole number of
    /// periods the valuation date sits inside the first period and that
    /// coupon is still paid in full (dirty valuation); the elapsed part of
    /// the period is the accrued interest.
    fn coupon_schedule(maturity_years: f64, coupon_frequency: usize) -> Vec<(f64, f64)> {
        let period = 1.0 / coupon_frequency as f64;
        // FP tolerance so aligned maturities (e.g. exactly 10 semi-annual
        // periods) do not gain an extra coupon.
        let n = ((maturity_years / period) - 1e-9).ceil().max(1.0) as usize;
        (1..=n)
            .map(|k| (maturity_years - (n - k) as f64 * period, period))
            .collect()
    }

    /// Take one twentieth of the physical sample by mass. The smallest PVs
    /// are the largest losses. Give full observations weight 20 and the
    /// boundary weight L mod 20, then divide by L. Round only after scaling
    /// the signed benchmark difference by face, including in near ties.
    fn tail_loss_95(path_pvs: &mut [f64], reference: f64, face: f64) -> Result<f64> {
        let count = path_pvs.len();
        let (whole, boundary, _) = path_pvs.select_nth_unstable_by(count / 20, f64::total_cmp);
        let weighted = exact::sum(whole)? * exact::rational(20.0)?
            + exact::rational(*boundary)? * exact::rational((count % 20) as f64)?;
        let loss = exact::rational(reference)? - weighted / exact::rational(count as f64)?;
        exact::rational_to_f64(&(loss / exact::rational(face)?))
    }

    /// Freeze the same discounted coupon and principal amounts for both the
    /// benchmark diagnostics and the spread fit. Only a toggle date can use
    /// a user-selected reference election.
    fn benchmark_payments(
        terms: &MertonBondTerms,
        config: &MertonMcConfig,
        discount_rate: f64,
    ) -> Result<Option<Benchmark>> {
        let df = |time| Self::df_at_time(config.cashflow_dfs.as_deref(), time, discount_rate);
        let mut payments = Vec::with_capacity(terms.coupons.len() + 1);
        let mut n = terms.notional;
        for &(t, accrual, coupon_rate) in &terms.coupons {
            let coupon = n * coupon_rate * accrual;
            let mode = match config.pik_schedule.mode_at(t) {
                PikMode::Toggle => {
                    let Some(schedule) = &config.benchmark_pik_schedule else {
                        return Ok(None);
                    };
                    schedule.mode_at(t)
                }
                mode => mode,
            };
            match mode {
                PikMode::Cash => payments.push((t, coupon * df(t))),
                PikMode::Pik => n += coupon,
                PikMode::Split {
                    cash_fraction,
                    pik_fraction,
                } => {
                    payments.push((t, coupon * cash_fraction * df(t)));
                    n += coupon * pik_fraction;
                }
                PikMode::Toggle => {
                    return Err(finstack_quant_core::Error::Validation(
                        "Merton benchmark must resolve each toggle".into(),
                    ));
                }
            }
        }
        payments.push((terms.maturity_years, n * df(terms.maturity_years)));
        let pv = payments.iter().map(|(_, pv)| pv).sum::<f64>();
        if !pv.is_finite() {
            return Err(finstack_quant_core::Error::Internal(
                "Merton benchmark PV is non-finite".into(),
            ));
        }
        Ok((pv > 0.0).then_some(Benchmark { payments, pv }))
    }

    /// Fit the continuous spread in bp to the frozen no-default payments.
    fn solve_effective_spread(
        terms: &MertonBondTerms,
        target_pv: f64,
        reference: &Benchmark,
    ) -> f64 {
        let (notional, maturity_years) = (terms.notional, terms.maturity_years);
        if target_pv <= 0.0 || maturity_years <= 0.0 {
            return 0.0;
        }
        let pv_at = |s: f64| {
            reference
                .payments
                .iter()
                .map(|&(t, pv)| pv * (-s * t).exp())
                .sum::<f64>()
        };
        let rf_pv = reference.pv;
        if target_pv >= rf_pv {
            return 0.0;
        }

        // Newton-Raphson with ZCB-approximation initial guess
        let mut s = (rf_pv / target_pv).ln() / maturity_years;
        let bump = 1e-4;
        for _ in 0..50 {
            let pv = pv_at(s);
            let f = pv - target_pv;
            if f.abs() < 1e-10 * notional {
                break;
            }
            let pv_up = pv_at(s + bump);
            let dpv = (pv_up - pv) / bump;
            if dpv.abs() < 1e-15 {
                break;
            }
            s -= f / dpv;
            if s < 0.0 {
                s = 0.0;
            }
        }
        s * 10_000.0
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
