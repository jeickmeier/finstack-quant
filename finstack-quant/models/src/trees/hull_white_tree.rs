//! Hull-White trinomial tree for Bermudan swaption pricing.
//!
//! Implements the industry-standard Hull-White 1-factor short rate model on a
//! recombining trinomial lattice. The tree is calibrated to the initial yield
//! curve via forward induction on the drift parameter α(t).
//!
//! # Model Dynamics
//!
//! The Hull-White model specifies the following short rate dynamics:
//!
//! ```text
//! dr(t) = [θ(t) - κr(t)]dt + σdW(t)
//! ```
//!
//! where:
//! - κ = mean reversion speed
//! - σ = short rate volatility
//! - θ(t) = time-dependent drift calibrated to fit initial yield curve
//!
//! # Tree Construction
//!
//! The tree uses a two-phase approach:
//! 1. Build tree in auxiliary x-space where x(t) = r(t) - α(t)
//! 2. Calibrate α(t) via forward induction to match discount curve
//!
//! The x-variable follows:
//! ```text
//! dx(t) = -κx(t)dt + σdW(t)
//! ```
//!
//! which has constant transition probabilities at each step.
//!
//! # References
//!
//! - Hull, J. & White, A. (1994). "Numerical Procedures for Implementing
//!   Term Structure Models I: Single-Factor Models", *Journal of Derivatives* `docs/REFERENCES.md#hull-white-1994-numerical-procedures`
//! - Hull, J. (2018). *Options, Futures, and Other Derivatives*, 10th ed.
//!   Chapter 31: Interest Rate Derivatives: Models of the Short Rate `docs/REFERENCES.md#hull-options-futures`

use crate::capture::{TreeNode, TreeRecorder};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
use finstack_quant_core::validation;
use finstack_quant_core::{Error, Result};

/// Hull-White 1-factor trinomial tree configuration.
///
/// # Parameter Guidelines
///
/// | Parameter | Typical Range | Description |
/// |-----------|---------------|-------------|
/// | kappa | 0.01-0.10 | Mean reversion (higher = faster reversion) |
/// | sigma | 0.005-0.015 | Normal volatility (50-150 bp) |
/// | steps | 50-200 | Tree steps (more = accuracy, O(n²) cost) |
#[derive(Debug, Clone)]
pub struct HullWhiteTreeConfig {
    /// Mean reversion speed (κ), annualized.
    ///
    /// Higher values cause rates to revert faster to the mean.
    /// Typical range: 0.01-0.10 (1-10% per year)
    pub kappa: f64,

    /// Short rate volatility (σ), annualized.
    ///
    /// This is normal/absolute volatility in rate units.
    /// Typical range: 0.005-0.015 (50-150 bp per year)
    pub sigma: f64,

    /// Number of time steps in the tree.
    ///
    /// More steps improve accuracy but increase computation time O(n²).
    /// Typical values: 50 (fast), 100 (standard), 200+ (high precision)
    pub steps: usize,

    /// Optional right-continuous piecewise-constant volatility schedule σ(t).
    ///
    /// When set it replaces the scalar `sigma` for transition widths and
    /// node bond prices, and its knots are merged into the time grid so no
    /// transition straddles a sigma change. Default: `None` (scalar `sigma`).
    pub volatility: Option<PiecewiseConstantCurve>,

    /// Per-node discount factor convention.
    ///
    /// Controls whether calibration and backward induction use continuous
    /// `exp(-r*dt)` or periodic compounding. Default: `Continuous`.
    pub compounding: Compounding,
}

impl Default for HullWhiteTreeConfig {
    fn default() -> Self {
        Self {
            kappa: 0.03,
            sigma: 0.01,
            steps: 100,
            volatility: None,
            compounding: Compounding::Continuous,
        }
    }
}

impl HullWhiteTreeConfig {
    /// Target a uniform Hull–White lattice with continuous discounting.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Finite positive mean reversion speed per model year.
    /// * `sigma` - Finite positive normal short-rate volatility in decimal
    ///   rate units per square root of a model year.
    /// * `steps` - Target interval count, at least two. Mandatory times
    ///   and volatility knots can change the final count.
    pub fn new(kappa: f64, sigma: f64, steps: usize) -> Self {
        Self {
            kappa,
            sigma,
            steps,
            volatility: None,
            compounding: Compounding::Continuous,
        }
    }

    /// Use a right-continuous piecewise-constant volatility schedule instead
    /// of the scalar `sigma`.
    ///
    /// # Arguments
    ///
    /// * `volatility` - Normal short-rate volatility σ(t) in annualized rate
    ///   units, keyed by time in years from the valuation date. Knots inside
    ///   the tree horizon become grid points.
    pub fn with_volatility(mut self, volatility: PiecewiseConstantCurve) -> Self {
        self.volatility = Some(volatility);
        self
    }

    /// Validate configuration parameters.
    pub fn validate(&self) -> Result<()> {
        validation::require_with(self.kappa.is_finite() && self.kappa > 0.0, || {
            "kappa must be finite and positive".into()
        })?;
        validation::require_with(self.sigma.is_finite() && self.sigma > 0.0, || {
            "sigma must be finite and positive".into()
        })?;
        if let Some(schedule) = &self.volatility {
            validation::require_with(
                schedule
                    .get_times()
                    .iter()
                    .all(|t| t.is_finite() && *t >= 0.0)
                    && schedule
                        .get_values()
                        .iter()
                        .all(|v| v.is_finite() && *v > 0.0),
                || {
                    "volatility schedule times must be finite >= 0 and values must be finite > 0"
                        .into()
                },
            )?;
        }
        validation::require_with(self.steps >= 2, || "steps must be at least 2".into())?;
        Ok(())
    }
}

/// Calibrated Hull-White trinomial tree.
///
/// The tree is built and calibrated via [`HullWhiteTree::calibrate`], whose
/// grid passes exactly through caller-supplied mandatory dates such as
/// exercise or coupon times (uniform when none are given). After calibration,
/// it can compute bond prices, forward swap rates, and annuities at any node.
///
/// # Node Indexing
///
/// Each level `i` covers a contiguous signed-index range
/// `[j_min(i), j_min(i) + width(i) - 1]`. Nodes are addressed by their array
/// index `idx` in `0..width(i)`, with signed index `j = j_min(i) + idx`.
///
/// The x-value at node (i, idx) is: `x = j * dx(i)` where `dx(i) = σ√(3·dt_{i-1})`
/// is the level spacing implied by the preceding step's size.
///
/// The short rate at node (i, idx) is: `r = x + alpha[i]`
///
/// # Branching
///
/// Each node stores its central child (array index at the next level) plus
/// trinomial probabilities matched to the conditional mean `x·(1 − κ·dt_i)`
/// and variance `σ²·dt_i` of the mean-reverting x-process. The central child
/// is chosen as the next-level node closest to the conditional mean, so the
/// lattice self-limits its width once mean reversion pulls strongly enough —
/// no explicit boundary-branching switch is needed.
#[derive(Debug, Clone)]
pub struct HullWhiteTree {
    /// Configuration parameters
    config: HullWhiteTreeConfig,
    /// Time grid (year fractions from t=0), `n+1` entries
    time_grid: Vec<f64>,
    /// Per-step time sizes: `dts[i] = time_grid[i+1] - time_grid[i]`, `n` entries
    dts: Vec<f64>,
    /// Per-level x-spacing: `dxs[i] = σ√(3·dts[i-1])` (`dxs[0] = dxs[1]`), `n+1` entries
    dxs: Vec<f64>,
    /// Number of nodes at each level, `n+1` entries
    widths: Vec<usize>,
    /// α(t) drift parameter at each time step (calibrated to yield curve)
    alpha: Vec<f64>,
    /// Start offset of each step's nodes inside `branches` and `node_dfs`, `n+1` entries
    branch_offsets: Vec<usize>,
    /// Flat packed per-step, per-node branching geometry
    branches: Vec<NodeBranch>,
    /// Flat packed per-step, per-node discount factors `comp.df_from_rate(r_j, dt_i)?`
    node_dfs: Vec<f64>,
    /// State variance and rate/integrated-rate covariance at each grid time.
    affine_moments: Vec<(f64, f64)>,
    /// Start offset of each level inside `state_prices`, `n+2` entries
    state_offsets: Vec<usize>,
    /// Flat packed Arrow-Debreu state prices Q(t,j) for verification
    state_prices: Vec<f64>,
}

const MAX_NODES: usize = 10_000_000;
// Even when every branch recombines to the same center, a step adds three nodes.
const MAX_TRANSITIONS: usize = (MAX_NODES - 1) / 3;

/// Branch geometry per node: (central child array index at the next level,
/// (p_up, p_mid, p_down)).
type NodeBranch = (usize, (f64, f64, f64));

impl HullWhiteTree {
    /// Build and calibrate a Hull-White tree whose time grid passes exactly
    /// through caller-supplied mandatory times.
    ///
    /// The grid is built segment-by-segment between consecutive mandatory
    /// times (exercise dates, coupon dates, fixing dates, ...), with each
    /// segment subdivided so the total step count stays close to
    /// `config.steps` while every mandatory time lands exactly on a grid
    /// point. Steps therefore have per-step sizes `dt_i`, and each level
    /// uses spacing `dx_i = σ√(3·dt_{i-1})`. With an empty `mandatory_times`
    /// the grid is uniform.
    ///
    /// When `config.volatility` holds a schedule, its knots are merged into
    /// the mandatory grid so no transition straddles a sigma change.
    ///
    /// # Arguments
    ///
    /// * `config` - Tree configuration (κ, σ or a σ(t) schedule, target steps)
    /// * `discount_curve` - Initial yield curve for calibration
    /// * `time_to_maturity` - Total tree horizon in years (must be finite and
    ///   strictly positive)
    /// * `mandatory_times` - Times (year fractions) that must coincide with
    ///   grid points; entries outside `(0, time_to_maturity)` are ignored.
    ///   Pass `&[]` for a uniform grid.
    ///
    /// # Returns
    ///
    /// Calibrated tree ready for pricing
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if the configuration is
    /// invalid, `time_to_maturity` is not a finite, strictly positive number
    /// of years, a mandatory time is not finite, or calibration produces
    /// invalid transition probabilities, non-finite state prices, or relative
    /// discount-factor errors above 0.1 bp. Discount targets must be finite
    /// and strictly positive on the entire grid. A tree exceeding 10 million
    /// nodes (including the root and terminal level) or 512 million bytes of
    /// live storage is rejected before allocating the node arrays.
    pub fn calibrate(
        config: HullWhiteTreeConfig,
        discount_curve: &dyn Discounting,
        time_to_maturity: f64,
        mandatory_times: &[f64],
    ) -> Result<Self> {
        config.validate()?;

        // Validate the tree horizon up front. Without this check a
        // non-positive `time_to_maturity` yields `dt <= 0`, and the failure
        // only surfaces deep inside the probability computation as the
        // misleading "probabilities require finite, positive inputs". The
        // `is_finite` check runs first so the subsequent `> 0.0` cannot see
        // a `NaN`.
        let horizon_ok = time_to_maturity.is_finite() && time_to_maturity > 0.0;
        if !horizon_ok {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Hull-White tree requires a finite, strictly positive \
                 time_to_maturity in years, got {time_to_maturity}"
            )));
        }

        let time_grid = Self::build_time_grid(&config, time_to_maturity, mandatory_times)?;
        let n = time_grid.len() - 1;
        let dts: Vec<f64> = time_grid.windows(2).map(|w| w[1] - w[0]).collect();
        let mut step_sigmas = Vec::with_capacity(n);
        let mut dxs = Vec::with_capacity(n + 1);
        dxs.push(0.0);
        for (step, &dt) in dts.iter().enumerate() {
            let sigma = match &config.volatility {
                Some(schedule) => schedule.get_value(time_grid[step])?,
                None => config.sigma,
            };
            let spacing = sigma * (3.0 * dt).sqrt();
            if !spacing.is_finite() || spacing <= 0.0 {
                return Err(Error::Validation(format!(
                    "invalid Hull-White node spacing at step {step}"
                )));
            }
            step_sigmas.push(sigma);
            dxs.push(spacing);
        }
        dxs[0] = dxs[1];
        let (widths, node_count) = Self::checked_widths(&config, &dts, &dxs)?;
        let mut target_dfs = Vec::with_capacity(n + 1);
        for &time in &time_grid {
            let target = discount_curve.df(time)?;
            if !target.is_finite() || target <= 0.0 {
                return Err(Error::Validation(format!(
                    "Hull-White calibration discount factor must be finite and positive at time {time}, got {target}"
                )));
            }
            target_dfs.push(target);
        }
        let branch_count = node_count - widths[n];
        let mut alpha = vec![0.0; n + 1];
        let mut branch_offsets = Vec::with_capacity(n + 1);
        let mut branches = Vec::with_capacity(branch_count);
        let mut node_dfs = Vec::with_capacity(branch_count);
        let mut state_offsets = Vec::with_capacity(n + 2);
        let mut state_prices: Vec<f64> = Vec::with_capacity(node_count);

        state_offsets.push(0);
        state_prices.push(1.0);
        state_offsets.push(1);

        let comp = config.compounding;
        const REANCHOR_STRIDE: usize = 16;

        for step in 0..n {
            let dt_i = dts[step];
            let dx_curr = dxs[step];
            let dx_next = dxs[step + 1];
            let variance = step_sigmas[step] * step_sigmas[step] * dt_i;
            let kappa_factor = 1.0 - config.kappa * dt_i;
            let inv_dx_next = 1.0 / dx_next;
            let inv_dx_next_sq = inv_dx_next * inv_dx_next;
            let center_scale = (dx_curr * kappa_factor) * inv_dx_next;

            let width = widths[step];
            let j_min = -((width / 2) as i32);
            let next_width = widths[step + 1];
            let next_j_min = -((next_width / 2) as i32);

            let branch_start = branches.len();
            branch_offsets.push(branch_start);
            for idx in 0..width {
                let j = j_min + idx as i32;
                // The preflight bounds all rounded centers by the two endpoints.
                let k = (f64::from(j) * center_scale).round() as i32;
                let m_target = (j as f64 * dx_curr) * kappa_factor;
                let eta = m_target - k as f64 * dx_next;
                let a = (variance + eta * eta) * inv_dx_next_sq;
                let b = eta * inv_dx_next;
                let probs =
                    Self::normalize_probabilities(0.5 * (a + b), 1.0 - a, 0.5 * (a - b), j)?;
                branches.push(((k - next_j_min) as usize, probs));
            }

            let q_start = state_offsets[step];
            let q_end = state_offsets[step + 1];
            let target_df = target_dfs[step + 1];

            // Calibrate α and precompute `node_dfs` for this step.
            let df_start = node_dfs.len();
            if matches!(comp, Compounding::Continuous) {
                let curr_q = &state_prices[q_start..q_end];
                let step_df = (-dx_curr * dt_i).exp();
                let use_geom = dx_curr * dt_i <= 1.0 && step_df.is_finite() && step_df > 0.0;
                let mut weighted_sum = 0.0;
                if use_geom {
                    let mut e_val = 0.0;
                    for (idx, &q) in curr_q.iter().enumerate() {
                        if !q.is_finite() || q < 0.0 {
                            return Err(Error::Validation(
                                "Hull-White calibration requires a finite positive discount target and finite non-negative state prices".into(),
                            ));
                        }
                        if idx.is_multiple_of(REANCHOR_STRIDE) {
                            let x_j = (j_min + idx as i32) as f64 * dx_curr;
                            e_val = (-x_j * dt_i).exp();
                        } else {
                            e_val *= step_df;
                        }
                        node_dfs.push(e_val);
                        weighted_sum += q * e_val;
                    }
                } else {
                    for (idx, &q) in curr_q.iter().enumerate() {
                        if !q.is_finite() || q < 0.0 {
                            return Err(Error::Validation(
                                "Hull-White calibration requires a finite positive discount target and finite non-negative state prices".into(),
                            ));
                        }
                        let x_j = (j_min + idx as i32) as f64 * dx_curr;
                        let e_val = (-x_j * dt_i).exp();
                        node_dfs.push(e_val);
                        weighted_sum += q * e_val;
                    }
                }
                if !weighted_sum.is_finite() || weighted_sum <= 0.0 {
                    return Err(Error::Validation(
                        "Invalid state prices in tree calibration".into(),
                    ));
                }
                let alpha_step = (weighted_sum.ln() - target_df.ln()) / dt_i;
                if !alpha_step.is_finite() {
                    return Err(Error::Validation(
                        "Hull-White calibration produced a non-finite drift adjustment".into(),
                    ));
                }
                alpha[step] = alpha_step;
                let exp_neg_alpha = (-alpha_step * dt_i).exp();
                for d in &mut node_dfs[df_start..] {
                    *d *= exp_neg_alpha;
                    if !d.is_finite() || *d <= 0.0 {
                        return Err(Error::Validation("invalid Hull-White node discount".into()));
                    }
                }
            } else {
                let alpha_step = Self::calibrate_alpha(
                    &state_prices[q_start..q_end],
                    j_min,
                    dx_curr,
                    dt_i,
                    target_df,
                    comp,
                )?;
                alpha[step] = alpha_step;
                for idx in 0..width {
                    let r_j = (j_min + idx as i32) as f64 * dx_curr + alpha_step;
                    node_dfs.push(comp.df_from_rate(r_j, dt_i)?);
                }
            }

            // Roll Arrow-Debreu state prices forward directly into flat `state_prices`.
            let next_q_start = state_prices.len();
            state_prices.resize(next_q_start + next_width, 0.0);
            let (prev_all, next_q) = state_prices.split_at_mut(next_q_start);
            let curr_q = &prev_all[q_start..q_end];
            let step_branches = &branches[branch_start..branch_start + width];
            let step_dfs = &node_dfs[df_start..df_start + width];
            for idx in 0..width {
                let (center, (p_up, p_mid, p_down)) = step_branches[idx];
                let contribution = curr_q[idx] * step_dfs[idx];
                next_q[center + 1] += contribution * p_up;
                next_q[center] += contribution * p_mid;
                next_q[center - 1] += contribution * p_down;
            }
            let model_df: f64 = next_q.iter().sum();
            let relative_error = (model_df - target_df).abs() / target_df;
            if next_q.iter().any(|q| !q.is_finite() || *q < 0.0)
                || !relative_error.is_finite()
                || relative_error > 1e-5
            {
                return Err(Error::Validation(format!(
                    "Hull-White calibration failed to reprice the discount curve at step {step}: model={model_df}, target={target_df}, relative error={relative_error} (maximum 0.1 bp)"
                )));
            }

            state_offsets.push(state_prices.len());
        }
        branch_offsets.push(branches.len());

        alpha[n] = alpha[n - 1];

        let mut affine_moments = Vec::with_capacity(n + 1);
        for &time in &time_grid {
            affine_moments.push(Self::affine_moments(&config, time)?);
        }

        Ok(Self {
            config,
            time_grid,
            dts,
            dxs,
            widths,
            alpha,
            branch_offsets,
            branches,
            node_dfs,
            affine_moments,
            state_offsets,
            state_prices,
        })
    }

    // Fallible schedule integration belongs to setup. Every node at a level
    // then uses the same checked affine bond coefficients.
    fn affine_moments(config: &HullWhiteTreeConfig, t: f64) -> Result<(f64, f64)> {
        let kappa = config.kappa;
        let (state_variance, shift) = if let Some(schedule) = &config.volatility {
            let state_variance = schedule.integrate(kappa, t, 0.0, t)?;
            let shift = if (kappa * t).abs() < 1e-10 {
                schedule
                    .get_times()
                    .iter()
                    .zip(schedule.get_values())
                    .enumerate()
                    .take_while(|(_, (left, _))| **left < t)
                    .map(|(i, (&left, &sigma))| {
                        let right = schedule.get_times().get(i + 1).copied().unwrap_or(t).min(t);
                        sigma * sigma * (right - left) * (t - 0.5 * (left + right))
                    })
                    .sum()
            } else {
                (schedule.integrate(0.5 * kappa, t, 0.0, t)? - state_variance) / kappa
            };
            (state_variance, shift)
        } else {
            let sigma_sq = config.sigma * config.sigma;
            let kt = kappa * t;
            let (bt, b2t) = if kt.abs() < 1e-6 {
                (
                    crate::rates::hull_white::hw_b(kappa, 0.0, t),
                    crate::rates::hull_white::hw_b(2.0 * kappa, 0.0, t),
                )
            } else {
                let e1 = (-kt).exp_m1();
                // `exp(-2kt) - 1 = (exp(-kt) - 1) * (exp(-kt) + 1) = e1 * (e1 + 2)`
                // computes both B(κ,t) and B(2κ,t) from a single `exp_m1`.
                let e2 = e1 * (e1 + 2.0);
                (-e1 / kappa, -e2 / (2.0 * kappa))
            };
            (sigma_sq * b2t, 0.5 * sigma_sq * bt * bt)
        };
        if state_variance.is_finite() && shift.is_finite() {
            Ok((state_variance, shift))
        } else {
            Err(Error::Internal(
                "unrepresentable Hull-White tree moments".into(),
            ))
        }
    }

    /// Build a time grid from `0` to `time_to_maturity` that passes exactly
    /// through every mandatory time, targeting ~`steps` total steps.
    ///
    /// Each segment between consecutive anchors is subdivided uniformly with
    /// the number of substeps chosen so the local step size stays close to
    /// the global target `time_to_maturity / steps`.
    fn build_time_grid(
        config: &HullWhiteTreeConfig,
        time_to_maturity: f64,
        mandatory_times: &[f64],
    ) -> Result<Vec<f64>> {
        let knots = config
            .volatility
            .as_ref()
            .map_or(&[][..], |v| v.get_times());
        let too_large = || Error::Validation("Hull-White grid exceeds the tree node budget".into());
        if config.steps > MAX_TRANSITIONS
            || mandatory_times.len().saturating_add(knots.len()) > MAX_NODES
        {
            return Err(too_large());
        }
        let mut anchors = Vec::with_capacity(mandatory_times.len() + knots.len() + 1);
        for &t in mandatory_times.iter().chain(knots) {
            if !t.is_finite() {
                return Err(Error::Validation(format!(
                    "Hull-White tree mandatory times must be finite, got {t}"
                )));
            }
            if t > 0.0 && t < time_to_maturity {
                anchors.push(t);
            }
        }
        anchors.sort_by(f64::total_cmp);
        anchors.dedup();
        anchors.push(time_to_maturity);

        let target_dt = time_to_maturity / config.steps as f64;
        if target_dt <= 0.0 {
            return Err(Error::Validation("Hull-White time step underflowed".into()));
        }
        let substeps = |segment: f64| ((segment / target_dt).round() as usize).max(1);
        let mut count = 0_usize;
        let mut prev = 0.0;
        for &anchor in &anchors {
            count = count
                .checked_add(substeps(anchor - prev))
                .filter(|&n| n <= MAX_TRANSITIONS)
                .ok_or_else(too_large)?;
            prev = anchor;
        }
        let mut grid = Vec::with_capacity(count + 1);
        grid.push(0.0);
        prev = 0.0;
        for anchor in anchors {
            let segment = anchor - prev;
            let n = substeps(segment);
            for i in 1..n {
                grid.push(prev + segment * i as f64 / n as f64);
            }
            grid.push(anchor);
            prev = anchor;
        }
        if grid.windows(2).any(|w| w[1] <= w[0] || !w[1].is_finite()) {
            return Err(Error::Validation(
                "Hull-White time grid is not strictly increasing".into(),
            ));
        }
        Ok(grid)
    }

    // A symmetric level maps monotonically to symmetric central children, even
    // if the mean-reversion factor is negative. An endpoint therefore determines
    // the entire next width, including the two outer branches.
    fn checked_widths(
        config: &HullWhiteTreeConfig,
        dts: &[f64],
        dxs: &[f64],
    ) -> Result<(Vec<usize>, usize)> {
        let mut widths = Vec::with_capacity(dts.len() + 1);
        widths.push(1_usize);
        let mut nodes = 1;
        let mut widest = 1;
        for (step, &dt) in dts.iter().enumerate() {
            let scale = (dxs[step] * (1.0 - config.kappa * dt)) * (1.0 / dxs[step + 1]);
            let edge = ((widths[step] / 2) as f64 * scale).round().abs();
            // Check in floating point before any integer cast. This budget
            // bounds the center, both neighbors and their signed difference.
            if !edge.is_finite() || edge > ((MAX_NODES - 3) / 2) as f64 {
                return Err(Error::Validation(format!(
                    "Hull-White child center exceeds the tree node budget at step {step}"
                )));
            }
            let width = 2 * edge as usize + 3;
            nodes += width;
            if nodes > MAX_NODES {
                return Err(Error::Validation(format!(
                    "Hull-White tree exceeds {MAX_NODES} nodes at step {step}"
                )));
            }
            widest = widest.max(width);
            widths.push(width);
        }

        // Grid, dt, spacings, alpha, two affine moments, widths and two offset
        // arrays. Calibration needs targets and sigmas, rollback two wide rows.
        let levels = widths.len();
        let schedule_len = config
            .volatility
            .as_ref()
            .map_or(0, |v| v.get_times().len());
        let branches = nodes - widths[dts.len()];
        let bytes = (6 * levels + nodes + 2 * schedule_len + 2 * levels.max(widest))
            * size_of::<f64>()
            + (3 * levels + 1) * size_of::<usize>()
            + branches * (size_of::<NodeBranch>() + size_of::<f64>());
        if bytes > MAX_WORKSPACE_BYTES {
            return Err(Error::Validation(format!(
                "Hull-White tree needs {bytes} bytes, exceeding the {MAX_WORKSPACE_BYTES} byte budget"
            )));
        }
        Ok((widths, nodes))
    }

    /// Reject negative or non-finite branch probabilities, normalize them to
    /// sum to one, and enforce the sum-to-one invariant in all builds so a
    /// mispriced lattice can never escape silently.
    ///
    /// `pub(crate)`: the Black-Karasinski trinomial lattice normalizes its
    /// branch probabilities with the same check.
    pub(crate) fn normalize_probabilities(
        p_up: f64,
        p_mid: f64,
        p_down: f64,
        j: i32,
    ) -> Result<(f64, f64, f64)> {
        if p_up < 0.0
            || p_mid < 0.0
            || p_down < 0.0
            || !p_up.is_finite()
            || !p_mid.is_finite()
            || !p_down.is_finite()
        {
            return Err(Error::Validation(format!(
                "Hull-White probabilities invalid at j={j} (p_up={p_up}, p_mid={p_mid}, p_down={p_down})"
            )));
        }

        let sum = p_up + p_mid + p_down;
        if !(sum > 0.0 && sum.is_finite()) {
            return Err(Error::Validation(
                "Hull-White probabilities did not sum to a finite value".to_string(),
            ));
        }
        let (p_up, p_mid, p_down) = if (sum - 1.0).abs() == 0.0 {
            (p_up, p_mid, p_down)
        } else {
            let inv_sum = 1.0 / sum;
            (p_up * inv_sum, p_mid * inv_sum, p_down * inv_sum)
        };

        let normalized_sum = p_up + p_mid + p_down;
        if (normalized_sum - 1.0).abs() > 1.0e-9 {
            return Err(Error::Validation(format!(
                "Hull-White probabilities failed the sum-to-one invariant at \
                 j={j}: p_up={p_up}, p_mid={p_mid}, p_down={p_down} (sum={normalized_sum})"
            )));
        }

        Ok((p_up, p_mid, p_down))
    }

    /// Solve the non-continuous interval discount equation for the shift α.
    fn calibrate_alpha(
        curr_state_prices: &[f64],
        j_min: i32,
        dx: f64,
        dt: f64,
        target_df: f64,
        compounding: Compounding,
    ) -> Result<f64> {
        if !target_df.is_finite()
            || target_df <= 0.0
            || curr_state_prices.iter().any(|q| !q.is_finite() || *q < 0.0)
        {
            return Err(Error::Validation(
                "Hull-White calibration requires a finite positive discount target and finite non-negative state prices".into(),
            ));
        }
        use finstack_quant_core::math::solver::BrentSolver;

        // The flat rate that reprices this interval uses the conditional
        // discount factor, not the cumulative discount back to time zero.
        let mass = curr_state_prices.iter().sum::<f64>();
        let flat = compounding.rate_from_df(target_df / mass, dt)?;
        if curr_state_prices.len() == 1 {
            return Ok(flat);
        }

        // Every node discount decreases with alpha. Shifting both extreme
        // states to the flat rate brackets the root. Keep even the lowest
        // node strictly inside the compounding domain during the search.
        let half_span = -f64::from(j_min) * dx;
        let rate_floor = match compounding {
            Compounding::Periodic(frequency) => -f64::from(frequency.get()),
            Compounding::Simple => -1.0 / dt,
            Compounding::Continuous => f64::NEG_INFINITY,
        };
        let lower = (flat - half_span).max((rate_floor.next_up() + half_span).next_up());
        let upper = flat + half_span;
        let objective = |alpha: f64| -> Result<f64> {
            let mut model_df = 0.0;
            for (idx, &q) in curr_state_prices.iter().enumerate() {
                let x_j = f64::from(j_min + idx as i32) * dx;
                model_df += q * compounding.df_from_rate(x_j + alpha, dt)?;
            }
            Ok(model_df - target_df)
        };
        let alpha = BrentSolver::new(1e-12, 100)?
            .solve_in_bracket(objective, lower, upper)
            .map_err(|e| Error::Validation(format!("HW alpha calibration failed: {e}")))?;
        if !alpha.is_finite() {
            return Err(Error::Validation(
                "Hull-White calibration produced a non-finite drift adjustment".into(),
            ));
        }
        Ok(alpha)
    }

    /// Get configuration.
    pub fn config(&self) -> &HullWhiteTreeConfig {
        &self.config
    }

    /// Get number of time steps.
    pub fn num_steps(&self) -> usize {
        self.time_grid.len() - 1
    }

    /// Return the model time in years, or zero outside the tree.
    ///
    /// # Arguments
    ///
    /// * `step` - Grid level from zero through the terminal level inclusive.
    pub fn time_at_step(&self, step: usize) -> f64 {
        self.time_grid.get(step).copied().unwrap_or(0.0)
    }

    /// Get the full time grid (year fractions from t=0), `num_steps() + 1`
    /// entries.
    pub fn time_grid(&self) -> &[f64] {
        &self.time_grid
    }

    /// Get the time step size of the interval `[t_step, t_{step+1}]`.
    ///
    /// # Arguments
    ///
    /// * `step` - Departing level in `0..num_steps()`. Later indices return
    ///   the last interval's width in model years.
    pub fn dt_at_step(&self, step: usize) -> f64 {
        self.dts
            .get(step)
            .or(self.dts.last())
            .copied()
            .unwrap_or(0.0)
    }

    /// Count the stored nodes at a level, returning zero outside the tree.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based grid level, including the terminal level.
    pub fn num_nodes(&self, step: usize) -> usize {
        self.widths.get(step).copied().unwrap_or(0)
    }

    /// Get the interval-average short rate used to discount to the next tree level.
    /// The rate includes the discrete calibration shift in annual decimal units.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based level. At maturity the final interval shift is repeated.
    /// * `node_idx` - Array position in `0..num_nodes(step)`, lowest rate first.
    pub fn rate_at_node(&self, step: usize, node_idx: usize) -> f64 {
        let dx = self.dxs.get(step).copied().unwrap_or(0.0);
        let x_j = (node_idx as f64 - (self.num_nodes(step) / 2) as f64) * dx;
        x_j + self.alpha.get(step).copied().unwrap_or(0.0)
    }

    /// Get transition probabilities at node (step, node_idx).
    ///
    /// Returns `(p_up, p_mid, p_down)`, or equal thirds outside the tree.
    ///
    /// # Arguments
    ///
    /// * `step` - Departing grid level in `0..num_steps()`.
    /// * `node_idx` - Parent state in `0..num_nodes(step)`, lowest rate first.
    pub fn probabilities(&self, step: usize, node_idx: usize) -> (f64, f64, f64) {
        if step < self.num_steps() && node_idx < self.widths[step] {
            self.branches[self.branch_offsets[step] + node_idx].1
        } else {
            (1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0)
        }
    }

    /// Get the central child of node (step, node_idx) as an array index at
    /// level `step + 1`.
    ///
    /// The up/down children are `center + 1` / `center - 1`. Out-of-range
    /// queries return 0.
    ///
    /// # Arguments
    ///
    /// * `step` - Departing grid level in `0..num_steps()`.
    /// * `node_idx` - Parent state in `0..num_nodes(step)`, lowest rate first.
    pub fn branch_center(&self, step: usize, node_idx: usize) -> usize {
        if step < self.num_steps() && node_idx < self.widths[step] {
            self.branches[self.branch_offsets[step] + node_idx].0
        } else {
            0
        }
    }

    /// Get the price of a unit payoff in this state, or zero outside the tree.
    ///
    /// # Arguments
    ///
    /// * `step` - Payment level from zero through the terminal level.
    /// * `node_idx` - State in `0..num_nodes(step)`, lowest rate first.
    pub fn state_price(&self, step: usize, node_idx: usize) -> f64 {
        if step < self.widths.len() && node_idx < self.widths[step] {
            self.state_prices[self.state_offsets[step] + node_idx]
        } else {
            0.0
        }
    }

    /// Compute zero-coupon bond price P(t, T) at node (step, node_idx).
    ///
    /// Uses the Hull-White analytical formula with the centered OU node state.
    /// The instantaneous short rate is `x + f(0,t) + Cov(x(t), integral x ds)`;
    /// the lattice interval shift returned by `rate_at_node` is not used.
    ///
    /// Formula:
    /// ```text
    /// P(t, T) = A(t, T) * exp(-B(t, T) * r(t))
    /// ```
    ///
    /// where:
    /// - B(t, T) = (1 - exp(-κ(T-t))) / κ
    /// - A(t, T) = P(0,T)/P(0,t) * exp(B(t,T)*f(0,t) - σ²(1-e^(-2κt))B²/(4κ))
    ///
    /// # Arguments
    ///
    /// * `step` - Current time step
    /// * `node_idx` - Node index at current step
    /// * `maturity_time` - Bond maturity time T (year fraction from t=0)
    /// * `discount_curve` - Initial yield curve for A(t,T) calculation
    ///
    /// # Errors
    ///
    /// Rejects invalid nodes, nonfinite or earlier maturities, failed curve
    /// lookups and nonpositive or unrepresentable discount factors.
    pub fn bond_price(
        &self,
        step: usize,
        node_idx: usize,
        maturity_time: f64,
        discount_curve: &dyn Discounting,
    ) -> Result<f64> {
        if step >= self.widths.len() || node_idx >= self.widths[step] || !maturity_time.is_finite()
        {
            return Err(Error::Validation(
                "invalid Hull-White bond node or maturity".into(),
            ));
        }
        let t = self.time_at_step(step);
        if maturity_time < t {
            return Err(Error::Validation(
                "Hull-White bond matures before the selected node".into(),
            ));
        }
        if maturity_time - t == 0.0 {
            return Ok(1.0);
        }

        let x = (node_idx as f64 - (self.widths[step] / 2) as f64) * self.dxs[step];
        let kappa = self.config.kappa;

        let b = crate::rates::hull_white::hw_b(kappa, t, maturity_time);

        let p_0_t = discount_curve.df(t)?;
        let p_0_tt = discount_curve.df(maturity_time)?;
        if !p_0_t.is_finite() || p_0_t <= 0.0 || !p_0_tt.is_finite() || p_0_tt <= 0.0 {
            return Err(Error::Validation(
                "Hull-White node bonds require positive finite curve discounts".into(),
            ));
        }
        let (state_variance, shift) = self.affine_moments[step];
        let var_term = 0.5 * state_variance * b * b;
        let value = (p_0_tt / p_0_t) * (-b * (x + shift) - var_term).exp();
        if !value.is_finite() || value <= 0.0 {
            return Err(Error::Validation(
                "unrepresentable Hull-White node bond".into(),
            ));
        }
        Ok(value)
    }

    /// Price an instrument using backward induction.
    ///
    /// # Arguments
    ///
    /// * `terminal_values` - Payoff values at maturity for each node, in the
    ///   instrument's value units and ordered by state. Smooth any exercise
    ///   kink in them with [`smoothed_max`] or [`smoothed_min`] first.
    /// * `level_fn` - Called once per step, from the last step before maturity
    ///   back to the root, with the step index and that level's discounted
    ///   continuation values ordered by state, and an optional matching slice
    ///   of captured nodes to annotate with the instrument's exercise terms
    ///   and cashflows. It adjusts the values in place
    ///   for coupons and exercise. Apply an exercise right to the whole level
    ///   with [`smoothed_max`] (holder) or [`smoothed_min`] (issuer) rather
    ///   than a node-by-node `max`: a kink sampled at the nodes makes the
    ///   price ripple with the rate level at the node spacing.
    ///
    /// [`smoothed_max`]: crate::trees::kink_smoothing::smoothed_max
    /// [`smoothed_min`]: crate::trees::kink_smoothing::smoothed_min
    ///
    /// # Errors
    ///
    /// Returns a validation error when `terminal_values.len()` does not match
    /// the number of nodes at the final step (`num_nodes(steps)`) or a node
    /// value is not finite. Propagates failures from the level callback.
    pub fn backward_induction<F>(
        &self,
        terminal_values: &[f64],
        mut level_fn: F,
    ) -> finstack_quant_core::Result<f64>
    where
        F: FnMut(usize, &mut [f64], Option<&mut [TreeNode]>) -> Result<()>,
    {
        let n = self.num_steps();

        let expected = self.num_nodes(n);
        if terminal_values.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "invalid Hull-White terminal value".into(),
            ));
        }
        if terminal_values.len() != expected {
            return Err(finstack_quant_core::Error::Validation(format!(
                "HullWhiteTree::backward_induction: terminal_values has {} entries but the \
                 final step has {} nodes",
                terminal_values.len(),
                expected
            )));
        }

        let max_nodes = self.widths.iter().copied().max().unwrap_or(1);
        let mut values = vec![0.0; max_nodes];
        values[..terminal_values.len()].copy_from_slice(terminal_values);
        let mut scratch = vec![0.0; max_nodes];
        let mut capture = TreeRecorder::new("hull_white", n, |step| self.num_nodes(step));
        let node = |step, index| TreeNode {
            step,
            index,
            time: self.time_at_step(step),
            state_price: Some(self.state_price(step, index)),
            short_rate: Some(self.rate_at_node(step, index)),
            ..TreeNode::default()
        };
        if let Some(rec) = capture.as_mut().filter(|r| r.includes(n)) {
            for (index, &value) in terminal_values.iter().enumerate() {
                rec.node(TreeNode {
                    value: Some(value),
                    decision: Some("maturity".into()),
                    ..node(n, index)
                });
            }
        }
        let mut observed = Vec::new();

        for step in (0..n).rev() {
            let start = self.branch_offsets[step];
            let num_nodes = self.widths[step];
            let step_branches = &self.branches[start..start + num_nodes];
            let step_dfs = &self.node_dfs[start..start + num_nodes];
            let out = &mut scratch[..num_nodes];

            for idx in 0..num_nodes {
                let (center, (p_up, p_mid, p_down)) = step_branches[idx];
                let expected_value = p_up * values[center + 1]
                    + p_mid * values[center]
                    + p_down * values[center - 1];
                out[idx] = expected_value * step_dfs[idx];
            }
            if out.iter().any(|v| !v.is_finite()) {
                return Err(Error::Validation("Hull-White continuation overflow".into()));
            }
            let retained = capture.as_mut().filter(|r| r.includes(step));
            if let Some(rec) = retained {
                for (index, &continuation) in out.iter().enumerate() {
                    let (center, (up, mid, down)) = step_branches[index];
                    rec.edge(step, index, center + 1, up);
                    rec.edge(step, index, center, mid);
                    rec.edge(step, index, center - 1, down);
                    observed.push(TreeNode {
                        continuation: Some(continuation),
                        discount_factor: Some(step_dfs[index]),
                        ..node(step, index)
                    });
                }
                level_fn(step, out, Some(&mut observed))?;
                for (mut state, &value) in observed.drain(..).zip(out.iter()) {
                    state.value = Some(value);
                    rec.node(state);
                }
            } else {
                level_fn(step, out, None)?;
            }
            if out.iter().any(|v| !v.is_finite()) {
                return Err(Error::Validation("invalid Hull-White level value".into()));
            }

            std::mem::swap(&mut values, &mut scratch);
        }

        let root = values
            .first()
            .copied()
            .ok_or_else(|| Error::Internal("missing Hull-White root".into()))?;
        if let Some(mut rec) = capture {
            rec.set_root(root);
            rec.publish();
        }
        Ok(root)
    }

    /// Map a finite year fraction to an exact grid point.
    ///
    /// # Errors
    ///
    /// Returns a validation error when no grid point matches — i.e. the time
    /// was not supplied as a mandatory time during calibration and does not
    /// happen to coincide with the grid.
    ///
    /// # Arguments
    ///
    /// * `time` - Evaluation time in years from the model origin.
    pub fn step_at_time(&self, time: f64) -> Result<usize> {
        let step = self.time_grid.partition_point(|&t| t < time);
        if time.is_finite() && self.time_grid.get(step) == Some(&time) {
            Ok(step)
        } else {
            Err(Error::Validation(format!(
                "Hull-White tree has no grid point at t={time}; pass a finite mandatory time to calibrate"
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use time::Month;

    fn test_discount_curve() -> DiscountCurve {
        DiscountCurve::builder("USD-OIS")
            .base_date(
                finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
                    .expect("Valid date"),
            )
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (0.5, 0.985),
                (1.0, 0.97),
                (2.0, 0.94),
                (5.0, 0.85),
                (10.0, 0.70),
            ])
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("Valid curve")
    }

    #[test]
    fn capture_hull_white_follows_actual_grid_and_owner_decisions() -> Result<()> {
        use crate::capture::{CaptureRequest, TreeWindow, with_capture};
        use crate::trees::tree_framework::NodeClaim;

        let tree = HullWhiteTree::calibrate(
            HullWhiteTreeConfig::new(0.03, 0.01, 8),
            &test_discount_curve(),
            2.0,
            &[0.37],
        )?;
        let end = tree.num_steps();
        let event = tree.step_at_time(0.37)?;
        let terminal = vec![1.0; tree.num_nodes(end)];
        let price = || {
            tree.backward_induction(&terminal, |step, values, observed| {
                if step == event {
                    if let Some(nodes) = observed {
                        for (node, &hold) in nodes.iter_mut().zip(values.iter()) {
                            node.set_claim(NodeClaim {
                                hold,
                                recovery: None,
                                floor: Some(1.5),
                                cap: None,
                                cashflow: 0.0,
                            });
                        }
                    }
                    for value in values {
                        *value = value.max(1.5);
                    }
                }
                Ok(())
            })
        };
        let expected = price()?;
        let request = CaptureRequest {
            tree: Some(TreeWindow {
                start_step: event,
                levels: 2,
                ..Default::default()
            }),
            paths: None,
        };
        let (actual, capture) = with_capture(Some(&request), price)?;
        let data = capture.unwrap().tree.unwrap();
        data.validate()?;
        assert_eq!(actual.to_bits(), expected.to_bits());
        assert_eq!(data.root_value, Some(expected));
        assert!(data.truncated);
        assert_eq!(data.nodes[0].time, 0.37);
        assert_eq!(data.nodes[0].decision.as_deref(), Some("put"));
        assert_eq!(data.nodes[0].value, Some(1.5));
        for edge in &data.edges {
            let center = tree.branch_center(event, edge.parent);
            let (up, mid, down) = tree.probabilities(event, edge.parent);
            assert_eq!(edge.probability, [down, mid, up][edge.child + 1 - center]);
        }
        Ok(())
    }

    #[test]
    fn test_tree_calibration() {
        // Use 200 steps for production-quality < 1 bp calibration
        let config = HullWhiteTreeConfig::new(0.03, 0.01, 200);
        let curve = test_discount_curve();

        let tree =
            HullWhiteTree::calibrate(config, &curve, 5.0, &[]).expect("Calibration should succeed");

        assert_eq!(tree.num_steps(), 200);

        // State prices should sum to discount factors. With the drift α
        // stored at the correct index (B4) the forward induction reprices
        // the curve essentially exactly; 0.1 bp leaves only solver/float
        // headroom. The pre-fix off-by-one bug produced ~0.8 bp errors on
        // this mild curve, which the old 1 bp tolerance could not see.
        for step in [20, 50, 100, 150, 200] {
            let t = tree.time_at_step(step);
            let target_df = curve.df(t).expect("valid");
            let sum_q: f64 = (0..tree.num_nodes(step))
                .map(|j| tree.state_price(step, j))
                .sum();

            let error = (sum_q - target_df).abs();
            let error_bp = (error / target_df) * 10000.0;

            assert!(
                error_bp < 0.1,
                "State price calibration error {:.6} ({:.4} bp) at step {} (t={:.2})",
                error,
                error_bp,
                step,
                t
            );
        }
    }

    #[test]
    fn calibration_rejects_invalid_later_discount_targets() {
        struct InvalidLaterDiscount<'a> {
            curve: &'a DiscountCurve,
            target: f64,
        }
        impl Discounting for InvalidLaterDiscount<'_> {
            fn id(&self) -> &finstack_quant_core::types::CurveId {
                self.curve.id()
            }
            fn base_date(&self) -> finstack_quant_core::dates::Date {
                self.curve.base_date()
            }
            fn df(&self, time: f64) -> finstack_quant_core::Result<f64> {
                if time < 0.75 {
                    self.curve.df(time)
                } else {
                    Ok(self.target)
                }
            }
            fn instantaneous_forward(&self, time: f64) -> finstack_quant_core::Result<f64> {
                if time < 0.75 {
                    self.curve.instantaneous_forward(time)
                } else {
                    Ok(self.target)
                }
            }
        }
        let curve = test_discount_curve();
        let valid =
            HullWhiteTree::calibrate(HullWhiteTreeConfig::new(0.03, 0.01, 2), &curve, 1.0, &[])
                .expect("valid tree");
        for t in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.1] {
            assert!(valid.bond_price(0, 0, t, &curve).is_err());
        }
        assert!(valid.bond_price(1, 0, 0.0, &curve).is_err());
        assert!(valid.bond_price(0, 1, 0.0, &curve).is_err());
        assert!(valid.bond_price(usize::MAX, 0, 1.0, &curve).is_err());
        let terminal = vec![1.0; valid.num_nodes(valid.num_steps())];
        let failed = valid.backward_induction(&terminal, |_, _, _| {
            Err(Error::Validation("exercise lookup failed".into()))
        });
        assert!(matches!(failed, Err(Error::Validation(msg)) if msg == "exercise lookup failed"));
        for compounding in [Compounding::Continuous, Compounding::Simple] {
            for target in [0.0, -0.1, f64::NAN, f64::INFINITY] {
                let bad = InvalidLaterDiscount {
                    curve: &curve,
                    target,
                };
                assert!(valid.bond_price(0, 0, 1.0, &bad).is_err());
                assert!(valid.bond_price(valid.num_steps(), 0, 2.0, &bad).is_err());
                let config = HullWhiteTreeConfig {
                    compounding,
                    ..HullWhiteTreeConfig::new(0.03, 0.01, 2)
                };
                assert!(
                    HullWhiteTree::calibrate(
                        config,
                        &InvalidLaterDiscount {
                            curve: &curve,
                            target
                        },
                        1.0,
                        &[],
                    )
                    .is_err(),
                    "compounding={compounding:?}, target={target}"
                );
            }
        }
    }

    #[test]
    fn falling_volatility_and_excessive_grids_fail_before_allocating_the_lattice() {
        let curve = test_discount_curve();
        for sigma in [1e-12, 1e-10] {
            let schedule = PiecewiseConstantCurve::new(vec![0.0, 1.0], vec![0.01, sigma]).unwrap();
            let config = HullWhiteTreeConfig::new(0.03, 0.01, 2).with_volatility(schedule);
            assert!(matches!(
                HullWhiteTree::calibrate(config, &curve, 2.0, &[]),
                Err(Error::Validation(_))
            ));
        }
        for steps in [usize::MAX, 10_000_000, 10_001] {
            let config = HullWhiteTreeConfig::new(0.03, 0.01, steps);
            assert!(matches!(
                HullWhiteTree::calibrate(config, &curve, 2.0, &[]),
                Err(Error::Validation(_))
            ));
        }
    }

    #[test]
    fn wide_intermediate_level_respects_live_storage_limit_below_node_cap() {
        // A single wide layer can fit under ten million nodes while its
        // packed branches plus rollback buffers exceed the live byte limit.
        let config = HullWhiteTreeConfig::new(0.03, 0.01, 3);
        let spacing = [1.0, 1.0, 0.97 / 4_900_000.0, 1.0];
        let err = HullWhiteTree::checked_widths(&config, &[1.0; 3], &spacing).unwrap_err();
        assert!(matches!(err, Error::Validation(ref msg) if msg.contains("byte budget")));
    }

    #[test]
    fn distinct_representable_times_remain_distinct_anchors() {
        let config = HullWhiteTreeConfig::new(0.03, 0.01, 2);
        let mandatory = [0.0, 1.0, 1.0, 1.0_f64.next_up(), 2.0];
        let grid = HullWhiteTree::build_time_grid(&config, 2.0, &mandatory).unwrap();
        assert_eq!(grid, [0.0, 1.0, 1.0_f64.next_up(), 2.0]);
    }

    #[test]
    fn scheduled_tree_includes_volatility_knots_in_grid() {
        let curve = test_discount_curve();
        let schedule =
            PiecewiseConstantCurve::new(vec![0.0, 1.0], vec![0.01, 0.02]).expect("schedule");
        let tree = HullWhiteTree::calibrate(
            HullWhiteTreeConfig::new(0.03, 0.01, 40).with_volatility(schedule),
            &curve,
            2.0,
            &[],
        )
        .expect("scheduled tree");

        assert!(
            tree.time_grid()
                .iter()
                .any(|time| (*time - 1.0).abs() < 1.0e-12),
            "volatility knot must be a tree time"
        );
    }

    #[test]
    fn test_tree_calibration_steep_curve() {
        // Regression: on a steep curve the off-by-one drift placement
        // produced 20-40 bp of ZCB bias. The calibrated tree must reprice
        // the input curve at every pillar to well under 0.1 bp.
        let steep_curve = DiscountCurve::builder("USD-OIS-STEEP")
            .base_date(
                finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
                    .expect("Valid date"),
            )
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            // Zero rates rising ~1% -> ~6%: df(t) = exp(-z(t)*t)
            .knots([
                (0.0, 1.0),
                (0.5, (-0.012_f64 * 0.5).exp()),
                (1.0, (-0.018_f64 * 1.0).exp()),
                (2.0, (-0.030_f64 * 2.0).exp()),
                (5.0, (-0.048_f64 * 5.0).exp()),
                (10.0, (-0.060_f64 * 10.0).exp()),
            ])
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("Valid curve");

        let config = HullWhiteTreeConfig::new(0.03, 0.01, 200);
        let tree = HullWhiteTree::calibrate(config, &steep_curve, 10.0, &[])
            .expect("Calibration should succeed");

        for step in [10, 20, 40, 100, 160, 200] {
            let t = tree.time_at_step(step);
            let target_df = steep_curve.df(t).expect("valid");
            let sum_q: f64 = (0..tree.num_nodes(step))
                .map(|j| tree.state_price(step, j))
                .sum();

            let error_bp = ((sum_q - target_df) / target_df).abs() * 10000.0;
            assert!(
                error_bp < 0.1,
                "Steep-curve calibration error {:.4} bp at step {} (t={:.2})",
                error_bp,
                step,
                t
            );
        }

        // Backward induction of a unit payoff must also recover the curve.
        let final_step = tree.num_steps();
        let terminal = vec![1.0; tree.num_nodes(final_step)];
        let value = tree
            .backward_induction(&terminal, |_, _, _| Ok(()))
            .expect("terminal values sized to final step");
        let target_df = steep_curve.df(10.0).expect("valid");
        let error_bp = ((value - target_df) / target_df).abs() * 10000.0;
        assert!(
            error_bp < 0.1,
            "Steep-curve backward induction error {:.4} bp (value={:.8}, df={:.8})",
            error_bp,
            value,
            target_df
        );
    }

    #[test]
    fn test_bond_price_at_maturity() {
        // Use 200 steps for production-quality < 1 bp accuracy
        let config = HullWhiteTreeConfig::new(0.03, 0.01, 200);
        let curve = test_discount_curve();

        let tree =
            HullWhiteTree::calibrate(config, &curve, 2.0, &[]).expect("Calibration should succeed");
        let final_step = tree.num_steps();
        let mid_node = tree.num_nodes(final_step) / 2;

        // Production standard: < 1 bp error
        let bp = tree
            .bond_price(final_step, mid_node, 2.0, &curve)
            .expect("valid node bond");
        let error_bp = (bp - 1.0).abs() * 10000.0;
        assert!(
            error_bp < 1.0,
            "Bond price at maturity should be 1.0, got {:.8} (error: {:.4} bp)",
            bp,
            error_bp
        );
    }

    #[test]
    fn test_backward_induction_zero_payoff() {
        let config = HullWhiteTreeConfig::new(0.03, 0.01, 10);
        let curve = test_discount_curve();

        let tree =
            HullWhiteTree::calibrate(config, &curve, 1.0, &[]).expect("Calibration should succeed");

        let terminal = vec![0.0; tree.num_nodes(10)];
        let value = tree
            .backward_induction(&terminal, |_, _, _| Ok(()))
            .expect("terminal values sized to final step");

        assert!(value.abs() < 1e-10, "Zero payoff should give zero value");
    }

    #[test]
    fn test_backward_induction_unit_payoff() {
        // Use 200 steps for production-quality < 1 bp backward induction
        let config = HullWhiteTreeConfig::new(0.03, 0.01, 200);
        let curve = test_discount_curve();

        let tree =
            HullWhiteTree::calibrate(config, &curve, 1.0, &[]).expect("Calibration should succeed");
        let final_step = tree.num_steps();

        let terminal = vec![1.0; tree.num_nodes(final_step)];
        let value = tree
            .backward_induction(&terminal, |_, _, _| Ok(()))
            .expect("terminal values sized to final step");

        let target_df = curve.df(1.0).expect("valid");
        let error = (value - target_df).abs();
        let error_bp = (error / target_df) * 10000.0;

        // Production standard: pricing error < 1 basis point
        assert!(
            error_bp < 1.0,
            "Unit payoff value {:.8} should match df {:.8} (error: {:.4} bp)",
            value,
            target_df,
            error_bp
        );
    }

    #[test]
    fn root_forward_swap_rate_matches_curve_par_rate_within_one_bp() {
        let curve = test_discount_curve();
        let tree =
            HullWhiteTree::calibrate(HullWhiteTreeConfig::new(0.03, 0.01, 80), &curve, 5.0, &[])
                .expect("calibration should succeed");
        let payment_times: Vec<f64> = (1..=10).map(|period| period as f64 * 0.5).collect();
        let accrual_fractions = [0.5; 10];

        let tree_annuity: f64 = payment_times
            .iter()
            .zip(accrual_fractions.iter())
            .map(|(&payment_time, &accrual)| {
                accrual
                    * tree
                        .bond_price(0, 0, payment_time, &curve)
                        .expect("valid node bond")
            })
            .sum();
        let tree_forward =
            (1.0 - tree.bond_price(0, 0, 5.0, &curve).expect("valid node bond")) / tree_annuity;
        let market_annuity: f64 = payment_times
            .iter()
            .zip(accrual_fractions.iter())
            .map(|(&payment_time, &accrual)| accrual * curve.df(payment_time).expect("valid"))
            .sum();
        let market_forward =
            (curve.df(0.0).expect("valid") - curve.df(5.0).expect("valid")) / market_annuity;
        let error_bp = (tree_forward - market_forward).abs() * 10_000.0;

        assert!(
            tree_forward.is_finite() && error_bp < 1.0,
            "root tree forward {tree_forward:.8} must match curve par rate \
             {market_forward:.8} within 1 bp; error={error_bp:.4} bp"
        );
    }

    #[test]
    fn low_kappa_tree_calibrates_and_requires_exact_time_mapping() {
        let curve = test_discount_curve();
        let steps = 80;
        let tree = HullWhiteTree::calibrate(
            HullWhiteTreeConfig::new(0.01, 0.01, steps),
            &curve,
            10.0,
            &[],
        )
        .expect("low-kappa calibration should succeed");

        for t in [
            f64::NAN,
            f64::NEG_INFINITY,
            f64::INFINITY,
            -1.0,
            15.0,
            5.0_f64.next_up(),
        ] {
            assert!(tree.step_at_time(t).is_err());
        }
        assert_eq!(tree.step_at_time(0.0).unwrap(), 0);
        assert_eq!(tree.step_at_time(10.0).unwrap(), steps);

        let midpoint = tree.step_at_time(5.0).unwrap();
        assert_eq!(midpoint, steps / 2);
        let state_price_sum: f64 = (0..tree.num_nodes(midpoint))
            .map(|node| tree.state_price(midpoint, node))
            .sum();
        let target_df = curve.df(5.0).expect("valid");
        let error_bp = ((state_price_sum - target_df) / target_df).abs() * 10_000.0;
        assert!(
            error_bp < 1.0,
            "low-kappa tree must preserve the curve within 1 bp at 5Y; \
             error={error_bp:.4} bp"
        );
    }

    #[test]
    fn higher_volatility_increases_node_rate_dispersion() {
        let curve = test_discount_curve();
        let steps = 60;
        let low_vol = HullWhiteTree::calibrate(
            HullWhiteTreeConfig::new(0.03, 0.005, steps),
            &curve,
            5.0,
            &[],
        )
        .expect("low-volatility calibration should succeed");
        let high_vol = HullWhiteTree::calibrate(
            HullWhiteTreeConfig::new(0.03, 0.02, steps),
            &curve,
            5.0,
            &[],
        )
        .expect("high-volatility calibration should succeed");
        let midpoint = steps / 2;

        let low_spread = low_vol.rate_at_node(midpoint, low_vol.num_nodes(midpoint) - 1)
            - low_vol.rate_at_node(midpoint, 0);
        let high_spread = high_vol.rate_at_node(midpoint, high_vol.num_nodes(midpoint) - 1)
            - high_vol.rate_at_node(midpoint, 0);

        assert!(low_spread.is_finite() && high_spread.is_finite());
        assert!(
            high_spread > low_spread,
            "higher Hull-White sigma must widen node-rate dispersion: \
             low={low_spread:.8}, high={high_spread:.8}"
        );
    }

    #[test]
    fn backward_induction_rejects_mis_sized_terminal_values() {
        let config = HullWhiteTreeConfig::new(0.03, 0.01, 50);
        let curve = test_discount_curve();
        let tree =
            HullWhiteTree::calibrate(config, &curve, 1.0, &[]).expect("Calibration should succeed");

        let expected = tree.num_nodes(tree.num_steps());
        for bad_len in [0, expected - 1, expected + 1] {
            let terminal = vec![1.0; bad_len];
            let err = tree
                .backward_induction(&terminal, |_, _, _| Ok(()))
                .expect_err("mis-sized terminal values must be rejected");
            assert!(
                err.to_string().contains("terminal_values"),
                "error should name terminal_values: {err}"
            );
        }
    }

    #[test]
    fn calibrate_rejects_non_positive_time_to_maturity() {
        // `calibrate` previously never validated `time_to_maturity`: a value
        // of `0` or negative produced `dt <= 0`, and the failure only
        // surfaced much later inside `compute_probabilities` with the
        // confusing message "probabilities require finite, positive inputs".
        // It must instead fail up front with a clear maturity error.
        let curve = test_discount_curve();
        for &bad_t in &[0.0_f64, -1.0, -5.0] {
            let config = HullWhiteTreeConfig::new(0.03, 0.01, 100);
            let err = HullWhiteTree::calibrate(config, &curve, bad_t, &[])
                .expect_err("non-positive time_to_maturity must be rejected");
            match err {
                finstack_quant_core::Error::Validation(msg) => {
                    let lower = msg.to_lowercase();
                    assert!(
                        lower.contains("maturity") || lower.contains("time"),
                        "error must clearly name the maturity input, got: {msg}"
                    );
                    assert!(
                        !lower.contains("probabilit"),
                        "error must be the up-front maturity check, not the \
                         downstream probability check: {msg}"
                    );
                }
                other => panic!("expected a validation error, got {other:?}"),
            }
        }
    }

    #[test]
    fn calibrate_accepts_small_positive_time_to_maturity() {
        // A genuinely small-but-positive horizon must still calibrate.
        let curve = test_discount_curve();
        let config = HullWhiteTreeConfig::new(0.03, 0.01, 10);
        let tree = HullWhiteTree::calibrate(config, &curve, 0.25, &[])
            .expect("small positive maturity should calibrate");
        assert_eq!(tree.num_steps(), 10);
    }

    #[test]
    fn test_high_kappa_boundary_nodes_hit() {
        // High mean reversion must contain the lattice width: branching
        // centers on the conditional mean x·(1 − κ·dt), so once |j|·κ·dt
        // exceeds 0.5 the central child rounds inward and growth stops at
        // roughly j ≈ 0.5/(κ·dt). With κ=0.15, steps=100, T=5 (dt=0.05),
        // that bound is j ≈ 67 (width ≈ 135) versus the uncontained 201.
        let config = HullWhiteTreeConfig::new(0.15, 0.01, 100);
        let curve = test_discount_curve();

        let tree =
            HullWhiteTree::calibrate(config, &curve, 5.0, &[]).expect("Calibration should succeed");

        // Verify mean reversion actually limits the width well below the
        // uncontained 2·steps + 1 node count.
        let final_width = tree.num_nodes(tree.num_steps());
        assert!(
            final_width < 150,
            "final width {} should be mean-reversion-contained (< 150)",
            final_width
        );

        // State prices should still approximately match discount factors
        // Relaxed tolerance to 5bp for boundary-heavy scenarios
        for step in [25, 50, 75, 100] {
            let t = tree.time_at_step(step);
            let target_df = curve.df(t).expect("valid");
            let sum_q: f64 = (0..tree.num_nodes(step))
                .map(|j| tree.state_price(step, j))
                .sum();

            let error_bp = ((sum_q - target_df) / target_df).abs() * 10000.0;
            assert!(
                error_bp < 5.0,
                "Boundary-heavy calibration error {:.2} bp at step {} (t={:.2})",
                error_bp,
                step,
                t
            );
        }

        // Unit payoff backward induction should still approximately recover df
        let final_step = tree.num_steps();
        let terminal = vec![1.0; tree.num_nodes(final_step)];
        let value = tree
            .backward_induction(&terminal, |_, _, _| Ok(()))
            .expect("terminal values sized to final step");
        let target_df = curve.df(5.0).expect("valid");
        let error_bp = ((value - target_df) / target_df).abs() * 10000.0;
        assert!(
            error_bp < 5.0,
            "Backward induction error {:.2} bp with boundary nodes (value={:.8}, df={:.8})",
            error_bp,
            value,
            target_df
        );
    }

    #[test]
    fn calibrate_places_mandatory_dates_on_grid() {
        let curve = test_discount_curve();
        let config = HullWhiteTreeConfig::new(0.03, 0.01, 100);
        // Irregular exercise dates that a uniform 100-step grid over 5y
        // (dt = 0.05) cannot represent exactly.
        let mandatory = [0.7123, 1.234, 2.5, 3.99];
        let tree = HullWhiteTree::calibrate(config, &curve, 5.0, &mandatory)
            .expect("Calibration should succeed");

        for &t in &mandatory {
            let step = tree
                .step_at_time(t)
                .expect("mandatory time must land exactly on a grid point");
            assert_eq!(tree.time_at_step(step), t);
        }

        // Total step count stays close to the target.
        let n = tree.num_steps();
        assert!(
            (95..=110).contains(&n),
            "step count {} should stay near the 100-step target",
            n
        );

        // Off-grid events must be supplied as mandatory times.
        assert!(tree.step_at_time(0.7).is_err());
    }

    #[test]
    fn steep_curve_recalibration_with_mandatory_pillars_stays_tight() {
        // Per-step dt regression: a non-uniform grid through every curve
        // pillar must still reprice the steep input curve to < 0.1 bp at
        // every pillar, both via state prices and backward induction.
        let steep_curve = DiscountCurve::builder("USD-OIS-STEEP")
            .base_date(
                finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
                    .expect("Valid date"),
            )
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (0.5, (-0.012_f64 * 0.5).exp()),
                (1.0, (-0.018_f64 * 1.0).exp()),
                (2.0, (-0.030_f64 * 2.0).exp()),
                (5.0, (-0.048_f64 * 5.0).exp()),
                (10.0, (-0.060_f64 * 10.0).exp()),
            ])
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("Valid curve");

        let config = HullWhiteTreeConfig::new(0.03, 0.01, 200);
        let pillars = [0.5, 1.0, 2.0, 5.0];
        let tree = HullWhiteTree::calibrate(config, &steep_curve, 10.0, &pillars)
            .expect("Calibration should succeed");

        for &t in &pillars {
            let step = tree.step_at_time(t).expect("pillar on grid");
            let target_df = steep_curve.df(t).expect("valid");
            let sum_q: f64 = (0..tree.num_nodes(step))
                .map(|j| tree.state_price(step, j))
                .sum();
            let error_bp = ((sum_q - target_df) / target_df).abs() * 10000.0;
            assert!(
                error_bp < 0.1,
                "Steep-curve per-step-dt calibration error {:.4} bp at pillar t={:.2}",
                error_bp,
                t
            );
        }

        let final_step = tree.num_steps();
        let terminal = vec![1.0; tree.num_nodes(final_step)];
        let value = tree
            .backward_induction(&terminal, |_, _, _| Ok(()))
            .expect("terminal values sized to final step");
        let target_df = steep_curve.df(10.0).expect("valid");
        let error_bp = ((value - target_df) / target_df).abs() * 10000.0;
        assert!(
            error_bp < 0.1,
            "Steep-curve per-step-dt backward induction error {:.4} bp",
            error_bp
        );
    }

    #[test]
    fn flat_hull_white_accessors_and_all_compounding_laws_reprice_curve() {
        let curve = test_discount_curve();
        for comp in [
            Compounding::Simple,
            Compounding::Continuous,
            Compounding::Periodic(std::num::NonZeroU32::new(2).expect("non-zero")),
        ] {
            let mut config = HullWhiteTreeConfig::new(0.04, 0.012, 40);
            config.compounding = comp;
            let tree = HullWhiteTree::calibrate(config, &curve, 5.0, &[1.0, 2.5])
                .expect("calibration succeeds");
            let n = tree.num_steps();
            let zcb = tree
                .backward_induction(&vec![1.0; tree.num_nodes(n)], |_, _, _| Ok(()))
                .expect("backward induction");
            let target = curve.df(5.0).expect("df");
            assert!(
                ((zcb - target) / target).abs() * 10_000.0 < 0.1,
                "comp={comp:?}: zcb={zcb} vs target={target}"
            );
            // Out-of-bounds accessor fallbacks remain deterministic.
            assert_eq!(
                tree.probabilities(n + 10, 0),
                (1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0)
            );
            assert_eq!(tree.branch_center(n + 10, 0), 0);
            assert_eq!(tree.state_price(n + 10, 0), 0.0);
        }
    }
}
