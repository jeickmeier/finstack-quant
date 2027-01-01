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
use finstack_quant_models::monte_carlo::pricer::polynomial::{
    PolynomialDegree, StandardizedPolynomialPolicy,
};
use finstack_quant_models::monte_carlo::process::lmm::{LmmParams, LmmProcess};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::{Discretization, RandomStream, StochasticProcess};
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_models::rates::hw1f::money_estimate_from_pairs;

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
///   Each fit uses only eligible training rows. The registry settings are
///   available through [`crate::swaption::lmm_bermudan_mc_config`].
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

/// Internal options controlling split-sample partition, origin exercise freeze,
/// and explicit discretization grid behavior for LMM Bermudans.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct LmmBermudanOptions {
    /// Optional disjoint `(train_groups, price_groups)` split.
    pub(super) explicit_split: Option<(usize, usize)>,
    /// Optional immediate exercise value at `t = 0` when `as_of` is an exercise date.
    pub(super) origin_exercise_value: Option<f64>,
    /// When `true`, honor `config.min_steps_between_events` directly without
    /// enforcing an implicit monthly subdivision floor (Rec 09 Cl. 4).
    pub(super) use_explicit_grid: bool,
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
    price_bermudan_lmm_with_options(
        params,
        exercise_times,
        swap,
        config,
        LmmBermudanOptions {
            explicit_split,
            origin_exercise_value: None,
            use_explicit_grid: false,
        },
    )
    .map(|(estimate, _)| estimate)
}

/// Internal LMM Bermudan entry point returning both the [`MoneyEstimate`] and
/// the held-out per-group PV observations (for paired finite-difference Student-t CI).
pub(super) fn price_bermudan_lmm_with_options(
    params: &LmmParams,
    exercise_times: &[f64],
    swap: &LmmBermudanSwap,
    config: &Hw1fMcConfig,
    options: LmmBermudanOptions,
) -> Result<(MoneyEstimate, Vec<f64>)> {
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
    let (time_grid, exercise_step_indices) = if options.use_explicit_grid {
        build_exercise_aligned_grid_inner(
            exercise_times,
            params,
            config.min_steps_between_events,
            false,
        )?
    } else {
        build_exercise_aligned_grid(exercise_times, params, config.min_steps_between_events)?
    };

    let n = params.num_forwards;
    let process = LmmProcess::new(params.clone())?;
    let disc = LmmPredictorCorrector::new();

    // The grid includes every exercise, fixing, and volatility-change date.
    let num_steps = time_grid.get_num_steps();
    let work_size = disc.work_size(&process);

    let mut recorder = SwaptionCapture::new(config, currency, &time_grid, "lmm_swaption", || {
        (0..n).map(|i| format!("forward_{i}")).collect()
    })?;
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
    let raw_paths = config.num_paths;

    // --- Phase 1: Simulate forward rate paths ---
    //
    // Store paths in one flat contiguous buffer `[path][slot][forward]`.
    // When no capture recorder is attached, retain only exercise-date slots.
    let total_paths = config.simulated_path_count();
    let keep_all_steps = recorder.is_some();
    let stored_steps = if keep_all_steps {
        num_steps + 1
    } else {
        exercise_step_indices.len()
    };
    let path_stride = stored_steps.checked_mul(n).ok_or_else(|| {
        finstack_quant_core::Error::Validation("LMM Bermudan path stride overflow".into())
    })?;
    let total_floats = total_paths.checked_mul(path_stride).ok_or_else(|| {
        finstack_quant_core::Error::Validation("LMM Bermudan path storage overflow".into())
    })?;
    if total_floats > MAX_WORKSPACE_BYTES / size_of::<f64>() {
        return Err(finstack_quant_core::Error::Validation(
            "LMM path storage exceeds the workspace budget".into(),
        ));
    }
    let mut flat_paths = Vec::<f64>::new();
    flat_paths.try_reserve_exact(total_floats).map_err(|_| {
        finstack_quant_core::Error::Internal("LMM path storage allocation failed".into())
    })?;
    let base_rng = PhiloxRng::with_stream(config.seed, 0);
    let num_factors = params.num_factors;
    let mut x = vec![0.0; n];
    let mut work = vec![0.0; work_size];
    let mut z_path = vec![0.0; num_steps * num_factors];
    let legs = if config.antithetic { 2 } else { 1 };

    for path_id in 0..raw_paths {
        let mut rng = base_rng.substream(path_id as u64);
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
                flat_paths.extend_from_slice(&x);
            } else if exercise_step_indices.first() == Some(&0) {
                flat_paths.extend_from_slice(&x);
                next_ex = 1;
            }
            for step in 0..num_steps {
                let t = time_grid.get_time(step)?;
                let dt = time_grid.get_dt(step)?;
                let z = &z_path[step * num_factors..(step + 1) * num_factors];
                disc.step(&process, t, dt, &mut x, z, &mut work)?;
                if keep_all_steps {
                    flat_paths.extend_from_slice(&x);
                } else if exercise_step_indices.get(next_ex) == Some(&(step + 1)) {
                    flat_paths.extend_from_slice(&x);
                    next_ex += 1;
                }
            }
        }
    }
    let path_slice = |path_idx: usize, slot: usize| -> &[f64] {
        let start = path_idx * path_stride + slot * n;
        &flat_paths[start..start + n]
    };

    // --- Phase 2: LSMC backward induction ---
    //
    // The simulation is under the terminal measure with numéraire
    // `P(t, T_N)`. The per-path estimator of a payoff realised at exercise
    // time `t` is therefore `payoff / P(t, T_N)`, deflated by the
    // *pathwise* terminal numéraire — and `cashflow[path_idx]` carries that
    // deflated, terminal-measure value. Because every entry is expressed in
    // the common `P(·, T_N)` accounting unit, deflated values from
    // different exercise dates are directly comparable in the
    // Longstaff-Schwartz continuation regression, and Phase 3 recovers the
    // time-0 price with a single `× P(0, T_N)`.
    let mut cashflow = vec![0.0_f64; total_paths];

    // Split-sample partition (see `Hw1fMcConfig::split`).
    let split = config.split();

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
    // Preserve only the stopping index. All pricing states are already
    // available, including the forwards defining the terminal numeraire.
    let mut stopping_steps = recorder.as_mut().map(|capture| {
        capture.retain_owner_bytes(total_paths * size_of::<usize>());
        vec![exercise_step_indices[exercise_step_indices.len() - 1]; total_paths]
    });

    // Reused scratch buffers across exercise dates.
    let mut exercise_values = Vec::with_capacity(total_paths);
    let mut basis_inputs = Vec::with_capacity(total_paths);
    let mut itm_continuation = Vec::with_capacity(total_paths);
    let mut features = Vec::with_capacity(total_paths);

    // Iterate backward through exercise dates
    for ex_idx in (0..exercise_step_indices.len()).rev() {
        let step = exercise_step_indices[ex_idx];
        let t_exercise = time_grid.get_time(step)?;

        exercise_values.clear();
        basis_inputs.clear();

        // Index of the first forward still alive at this exercise date.
        // A forward `j` is alive while its fixing date `T_j >= t`. The
        // co-terminal swap entered on exercise at `T_k` covers exactly the
        // periods `[T_{first_alive}, T_N]`.
        let first_alive = first_alive_forward(&params.tenors[..n], t_exercise);

        let slot = if keep_all_steps { step } else { ex_idx };
        for path_idx in 0..total_paths {
            let forwards = path_slice(path_idx, slot);
            // Numerator: the *genuine time-`t`* co-terminal swap value.
            //
            // A Bermudan SWAPTION exercised at `T_k` confers the right to
            // enter the swap `[T_k, T_N]` — the *remaining* swap, not the
            // full `[T_0, T_N]` swap. `compute_swap_rate_and_annuity` with
            // `start_idx = first_alive` returns `S_t` and the annuity
            // `A_t = Σ_{j>=first_alive} τ_j P(t,T_{j+1})`, both discounted
            // to time `t`. Hence `intrinsic = (S_t-K)·A_t·N` is a genuine
            // *time-`t`* quantity (reference date `t`).
            let (swap_rate, annuity) =
                compute_swap_rate_and_annuity(forwards, &params.accrual_factors, first_alive, n)?;
            let intrinsic = intrinsic_at((swap_rate, annuity));
            // Deflator: the pathwise terminal-measure numéraire
            // `P(t,T_N) = Π_{j>=first_alive} 1/(1+τ_j F_j)` — also a
            // *time-`t`* quantity, built from the same `first_alive`
            // forwards. Numerator and deflator therefore share reference
            // date `t`, so the terminal-measure identity
            //   V_0 = P(0,T_N) · E^{T_N}[ H_t / P(t,T_N) ]
            // holds with `H_t` the genuine time-`t` co-terminal swap value:
            //   intrinsic / P(t,T_N) = (S_t-K)·A_t·N / P(t,T_N).
            // (Hard-coding `start_idx = 0` would make the numerator the
            // `T_0`-referenced `P(T_0,t)·Swap_t`, leaving a spurious
            // `P(T_0,t)` factor against this `t`-referenced deflator.)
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
            exercise_values.push(deflated);

            // Regression features are the (un-deflated) state variables:
            // forward swap rate and annuity.
            basis_inputs.push((swap_rate, annuity));
        }

        if ex_idx == exercise_step_indices.len() - 1 {
            // Last exercise date: exercise if intrinsic > 0
            for (i, &ev) in exercise_values.iter().enumerate() {
                if ev > 0.0 {
                    cashflow[i] = ev;
                }
            }
        } else {
            // Interior exercise date: regress the continuation value.
            //
            // No explicit time-stepping discount factor is applied here:
            // `cashflow[i]` already holds the terminal-measure-deflated
            // value `payoff / P(t', T_N)` from the future exercise step,
            // and the current `exercise_values[i]` are deflated the same
            // way, so exercise vs continuation is compared in a single
            // consistent accounting unit.

            // Collect ITM train paths for regression directly into flat buffers.
            // In split-sample mode only train paths feed the fit; the fitted
            // rule is applied to every ITM path below so price paths get it
            // out-of-sample.
            features.clear();
            let mut groups = 0;
            let mut previous = None;
            itm_continuation.clear();

            for (i, &ev) in exercise_values.iter().enumerate() {
                let group = i / split.multiplicity;
                let is_train = match explicit_split {
                    Some((train_groups, _)) => group < train_groups,
                    None => split.is_train(i),
                };
                if ev > 0.0 && is_train {
                    let (sr, ann) = basis_inputs[i];
                    if previous != Some(group) {
                        groups += 1;
                        previous = Some(group);
                    }
                    features.push([sr, ann]);
                    itm_continuation.push(cashflow[i]);
                }
            }

            if groups >= num_basis.max(2) {
                let coeffs = StandardizedPolynomialPolicy::fit(
                    &features,
                    &itm_continuation,
                    active,
                    degree,
                    1e-10,
                    100,
                )?;
                // Apply the fitted rule to every ITM path (train and price).
                for (i, &ev) in exercise_values.iter().enumerate() {
                    if ev <= 0.0 {
                        continue;
                    }
                    let cont_value = coeffs.predict(&basis_inputs[i].into())?;
                    if ev > cont_value {
                        cashflow[i] = ev;
                        if let Some(steps) = &mut stopping_steps {
                            steps[i] = step;
                        }
                    }
                }
                if let Some(rec) = &mut recorder {
                    rec.freeze(step, Some(coeffs));
                }
            } else if let Some(rec) = &mut recorder {
                rec.freeze(step, None);
            }
            // With insufficient ITM training observations retain the later exercise
            // policy (`cashflow[i]`); comparing against realized future payoffs would
            // introduce look-ahead bias.
        }
    }

    // Origin exercise decision (Rec 09 Cl. 2, 8): compare immediate exercise
    // value against mean training continuation in terminal units and freeze
    // the decision prior to held-out pricing (strict `>` — equality continues).
    if let Some(origin_ev) = options.origin_exercise_value {
        let mut train_sum = 0.0_f64;
        let mut train_count = 0_usize;
        for (i, &cf) in cashflow.iter().enumerate() {
            let group = i / split.multiplicity;
            let is_train = match explicit_split {
                Some((train_groups, _)) => group < train_groups,
                None => split.is_train(i),
            };
            if is_train {
                train_sum += cf * discount_factor_terminal;
                train_count += 1;
            }
        }
        let train_mean_pv = if train_count > 0 {
            train_sum / train_count as f64
        } else {
            0.0
        };
        if origin_ev > train_mean_pv && origin_ev > 0.0 {
            let deflated_origin = origin_ev / discount_factor_terminal;
            cashflow.fill(deflated_origin);
        }
    }

    // --- Phase 3: Recover the time-0 price ---
    //
    // `cashflow[i]` is the terminal-measure-deflated payoff
    // `payoff / P(t, T_N)`. The terminal-measure pricing identity
    // `V(0) = P(0, T_N) · E^{T_N}[ payoff / P(t, T_N) ]` then recovers the
    // present value with a single multiplication by the constant
    // `discount_factor_terminal = P(0, T_N)`.
    if let (Some(capture), Some(stopping_steps)) = (recorder, stopping_steps) {
        let terms = |i: usize, step: usize| {
            let t = time_grid.get_time(step)?;
            let forwards = path_slice(i, step);
            let alive = first_alive_forward(&params.tenors[..n], t);
            let inputs =
                compute_swap_rate_and_annuity(forwards, &params.accrual_factors, alive, n)?;
            let bond = params.bond_ratio(forwards, t, alive, n)?;
            finstack_quant_core::Result::Ok((inputs, bond))
        };
        capture.finish(
            &time_grid,
            &cashflow,
            discount_factor_terminal,
            |i| {
                let step = stopping_steps[i];
                let (inputs, bond) = terms(i, step)?;
                Ok(Settlement {
                    step,
                    amount: cashflow[i] * bond,
                    exercise: intrinsic_at(inputs),
                    // LMM is physical delivery of the remaining swap.
                    cash: None,
                })
            },
            |i, path, last| {
                for (step, &time) in time_grid.get_times()[..=last].iter().enumerate() {
                    path.point(time, path_slice(i, step), None);
                }
                Ok(())
            },
            |i, step, coefficients| {
                let (inputs, bond) = terms(i, step)?;
                let immediate = intrinsic_at(inputs);
                let continuation = coefficients
                    .filter(|_| immediate > 0.0 && bond > 0.0)
                    .map(|coeffs| coeffs.predict(&inputs.into()).map(|x| x * bond))
                    .transpose()?;
                Ok((Some(immediate), continuation))
            },
        );
    }
    if let Some((train_groups, _)) = explicit_split {
        let mut acc =
            finstack_quant_models::monte_carlo::estimate::IndependentEstimatorAccumulator::new(
                split.multiplicity == 2,
            );
        let mut group_observations = Vec::new();
        for (pair_idx, chunk) in cashflow.chunks(split.multiplicity).enumerate() {
            if pair_idx < train_groups {
                continue;
            }
            let mut group_sum = 0.0;
            for value in chunk {
                let pv = value * discount_factor_terminal;
                acc.observe(pv)?;
                group_sum += pv;
            }
            group_observations.push(group_sum / chunk.len() as f64);
        }
        let est = MoneyEstimate::from_estimate(acc.finish_estimate()?, currency)?;
        return Ok((est, group_observations));
    }
    let mut group_observations = Vec::new();
    for (pair_idx, chunk) in cashflow.chunks(split.multiplicity).enumerate() {
        let first_path = pair_idx * split.multiplicity;
        if split.oos_lsmc && split.is_train(first_path) {
            continue;
        }
        let group_pv: f64 = chunk
            .iter()
            .map(|v| v * discount_factor_terminal)
            .sum::<f64>()
            / chunk.len() as f64;
        group_observations.push(group_pv);
    }
    let est = money_estimate_from_pairs(&cashflow, split, discount_factor_terminal, currency)?;
    Ok((est, group_observations))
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
    build_exercise_aligned_grid_inner(exercise_times, params, min_steps_between, true)
}

fn build_exercise_aligned_grid_inner(
    exercise_times: &[f64],
    params: &LmmParams,
    min_steps_between: usize,
    enforce_monthly_floor: bool,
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
    // The predictor-corrector discretization requires its own mesh between
    // critical dates. Exact Gaussian Hull-White transitions do not.
    events.insert(0, 0.0);
    events.push(maturity);
    let subdivisions = |pair: &[f64]| {
        if enforce_monthly_floor {
            min_steps_between
                .max(1)
                .max(((pair[1] - pair[0]) * 12.0).ceil() as usize)
        } else {
            min_steps_between.max(1)
        }
    };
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
