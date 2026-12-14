//! Core traits for Monte Carlo simulation and pricing.
//!
//! This module defines the fundamental abstractions that enable composable,
//! testable Monte Carlo simulation:
//!
//! - `RandomStream`: RNG abstraction with splittable streams
//! - `StochasticProcess`: SDE specification (drift, diffusion)
//! - `ProcessMetadata`: Captured-path metadata reported by a process
//! - `Discretization`: Time-stepping schemes
//! - `PathState`: State information at a point along a path
//! - `Payoff`: Payoff computation with currency safety
//!
//! Times are expressed as year fractions, and process-specific quantities such
//! as rates, dividend yields, and volatilities are generally quoted in decimals
//! rather than basis points unless a process module says otherwise.
//!
//! # Example
//!
//! The example below shows the most important interaction in this module:
//! a process maps raw state-vector entries into named [`state_keys`] so a payoff
//! can read them through [`PathState`] during `on_event`.
//!
//! ```rust
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::money::Money;
//! use finstack_quant_models::monte_carlo::traits::{
//!     state_keys, PathState, Payoff, StochasticProcess,
//! };
//!
//! struct SpotOnlyProcess;
//!
//! impl StochasticProcess for SpotOnlyProcess {
//!     fn dim(&self) -> usize { 1 }
//!
//!     fn drift(&self, _t: f64, _x: &[f64], out: &mut [f64]) {
//!         out[0] = 0.0;
//!     }
//!
//!     fn diffusion(&self, _t: f64, _x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
//!         out[0] = 0.0;
//!         Ok(())
//!     }
//!
//!     fn populate_path_state(&self, x: &[f64], state: &mut PathState) {
//!         state.set(state_keys::SPOT, x[0]);
//!     }
//! }
//!
//! #[derive(Clone, Default)]
//! struct IntrinsicValuePayoff {
//!     terminal_spot: f64,
//! }
//!
//! impl Payoff for IntrinsicValuePayoff {
//!     fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
//!         self.terminal_spot = state.spot().unwrap_or(0.0);
//!         Ok(())
//!     }
//!
//!     fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
//!         Money::new((self.terminal_spot - 100.0).max(0.0), currency)
//!     }
//!
//!     fn reset(&mut self) {
//!         self.terminal_spot = 0.0;
//!     }
//! }
//! ```

use super::paths::ProcessParams;
pub use super::payoff::observations::PayoffCapture;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use smallvec::SmallVec;

/// Random stream trait for generating random numbers.
///
/// Implementations must be cheap enough to clone for serial execution. Parallel
/// execution additionally requires deterministic stream splitting; each stream
/// is independent and can be split into substreams identified by a unique ID.
pub trait RandomStream: Clone + Send + Sync {
    /// Split this stream into a new independent substream.
    ///
    /// The `stream_id` should be unique across all substreams to ensure independence.
    /// This enables deterministic parallel execution where each path gets its own stream.
    ///
    /// Returns `None` when the underlying generator cannot be split into
    /// independent streams (e.g. Sobol quasi-random sequences). Callers should
    /// check [`RandomStream::supports_splitting`] before requesting per-path
    /// streams, and treat `None` as a validation error.
    fn split(&self, stream_id: u64) -> Option<Self>
    where
        Self: Sized;

    /// Fill a buffer with uniform random numbers in the open interval (0, 1).
    ///
    /// Implementations must never return exactly 0.0 or 1.0: consumers feed
    /// these values into inverse CDFs and logs, and antithetic sampling
    /// mirrors them as `1 − u`, so either boundary value would produce
    /// infinities. For `f64`, use at most 52 random bits in a centred mapping
    /// such as `(bits + 0.5)·2⁻⁵²` so its endpoints and their mirrors stay
    /// representable strictly inside the unit interval.
    ///
    /// # Arguments
    ///
    /// * `out` - Caller-owned buffer filled with uniforms whose values and
    ///   antithetic complements are strictly between zero and one.
    fn fill_u01(&mut self, out: &mut [f64]);

    /// Fill a buffer with standard normal random numbers N(0,1).
    ///
    /// Implementations may use Box-Muller, inverse CDF, or other transforms.
    ///
    /// # Arguments
    ///
    /// * `out` - Caller-owned standard normal buffer. Discard its contents on error.
    fn fill_std_normals(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()>;

    /// Generate a single uniform random number in the open interval (0, 1).
    fn next_u01(&mut self) -> f64 {
        let mut buf = [0.0];
        self.fill_u01(&mut buf);
        buf[0]
    }

    /// Generate a single standard normal random number.
    fn next_std_normal(&mut self) -> finstack_quant_core::Result<f64> {
        let mut buf = [0.0];
        self.fill_std_normals(&mut buf)?;
        Ok(buf[0])
    }

    /// Returns whether this RNG supports stream splitting for parallel execution.
    ///
    /// Returns `true` if `split(stream_id)` produces independent streams for any `stream_id`.
    /// Returns `false` for quasi-random sequences (e.g., Sobol) that cannot be meaningfully split.
    ///
    /// The MC engine checks this before enabling parallel mode.
    fn supports_splitting(&self) -> bool {
        true // Default: most PRNGs support splitting
    }
}

/// Standard named keys for values stored in [`PathState`].
pub mod state_keys {
    /// Spot price (equity/FX)
    pub const SPOT: &str = "spot";
    /// Stochastic volatility (Heston, etc.)
    pub const VARIANCE: &str = "variance";
    /// Short rate (Hull-White, etc.)
    pub const SHORT_RATE: &str = "short_rate";
}

/// Indexed state variable key for O(1) array access in the MC inner loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum StateKey {
    /// Spot price (equity/FX)
    Spot = 0,
    /// Stochastic variance (Heston, etc.)
    Variance = 1,
    /// Short rate (Hull-White, etc.)
    ShortRate = 2,
    /// Credit spread
    CreditSpread = 3,
    /// Pathwise money-market account `B(t) = exp(∫₀ᵗ r(s) ds)` (numeraire)
    BankAccount = 4,
    /// Full log-return variance integrated across the arriving Heston QE-M
    /// interval. Absent at time zero and for other discretizations.
    HestonIntegratedVariance = 5,
}

const STATE_ARRAY_LEN: usize = StateKey::HestonIntegratedVariance as usize + 1;

/// Resolve a string key to its fixed-slot `StateKey`, if it matches a known key.
fn resolve_key(key: &str) -> Option<StateKey> {
    match key {
        "spot" => Some(StateKey::Spot),
        "variance" => Some(StateKey::Variance),
        "short_rate" => Some(StateKey::ShortRate),
        "credit_spread" => Some(StateKey::CreditSpread),
        "bank_account" => Some(StateKey::BankAccount),
        "heston_integrated_variance" => Some(StateKey::HestonIntegratedVariance),
        _ => None,
    }
}

fn parse_indexed_spot_key(key: &str) -> Option<usize> {
    key.strip_prefix("spot_")?.parse::<usize>().ok()
}

#[derive(Debug, Clone, Default)]
struct PathStateExtras {
    indexed_spots: SmallVec<[Option<f64>; 4]>,
    dynamic: FxHashMap<&'static str, f64>,
}

/// State information for a point along a Monte Carlo path.
///
/// Uses a fixed-size array for known state keys (O(1) access) and stores rarer
/// dynamic/indexed state in an optional sidecar allocation.
#[derive(Debug, Clone)]
pub struct PathState {
    /// Time step index (0 = initial, N = final)
    pub step: usize,
    /// Time in years from valuation date
    pub time: f64,
    /// Fixed-slot storage for known state keys (indexed by `StateKey`)
    fixed: [f64; STATE_ARRAY_LEN],
    /// Bitmask tracking which fixed slots contain valid values
    fixed_set: u16,
    extras: Option<Box<PathStateExtras>>,
    uniform_random: f64,
}

impl PathState {
    fn extras(&self) -> Option<&PathStateExtras> {
        self.extras.as_deref()
    }

    fn extras_mut(&mut self) -> &mut PathStateExtras {
        self.extras
            .get_or_insert_with(|| Box::new(PathStateExtras::default()))
            .as_mut()
    }

    /// Create a new path state.
    #[inline]
    pub fn new(step: usize, time: f64) -> Self {
        Self {
            step,
            time,
            fixed: [0.0; STATE_ARRAY_LEN],
            fixed_set: 0,
            extras: None,
            uniform_random: 0.0,
        }
    }

    /// Reset this path state for reuse on a new path while retaining any
    /// allocated sidecar capacity (`indexed_spots`, `dynamic`).
    #[inline]
    pub(crate) fn reset(&mut self, step: usize, time: f64) {
        self.step = step;
        self.time = time;
        self.fixed_set = 0;
        self.uniform_random = 0.0;
        if let Some(extras) = self.extras.as_deref_mut() {
            extras.indexed_spots.clear();
            extras.dynamic.clear();
        }
    }

    /// Set a state variable by indexed key (fast path, no hashing).
    #[inline]
    pub fn set_key(&mut self, key: StateKey, value: f64) {
        let idx = key as usize;
        self.fixed[idx] = value;
        self.fixed_set |= 1 << idx;
    }

    /// Get a state variable by indexed key (fast path, no hashing).
    #[inline]
    pub fn get_key(&self, key: StateKey) -> Option<f64> {
        let idx = key as usize;
        if self.fixed_set & (1 << idx) != 0 {
            Some(self.fixed[idx])
        } else {
            None
        }
    }

    /// Set the uniform random value for this timestep.
    #[inline]
    pub fn set_uniform_random(&mut self, u: f64) {
        self.uniform_random = u;
    }

    /// Get the uniform random value for this timestep.
    #[inline]
    pub fn uniform_random(&self) -> f64 {
        self.uniform_random
    }

    /// Get a state variable by string key.
    /// Routes known keys to the fixed array; unknown keys to the dynamic FxHashMap.
    pub fn get(&self, key: &str) -> Option<f64> {
        if let Some(sk) = resolve_key(key) {
            self.get_key(sk)
        } else if let Some(index) = parse_indexed_spot_key(key) {
            self.extras()
                .and_then(|extras| extras.indexed_spots.get(index))
                .copied()
                .flatten()
        } else {
            self.extras()
                .and_then(|extras| extras.dynamic.get(key))
                .copied()
        }
    }

    /// Get a state variable with a default value.
    pub fn get_or(&self, key: &str, default: f64) -> f64 {
        self.get(key).unwrap_or(default)
    }

    /// Set a state variable by string key.
    /// Routes known keys to the fixed array; unknown keys to the dynamic FxHashMap.
    pub fn set(&mut self, key: &'static str, value: f64) {
        if let Some(sk) = resolve_key(key) {
            self.set_key(sk, value);
        } else if let Some(index) = parse_indexed_spot_key(key) {
            self.set_indexed_spot(index, value);
        } else {
            self.extras_mut().dynamic.insert(key, value);
        }
    }

    /// Set a multi-asset indexed spot without hashing a string key.
    #[inline]
    pub fn set_indexed_spot(&mut self, index: usize, value: f64) {
        let indexed_spots = &mut self.extras_mut().indexed_spots;
        if indexed_spots.len() <= index {
            indexed_spots.resize_with(index + 1, || None);
        }
        indexed_spots[index] = Some(value);
    }

    /// Overwrite contiguous indexed spots `0..values.len()` in one pass,
    /// avoiding repeated length checks and sidecar borrows.
    #[inline]
    pub(crate) fn set_indexed_spots(&mut self, values: &[f64]) {
        if values.is_empty() {
            return;
        }
        let indexed_spots = &mut self.extras_mut().indexed_spots;
        if indexed_spots.len() < values.len() {
            indexed_spots.resize_with(values.len(), || None);
        }
        for (slot, &v) in indexed_spots.iter_mut().zip(values.iter()) {
            *slot = Some(v);
        }
    }

    /// Update the path step index and elapsed model time together.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based simulation event index.
    /// * `time` - Elapsed model time in years from valuation.
    #[inline]
    pub fn set_step_time(&mut self, step: usize, time: f64) {
        self.step = step;
        self.time = time;
    }

    /// Get spot price (convenience method).
    #[inline]
    pub fn spot(&self) -> Option<f64> {
        self.get_key(StateKey::Spot)
    }

    /// Get variance (convenience method).
    #[inline]
    pub fn variance(&self) -> Option<f64> {
        self.get_key(StateKey::Variance)
    }
}

/// Stochastic process specification (SDE).
///
/// A stochastic process defines the drift and diffusion coefficients
/// for a system of SDEs:
///
/// ```text
/// dX_t = μ(t, X_t) dt + Σ(t, X_t) dW_t
/// ```
///
/// where μ is the drift vector and Σ is the diffusion matrix (or diagonal).
/// Implementers are responsible for documenting the economic meaning and units
/// of each state variable in their concrete process modules.
///
/// # Example
///
/// GBM for equity under risk-neutral measure:
///
/// ```text
/// dS_t = (r - q) S_t dt + σ S_t dW_t
/// ```
pub trait StochasticProcess: Send + Sync {
    /// Number of state variables.
    fn dim(&self) -> usize;

    /// Number of independent Brownian motions (may differ from dim).
    ///
    /// For example, Heston has dim=2 (S, v) but may have 2 correlated BMs.
    fn num_factors(&self) -> usize {
        self.dim()
    }

    /// Compute drift vector: μ(t, x).
    ///
    /// # Arguments
    ///
    /// * `t` - Time in years
    /// * `x` - Current state vector (length = dim)
    /// * `out` - Output drift vector (length = dim)
    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]);

    /// Compute diffusion matrix or diagonal: Σ(t, x).
    ///
    /// For diagonal diffusion, `out` contains the diagonal elements.
    /// For full matrix, `out` is row-major (or Cholesky factor).
    ///
    /// # Arguments
    ///
    /// * `t` - Time in years
    /// * `x` - Current state vector (length = dim)
    /// * `out` - Output diffusion vector/matrix
    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()>;

    /// Optional factor correlation matrix (`num_factors × num_factors`, row-major).
    ///
    /// When present, the engine treats the simulation shocks `z` as the output
    /// of `L · z_raw` where `L L^T` reconstructs this correlation matrix and
    /// `z_raw` are independent standard normals generated by the RNG. Any
    /// [`Discretization`] that applies correlation to the shocks itself (e.g.
    /// [`QeHeston`](crate::monte_carlo::discretization::qe_heston::QeHeston)) should return `true` from
    /// [`Discretization::applies_correlation_internally`]; the engine then
    /// skips its Cholesky transform and passes the raw independent shocks
    /// unchanged.
    ///
    /// # Returns
    ///
    /// `None` when the factors are structurally independent or the process
    /// uses a non-standard noise basis (e.g. fractional Brownian motion
    /// increments, factor loadings) that the engine cannot correlate via a
    /// standard Cholesky transform. Otherwise a symmetric positive-semidefinite
    /// matrix with unit diagonal in row-major order.
    ///
    /// The returned vector is consumed once per pricing invocation to build a
    /// Cholesky factor, so the allocation cost is amortised over the full
    /// simulation and is not on a hot path.
    fn factor_correlation(&self) -> Option<Vec<f64>> {
        None
    }

    /// Whether this process requires externally injected noise in some factor
    /// slots (e.g. Riemann-Liouville Volterra increments and driving normals
    /// for rough-volatility models).
    ///
    /// The generic [`crate::monte_carlo::engine::McEngine`] fills every factor slot with
    /// i.i.d. N(0,1) draws, which is silently wrong for such processes — the
    /// variance path would receive uncorrelated, unscaled noise with no
    /// error. `McEngine` rejects processes that return `true`; drive them
    /// through [`crate::monte_carlo::engine::simulate_path_fractional`] (or a
    /// dedicated pricer) instead.
    fn requires_injected_noise(&self) -> bool {
        false
    }

    /// Identifier of the dedicated discretization this process requires, if
    /// any.
    ///
    /// Some processes carry dynamics a generic scheme cannot see, such as
    /// discrete dividends ([`crate::monte_carlo::process::gbm_dividends::GbmWithDividends`]).
    /// Pairing them
    /// with generic Euler-style schemes type-checks but silently simulates
    /// only the diffusion, producing systematically wrong prices. Returning
    /// `Some(id)` here makes the engine reject any scheme whose
    /// [`Discretization::scheme_id`] differs from `id`.
    fn dedicated_scheme(&self) -> Option<&'static str> {
        None
    }

    /// Check all opening coordinates before drawing any innovations.
    ///
    /// # Arguments
    ///
    /// * `initial_state` - Raw coordinates in process order, including any
    ///   model-owned starting values inserted by the pricing adapter.
    fn validate_initial_state(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        if self.dim() == 0
            || initial_state.len() != self.dim()
            || initial_state.iter().any(|x| !x.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "initial_state must hold {} finite coordinates",
                self.dim()
            )));
        }
        self.validate_initial_domain(initial_state)
    }

    /// Apply process-specific bounds after shape and finiteness checks.
    ///
    /// # Arguments
    ///
    /// * `initial_state` - Finite opening vector in the process's native units.
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        let _ = initial_state;
        Ok(())
    }

    /// Validate that simulation intervals preserve the process's event boundaries.
    ///
    /// # Arguments
    ///
    /// * `time_grid` - Model times in years, starting at zero; processes with
    ///   fixing or coefficient discontinuities may require those times as nodes.
    ///
    /// # Errors
    ///
    /// Returns a validation error when a step crosses an event that the
    /// process's discretization cannot integrate within one interval.
    fn validate_time_grid(
        &self,
        time_grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        let _ = time_grid;
        Ok(())
    }

    /// Populate a [`PathState`] from the raw state vector.
    ///
    /// This is the bridge between process-specific storage and payoff logic.
    /// Implementations should map raw state-vector indices to stable semantic
    /// keys such as [`state_keys::SPOT`] or [`state_keys::SHORT_RATE`] so payoffs
    /// can read the values without knowing the process's raw layout. Override
    /// this method whenever the default equity-style mapping is not sufficient.
    ///
    /// Default mapping (suitable for GBM and Heston-like models):
    /// - `x[0]` => `SPOT`
    /// - `x[1]` => `VARIANCE` (if dim >= 2)
    #[inline]
    fn populate_path_state(&self, x: &[f64], state: &mut PathState) {
        // Use the indexed `set_key` fast path (array write + bitmask) rather than
        // the string-keyed `set`, which resolves the key through a per-call
        // `&str` match. This method runs once per step per path.
        if !x.is_empty() {
            state.set_key(StateKey::Spot, x[0]);
        }
        if x.len() >= 2 {
            state.set_key(StateKey::Variance, x[1]);
        }
    }
}

/// Captured-path metadata a process reports about itself.
///
/// Implementations return a [`ProcessParams`] snapshot that lets downstream
/// consumers of [`crate::capture::PathDataset`] interpret captured
/// paths outside the engine; plain pricing does not need it. The snapshot
/// should be stable enough for visualization, diagnostics, and serialization:
///
/// - `process_type` should identify the model family, such as `"GBM"` or `"Heston"`.
/// - `parameters` should use clear, documented keys such as `r`, `q`, `sigma`,
///   `kappa`, or `theta`.
/// - `factor_names` should describe the order of entries in captured state vectors.
/// - `correlation`, when present, should be a row-major square matrix aligned with
///   `factor_names`.
pub trait ProcessMetadata: Send + Sync {
    /// Return metadata describing the process configuration and state layout.
    fn metadata(&self) -> ProcessParams;
}

/// Marker for processes with **GBM-style proportional diffusion**: `σ(X) = σ_const · X`.
///
/// # Numerical contract (read carefully)
///
/// A correct implementation guarantees that the diffusion coefficient is
/// strictly proportional to the state variable in each dimension, so
/// `∂σ/∂X = σ/X` holds exactly. Under that contract the
/// [`crate::monte_carlo::discretization::milstein::Milstein`] correction term
/// `½ σ σ' (Z² − 1) Δt` reduces to its exact GBM form using `σ' ≈ σ/X`.
///
/// **Implementing this trait on a process where the diffusion is *not*
/// proportional silently corrupts every Milstein-discretised price you
/// produce** — Milstein degrades to Euler accuracy *and* applies an
/// incorrect Itô correction. The crate's `#![forbid(unsafe_code)]` posture
/// prevents this from being modelled as an `unsafe` trait, so the contract
/// is enforced by convention and code review:
///
/// - Only implement on processes whose `diffusion(t, x)` returns `σ_const ·
///   x[i]` for every state component `i` simulated by Milstein.
/// - Do **not** implement on CIR, OU, Heston variance, jump-diffusion, or
///   any stochastic-volatility variance state. None of these satisfy the
///   contract.
/// - When in doubt, omit the impl. `Milstein` is bounded on
///   `ProportionalDiffusion`, so omitting the impl yields a compile error
///   rather than a silently-biased run.
///
/// This trait is intentionally safe to **call** but dangerous to **implement**.
/// New impls must be reviewed against the proportional-diffusion contract.
pub trait ProportionalDiffusion: StochasticProcess {
    /// Optional monotonic instance identifier used by prepared discretizations
    /// to validate process identity in `O(1)` before reusing cached step tables.
    ///
    /// Returns `None` by default so custom external implementations never risk
    /// stale cross-process cache reuse.
    #[inline]
    fn cache_instance_id(&self) -> Option<u64> {
        None
    }
}

/// Indexed simulation interval passed to [`Discretization::step_at`].
///
/// Bundles the zero-based grid interval index with its left endpoint `t` and
/// width `dt` (both in model years) so prepared schemes can index their
/// precomputed tables in O(1) while verifying `(t, dt)` against the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepInterval {
    /// Zero-based interval index on the simulation time grid.
    pub index: usize,
    /// Left endpoint of the interval in years on the process clock.
    pub t: f64,
    /// Length of the interval in model years.
    pub dt: f64,
}

/// Time discretization scheme for SDEs.
///
/// A discretization scheme advances the state from time t to t + Δt
/// given random shocks.
///
/// # Example Schemes
///
/// - **Exact**: Analytical solution (GBM, OU)
/// - **Euler-Maruyama**: First-order explicit
/// - **Milstein**: Improved for diagonal diffusion
/// - **QE**: Quadratic-exponential for CIR/Heston variance
///
/// # Arguments to `step`
///
/// * `process` - The stochastic process
/// * `t` - Current time
/// * `dt` - Time step size
/// * `x` - Current state (updated in-place)
/// * `z` - Standard normal shocks (length = num_factors)
/// * `work` - Workspace buffer for intermediate calculations
pub trait Discretization<P: StochasticProcess + ?Sized>: Send + Sync {
    /// Advance one simulation interval and propagate model evaluation failures.
    ///
    /// # Arguments
    ///
    /// * `process` - Stochastic dynamics whose coefficients drive the step.
    /// * `t` - Left endpoint in years on the process clock.
    /// * `dt` - Length of the interval in model years.
    /// * `x` - Current state, overwritten with the next state on success.
    /// * `z` - Innovations in the scheme's documented factor order.
    /// * `work` - Per-path scratch and history of size [`Self::work_size`].
    fn step(
        &self,
        process: &P,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()>;

    /// Advance one indexed simulation interval on a prepared time grid.
    ///
    /// The engine calls this from its path loops so schemes that precompute
    /// per-step tables in [`Self::prepare`] (such as time-varying drift or
    /// non-uniform step constants) can index directly in O(1) without searching
    /// by `t`. Implementations must verify that the cached entry matches
    /// `(interval.t, interval.dt)` and fall back to [`Self::step`] otherwise.
    ///
    /// # Arguments
    ///
    /// * `interval` - Zero-based grid step index together with left endpoint
    ///   `t` and interval length `dt` in model years.
    /// * `process` - Stochastic dynamics whose coefficients drive the step.
    /// * `x` - Current state, overwritten with the next state on success.
    /// * `z` - Innovations in the scheme's documented factor order.
    /// * `work` - Per-path scratch and history of size [`Self::work_size`].
    #[inline]
    fn step_at(
        &self,
        interval: StepInterval,
        process: &P,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        self.step(process, interval.t, interval.dt, x, z, work)
    }

    /// Advance one interval and publish any scheme-specific cell quantities.
    ///
    /// Schemes without extra outputs use [`Self::step_at`]. The engine then
    /// projects the endpoint through [`StochasticProcess::populate_path_state`]
    /// without discarding the cell outputs.
    ///
    /// # Arguments
    ///
    /// * `interval` - Grid index, left endpoint and interval width in model years.
    /// * `process` - Stochastic dynamics whose coefficients drive the step.
    /// * `x` - Raw process state, overwritten with the next endpoint on success.
    /// * `z` - Innovations in the scheme's factor order.
    /// * `work` - Per-path scratch and history of size [`Self::work_size`].
    /// * `node` - Fresh receiving node for quantities computed during this
    ///   interval. Discard it if stepping fails.
    #[inline]
    fn step_at_with_state(
        &self,
        interval: StepInterval,
        process: &P,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
        node: &mut PathState,
    ) -> finstack_quant_core::Result<()> {
        let _ = node;
        self.step_at(interval, process, x, z, work)
    }

    /// Precompute per-run constants that depend on the process and the time
    /// grid but not on the simulated path.
    ///
    /// The engine calls this exactly once, on a private owned copy of the
    /// scheme, before the path loop; the prepared copy is then shared read-only
    /// across every path and every parallel chunk. Schemes whose [`Self::step`]
    /// recomputes `dt`-dependent transcendentals (e.g. `exp(-κΔt)` in exact
    /// rate or QE variance schemes) override this to hoist that work out of the
    /// per-step hot path.
    ///
    /// Implementations **must** stay correct when `step` later sees a `dt` that
    /// differs from any cached value (non-uniform grids): treat the cache as a
    /// fast path guarded by an exact `dt` match and fall back to direct
    /// computation otherwise, so results remain bit-identical regardless of
    /// whether `prepare` ran. The default is a no-op.
    fn prepare(
        &mut self,
        _process: &P,
        _time_grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) {
    }

    /// Workspace size required for intermediate calculations.
    fn work_size(&self, process: &P) -> usize {
        process.dim()
    }

    /// Whether this scheme applies the process's factor correlation itself.
    ///
    /// When `true`, the engine skips its own Cholesky transform of the shock
    /// vector and passes independent standard normals (or the scheme's
    /// expected non-standard driver) directly to [`Self::step`]. Schemes that
    /// encode correlation inside their update (e.g. the QE scheme for Heston
    /// which uses `ρ` in the conditional log-spot update, or fBM-based rough
    /// schemes) must return `true`.
    ///
    /// Returns `false` by default, which lets the engine build a Cholesky
    /// factor from [`StochasticProcess::factor_correlation`] and apply it to the
    /// raw shocks before each `step` call.
    fn applies_correlation_internally(&self) -> bool {
        false
    }

    /// Identifier used to satisfy a process's
    /// [`StochasticProcess::dedicated_scheme`] requirement.
    ///
    /// Generic schemes keep the default `"generic"`. A scheme written for a
    /// specific process (e.g. `ExactGbmWithDividends`) overrides
    /// this with a stable name so the engine can verify the pairing.
    fn scheme_id(&self) -> &'static str {
        "generic"
    }

    /// Validate the grid and all inputs required by a precomputed scheme.
    ///
    /// # Arguments
    ///
    /// * `process` - Dynamics whose parameters must match any stored weights.
    /// * `grid` - Exact model-year knots used by the path loop.
    fn validate_grid(
        &self,
        process: &P,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        let _ = (process, grid);
        Ok(())
    }

    /// Required external increment and coupled Brownian slots, if this
    /// scheme uses both. Single-driver custom schemes need no extra slot.
    fn coupled_noise_slots(&self) -> Option<(usize, usize)> {
        None
    }
}

/// Payoff computation with currency safety.
///
/// Payoffs accumulate path information via `on_event` calls and
/// return a final `Money` value. This ensures all results carry
/// explicit currency information. The engine calls `reset()` before each path
/// and then invokes `on_event()` at the initial state and after every time step.
///
/// # Event Order
///
/// For each simulated path, the engine calls methods in this order:
///
/// 1. [`Payoff::reset`] to clear state from the previous path.
/// 2. [`Payoff::on_event`] at the initial state and after every time step.
/// 3. [`Payoff::value`] once, after the terminal event.
///
/// Implementations should treat [`Payoff::value`] as an undiscounted payoff.
/// The generic [`crate::monte_carlo::engine::McEngine`] applies the caller-supplied
/// discount factor outside the payoff.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_models::monte_carlo::traits::{state_keys, PathState, Payoff};
///
/// #[derive(Clone)]
/// struct TerminalCall {
///     strike: f64,
///     terminal_spot: f64,
/// }
///
/// impl TerminalCall {
///     fn new(strike: f64) -> Self {
///         Self {
///             strike,
///             terminal_spot: 0.0,
///         }
///     }
/// }
///
/// impl Payoff for TerminalCall {
///     fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
///         if let Some(spot) = state.get(state_keys::SPOT) {
///             self.terminal_spot = spot;
///         }
///         Ok(())
///     }
///
///     fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
///         Money::new((self.terminal_spot - self.strike).max(0.0), currency)
///     }
///
///     fn reset(&mut self) {
///         self.terminal_spot = 0.0;
///     }
/// }
///
/// let mut payoff = TerminalCall::new(100.0);
/// let mut state = PathState::new(1, 1.0);
/// state.set(state_keys::SPOT, 112.0);
///
/// payoff.reset();
/// payoff.on_event(&mut state).expect("valid payoff state");
///
/// assert_eq!(payoff.value(Currency::USD).expect("valid payoff").amount(), 12.0);
/// ```
pub trait Payoff: Send + Sync + Clone {
    /// Whether GBM likelihood-ratio delta and vega need no explicit payoff derivative.
    ///
    /// Return `true` only when the payoff, conditional on post-zero simulated
    /// spots, is independent of the initial spot and volatility. Time-zero
    /// fixings and extrema depend explicitly on initial spot; continuous
    /// barrier bridge corrections depend explicitly on volatility. Those
    /// payoffs require a pathwise derivative or common-random-number bumps.
    /// Unknown custom payoffs remain unsupported unless they opt in.
    fn supports_lrm_greeks(&self) -> bool {
        false
    }

    /// Process one path event such as a fixing, barrier check, or cashflow date.
    ///
    /// The engine passes a mutable [`PathState`]. Payoffs should read named state
    /// variables from the state rather than assuming a raw process vector
    /// layout. Missing or invalid required state must be returned as an error.
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()>;

    /// Calendar dates aligned with the simulation knots, including the origin,
    /// with `None` for numerical substeps or ambiguous dates. An empty slice
    /// preserves the numeric model clock alone.
    fn observation_dates(&self) -> &[Option<time::Date>] {
        &[]
    }

    /// Last economically live simulation knot, inclusive, after early
    /// redemption. A missing step keeps the full grid. This affects only
    /// observation storage and never the simulated random stream.
    fn economic_end(&self) -> Option<usize> {
        None
    }

    /// Project economic events and cashflows after each observation, including the origin.
    ///
    /// This read-only projection must neither settle the payoff nor consume random draws.
    /// Projection errors invalidate diagnostics while letting the valuation complete.
    ///
    /// # Arguments
    ///
    /// * `state` - Observed state at the current simulation knot, in model units.
    /// * `currency` - ISO currency used to label signed payment amounts.
    /// * `path` - Selected trajectory to which events and payments are appended in order.
    fn capture(
        &self,
        state: &PathState,
        currency: Currency,
        path: &mut PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        let _ = (state, currency, path);
        Ok(())
    }

    /// Record final payments from an already evaluated settlement, when applicable.
    ///
    /// # Arguments
    ///
    /// * `step` - Final observation index on the simulation grid.
    /// * `time` - Final observation time in years from the model origin.
    /// * `amount` - Undiscounted settlement in the price currency.
    /// * `path` - Selected trajectory receiving the payment detail in emission order.
    fn capture_settlement(
        &self,
        step: usize,
        time: f64,
        amount: Money,
        path: &mut PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        let _ = (step, time, amount, path);
        Ok(())
    }

    /// Compute final payoff value in the specified currency (undiscounted).
    ///
    /// The returned [`Money`] is in payoff-date units. The generic engine
    /// multiplies it by the run-level `discount_factor` after this method
    /// returns.
    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money>;

    /// Compute the scalar `f64` amount of the undiscounted final payoff in the
    /// specified currency, bit-identical to `self.value(currency)?.amount()`.
    ///
    /// The engine calls this from per-path accumulation loops so built-in
    /// payoffs can validate finiteness and domain bounds without paying a
    /// `f64 -> Decimal -> f64` round-trip on every path. Custom payoffs inherit
    /// the default delegation to [`Self::value`].
    ///
    /// # Arguments
    ///
    /// * `currency` - ISO-4217 currency in which the undiscounted payoff is
    ///   denominated and validated before extracting its scalar `f64` amount.
    ///
    /// # Errors
    ///
    /// Propagates the same validation or conversion errors that [`Self::value`]
    /// would return (for example non-finite or out-of-range payoff amounts).
    #[inline]
    fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> {
        settlement_amount(self.value(currency)?, currency)
    }

    /// Reset all path-local state before simulating the next path.
    ///
    /// Implementations must clear terminal fixings, barrier flags, accumulated
    /// averages, random thresholds, and any other state that should not leak
    /// between paths.
    fn reset(&mut self);

    /// Whether this payoff consumes the per-step uniform random draw exposed via
    /// [`PathState::uniform_random`] (e.g. the Brownian-bridge barrier
    /// correction).
    ///
    /// Returns `false` by default. The engine only draws the per-step uniform
    /// when this is `true`, so the common case (European/Asian/lookback/basket
    /// payoffs that never read it) avoids ~one RNG draw per step per path. Note
    /// that enabling/disabling this changes a payoff's RNG stream, so the value
    /// is part of a payoff's reproducibility contract.
    fn needs_uniform_random(&self) -> bool {
        false
    }

    /// Whether this node requires an independent uniform innovation.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based index on the fixed event grid, including the origin.
    fn needs_uniform_at(&self, step: usize) -> bool {
        let _ = step;
        self.needs_uniform_random()
    }

    /// An optional read-only diagnostic after a nonterminal event.
    /// The engine stores the completed settlement at the last node.
    ///
    /// # Arguments
    ///
    /// * `currency` - Settlement currency of the undiscounted amount.
    fn snapshot(&self, currency: Currency) -> finstack_quant_core::Result<Option<f64>> {
        let _ = currency;
        Ok(None)
    }

    /// Exact model-year knots required by a dated schedule, in contractual
    /// order. Tied observations can share one stored knot.
    fn event_times(&self) -> &[f64] {
        &[]
    }

    /// Require every scheduled event to have a receiving node before draws.
    ///
    /// # Arguments
    ///
    /// * `grid` - Stored model-year times, including the origin at step zero.
    fn validate_events(
        &self,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        if let Some(step) = self.max_event_step()
            && step > grid.num_steps()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "payoff expects an event at step {step} but the time grid has only {} steps",
                grid.num_steps()
            )));
        }
        for &event in self.event_times() {
            if grid
                .times()
                .binary_search_by(|t| t.total_cmp(&event))
                .is_err()
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "payoff observation at {event} years requires an exact grid knot"
                )));
            }
        }
        Ok(())
    }

    /// The largest grid step at which this payoff expects an event, if known.
    ///
    /// The engine validates that the time grid has at least this many steps
    /// before simulating. Without this check, a maturity or fixing step
    /// beyond the grid silently never fires: a European payoff keeps its
    /// 0.0 terminal spot and an Asian average quietly shrinks — both produce
    /// systematically wrong prices with no diagnostic.
    ///
    /// Return `None` (the default) when the payoff has no fixed event
    /// schedule.
    fn max_event_step(&self) -> Option<usize> {
        None
    }
}

/// Extract an undiscounted amount only after checking its settlement currency.
pub(crate) fn settlement_amount(
    value: Money,
    currency: Currency,
) -> finstack_quant_core::Result<f64> {
    if value.currency() != currency {
        return Err(finstack_quant_core::Error::CurrencyMismatch {
            expected: currency,
            actual: value.currency(),
        });
    }
    Ok(value.amount())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_path_state_creation() {
        let state = PathState::new(5, 0.5);
        assert_eq!(state.step, 5);
        assert_eq!(state.time, 0.5);
        assert_eq!(state.get("step"), None);
        assert_eq!(state.get("time"), None);
    }

    #[test]
    fn test_path_state_lookup() {
        let mut state = PathState::new(0, 0.0);
        state.set(state_keys::SPOT, 100.0);
        state.set(state_keys::VARIANCE, 0.04);
        state.set_indexed_spot(1, 120.0);

        assert_eq!(state.spot(), Some(100.0));
        assert_eq!(state.variance(), Some(0.04));
        assert_eq!(state.get("spot_1"), Some(120.0));
        assert_eq!(state.get("nonexistent"), None);
        assert_eq!(state.get_or("nonexistent", 42.0), 42.0);
    }

    #[test]
    fn indexed_spots_have_no_inline_limit() {
        let mut state = PathState::new(0, 0.0);
        for index in [0, 127, 128, 2048] {
            state.set_indexed_spot(index, index as f64);
            assert_eq!(state.get(&format!("spot_{index}")), Some(index as f64));
        }
        state.set_step_time(7, 0.75);
        assert_eq!(state.step, 7);
        assert_eq!(state.time, 0.75);
    }

    #[test]
    fn path_state_reset_clears_fixed_indexed_and_dynamic_while_retaining_capacity() {
        let mut state = PathState::new(5, 0.5);
        state.set_key(StateKey::Spot, 105.0);
        state.set_key(StateKey::Variance, 0.04);
        state.set_uniform_random(0.73);
        state.set_indexed_spots(&[10.0, 20.0, 30.0, 40.0, 50.0]);
        state.set("custom_key", 99.0);

        let extras_ptr_before = state
            .extras
            .as_deref()
            .expect("extras allocated")
            .indexed_spots
            .as_ptr();
        let indexed_cap_before = state
            .extras
            .as_deref()
            .expect("extras allocated")
            .indexed_spots
            .capacity();

        state.reset(0, 0.0);
        assert_eq!(state.step, 0);
        assert_eq!(state.time, 0.0);
        assert_eq!(state.spot(), None);
        assert_eq!(state.variance(), None);
        assert_eq!(state.uniform_random(), 0.0);
        assert_eq!(state.get("spot_0"), None);
        assert_eq!(state.get("spot_4"), None);
        assert_eq!(state.get("custom_key"), None);

        // Sidecar Box and heap buffer capacity are retained for zero-alloc reuse.
        let extras = state.extras.as_deref().expect("extras retained");
        assert_eq!(extras.indexed_spots.as_ptr(), extras_ptr_before);
        assert_eq!(extras.indexed_spots.capacity(), indexed_cap_before);

        // Overwrite with fewer spots after reset: higher slots must remain None.
        state.set_indexed_spots(&[1.0, 2.0]);
        assert_eq!(state.get("spot_0"), Some(1.0));
        assert_eq!(state.get("spot_1"), Some(2.0));
        assert_eq!(state.get("spot_2"), None);
    }

    #[test]
    fn path_state_set_indexed_spots_empty_slice_does_not_allocate_extras() {
        let mut fresh = PathState::new(0, 0.0);
        fresh.set_indexed_spots(&[]);
        assert!(fresh.extras.is_none());
    }
}
