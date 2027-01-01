//! Bermudan swaption pricing via LSMC with LMM/BGM dynamics.
//!
//! Uses the calibrated LMM process with predictor-corrector discretization and
//! Longstaff-Schwartz backward induction for optimal exercise decisions.
//!
//! # Product
//!
//! This prices the standard **co-terminal** Bermudan swaption: the right, at
//! each exercise date `T_k`, to enter the *remaining* swap `[T_k, T_N]`. Every
//! exercise date shares the common terminal date `T_N`. The exercise intrinsic
//! is therefore the genuine time-`T_k` value of the co-terminal swap, computed
//! from the forwards still alive at `T_k` (`start_idx = first_alive(T_k)`), not
//! the value of a fixed `[T_0, T_N]` swap.
//!
//! The payoff is evaluated entirely from forward rates in the path state,
//! using a single curve: each modeled forward must be a bond-ratio forward
//! of the same discount curve. Independent projection curves and floating
//! spreads are unsupported. The simulation is conducted under the terminal measure with
//! `P(t, T_N)` as numeraire.
//!
//! # References
//!
//! - Longstaff, F. A. & Schwartz, E. S. (2001). "Valuing American Options
//!   by Simulation: A Simple Least-Squares Approach." *Review of Financial
//!   Studies*, 14(1), 113-147.
//! - Andersen, L. & Piterbarg, V. (2010). *Interest Rate Modeling*, Vol. 2,
//!   Ch. 15-16, Atlantic Financial Press. `docs/REFERENCES.md#andersen-piterbarg-interest-rate-modeling`
//! - Glasserman, P. (2003). *Monte Carlo Methods in Financial Engineering*,
//!   Ch. 8, Springer. `docs/REFERENCES.md#glasserman-2004-monte-carlo`

use super::capture::{Settlement, SwaptionCapture};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_models::monte_carlo::discretization::lmm_predictor_corrector::LmmPredictorCorrector;
use finstack_quant_models::monte_carlo::engine::MAX_NUM_PATHS;
use finstack_quant_models::monte_carlo::estimate::Estimate;
use finstack_quant_models::monte_carlo::pricer::polynomial::{
    PolynomialDegree, StandardizedPolynomialPolicy,
};
use finstack_quant_models::monte_carlo::process::lmm::{LmmParams, LmmProcess};
#[cfg(test)]
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::{Discretization, RandomStream, StochasticProcess};
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;

#[cfg(test)]
#[path = "../../../tests/performance/lmm_consumer.rs"]
mod ccm_lmm_consumer;

/// Underlying swap of an LMM Bermudan swaption.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LmmBermudanSwap {
    /// Fixed rate K of the underlying swap, as a decimal (0.03 = 3%).
    pub strike: f64,
    /// `true` for a payer swaption, `false` for a receiver.
    pub payer: bool,
    /// Swap notional in units of `currency`.
    pub notional: f64,
    /// Discount factor `P(0, T_N)` to the terminal LMM tenor.
    pub discount_factor_terminal: f64,
    /// Currency of the returned estimate.
    pub currency: Currency,
}

/// Price a Bermudan swaption using LMM dynamics and LSMC.
///
/// # Arguments
///
/// * `params` — Calibrated LMM parameters.
/// * `exercise_times` — Strictly increasing, unique year fractions at which
///   the holder may exercise. Every time must be finite and lie strictly
///   between zero and the terminal LMM tenor and coincide with a tenor start.
/// * `swap` — Strike, direction, notional, terminal discount factor and
///   result currency of the underlying swap (see [`LmmBermudanSwap`]).
/// * `config` — Monte Carlo configuration. `num_paths` counts independent
///   estimators; the simulated path count (`2 × num_paths` with antithetic
///   sampling) must not exceed [`MAX_NUM_PATHS`], and the pricer needs at
///   least two independent pricing observations (2 estimators in-sample, 4
///   with out-of-sample pricing). `min_steps_between_events` is the minimum number
///   of simulation sub-steps between consecutive exercise dates. `basis_degree`
///   selects an intercept alone (0) or a full polynomial in the standardized
///   swap rate and annuity through degree 1, 2 or 3 (3, 6 or 10 columns).
///   Each fit uses only eligible training rows.
///
/// # Returns
///
/// A [`MoneyEstimate`] with the Bermudan swaption price and standard error.
///
/// # Errors
///
/// Returns an error if the terminal tenor is not finite and positive, if the
/// exercise schedule is empty, unordered, duplicated, or has a
/// time outside `(0, maturity)`, if `basis_degree > 3`, if the path
/// configuration cannot provide at least two independent pricing observations,
/// if any simulated path produces a non-finite or non-positive terminal
/// numeraire `P(t, T_N)` (for instance when `1 + τ F <= 0`), or if the LMM
/// parameters are inconsistent.
#[cfg(test)]
pub fn price_bermudan_lmm(
    params: &LmmParams,
    exercise_times: &[f64],
    swap: &LmmBermudanSwap,
    config: &Hw1fMcConfig,
) -> Result<MoneyEstimate> {
    price_bermudan_lmm_with_split(params, exercise_times, swap, config, None)
}

/// Per-exercise-date LSMC continuation regression coverage and fit diagnostic.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LsmcDateDiagnostic {
    /// Zero-based index of the exercise date in the future exercise schedule.
    pub(super) exercise_index: usize,
    /// Model time in ACT/365F years from valuation.
    pub(super) exercise_time: f64,
    /// Count of distinct in-the-money training base groups at this date.
    pub(super) itm_groups: usize,
    /// Minimum required distinct training base groups (`max(2, num_basis)`).
    pub(super) required_groups: usize,
    /// `true` if the SVD continuation fit ran; `false` if frozen continue-only.
    pub(super) fitted: bool,
}

/// Complete unrounded LMM Bermudan simulation output including held-out group
/// observations, frozen origin-exercise decision, and per-date LSMC diagnostics.
pub(super) struct LmmBermudanRunOutput {
    /// Unrounded PV mean (exact origin exercise value when frozen origin exercise skips pricing draws).
    pub(super) mean: f64,
    /// Fixed-sample pricing estimate (`None` when frozen origin exercise skips pricing draws).
    pub(super) estimate: Option<Estimate>,
    /// Per-group held-out PV observations (`None` when frozen origin exercise skipped pricing draws).
    pub(super) observations: Option<Vec<f64>>,
    /// Exact simulation grid in ACT/365F model years.
    pub(super) time_grid: Vec<f64>,
    /// Count of training base groups simulated.
    pub(super) train_groups: usize,
    /// Count of held-out pricing base groups simulated (`0` on frozen origin exercise).
    pub(super) price_groups: usize,
    /// Whether an eligible origin right existed and exercised (`Some(true)`) or held (`Some(false)`).
    pub(super) origin_exercised: Option<bool>,
    /// Per-date continuation regression coverage and fit diagnostics for interior exercises.
    pub(super) date_diagnostics: Vec<LsmcDateDiagnostic>,
}

/// Internal options controlling split-sample partition and origin exercise freeze
/// for LMM Bermudans.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct LmmBermudanOptions {
    /// Optional disjoint `(train_groups, price_groups)` split.
    pub(super) explicit_split: Option<(usize, usize)>,
    /// Optional immediate exercise value at `t = 0` when `as_of` is an exercise date.
    pub(super) origin_exercise_value: Option<f64>,
}

/// Internal LMM Bermudan entry point supporting an explicit disjoint
/// `(train_groups, price_groups)` partition (`[0, train_groups)` trains,
/// `[train_groups, train_groups + price_groups)` prices out-of-sample).
#[cfg(test)]
pub(super) fn price_bermudan_lmm_with_split(
    params: &LmmParams,
    exercise_times: &[f64],
    swap: &LmmBermudanSwap,
    config: &Hw1fMcConfig,
    explicit_split: Option<(usize, usize)>,
) -> Result<MoneyEstimate> {
    let out = price_bermudan_lmm_raw_with_options(
        params,
        exercise_times,
        swap,
        config,
        LmmBermudanOptions {
            explicit_split,
            origin_exercise_value: None,
        },
    )?;
    match out.estimate {
        Some(estimate) => MoneyEstimate::from_estimate(estimate, swap.currency),
        None => Ok(MoneyEstimate::deterministic(
            finstack_quant_core::money::Money::from_model_value(out.mean, swap.currency)?,
        )),
    }
}

/// Internal LMM Bermudan entry point returning the unrounded `f64` [`Estimate`],
/// held-out per-group PV observations, and per-date LSMC diagnostics.
pub(super) fn price_bermudan_lmm_raw_with_options(
    params: &LmmParams,
    exercise_times: &[f64],
    swap: &LmmBermudanSwap,
    config: &Hw1fMcConfig,
    options: LmmBermudanOptions,
) -> Result<LmmBermudanRunOutput> {
    let explicit_split = options.explicit_split;
    let &LmmBermudanSwap {
        strike,
        payer,
        notional,
        discount_factor_terminal,
        currency,
    } = swap;
    validate_path_config(config)?;
    if let Some((train_groups, price_groups)) = explicit_split {
        if train_groups < 2 || price_groups < 2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LMM explicit split requires train_groups >= 2 and price_groups >= 2, got ({train_groups}, {price_groups})"
            )));
        }
        if train_groups.checked_add(price_groups) != Some(config.num_paths) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LMM explicit split ({train_groups} + {price_groups}) must equal num_paths ({})",
                config.num_paths
            )));
        }
    }
    if !discount_factor_terminal.is_finite()
        || discount_factor_terminal <= 0.
        || !strike.is_finite()
        || !notional.is_finite()
        || notional <= 0.
    {
        return Err(finstack_quant_core::Error::Validation("LMM requires finite strike, positive finite notional and positive finite terminal discount factor".into()));
    }
    let (time_grid, exercise_step_indices) =
        build_exercise_aligned_grid(exercise_times, params, config.min_steps_between_events)?;

    let n = params.num_forwards;
    let process = LmmProcess::new(params.clone())?;
    let disc = LmmPredictorCorrector::new();

    // The grid includes every exercise, fixing, and volatility-change date.
    let num_steps = time_grid.get_num_steps();
    let work_size = disc.work_size(&process);

    let mut recorder = SwaptionCapture::new_with_split(
        config,
        currency,
        &time_grid,
        "lmm_swaption",
        || (0..n).map(|i| format!("forward_{i}")).collect(),
        explicit_split,
    )?;
    if let Some(rec) = &mut recorder {
        let parameters = &mut rec.recorder.dataset_mut().parameters;
        parameters.insert("discount_factor_terminal".into(), discount_factor_terminal);
        parameters.insert("strike".into(), strike);
        parameters.insert("payer".into(), f64::from(payer));
        parameters.insert("num_factors".into(), params.num_factors as f64);
        for (i, &displacement) in params.displacements.iter().enumerate() {
            parameters.insert(format!("displacement_{i}"), displacement);
            parameters.insert(format!("accrual_{i}"), params.accrual_factors[i]);
        }
        for (i, &t) in params.vol_times.iter().enumerate() {
            parameters.insert(format!("vol_time_{i}"), t);
        }
        for (i, block) in params.vol_values.iter().enumerate() {
            for (j, forward) in block.iter().enumerate() {
                for (k, &vol) in forward.iter().take(params.num_factors).enumerate() {
                    parameters.insert(format!("vol_{i}_{j}_{k}"), vol);
                }
            }
        }
        parameters.insert("notional".into(), notional);
        for (i, &tenor) in params.tenors.iter().enumerate() {
            parameters.insert(format!("tenor_{i}"), tenor);
        }
    }

    let split = config.split();
    let legs = split.multiplicity;
    let degree = PolynomialDegree::try_from(config.basis_degree)?;
    let num_basis = [1, 3, 6, 10][config.basis_degree];
    let active: &[usize] = if degree == PolynomialDegree::Intercept {
        &[]
    } else {
        &[0, 1]
    };
    let intrinsic_at = |(swap_rate, annuity)| {
        if payer {
            (swap_rate - strike) * annuity * notional
        } else {
            (strike - swap_rate) * annuity * notional
        }
    };

    let base_rng = PhiloxRng::with_stream(config.seed, 0);
    let num_factors = params.num_factors;
    let keep_all_steps = recorder.is_some();
    let stored_steps = if keep_all_steps {
        num_steps + 1
    } else {
        exercise_step_indices.len()
    };
    let path_stride = stored_steps.checked_mul(n).ok_or_else(|| {
        finstack_quant_core::Error::Validation("LMM Bermudan path stride overflow".into())
    })?;

    // Helper to simulate a slice of Philox base group IDs into a contiguous flat buffer.
    let simulate_groups = |group_ids: &[usize]| -> Result<Vec<f64>> {
        let total_paths = group_ids.len().checked_mul(legs).ok_or_else(|| {
            finstack_quant_core::Error::Validation("LMM Bermudan path count overflow".into())
        })?;
        let total_floats = total_paths.checked_mul(path_stride).ok_or_else(|| {
            finstack_quant_core::Error::Validation("LMM Bermudan path storage overflow".into())
        })?;
        if total_floats > MAX_WORKSPACE_BYTES / size_of::<f64>() {
            return Err(finstack_quant_core::Error::Validation(
                "LMM path storage exceeds the workspace budget".into(),
            ));
        }
        let mut flat = Vec::<f64>::new();
        flat.try_reserve_exact(total_floats).map_err(|_| {
            finstack_quant_core::Error::Internal("LMM path storage allocation failed".into())
        })?;
        let mut x = vec![0.0; n];
        let mut work = vec![0.0; work_size];
        let mut z_path = vec![0.0; num_steps * num_factors];
        for &group_id in group_ids {
            let mut rng = base_rng.substream(group_id as u64);
            for block in z_path.chunks_mut(num_factors.max(1)) {
                rng.fill_std_normals(block)?;
            }
            for leg in 0..legs {
                if leg == 1 {
                    for zz in &mut z_path {
                        *zz = -*zz;
                    }
                }
                x.copy_from_slice(&params.initial_forwards);
                work.fill(0.0);
                let mut next_ex = 0;
                if keep_all_steps {
                    flat.extend_from_slice(&x);
                } else if exercise_step_indices.first() == Some(&0) {
                    flat.extend_from_slice(&x);
                    next_ex = 1;
                }
                for step in 0..num_steps {
                    let t = time_grid.get_time(step)?;
                    let dt = time_grid.get_dt(step)?;
                    let z = &z_path[step * num_factors..(step + 1) * num_factors];
                    disc.step(&process, t, dt, &mut x, z, &mut work)?;
                    if keep_all_steps {
                        flat.extend_from_slice(&x);
                    } else if exercise_step_indices.get(next_ex) == Some(&(step + 1)) {
                        flat.extend_from_slice(&x);
                        next_ex += 1;
                    }
                }
            }
        }
        Ok(flat)
    };

    // Determine training and held-out pricing base group IDs.
    let (train_group_ids, price_group_ids, disjoint_price): (Vec<usize>, Vec<usize>, bool) =
        match explicit_split {
            Some((train_g, price_g)) => (
                (0..train_g).collect(),
                (train_g..train_g + price_g).collect(),
                true,
            ),
            None if split.oos_lsmc => {
                let mut tr = Vec::new();
                let mut pr = Vec::new();
                for g in 0..config.num_paths {
                    if split.is_train(g * legs) {
                        tr.push(g);
                    } else {
                        pr.push(g);
                    }
                }
                (tr, pr, true)
            }
            None => {
                let all: Vec<usize> = (0..config.num_paths).collect();
                (all.clone(), all, false)
            }
        };
    let train_groups = train_group_ids.len();
    let train_paths = train_groups * legs;

    // --- Phase 1a: Simulate ONLY training groups ---
    let train_flat = simulate_groups(&train_group_ids)?;
    let train_slice = |path_idx: usize, slot: usize| -> &[f64] {
        let start = path_idx * path_stride + slot * n;
        &train_flat[start..start + n]
    };

    // Helper evaluating deflated terminal-unit exercise value & `(swap_rate, annuity)`.
    let eval_exercise = |forwards: &[f64],
                         t_exercise: f64,
                         first_alive: usize,
                         path_idx: usize|
     -> Result<(f64, (f64, f64))> {
        let (swap_rate, annuity) =
            compute_swap_rate_and_annuity(forwards, &params.accrual_factors, first_alive, n)?;
        let intrinsic = intrinsic_at((swap_rate, annuity));
        let numeraire = params.bond_ratio(forwards, t_exercise, first_alive, n)?;
        if !numeraire.is_finite() || numeraire <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LMM Bermudan terminal numeraire P(t, T_N) must be finite and positive at exercise time {t_exercise}, got {numeraire} (a simulated forward violated 1 + tau*F > 0)"
            )));
        }
        let deflated = intrinsic / numeraire;
        if !deflated.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LMM deflated exercise value is not finite at {t_exercise} on path {path_idx}"
            )));
        }
        Ok((deflated, (swap_rate, annuity)))
    };

    // --- Phase 2a: Train stopping rules backward on training paths ONLY ---
    let mut train_cashflow = vec![0.0_f64; train_paths];
    let mut frozen_policies: Vec<Option<StandardizedPolynomialPolicy<2>>> =
        vec![None; exercise_step_indices.len()];
    let mut date_diagnostics = Vec::with_capacity(exercise_step_indices.len().saturating_sub(1));
    let mut exercise_values = Vec::with_capacity(train_paths);
    let mut basis_inputs = Vec::with_capacity(train_paths);
    let mut itm_continuation = Vec::with_capacity(train_paths);
    let mut features = Vec::with_capacity(train_paths);
    let required_groups = num_basis.max(2);

    for ex_idx in (0..exercise_step_indices.len()).rev() {
        let step = exercise_step_indices[ex_idx];
        let t_exercise = time_grid.get_time(step)?;
        let first_alive = first_alive_forward(&params.tenors[..n], t_exercise);
        let slot = if keep_all_steps { step } else { ex_idx };

        exercise_values.clear();
        basis_inputs.clear();
        for path_idx in 0..train_paths {
            let (deflated, inputs) = eval_exercise(
                train_slice(path_idx, slot),
                t_exercise,
                first_alive,
                path_idx,
            )?;
            exercise_values.push(deflated);
            basis_inputs.push(inputs);
        }

        if ex_idx == exercise_step_indices.len() - 1 {
            for (i, &ev) in exercise_values.iter().enumerate() {
                if ev > 0.0 {
                    train_cashflow[i] = ev;
                }
            }
        } else {
            features.clear();
            itm_continuation.clear();
            let mut groups = 0_usize;
            let mut previous = None;
            for (i, &ev) in exercise_values.iter().enumerate() {
                if ev > 0.0 {
                    let group = i / legs;
                    if previous != Some(group) {
                        groups += 1;
                        previous = Some(group);
                    }
                    let (sr, ann) = basis_inputs[i];
                    features.push([sr, ann]);
                    itm_continuation.push(train_cashflow[i]);
                }
            }

            if groups >= required_groups {
                let coeffs = StandardizedPolynomialPolicy::fit(
                    &features,
                    &itm_continuation,
                    active,
                    degree,
                    1e-10,
                    100,
                )?;
                for (i, &ev) in exercise_values.iter().enumerate() {
                    if ev <= 0.0 {
                        continue;
                    }
                    let cont_value = coeffs.predict(&basis_inputs[i].into())?;
                    if ev > cont_value {
                        train_cashflow[i] = ev;
                    }
                }
                if let Some(rec) = &mut recorder {
                    rec.freeze(step, Some(coeffs.clone()));
                }
                frozen_policies[ex_idx] = Some(coeffs);
                date_diagnostics.push(LsmcDateDiagnostic {
                    exercise_index: ex_idx,
                    exercise_time: t_exercise,
                    itm_groups: groups,
                    required_groups,
                    fitted: true,
                });
            } else {
                if let Some(rec) = &mut recorder {
                    rec.freeze(step, None);
                }
                date_diagnostics.push(LsmcDateDiagnostic {
                    exercise_index: ex_idx,
                    exercise_time: t_exercise,
                    itm_groups: groups,
                    required_groups,
                    fitted: false,
                });
            }
        }
    }
    date_diagnostics.reverse();

    // --- Origin exercise freeze (Rec 09 Cl. 2, 8) BEFORE held-out pricing draws ---
    let mut origin_exercised = None;
    if let Some(origin_ev) = options.origin_exercise_value {
        let mut train_group_sum = 0.0_f64;
        for chunk in train_cashflow.chunks(legs) {
            let group_pv = chunk
                .iter()
                .map(|&cf| cf * discount_factor_terminal)
                .sum::<f64>()
                / legs as f64;
            train_group_sum += group_pv;
        }
        let train_mean_pv = if train_groups > 0 {
            train_group_sum / train_groups as f64
        } else {
            0.0
        };
        if origin_ev > train_mean_pv && origin_ev > 0.0 {
            origin_exercised = Some(true);
            if let Some(capture) = recorder {
                capture.finish_origin_exercise(origin_ev, train_mean_pv, &params.initial_forwards);
            }
            return Ok(LmmBermudanRunOutput {
                mean: origin_ev,
                estimate: None,
                observations: None,
                time_grid: time_grid.get_times().to_vec(),
                train_groups,
                price_groups: 0,
                origin_exercised,
                date_diagnostics,
            });
        } else {
            origin_exercised = Some(false);
            if finstack_quant_models::capture::path_request().is_some_and(|r| r.events) {
                finstack_quant_models::capture::publish_event(
                    finstack_quant_models::capture::PricingEvent {
                        step: 0,
                        time: 0.0,
                        kind: "hold".into(),
                        value: Some(train_mean_pv),
                        exercise: Some(origin_ev),
                        continuation: Some(train_mean_pv),
                    },
                );
            }
        }
    }

    // --- Phase 1b & 2b: Simulate held-out pricing paths and replay frozen policy forward ---
    let price_groups = price_group_ids.len();
    let price_paths = price_groups * legs;
    let price_flat = if disjoint_price {
        drop(train_flat);
        simulate_groups(&price_group_ids)?
    } else {
        train_flat
    };
    let price_slice = |path_idx: usize, slot: usize| -> &[f64] {
        let start = path_idx * path_stride + slot * n;
        &price_flat[start..start + n]
    };

    let mut price_cashflow = vec![0.0_f64; price_paths];
    let mut stopping_steps = recorder.as_mut().map(|capture| {
        capture.retain_owner_bytes(price_paths * size_of::<usize>());
        vec![exercise_step_indices[exercise_step_indices.len() - 1]; price_paths]
    });
    let mut stopped = vec![false; price_paths];

    for (ex_idx, &step) in exercise_step_indices.iter().enumerate() {
        let t_exercise = time_grid.get_time(step)?;
        let first_alive = first_alive_forward(&params.tenors[..n], t_exercise);
        let slot = if keep_all_steps { step } else { ex_idx };
        let is_terminal = ex_idx == exercise_step_indices.len() - 1;
        let policy = frozen_policies[ex_idx].as_ref();

        for path_idx in 0..price_paths {
            if stopped[path_idx] {
                continue;
            }
            let (ev, inputs) = eval_exercise(
                price_slice(path_idx, slot),
                t_exercise,
                first_alive,
                path_idx,
            )?;
            if ev <= 0.0 {
                continue;
            }
            let should_exercise = if is_terminal {
                true
            } else if let Some(coeffs) = policy {
                ev > coeffs.predict(&inputs.into())?
            } else {
                false
            };
            if should_exercise {
                price_cashflow[path_idx] = ev;
                stopped[path_idx] = true;
                if let Some(steps) = &mut stopping_steps {
                    steps[path_idx] = step;
                }
            }
        }
    }

    // --- Phase 3: Recover time-0 price and finish optional capture ---
    if let (Some(capture), Some(stopping_steps)) = (recorder, stopping_steps) {
        // Capture expects physical-index indexing over the full simulated stream;
        // map held-out pricing paths to their physical offsets cleanly.
        let mut full_values = vec![0.0_f64; config.simulated_path_count()];
        let mut phys_to_local = vec![None; config.simulated_path_count()];
        for (local_g, &orig_g) in price_group_ids.iter().enumerate() {
            for leg in 0..legs {
                let local_p = local_g * legs + leg;
                let phys_p = orig_g * legs + leg;
                full_values[phys_p] = price_cashflow[local_p];
                phys_to_local[phys_p] = Some(local_p);
            }
        }
        let terms = |local_p: usize, step: usize| {
            let t = time_grid.get_time(step)?;
            let forwards = price_slice(local_p, step);
            let alive = first_alive_forward(&params.tenors[..n], t);
            let inputs =
                compute_swap_rate_and_annuity(forwards, &params.accrual_factors, alive, n)?;
            let bond = params.bond_ratio(forwards, t, alive, n)?;
            finstack_quant_core::Result::Ok((inputs, bond))
        };
        capture.finish(
            &time_grid,
            &full_values,
            discount_factor_terminal,
            |phys_p| {
                let local_p = phys_to_local[phys_p].unwrap_or(0);
                let step = stopping_steps[local_p];
                let (inputs, bond) = terms(local_p, step)?;
                Ok(Settlement {
                    step,
                    amount: price_cashflow[local_p] * bond,
                    exercise: intrinsic_at(inputs),
                    cash: None,
                })
            },
            |phys_p, path, last| {
                let local_p = phys_to_local[phys_p].unwrap_or(0);
                for (step, &time) in time_grid.get_times()[..=last].iter().enumerate() {
                    path.point(time, price_slice(local_p, step), None);
                }
                Ok(())
            },
            |phys_p, step, coefficients| {
                let local_p = phys_to_local[phys_p].unwrap_or(0);
                let (inputs, bond) = terms(local_p, step)?;
                let immediate = intrinsic_at(inputs);
                let continuation = coefficients
                    .filter(|_| immediate > 0.0 && bond > 0.0)
                    .map(|coeffs| coeffs.predict(&inputs.into()).map(|x| x * bond))
                    .transpose()?;
                Ok((Some(immediate), continuation))
            },
        );
    }

    let mut acc =
        finstack_quant_models::monte_carlo::estimate::IndependentEstimatorAccumulator::new(
            legs == 2,
        );
    let mut group_observations = Vec::with_capacity(price_groups);
    for chunk in price_cashflow.chunks(legs) {
        let mut group_sum = 0.0;
        for &value in chunk {
            let pv = value * discount_factor_terminal;
            acc.observe(pv)?;
            group_sum += pv;
        }
        group_observations.push(group_sum / chunk.len() as f64);
    }
    let est = acc.finish_estimate()?;
    let mean = est.mean;
    Ok(LmmBermudanRunOutput {
        mean,
        estimate: Some(est),
        observations: Some(group_observations),
        time_grid: time_grid.get_times().to_vec(),
        train_groups,
        price_groups,
        origin_exercised,
        date_diagnostics,
    })
}

/// Build a time grid with steps aligned to exercise dates.
///
/// Public so reference simulations (e.g. no-arbitrage bound tests) can
/// replay the *identical* grid the `price_bermudan_lmm_with_split` engine uses.
///
/// # Arguments
///
/// * `exercise_times` — Strictly increasing, unique exercise times in year
///   fractions. Every time must be finite, lie in `(0, maturity)`, and match
///   a tenor start exactly.
/// * `params` — Valid LMM parameters; the last tenor is terminal maturity in
///   years. Every fixing date and volatility knot inside the horizon is
///   inserted exactly, so a step never crosses a model discontinuity.
/// * `min_steps_between` — Minimum number of simulation intervals between
///   adjacent critical dates. Values below one are treated as one.
///
/// # Returns
///
/// The simulation grid and the index of the canonical tenor node for each
/// input exercise time, in caller-supplied order.
///
/// # Errors
///
/// Returns an error if model parameters are invalid, maturity is not finite
/// and positive, or if the
/// exercise schedule is empty, unordered, duplicated, or has a
/// time outside `(0, maturity)` or without a matching tenor start.
pub fn build_exercise_aligned_grid(
    exercise_times: &[f64],
    params: &LmmParams,
    min_steps_between: usize,
) -> Result<(TimeGrid, Vec<usize>)> {
    build_exercise_aligned_grid_inner(exercise_times, params, min_steps_between)
}

fn build_exercise_aligned_grid_inner(
    exercise_times: &[f64],
    params: &LmmParams,
    min_steps_between: usize,
) -> Result<(TimeGrid, Vec<usize>)> {
    let maturity = *params
        .tenors
        .last()
        .ok_or_else(|| finstack_quant_core::Error::Validation("empty LMM tenors".to_string()))?;
    validate_exercise_schedule(exercise_times, maturity)?;
    params.validate()?;
    let process = LmmProcess::new(params.clone())?;
    if exercise_times
        .iter()
        .any(|t| !params.tenors[..params.num_forwards].contains(t))
    {
        return Err(finstack_quant_core::Error::Validation(
            "LMM exercise times must coincide with tenor starts".into(),
        ));
    }
    let mut events: Vec<_> = exercise_times
        .iter()
        .chain(&params.tenors)
        .chain(&params.vol_times)
        .copied()
        .filter(|&time| time > 0.0 && time < maturity)
        .collect();
    events.sort_by(f64::total_cmp);
    events.dedup();
    // Honor `min_steps_between` explicitly without an implicit monthly floor (Rec 09 Cl. 4).
    events.insert(0, 0.0);
    events.push(maturity);
    let subdivisions = |_pair: &[f64]| min_steps_between.max(1);
    let nodes = events.windows(2).try_fold(1_usize, |total, pair| {
        total
            .checked_add(subdivisions(pair))
            .filter(|&count| count <= MAX_WORKSPACE_BYTES / (2 * size_of::<f64>()))
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("LMM grid exceeds the storage budget".into())
            })
    })?;
    let mut times = Vec::new();
    times
        .try_reserve_exact(nodes)
        .map_err(|_| finstack_quant_core::Error::Internal("LMM grid allocation failed".into()))?;
    times.push(0.0);
    for pair in events.windows(2) {
        let count = subdivisions(pair);
        let dt = (pair[1] - pair[0]) / count as f64;
        times.extend((1..count).map(|i| pair[0] + i as f64 * dt));
        times.push(pair[1]);
    }
    let grid = TimeGrid::from_times(times)?;
    process.validate_time_grid(&grid)?;
    let exercise_indices = exercise_times
        .iter()
        .map(|time| {
            grid.get_times()
                .binary_search_by(|node| node.total_cmp(time))
                .map_err(|_| {
                    finstack_quant_core::Error::Validation(format!(
                        "LMM exercise time {time} is missing from the simulation grid"
                    ))
                })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((grid, exercise_indices))
}

fn validate_exercise_schedule(exercise_times: &[f64], maturity: f64) -> Result<()> {
    if !maturity.is_finite() || maturity <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "LMM Bermudan maturity must be finite and positive, got {maturity}"
        )));
    }
    if exercise_times.is_empty() {
        return Err(finstack_quant_core::Error::Validation(
            "LMM Bermudan exercise schedule must not be empty".to_string(),
        ));
    }

    for (index, &exercise_time) in exercise_times.iter().enumerate() {
        if !exercise_time.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LMM Bermudan exercise time at index {index} must be finite, got {exercise_time}"
            )));
        }
        if exercise_time <= 0.0 || exercise_time >= maturity {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LMM Bermudan exercise time at index {index} must lie strictly inside (0, {maturity}), got {exercise_time}"
            )));
        }

        if let Some(&previous) = index.checked_sub(1).and_then(|i| exercise_times.get(i)) {
            let separation = exercise_time - previous;
            if separation == 0. {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "LMM Bermudan exercise times at indices {} and {index} are duplicates",
                    index - 1
                )));
            }
            if separation < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "LMM Bermudan exercise times must be strictly increasing; index {} is {previous} but index {index} is {exercise_time}",
                    index - 1
                )));
            }
        }
    }

    Ok(())
}

fn validate_path_config(config: &Hw1fMcConfig) -> Result<()> {
    if config.basis_degree > 3 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "LMM Bermudan regression basis_degree must be <= 3, got {}",
            config.basis_degree
        )));
    }
    let physical_paths = config.num_paths as u128 * config.split().multiplicity as u128;
    if physical_paths > MAX_NUM_PATHS as u128 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "LMM Bermudan simulated path count {physical_paths} (num_paths {} with antithetic={}) exceeds maximum {MAX_NUM_PATHS}",
            config.num_paths, config.antithetic
        )));
    }

    let pricing_observations = if config.oos_lsmc {
        config.num_paths / 2
    } else {
        config.num_paths
    };
    if pricing_observations < 2 {
        let minimum_paths = if config.oos_lsmc { 4 } else { 2 };
        return Err(finstack_quant_core::Error::Validation(format!(
            "LMM Bermudan pricing requires at least two independent pricing observations; num_paths must be at least {minimum_paths} for antithetic={} and oos_lsmc={}, got {}",
            config.antithetic, config.oos_lsmc, config.num_paths
        )));
    }

    Ok(())
}

/// Compute forward swap rate and annuity from forward rates.
///
/// For the swap covering periods `[start_idx, end_idx)`:
/// - Swap rate `S = (1 - P(T_start, T_end)) / A`
/// - Annuity `A = Σ τ_j P(T_start, T_{j+1})`
fn compute_swap_rate_and_annuity(
    forwards: &[f64],
    accrual_factors: &[f64],
    start_idx: usize,
    end_idx: usize,
) -> Result<(f64, f64)> {
    let mut df = 1.0;
    let mut annuity = 0.0;
    let mut floating_leg = 0.;
    for i in start_idx..end_idx {
        let tau = accrual_factors[i];
        df /= tau.mul_add(forwards[i], 1.);
        if !df.is_finite() || df <= 0. {
            return Err(finstack_quant_core::Error::Validation(
                "LMM terminal numeraire must be positive and finite".into(),
            ));
        }
        annuity = tau.mul_add(df, annuity);
        // Sum discounted floating coupons to preserve small par rates
        // when the terminal bond rounds to one.
        floating_leg = forwards[i].mul_add(tau * df, floating_leg);
    }
    let swap_rate = floating_leg / annuity;
    if annuity <= 0. || !annuity.is_finite() || !swap_rate.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "LMM swap projection requires a positive finite annuity and a finite rate".into(),
        ));
    }
    Ok((swap_rate, annuity))
}

/// First forward included in a bond projection. Includes a rate fixing at `t`.
pub(crate) fn first_alive_forward(tenors: &[f64], t: f64) -> usize {
    tenors.partition_point(|&tenor| tenor < t)
}

#[cfg(test)]
#[path = "tests/lmm_bermudan.rs"]
mod tests;
