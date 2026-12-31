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
//! whose conditional mean and variance determine each transition.
//!
//! # References
//!
//! - Hull, J. & White, A. (1994). "Numerical Procedures for Implementing
//!   Term Structure Models I: Single-Factor Models", *Journal of Derivatives* `docs/REFERENCES.md#hull-white-1994-numerical-procedures`
//! - Hull, J. (2018). *Options, Futures, and Other Derivatives*, 10th ed.
//!   Chapter 31: Interest Rate Derivatives: Models of the Short Rate `docs/REFERENCES.md#hull-options-futures`

use super::short_rate_tree::{DEFAULT_CURVE_FIT_TOLERANCE_BP, TreeCalibrationResult};
use super::tree_framework::{discounted_expectation, ou_spacing, tree_oas_rate, tree_oas_shift};
use crate::capture::{TreeNode, TreeRecorder};
use crate::rates::hull_white::HullWhiteParams;
use crate::trees::state_price;
use crate::types::OptionType;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::validation;
use finstack_quant_core::{Error, Result};

/// Absolute rate volatility per square root of a model year.
#[derive(Debug, Clone)]
pub enum HullWhiteVolatility {
    /// A finite nonnegative scalar.
    Constant(f64),
    /// A right-continuous curve on the model clock.
    Scheduled(PiecewiseConstantCurve),
}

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

    /// Selected volatility law, including its original schedule knots.
    pub volatility: HullWhiteVolatility,

    /// Number of time steps in the tree.
    ///
    /// More steps improve accuracy but increase computation time O(n²).
    /// Typical values: 50 (fast), 100 (standard), 200+ (high precision)
    pub steps: usize,

    /// Per-node discount factor convention.
    ///
    /// Calibration and rollback require Continuous compounding.
    pub compounding: Compounding,
    /// Inclusive positive maximum relative discount error in basis points.
    pub curve_fit_tolerance_bp: f64,
}

impl HullWhiteTreeConfig {
    /// Target a uniform Hull–White lattice with continuous discounting.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Finite nonnegative mean reversion speed per model year.
    /// * `sigma` - Finite nonnegative normal short-rate volatility in decimal
    ///   rate units per square root of a model year.
    /// * `steps` - Target interval count, at least one for positive horizons. Mandatory times
    ///   and volatility knots can change the final count.
    pub fn new(kappa: f64, sigma: f64, steps: usize) -> Self {
        Self {
            kappa,
            volatility: HullWhiteVolatility::Constant(sigma),
            steps,
            compounding: Compounding::Continuous,
            curve_fit_tolerance_bp: DEFAULT_CURVE_FIT_TOLERANCE_BP,
        }
    }

    /// Select the supplied piecewise law on its original model clock.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Finite nonnegative annual mean-reversion speed.
    /// * `volatility` - Right-continuous absolute decimal rate volatility
    ///   per square root year. Knots are model years from the origin.
    /// * `steps` - Target number of intervals, zero only for a terminal-only grid.
    pub fn scheduled(kappa: f64, volatility: PiecewiseConstantCurve, steps: usize) -> Self {
        Self {
            kappa,
            volatility: HullWhiteVolatility::Scheduled(volatility),
            steps,
            compounding: Compounding::Continuous,
            curve_fit_tolerance_bp: DEFAULT_CURVE_FIT_TOLERANCE_BP,
        }
    }

    /// Return the scalar volatility for constant-parameter product payoffs.
    /// Scheduled models require a schedule-aware payoff.
    pub fn get_sigma(&self) -> Result<f64> {
        match self.volatility {
            HullWhiteVolatility::Constant(sigma) => Ok(sigma),
            HullWhiteVolatility::Scheduled(_) => Err(Error::Validation(
                "constant-volatility payoff cannot use a scheduled Hull-White model".into(),
            )),
        }
    }

    fn knots(&self) -> &[f64] {
        match &self.volatility {
            HullWhiteVolatility::Constant(_) => &[],
            HullWhiteVolatility::Scheduled(schedule) => schedule.get_times(),
        }
    }

    fn model(&self) -> Result<HullWhiteParams> {
        self.validate_basis()?;
        match &self.volatility {
            HullWhiteVolatility::Constant(sigma) => HullWhiteParams::constant(self.kappa, *sigma),
            HullWhiteVolatility::Scheduled(schedule) => {
                HullWhiteParams::new(self.kappa, schedule.clone())
            }
        }
    }

    /// Validate configuration parameters.
    pub fn validate(&self) -> Result<()> {
        self.model().map(|_| ())
    }

    fn validate_basis(&self) -> Result<()> {
        validation::require_with(self.compounding == Compounding::Continuous, || {
            "Hull-White requires continuous base compounding".into()
        })?;
        validation::require_with(
            self.curve_fit_tolerance_bp.is_finite() && self.curve_fit_tolerance_bp > 0.0,
            || "invalid Hull-White curve fit tolerance".into(),
        )?;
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
/// The x-value at node (i, idx) is: `x = j * dx(i)` where `dx(i) = √(3 Var[Δx | x])`
/// is the level spacing implied by the preceding step's size.
///
/// The short rate at node (i, idx) is: `r = x + alpha[i]`
///
/// # Branching
///
/// Each node stores its central child (array index at the next level) plus
/// trinomial probabilities matched to the conditional mean `x·exp(−κ·dt_i)`
/// and exact OU variance of the mean-reverting x-process. The central child
/// is chosen as the next-level node closest to the conditional mean, so the
/// lattice self-limits its width once mean reversion pulls strongly enough —
/// no explicit boundary-branching switch is needed.
#[derive(Debug, Clone)]
pub struct HullWhiteTree {
    fit: Option<TreeCalibrationResult>,
    target_dfs: Vec<f64>,
    source: std::sync::Arc<[u8]>,
    mandatory_times: Vec<f64>,
    origin: finstack_quant_core::dates::Date,
    curve_id: finstack_quant_core::types::CurveId,
    /// Configuration parameters
    config: HullWhiteTreeConfig,
    /// Time grid (year fractions from t=0), `n+1` entries
    grid: TimeGrid,
    /// Level spacing from the preceding OU innovation or deterministic contraction.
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
    /// Flat packed replayed Arrow-Debreu prices. Calibration keeps scaled rows.
    state_prices: Vec<f64>,
}

const MAX_NODES: usize = 10_000_000;
// Even when every branch recombines to the same center, a step adds three nodes.
const MAX_TRANSITIONS: usize = (MAX_NODES - 1) / 3;

/// Branch geometry per node: (central child array index at the next level,
/// (p_up, p_mid, p_down)).
type NodeBranch = (usize, (f64, f64, f64));

fn advance(prices: &[ScaledFloat], next: &mut [ScaledFloat], branches: &[NodeBranch], dfs: &[f64]) {
    for ((&q, &(center, (up, mid, down))), &df) in prices.iter().zip(branches).zip(dfs) {
        let discounted = q.mul_scaled(ScaledFloat::new(df));
        state_price::add(&mut next[center], discounted, mid);
        if up != 0.0 {
            state_price::add(&mut next[center + 1], discounted, up);
            state_price::add(&mut next[center - 1], discounted, down);
        }
    }
}

impl HullWhiteTree {
    /// Build and calibrate a Hull-White tree whose time grid passes exactly
    /// through caller-supplied mandatory times.
    ///
    /// The grid is built segment-by-segment between consecutive mandatory
    /// times (exercise dates, coupon dates, fixing dates, ...), with each
    /// segment subdivided so the total step count stays close to
    /// `config.steps` while every mandatory time lands exactly on a grid
    /// point. Steps therefore have per-step sizes `dt_i`, and each level
    /// uses spacing `dx_i = √(3 Var[Δx | x])`. With an empty `mandatory_times`
    /// the grid is uniform.
    ///
    /// When `config.volatility` holds a schedule, its knots are merged into
    /// the mandatory grid so no transition straddles a sigma change.
    ///
    /// # Arguments
    ///
    /// * `config` - Tree configuration (κ, σ or a σ(t) schedule, target steps)
    /// * `discount_curve` - Origin-relative discounts on the model clock.
    ///   The source must expose an immutable snapshot including its tail policy.
    /// * `time_to_maturity` - Total tree horizon in years (must be finite and
    ///   nonnegative, zero only with zero steps)
    /// * `mandatory_times` - Times (year fractions) that must coincide with
    ///   grid points. Entries outside `[0, time_to_maturity]` are rejected.
    ///   Pass `&[]` for a uniform grid.
    ///
    /// # Returns
    ///
    /// Calibrated tree ready for pricing
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if the configuration is
    /// invalid, `time_to_maturity` is not a finite, nonnegative number
    /// of years, a mandatory time is not finite, or calibration produces
    /// invalid transition probabilities, non-finite state prices, or relative
    /// discount-factor errors above the supplied tolerance. Discount targets must be finite
    /// and strictly positive on the entire grid. A tree exceeding 10 million
    /// nodes (including the root and terminal level) or 512 million bytes of
    /// live storage is rejected before allocating the node arrays.
    pub fn calibrate(
        config: HullWhiteTreeConfig,
        discount_curve: &dyn Discounting,
        time_to_maturity: f64,
        mandatory_times: &[f64],
    ) -> Result<Self> {
        let grid = TimeGrid::from_times(Self::build_time_grid(
            &config,
            time_to_maturity,
            mandatory_times,
        )?)?;
        Self::calibrate_grid(config, discount_curve, grid, mandatory_times)
    }

    /// Calibrate on a frozen grid without adding, replacing or moving knots.
    ///
    /// # Arguments
    ///
    /// * `config` - Selected model and fit tolerance. A zero step request requires a terminal-only grid.
    /// * `discount_curve` - Origin-relative discounts on the grid's model clock.
    ///   The source must expose an immutable snapshot including its tail policy.
    /// * `grid` - Checked grid in model years, including the zero origin.
    /// * `mandatory_times` - Exact event times in model years. All must exist in the grid,
    ///   as must every in-horizon volatility knot.
    pub fn calibrate_grid(
        config: HullWhiteTreeConfig,
        discount_curve: &dyn Discounting,
        grid: TimeGrid,
        mandatory_times: &[f64],
    ) -> Result<Self> {
        let model = config.model()?;
        let n = grid.get_num_steps();
        if (n == 0) != (config.steps == 0)
            || n > MAX_TRANSITIONS
            || config.steps > MAX_TRANSITIONS
            || mandatory_times.len().saturating_add(config.knots().len()) > MAX_NODES
        {
            return Err(Error::Validation(
                "invalid Hull-White interval count".into(),
            ));
        }
        for &time in mandatory_times
            .iter()
            .chain(config.knots().iter().filter(|&&t| t <= grid.get_t_max()))
        {
            grid.get_index(time)?;
        }
        let time_grid = grid.get_times();
        let dts = grid.get_dts();
        let mut dxs = vec![0.0];
        let mut noisy = Vec::with_capacity(n);
        for (step, &dt) in dts.iter().enumerate() {
            let sigma = model.get_sigma(time_grid[step])?;
            noisy.push(sigma > 0.0);
            let dx = if sigma > 0.0 {
                ou_spacing(sigma, config.kappa, dt)?
            } else {
                dxs[step] * (-config.kappa * dt).exp()
            };
            if dxs[step] > 0.0 && dx == 0.0 {
                return Err(Error::Validation("lost Hull-White state separation".into()));
            }
            dxs.push(dx);
        }
        let mut target_dfs = Vec::with_capacity(n + 1);
        for &time in time_grid {
            let target = discount_curve.df(time)?;
            if !target.is_finite()
                || target <= 0.0
                || (time == 0.0 && target.to_bits() != 1.0_f64.to_bits())
            {
                return Err(Error::Validation(format!(
                    "Hull-White calibration discount factor must be finite and positive at time {time}, got {target}"
                )));
            }
            target_dfs.push(target);
        }
        let source = discount_curve.source_snapshot()?;
        let provenance_bytes = source.len().saturating_add(size_of_val(mandatory_times));
        let (widths, node_count) =
            Self::checked_widths(&config, dts, &dxs, &noisy, provenance_bytes)?;
        let branch_count = node_count - widths[n];
        let mut alpha = vec![0.0; n];
        let mut branch_offsets = Vec::with_capacity(n + 1);
        let mut branches = Vec::with_capacity(branch_count);
        let mut node_dfs = Vec::with_capacity(branch_count);
        let mut state_offsets = Vec::with_capacity(n + 2);
        let mut state_prices: Vec<f64> = Vec::with_capacity(node_count);

        state_offsets.push(0);
        state_prices.push(1.0);
        let widest = widths.iter().copied().max().unwrap_or(1);
        let mut prices = Vec::with_capacity(widest);
        prices.push(ScaledFloat::new(1.0));
        let mut next = Vec::with_capacity(widest);
        state_offsets.push(1);

        for step in 0..n {
            let dt_i = dts[step];
            let dx_curr = dxs[step];
            let center_scale = if noisy[step] {
                dx_curr * (-config.kappa * dt_i).exp() / dxs[step + 1]
            } else {
                1.0
            };
            let width = widths[step];
            let j_min = -((width / 2) as i32);
            let next_width = widths[step + 1];
            let next_j_min = -((next_width / 2) as i32);

            let branch_start = branches.len();
            branch_offsets.push(branch_start);
            for idx in 0..width {
                let j = j_min + idx as i32;
                if !noisy[step] {
                    branches.push((idx, (0.0, 1.0, 0.0)));
                    continue;
                }
                let mean = f64::from(j) * center_scale;
                let k = mean.round();
                let b = mean - k;
                let m = 1.0 / 3.0 + b * b;
                let probs = Self::checked_probabilities((m + b) * 0.5, 1.0 - m, (m - b) * 0.5, j)?;
                let center = (k as i32 - next_j_min) as usize;
                if center == 0 || center + 1 >= next_width {
                    return Err(Error::Validation("invalid Hull-White branch center".into()));
                }
                branches.push((center, probs));
            }
            let target_df = target_dfs[step + 1];

            let df_start = node_dfs.len();
            let x = |idx: usize| f64::from(j_min + idx as i32) * dx_curr;
            let center =
                state_price::log_ratio(&prices, (0..width).map(|i| -x(i) * dt_i), target_df)?
                    / dt_i;
            if !center.is_finite() {
                return Err(Error::Validation("invalid Hull-White fitted shift".into()));
            }
            alpha[step] = center;
            for idx in 0..width {
                node_dfs.push(Compounding::Continuous.df_from_rate(center + x(idx), dt_i)?);
            }

            next.clear();
            next.resize(next_width, ScaledFloat::new(0.));
            advance(
                &prices,
                &mut next,
                &branches[branch_start..],
                &node_dfs[df_start..],
            );
            std::mem::swap(&mut prices, &mut next);
            state_offsets.push(state_offsets[step + 1] + next_width);
        }
        branch_offsets.push(branches.len());

        // Start again at the root. No provisional fitted mass enters the replay.
        prices.clear();
        prices.push(ScaledFloat::new(1.));
        let mut fit = TreeCalibrationResult::default();
        for step in 0..n {
            let row = branch_offsets[step]..branch_offsets[step + 1];
            next.clear();
            next.resize(widths[step + 1], ScaledFloat::new(0.));
            advance(&prices, &mut next, &branches[row.clone()], &node_dfs[row]);
            let model_df = state_price::mass(&next)?;
            for &p in &next {
                state_prices.push(p.to_f64()?);
            }
            std::mem::swap(&mut prices, &mut next);
            let target_df = target_dfs[step + 1];
            let error = ((model_df - target_df) / target_df).abs() * 10_000.0;
            if !error.is_finite() || error > config.curve_fit_tolerance_bp {
                return Err(Error::Validation(format!(
                    "Hull-White stored-state replay failed at step {step}: {error} bp"
                )));
            }
            if step == 0 || error > fit.max_error_bp {
                fit.max_error_bp = error;
                fit.max_error_step = step + 1;
            }
        }

        let mut affine_moments = Vec::with_capacity(n + 1);
        for &time in time_grid {
            affine_moments.push((
                model.state_variance(time)?,
                model.integral_covariance(0.0, time)?.checked_value()?,
            ));
        }

        Ok(Self {
            origin: discount_curve.base_date(),
            curve_id: discount_curve.id().clone(),
            source,
            mandatory_times: mandatory_times.to_vec(),
            target_dfs,
            fit: (n > 0).then_some(fit),
            config,
            grid,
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
        if !time_to_maturity.is_finite()
            || time_to_maturity < 0.0
            || (time_to_maturity == 0.0) != (config.steps == 0)
        {
            return Err(Error::Validation("Hull-White time_to_maturity and step count must be finite, nonnegative and zero together".into()));
        }
        if mandatory_times
            .iter()
            .any(|&t| !(0.0..=time_to_maturity).contains(&t))
        {
            return Err(Error::Validation(
                "Hull-White mandatory time is outside the horizon".into(),
            ));
        }
        if time_to_maturity == 0.0 {
            return Ok(vec![0.0]);
        }
        let knots = config.knots();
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

    // A symmetric level maps monotonically to symmetric central children.
    // An endpoint therefore determines
    // the entire next width, including the two outer branches.
    fn checked_widths(
        config: &HullWhiteTreeConfig,
        dts: &[f64],
        dxs: &[f64],
        noisy: &[bool],
        provenance_bytes: usize,
    ) -> Result<(Vec<usize>, usize)> {
        let mut widths = Vec::with_capacity(dts.len() + 1);
        widths.push(1_usize);
        let mut nodes = 1;
        let mut widest = 1;
        for (step, &dt) in dts.iter().enumerate() {
            let scale = if noisy[step] {
                dxs[step] * (-config.kappa * dt).exp() / dxs[step + 1]
            } else {
                1.0
            };
            let edge = ((widths[step] / 2) as f64 * scale).round().abs();
            // Check in floating point before any integer cast. This budget
            // bounds the center, both neighbors and their signed difference.
            if !edge.is_finite() || edge > ((MAX_NODES - 3) / 2) as f64 {
                return Err(Error::Validation(format!(
                    "Hull-White child center exceeds the tree node budget at step {step}"
                )));
            }
            let width = if noisy[step] {
                2 * edge as usize + 3
            } else {
                widths[step]
            };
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
        // arrays. Calibration needs targets and sigmas, rollback two wide rows and applied shifts.
        let levels = widths.len();
        let schedule_len = config.knots().len();
        let branches = nodes - widths[dts.len()];
        let bytes = (7 * levels + nodes + 2 * schedule_len + 3 * levels.max(widest))
            * size_of::<f64>()
            + 2 * widest * size_of::<ScaledFloat>()
            + (3 * levels + 1) * size_of::<usize>()
            + branches * (size_of::<NodeBranch>() + size_of::<f64>());
        let bytes = bytes.saturating_add(provenance_bytes);
        if bytes > MAX_WORKSPACE_BYTES {
            return Err(Error::Validation(format!(
                "Hull-White tree needs {bytes} bytes, exceeding the {MAX_WORKSPACE_BYTES} byte budget"
            )));
        }
        Ok((widths, nodes))
    }

    fn checked_probabilities(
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
        if (sum - 1.0).abs() > 8.0 * f64::EPSILON || p_up > 1.0 || p_mid > 1.0 || p_down > 1.0 {
            return Err(Error::Validation(
                "invalid Hull-White transition mass".into(),
            ));
        }
        Ok((p_up, p_mid, p_down))
    }

    /// Worst relative discount error and first attaining maturity. A terminal-only tree has no fit.
    pub fn calibration_result(&self) -> Option<&TreeCalibrationResult> {
        self.fit.as_ref()
    }

    /// Parameters and fit tolerance used to prepare this tree.
    pub fn config(&self) -> &HullWhiteTreeConfig {
        &self.config
    }

    /// Get number of time steps.
    pub fn num_steps(&self) -> usize {
        self.grid.get_num_steps()
    }

    /// Return the model time in years.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based grid level, including maturity.
    pub fn time_at_step(&self, step: usize) -> Result<f64> {
        self.grid.get_time(step)
    }

    /// Get the full time grid (year fractions from t=0), `num_steps() + 1`
    /// entries.
    pub fn time_grid(&self) -> &[f64] {
        self.grid.get_times()
    }

    /// Valuation date defining model time zero for the bound discount curve.
    pub fn get_origin(&self) -> finstack_quant_core::dates::Date {
        self.origin
    }

    /// Owner-required model times in their original order, including repeated events.
    pub fn mandatory_times(&self) -> &[f64] {
        &self.mandatory_times
    }

    /// Require the exact source and origin used for calibration.
    ///
    /// # Arguments
    ///
    /// * `discount_curve` - Projection discounts on the fitted model clock,
    ///   including the original source data beyond the lattice horizon.
    pub fn validate_curve_match(&self, discount_curve: &dyn Discounting) -> Result<()> {
        if discount_curve.base_date() != self.origin
            || discount_curve.id() != &self.curve_id
            || discount_curve.source_snapshot()? != self.source
        {
            return Err(Error::Validation(
                "prepared Hull-White model valuation date or curve content differs from the pricing request".into(),
            ));
        }
        Ok(())
    }

    /// Get the time step size of the interval `[t_step, t_{step+1}]`.
    ///
    /// # Arguments
    ///
    /// * `step` - Departing level, strictly before maturity.
    pub fn dt_at_step(&self, step: usize) -> Result<f64> {
        self.grid.get_dt(step)
    }

    /// Return the number of stored states at a level.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based grid level, including maturity.
    pub fn num_nodes(&self, step: usize) -> Result<usize> {
        self.widths
            .get(step)
            .copied()
            .ok_or_else(|| Error::Validation("invalid Hull-White step".into()))
    }

    /// Centered OU state in decimal annual rate units.
    ///
    /// # Arguments
    ///
    /// * `step` - Grid index including maturity.
    /// * `node_idx` - Stored position in ascending state order.
    pub fn centered_state(&self, step: usize, node_idx: usize) -> Result<f64> {
        let width = self.num_nodes(step)?;
        if node_idx >= width {
            return Err(Error::Validation("invalid Hull-White node".into()));
        }
        Ok((node_idx as f64 - (width / 2) as f64) * self.dxs[step])
    }

    /// Continuous annual decimal short rate for an outgoing interval.
    ///
    /// # Arguments
    ///
    /// * `step` - Departing level, strictly before maturity.
    /// * `node_idx` - Stored position in ascending state order.
    pub fn rate_at_node(&self, step: usize, node_idx: usize) -> Result<f64> {
        Ok(self.centered_state(step, node_idx)?
            + self
                .alpha
                .get(step)
                .ok_or_else(|| Error::Validation("terminal node has no outgoing rate".into()))?)
    }

    fn branch(&self, step: usize, node_idx: usize) -> Result<NodeBranch> {
        if step >= self.num_steps() || node_idx >= self.widths[step] {
            return Err(Error::Validation("invalid Hull-White parent".into()));
        }
        Ok(self.branches[self.branch_offsets[step] + node_idx])
    }

    /// Up, middle and down probabilities. A deterministic branch uses the middle child alone.
    ///
    /// # Arguments
    ///
    /// * `step` - Departing level, strictly before maturity.
    /// * `node_idx` - Stored position in ascending state order.
    pub fn probabilities(&self, step: usize, node_idx: usize) -> Result<(f64, f64, f64)> {
        Ok(self.branch(step, node_idx)?.1)
    }

    /// Index of the central child, or sole child for a deterministic step.
    ///
    /// # Arguments
    ///
    /// * `step` - Departing level, strictly before maturity.
    /// * `node_idx` - Stored position in ascending state order.
    pub fn branch_center(&self, step: usize, node_idx: usize) -> Result<usize> {
        Ok(self.branch(step, node_idx)?.0)
    }

    /// Price of a unit payment in a selected state.
    ///
    /// # Arguments
    ///
    /// * `step` - Payment level including maturity.
    /// * `node_idx` - Stored position in ascending state order.
    pub fn state_price(&self, step: usize, node_idx: usize) -> Result<f64> {
        if node_idx >= self.num_nodes(step)? {
            return Err(Error::Validation("invalid Hull-White node".into()));
        }
        Ok(self.state_prices[self.state_offsets[step] + node_idx])
    }

    /// Compute zero-coupon bond price P(t, T) at node (step, node_idx).
    ///
    /// The continuous affine projection uses the centered OU state x,
    /// loading B, state variance V and covariance J of the state with
    /// its time integral. The coefficients include every volatility segment.
    /// ```text
    /// log P(t,T) = log(D(T)/D(t)) - B(t,T) (x + J(t)) - B(t,T)^2 V(t) / 2
    /// ```
    ///
    /// # Arguments
    ///
    /// * `step` - Current time step
    /// * `node_idx` - Node index at current step
    /// * `maturity_time` - Bond maturity time T (year fraction from t=0)
    /// * `discount_curve` - Same discount source and clock used to fit this tree.
    ///
    /// # Errors
    ///
    /// Rejects mismatched sources, invalid nodes, nonfinite or earlier maturities,
    /// failed curve lookups and nonpositive or unrepresentable factors.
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
        let t = self.time_at_step(step)?;
        if maturity_time < t {
            return Err(Error::Validation(
                "Hull-White bond matures before the selected node".into(),
            ));
        }
        let x = (node_idx as f64 - (self.widths[step] / 2) as f64) * self.dxs[step];
        let kappa = self.config.kappa;

        let b = crate::rates::hull_white::hw_b(kappa, t, maturity_time)?;

        let p_0_t = discount_curve.df(t)?;
        let p_0_tt = discount_curve.df(maturity_time)?;
        if !p_0_t.is_finite() || p_0_t <= 0.0 || !p_0_tt.is_finite() || p_0_tt <= 0.0 {
            return Err(Error::Validation(
                "Hull-White node bonds require positive finite curve discounts".into(),
            ));
        }
        self.validate_curve_match(discount_curve)?;
        if p_0_t.to_bits() != self.target_dfs[step].to_bits() {
            return Err(Error::Validation(
                "Hull-White projection source differs from fitted curve".into(),
            ));
        }
        if maturity_time - t == 0.0 {
            return Ok(1.0);
        }
        let (state_variance, shift) = self.affine_moments[step];
        let var_term = 0.5 * state_variance * b * b;
        let value = (finstack_quant_core::math::stable_positive_log_ratio(p_0_tt, p_0_t)?
            - b * (x + shift)
            - var_term)
            .exp();
        if !value.is_finite() || value <= 0.0 {
            return Err(Error::Validation(
                "unrepresentable Hull-White node bond".into(),
            ));
        }
        Ok(value)
    }

    /// Price a European option on a unit zero-coupon bond at the final tree date.
    ///
    /// Exercise uses the continuous affine bond at each terminal state.
    /// Discounting to the origin uses the calibrated finite lattice. The
    /// result is expressed per unit face in the bond's currency.
    ///
    /// # Arguments
    ///
    /// * `maturity_time` - Bond payment time in model years from the tree
    ///   origin, on or after the last grid time.
    /// * `strike` - Finite nonnegative exercise price per unit face.
    /// * `option_type` - Call to buy the bond or put to sell it at exercise.
    /// * `smooth` - Apply the lattice kink correction at exercise when true.
    ///   False uses the pointwise intrinsic at each node.
    /// * `discount_curve` - Same discount source and clock used to fit the tree.
    ///
    /// # Errors
    ///
    /// Propagates invalid inputs, bond valuation and rollback errors. Kink
    /// correction can produce signed node values. Returns a computation error
    /// if the resulting option price at the root is negative.
    pub fn bond_option_price(
        &self,
        maturity_time: f64,
        strike: f64,
        option_type: OptionType,
        smooth: bool,
        discount_curve: &dyn Discounting,
    ) -> Result<f64> {
        validation::validate_f64_non_negative(strike, "Hull-White bond option strike")?;
        let expiry = self.num_steps();
        let nodes = self.num_nodes(expiry)?;
        let mut values = Vec::with_capacity(nodes);
        for node in 0..nodes {
            let bond = self.bond_price(expiry, node, maturity_time, discount_curve)?;
            values.push(if smooth {
                match option_type {
                    OptionType::Call => bond - strike,
                    OptionType::Put => strike - bond,
                }
            } else {
                option_type.intrinsic(bond, strike)
            });
        }
        if smooth {
            let exercise = std::mem::replace(&mut values, vec![0.; nodes]);
            crate::trees::kink_smoothing::smoothed_max(&mut values, &exercise);
        }
        let price = self.backward_induction(&values, |_, _, _| Ok(()))?;
        if price < 0.0 {
            return Err(Error::Computation(format!(
                "negative Hull-White bond option price {price} after lattice rollback (smoothing={smooth})"
            )));
        }
        Ok(price)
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
        self.backward_induction_with_spread(
            terminal_values,
            0.0,
            Compounding::Continuous,
            |step, values, _, observed| level_fn(step, values, observed),
        )
    }

    /// Discount each continuation once on the shifted interval rate.
    ///
    /// # Arguments
    ///
    /// * `terminal_values` - Finite terminal payoffs ordered by ascending centered state.
    /// * `oas_bp` - Signed option-adjusted spread in basis points.
    /// * `basis` - Continuous or periodic annual compounding of the original spread quote.
    /// * `level_fn` - Fallible per-level callback from last departure to root. Receives
    ///   the level index, mutable discounted continuation, per-node continuous decimal
    ///   shifts and optional capture records in the same state order.
    pub fn backward_induction_with_spread<F>(
        &self,
        terminal_values: &[f64],
        oas_bp: f64,
        basis: Compounding,
        mut level_fn: F,
    ) -> Result<f64>
    where
        F: FnMut(usize, &mut [f64], &[f64], Option<&mut [TreeNode]>) -> Result<()>,
    {
        let spread = tree_oas_rate(oas_bp, basis)?;
        let n = self.num_steps();

        let expected = self.widths[n];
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
        let mut shifts = vec![0.0; max_nodes];
        let mut capture = TreeRecorder::new("hull_white", n, |step| self.widths[step]);
        let node = |step, index| TreeNode {
            step,
            index,
            time: self.time_grid()[step],
            state_price: Some(self.state_prices[self.state_offsets[step] + index]),
            short_rate: (step < n).then(|| {
                self.alpha[step] + (index as f64 - (self.widths[step] / 2) as f64) * self.dxs[step]
            }),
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

            let dt = self.dt_at_step(step)?;
            let applied = |idx: usize, shift: f64| -> Result<f64> {
                if shift == 0.0 {
                    return Ok(step_dfs[idx]);
                }
                Compounding::Continuous.df_from_rate(self.rate_at_node(step, idx)? + shift, dt)
            };
            let shifts = &mut shifts[..num_nodes];
            for idx in 0..num_nodes {
                let (center, (p_up, p_mid, p_down)) = step_branches[idx];
                if spread != 0.0 {
                    shifts[idx] = tree_oas_shift(self.rate_at_node(step, idx)?, spread, basis)?;
                }
                let df = applied(idx, shifts[idx])?;
                out[idx] = if p_mid.to_bits() == 1.0_f64.to_bits() {
                    discounted_expectation(df, [(1.0, values[center])])?
                } else {
                    discounted_expectation(
                        df,
                        [
                            (p_up, values[center + 1]),
                            (p_mid, values[center]),
                            (p_down, values[center - 1]),
                        ],
                    )?
                };
            }
            if out.iter().any(|v| !v.is_finite()) {
                return Err(Error::Validation("Hull-White continuation overflow".into()));
            }
            let retained = capture.as_mut().filter(|r| r.includes(step));
            if let Some(rec) = retained {
                for (index, &continuation) in out.iter().enumerate() {
                    let (center, (up, mid, down)) = step_branches[index];
                    if up > 0.0 {
                        rec.edge(step, index, center + 1, up);
                    }
                    rec.edge(step, index, center, mid);
                    if down > 0.0 {
                        rec.edge(step, index, center - 1, down);
                    }
                    observed.push(TreeNode {
                        continuation: Some(continuation),
                        discount_factor: Some(applied(index, shifts[index])?),
                        ..node(step, index)
                    });
                }
                level_fn(step, out, shifts, Some(&mut observed))?;
                for (mut state, &value) in observed.drain(..).zip(out.iter()) {
                    state.value = Some(value);
                    rec.node(state);
                }
            } else {
                level_fn(step, out, shifts, None)?;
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
        let step = self.time_grid().partition_point(|&t| t < time);
        if time.is_finite() && self.time_grid().get(step) == Some(&time) {
            Ok(step)
        } else {
            Err(Error::Validation(format!(
                "Hull-White tree has no grid point at t={time}; pass a finite mandatory time to calibrate"
            )))
        }
    }
}

#[cfg(test)]
#[path = "tests/hull_white_tree.rs"]
mod tests;
