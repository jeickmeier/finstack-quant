//! LIBOR Market Model (LMM/BGM) with displaced diffusion.
//!
//! The LMM models the joint evolution of N forward rates under the terminal
//! measure, enabling consistent pricing of exotic rate derivatives such as
//! Bermudan swaptions. This implementation supports 2–3 factor dynamics with
//! piecewise-constant instantaneous volatilities and displacement shifts for
//! negative-rate environments.
//!
//! # Stochastic Differential Equation
//!
//! Under the terminal measure $T_N$:
//!
//! ```text
//! dF_i(t) = μ_i(t, F) dt + (F_i(t) + d_i) Σ_k λ_{i,k}(t) dW_k(t)
//! ```
//!
//! where:
//! - `F_i(t)` = i-th SOFR forward rate for period `[T_i, T_{i+1}]`
//! - `d_i` = displacement (shift) for negative-rate support
//! - `λ_{i,k}(t)` = factor loading of forward i on Brownian motion k
//! - `μ_i` = drift correction under terminal measure
//!
//! # Drift Under Terminal Measure
//!
//! ```text
//! μ_i(t, F) = -Σ_{j=i+1}^{N-1} [τ_j (F_j + d_j) / (1 + τ_j F_j)] ρ_{ij} σ_i σ_j
//! ```
//!
//! where `ρ_{ij} = λ_i · λ_j` and `σ_i = |λ_i|`.
//!
//! # References
//!
//! - Brace, Gatarek, Musiela (1997). "The Market Model of Interest Rate
//!   Dynamics." *Mathematical Finance*, 7(2), 127-155.
//! - Glasserman (2003). *Monte Carlo Methods in Financial Engineering*,
//!   Ch. 7, Springer. `docs/REFERENCES.md#glasserman-2004-monte-carlo`
//! - Rebonato (2002). *Modern Pricing of Interest-Rate Derivatives*,
//!   Ch. 8-9, Princeton University Press. `docs/REFERENCES.md#rebonato-2004-volatility-correlation`
//! - Andersen & Piterbarg (2010). *Interest Rate Modeling*, Vol. 2,
//!   Ch. 15-16, Atlantic Financial Press. `docs/REFERENCES.md#andersen-piterbarg-interest-rate-modeling`

use super::super::paths::ProcessParams;
use super::super::traits::StochasticProcess;
use crate::monte_carlo::traits::ProcessMetadata;

/// Maximum number of LMM factors supported.
const MAX_FACTORS: usize = 3;

/// Safe nonzero magnitude band `[1e-90, 1e90]` for O(N·K) reverse factor-tail
/// contraction. Any nonzero weight `w_j` or factor loading `λ_{j,k}` outside
/// this band (including subnormals, `NaN`, or `±∞`) triggers the exact
/// pairwise fallback so neither intermediate overflow nor underflow can alter
/// the terminal-measure drift.
const MIN_SAFE_CONTRACTION_MAG: f64 = 1e-90;
const MAX_SAFE_CONTRACTION_MAG: f64 = 1e90;

#[inline]
fn is_safe_contraction_magnitude(v: f64) -> bool {
    let a = v.abs();
    a == 0.0 || (MIN_SAFE_CONTRACTION_MAG..=MAX_SAFE_CONTRACTION_MAG).contains(&a)
}

/// Parameters for the LMM/BGM model.
///
/// Encapsulates all static configuration needed to evolve forward rates:
/// tenor schedule, displacements, piecewise-constant factor loadings, and
/// initial forward rates.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LmmParams {
    /// Number of forward rates (N).
    pub num_forwards: usize,
    /// Number of Brownian factors (2 or 3).
    pub num_factors: usize,
    /// Tenor dates T_0, T_1, ..., T_N (N+1 dates, year fractions).
    pub tenors: Vec<f64>,
    /// Accrual factors τ_i = T_{i+1} − T_i (length N).
    pub accrual_factors: Vec<f64>,
    /// Displacement per forward for negative-rate support (length N).
    pub displacements: Vec<f64>,
    /// Piecewise-constant vol breakpoints (ascending, length M).
    pub vol_times: Vec<f64>,
    /// Factor loadings λ_{i,k}(t) per forward, per time period.
    ///
    /// Outer: M+1 time periods.
    /// Inner: N forwards, each with up to 3 factor loadings.
    pub vol_values: Vec<Vec<[f64; MAX_FACTORS]>>,
    /// Initial forward rates F_i(0) from the curve (length N).
    pub initial_forwards: Vec<f64>,
}

impl LmmParams {
    /// Validate LMM parameters assembled as a single cohesive configuration.
    ///
    /// # Errors
    ///
    /// Returns an error if dimensions are inconsistent, factor count is out of
    /// range, or any input is non-finite.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let Self {
            num_forwards,
            num_factors,
            tenors,
            accrual_factors,
            displacements,
            vol_times,
            vol_values,
            initial_forwards,
        } = self;
        let (num_forwards, num_factors) = (*num_forwards, *num_factors);
        if num_forwards == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "LMM requires at least one forward rate".to_string(),
            ));
        }
        if !(2..=MAX_FACTORS).contains(&num_factors) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LMM supports 2-{MAX_FACTORS} factors, got {num_factors}"
            )));
        }
        if tenors.len() != num_forwards + 1 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "tenors length must be num_forwards+1 ({}), got {}",
                num_forwards + 1,
                tenors.len()
            )));
        }
        if accrual_factors.len() != num_forwards {
            return Err(finstack_quant_core::Error::Validation(format!(
                "accrual_factors length must be {num_forwards}, got {}",
                accrual_factors.len()
            )));
        }
        if displacements.len() != num_forwards {
            return Err(finstack_quant_core::Error::Validation(format!(
                "displacements length must be {num_forwards}, got {}",
                displacements.len()
            )));
        }
        if initial_forwards.len() != num_forwards {
            return Err(finstack_quant_core::Error::Validation(format!(
                "initial_forwards length must be {num_forwards}, got {}",
                initial_forwards.len()
            )));
        }
        let num_periods = vol_times.len() + 1;
        if vol_values.len() != num_periods {
            return Err(finstack_quant_core::Error::Validation(format!(
                "vol_values length must be {} (vol_times.len()+1), got {}",
                num_periods,
                vol_values.len()
            )));
        }
        for (p, period) in vol_values.iter().enumerate() {
            if period.len() != num_forwards {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "vol_values[{p}] length must be {num_forwards}, got {}",
                    period.len()
                )));
            }
        }
        // Validate finite values
        for (i, t) in tenors.iter().enumerate() {
            if !t.is_finite() || *t < 0.0 || (i > 0 && *t <= tenors[i - 1]) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "tenors must be finite and strictly increasing, issue at index {i}"
                )));
            }
        }
        for (i, tau) in accrual_factors.iter().enumerate() {
            if !tau.is_finite() || *tau <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "accrual_factors[{i}] must be positive and finite, got {tau}"
                )));
            }
        }
        for (i, &time) in vol_times.iter().enumerate() {
            if !time.is_finite() || time < 0.0 || (i > 0 && time <= vol_times[i - 1]) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "LMM volatility knots must be finite, non-negative and strictly increasing, issue at index {i}"
                )));
            }
        }
        for i in 0..num_forwards {
            let forward = initial_forwards[i];
            let displacement = displacements[i];
            if !forward.is_finite()
                || !displacement.is_finite()
                || !((forward + displacement).is_finite() && forward + displacement > 0.0)
                || !((1.0 + accrual_factors[i] * forward).is_finite()
                    && 1.0 + accrual_factors[i] * forward > 0.0)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "LMM forward {i} must have finite inputs, positive displaced level and positive accrual discount denominator"
                )));
            }
        }
        if vol_values
            .iter()
            .flatten()
            .flatten()
            .any(|value| !value.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(
                "LMM factor loadings must be finite".to_string(),
            ));
        }

        Ok(())
    }

    /// Return the vol period index for time t.
    #[inline]
    pub(crate) fn vol_period(&self, t: f64) -> usize {
        if self.vol_times.is_empty() {
            return 0;
        }
        match self
            .vol_times
            .binary_search_by(|v| v.partial_cmp(&t).unwrap_or(std::cmp::Ordering::Equal))
        {
            Ok(i) => i + 1, // t exactly matches a breakpoint → next period
            Err(i) => i,    // t falls before breakpoint i
        }
    }

    /// Return factor loadings for forward `i` at time `t`.
    #[cfg(test)]
    #[inline]
    pub(crate) fn factor_loadings(&self, i: usize, t: f64) -> &[f64; MAX_FACTORS] {
        let p = self.vol_period(t);
        &self.vol_values[p][i]
    }
}

/// LMM/BGM stochastic process with displaced diffusion.
///
/// State vector: `[F_0, F_1, ..., F_{N-1}]` — the N forward rates.
///
/// The process uses the terminal measure (`T_N`) numeraire convention.
/// [`populate_path_state`](StochasticProcess::populate_path_state) stores
/// each forward rate as `indexed_spot(i)` and additionally stores, under
/// `"lmm_numeraire"`, the product `Π_{j ≥ first_period} 1/(1 + τ_j F_j)` —
/// i.e. `P(t, T_N) / P(t, T_{first_period})`, **not** `P(t, T_N)` itself:
/// the stub discount over `[t, T_{first_period})` is omitted (and nothing
/// divides by `P(0, T_N)`). Consumers must either evaluate only at tenor
/// dates where the stub is empty, or — like the Bermudan LSMC pricer —
/// form ratios in which the common `T_{first_period}` reference cancels.
/// A forward fixing exactly at `t` enters this discount product but is frozen
/// for subsequent evolution. Simulation grids must include all fixing dates
/// and volatility knots within the simulation horizon.
#[derive(Debug, Clone)]
pub struct LmmProcess {
    /// Model parameters.
    params: LmmParams,
}

impl LmmProcess {
    /// Create a new LMM process from validated parameters.
    pub fn new(params: LmmParams) -> Self {
        Self { params }
    }

    /// Access the underlying parameters.
    pub fn params(&self) -> &LmmParams {
        &self.params
    }

    /// Return index of the first alive forward at time `t`.
    ///
    /// Forward `i` is alive for evolution only if `T_i > t`.
    #[inline]
    pub(crate) fn first_alive(&self, t: f64) -> usize {
        self.params.tenors[..self.params.num_forwards].partition_point(|&v| v <= t)
    }

    /// First accrual period in the terminal-numeraire ratio. Unlike evolution,
    /// the product includes the forward that has just fixed at this instant.
    fn first_numeraire_period(&self, t: f64) -> usize {
        self.params.tenors[..self.params.num_forwards].partition_point(|&v| v < t)
    }

    /// Validate that coefficients and evolution eligibility are constant inside
    /// `[t, t + dt]` and return `(first_alive, vol_period)` in a single pass.
    #[inline]
    pub(crate) fn aligned_step_regime(&self, t: f64, dt: f64) -> Option<(usize, usize)> {
        let end = t + dt;
        let tolerance = 32.0 * f64::EPSILON * end.abs().max(t.abs()).max(1.0);
        let vol_period = if self.params.vol_times.is_empty() {
            0
        } else {
            let idx = self.params.vol_times.partition_point(|&knot| knot <= t);
            if !self
                .params
                .vol_times
                .get(idx)
                .is_none_or(|&knot| knot >= end - tolerance)
            {
                return None;
            }
            idx
        };
        let fixings = &self.params.tenors[..self.params.num_forwards];
        let first_alive = fixings.partition_point(|&knot| knot <= t);
        if !fixings
            .get(first_alive)
            .is_none_or(|&knot| knot >= end - tolerance)
        {
            return None;
        }
        Some((first_alive, vol_period))
    }

    /// Whether coefficients and evolution eligibility are constant inside a
    /// step. Only roundoff in reconstructing the step's end from `t+dt` is
    /// allowed; the start must use the exact coefficient regime at `t`.
    #[cfg(test)]
    pub(crate) fn step_is_aligned(&self, t: f64, dt: f64) -> bool {
        self.aligned_step_regime(t, dt).is_some()
    }

    /// Exact O(N²) pairwise proportional drift fallback for extreme scales
    /// (overflow, underflow, subnormal, or non-finite intermediates).
    #[cold]
    #[inline(never)]
    fn compute_drift_rates_pairwise(
        &self,
        first: usize,
        loadings: &[[f64; MAX_FACTORS]],
        x: &[f64],
        out: &mut [f64],
    ) {
        let n = self.params.num_forwards;
        let nf = self.params.num_factors.min(MAX_FACTORS);
        let accruals = &self.params.accrual_factors;
        let displacements = &self.params.displacements;

        out[..first.min(n)].fill(0.0);
        for i in first..n {
            let lam_i = &loadings[i];
            let mut mu = 0.0;
            for j in (i + 1)..n {
                let tau_j = accruals[j];
                let f_j = x[j];
                let d_j = displacements[j];
                let denom = 1.0 + tau_j * f_j;
                if denom.abs() < 1e-15 {
                    continue;
                }
                let lam_j = &loadings[j];
                let mut dot = 0.0;
                for k in 0..nf {
                    dot += lam_i[k] * lam_j[k];
                }
                mu -= tau_j * (f_j + d_j) / denom * dot;
            }
            out[i] = mu;
        }
    }

    /// Compute proportional terminal-measure drift rates `μ_i` (without the
    /// `(F_i + d_i)` factor) for a pre-resolved `(first, period)` regime.
    ///
    /// Uses an O(N·K) reverse factor-tail contraction whenever all active
    /// loadings and weights lie inside `[1e-90, 1e90]` (or are exact zero),
    /// and falls back to exact pairwise summation otherwise.
    pub(crate) fn compute_drift_rates_for_regime(
        &self,
        first: usize,
        period: usize,
        x: &[f64],
        out: &mut [f64],
    ) {
        let n = self.params.num_forwards;
        out[..first.min(n)].fill(0.0);
        if first >= n {
            return;
        }
        let last = n - 1;
        if first == last {
            out[last] = 0.0;
            return;
        }

        let loadings = &self.params.vol_values[period];
        let accruals = &self.params.accrual_factors;
        let displacements = &self.params.displacements;
        let nf = self.params.num_factors;

        match nf {
            2 => {
                let lam_last = loadings[last];
                if !(is_safe_contraction_magnitude(lam_last[0])
                    & is_safe_contraction_magnitude(lam_last[1]))
                {
                    self.compute_drift_rates_pairwise(first, loadings, x, out);
                    return;
                }
                out[last] = 0.0;
                let mut tail0 = 0.0_f64;
                let mut tail1 = 0.0_f64;
                let tau_last = accruals[last];
                let f_last = x[last];
                let denom_last = 1.0 + tau_last * f_last;
                if denom_last.is_nan() || denom_last.abs() >= 1e-15 {
                    let w = tau_last * (f_last + displacements[last]) / denom_last;
                    if !is_safe_contraction_magnitude(w) {
                        self.compute_drift_rates_pairwise(first, loadings, x, out);
                        return;
                    }
                    tail0 = w * lam_last[0];
                    tail1 = w * lam_last[1];
                }
                for i in (first + 1..last).rev() {
                    let lam = loadings[i];
                    let (l0, l1) = (lam[0], lam[1]);
                    if !(is_safe_contraction_magnitude(l0) & is_safe_contraction_magnitude(l1)) {
                        self.compute_drift_rates_pairwise(first, loadings, x, out);
                        return;
                    }
                    let mu = 0.0 - (l0 * tail0 + l1 * tail1);
                    if !mu.is_finite() {
                        self.compute_drift_rates_pairwise(first, loadings, x, out);
                        return;
                    }
                    out[i] = mu;
                    let tau = accruals[i];
                    let f_i = x[i];
                    let denom = 1.0 + tau * f_i;
                    if denom.is_nan() || denom.abs() >= 1e-15 {
                        let w = tau * (f_i + displacements[i]) / denom;
                        if !is_safe_contraction_magnitude(w) {
                            self.compute_drift_rates_pairwise(first, loadings, x, out);
                            return;
                        }
                        tail0 += w * l0;
                        tail1 += w * l1;
                    }
                }
                let lam_first = loadings[first];
                let (l0, l1) = (lam_first[0], lam_first[1]);
                if !(is_safe_contraction_magnitude(l0) & is_safe_contraction_magnitude(l1)) {
                    self.compute_drift_rates_pairwise(first, loadings, x, out);
                    return;
                }
                let mu_first = 0.0 - (l0 * tail0 + l1 * tail1);
                if !mu_first.is_finite() {
                    self.compute_drift_rates_pairwise(first, loadings, x, out);
                    return;
                }
                out[first] = mu_first;
            }
            3 => {
                let lam_last = loadings[last];
                if !(is_safe_contraction_magnitude(lam_last[0])
                    & is_safe_contraction_magnitude(lam_last[1])
                    & is_safe_contraction_magnitude(lam_last[2]))
                {
                    self.compute_drift_rates_pairwise(first, loadings, x, out);
                    return;
                }
                out[last] = 0.0;
                let mut tail0 = 0.0_f64;
                let mut tail1 = 0.0_f64;
                let mut tail2 = 0.0_f64;
                let tau_last = accruals[last];
                let f_last = x[last];
                let denom_last = 1.0 + tau_last * f_last;
                if denom_last.is_nan() || denom_last.abs() >= 1e-15 {
                    let w = tau_last * (f_last + displacements[last]) / denom_last;
                    if !is_safe_contraction_magnitude(w) {
                        self.compute_drift_rates_pairwise(first, loadings, x, out);
                        return;
                    }
                    tail0 = w * lam_last[0];
                    tail1 = w * lam_last[1];
                    tail2 = w * lam_last[2];
                }
                for i in (first + 1..last).rev() {
                    let lam = loadings[i];
                    let (l0, l1, l2) = (lam[0], lam[1], lam[2]);
                    if !(is_safe_contraction_magnitude(l0)
                        & is_safe_contraction_magnitude(l1)
                        & is_safe_contraction_magnitude(l2))
                    {
                        self.compute_drift_rates_pairwise(first, loadings, x, out);
                        return;
                    }
                    let mu = 0.0 - (l0 * tail0 + l1 * tail1 + l2 * tail2);
                    if !mu.is_finite() {
                        self.compute_drift_rates_pairwise(first, loadings, x, out);
                        return;
                    }
                    out[i] = mu;
                    let tau = accruals[i];
                    let f_i = x[i];
                    let denom = 1.0 + tau * f_i;
                    if denom.is_nan() || denom.abs() >= 1e-15 {
                        let w = tau * (f_i + displacements[i]) / denom;
                        if !is_safe_contraction_magnitude(w) {
                            self.compute_drift_rates_pairwise(first, loadings, x, out);
                            return;
                        }
                        tail0 += w * l0;
                        tail1 += w * l1;
                        tail2 += w * l2;
                    }
                }
                let lam_first = loadings[first];
                let (l0, l1, l2) = (lam_first[0], lam_first[1], lam_first[2]);
                if !(is_safe_contraction_magnitude(l0)
                    & is_safe_contraction_magnitude(l1)
                    & is_safe_contraction_magnitude(l2))
                {
                    self.compute_drift_rates_pairwise(first, loadings, x, out);
                    return;
                }
                let mu_first = 0.0 - (l0 * tail0 + l1 * tail1 + l2 * tail2);
                if !mu_first.is_finite() {
                    self.compute_drift_rates_pairwise(first, loadings, x, out);
                    return;
                }
                out[first] = mu_first;
            }
            _ => self.compute_drift_rates_pairwise(first, loadings, x, out),
        }
    }

    /// Compute terminal-measure drift for all alive forwards.
    ///
    /// Writes drift correction `μ_i * (F_i + d_i)` into `out[i]` for alive forwards.
    /// Dead forwards get zero drift.
    fn compute_drift(&self, t: f64, x: &[f64], out: &mut [f64]) {
        let n = self.params.num_forwards;
        let first = self.first_alive(t);
        let period = self.params.vol_period(t);
        self.compute_drift_rates_for_regime(first, period, x, out);
        for (dst, (&f_i, &d_i)) in out[first..n]
            .iter_mut()
            .zip(x[first..n].iter().zip(&self.params.displacements[first..n]))
        {
            *dst *= f_i + d_i;
        }
    }
}

impl StochasticProcess for LmmProcess {
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        if initial_state.iter().map(|x| x.to_bits()).ne(self
            .params
            .initial_forwards
            .iter()
            .map(|x| x.to_bits()))
        {
            return Err(finstack_quant_core::Error::Validation(
                "LMM initial_state must equal initial_forwards".into(),
            ));
        }
        Ok(())
    }

    fn validate_time_grid(
        &self,
        time_grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        self.params.validate()?;
        // Require exact nodes: accepting a near-knot start while selecting
        // loadings at the unadjusted time would use the previous volatility
        // regime for the entire following interval.
        let horizon = time_grid.t_max();
        for &knot in self
            .params
            .vol_times
            .iter()
            .chain(&self.params.tenors[..self.params.num_forwards])
        {
            if knot > 0.0
                && knot < horizon
                && time_grid
                    .times()
                    .binary_search_by(|time| time.total_cmp(&knot))
                    .is_err()
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "LMM simulation grid must contain every fixing date and volatility knot exactly; missing model time {knot}"
                )));
            }
        }
        Ok(())
    }

    fn dim(&self) -> usize {
        self.params.num_forwards
    }

    fn num_factors(&self) -> usize {
        self.params.num_factors
    }

    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) {
        self.compute_drift(t, x, out);
    }

    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        let n = self.params.num_forwards;
        let nf = self.params.num_factors;
        let first = self.first_alive(t);
        let loadings = &self.params.vol_values[self.params.vol_period(t)];

        // out is row-major N × K matrix
        out[..n * nf].fill(0.0);

        for i in first..n {
            let d_i_shifted = x[i] + self.params.displacements[i];
            let lam = &loadings[i];
            let row = &mut out[i * nf..(i + 1) * nf];
            for (dst, &loading) in row.iter_mut().zip(&lam[..nf]) {
                *dst = d_i_shifted * loading;
            }
        }
        Ok(())
    }

    fn populate_path_state(&self, x: &[f64], state: &mut super::super::traits::PathState) {
        let n = self.params.num_forwards;
        // Store each forward rate as indexed_spot(i)
        for (i, &fwd) in x.iter().enumerate().take(n) {
            state.set_indexed_spot(i, fwd);
        }

        // Compute numeraire ratio P(t, T_N) from forwards:
        // P(t, T_N) / P(t, T_{first_alive}) = Π_{j=first_alive}^{N-1} 1/(1 + τ_j F_j)
        // We store the product of discount factors from first alive to terminal.
        let first = self.first_numeraire_period(state.time);
        let mut numeraire = 1.0;
        for (fwd, tau) in x[first..n]
            .iter()
            .zip(&self.params.accrual_factors[first..n])
        {
            numeraire /= 1.0 + tau * fwd;
        }
        state.set("lmm_numeraire", numeraire);

        // Also store the first alive index for downstream payoffs
        state.set("lmm_first_alive", first as f64);
    }

    /// Only [`LmmPredictorCorrector`](crate::monte_carlo::discretization::lmm_predictor_corrector::LmmPredictorCorrector)
    /// evolves the n×K displaced-diffusion system under the terminal measure.
    /// A generic scheme such as Euler-Maruyama type-checks but treats diffusion
    /// as an n-vector, so the pairing either panics on the n×K slice or
    /// silently simulates the wrong SDE.
    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("lmm_predictor_corrector")
    }
}

impl ProcessMetadata for LmmProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("LMM");
        params.add_param("num_forwards", self.params.num_forwards as f64);
        params.add_param("num_factors", self.params.num_factors as f64);

        let factor_names: Vec<String> = (0..self.params.num_forwards)
            .map(|i| format!("forward_{i}"))
            .collect();
        params.with_factors(factor_names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::traits::PathState;

    fn simple_2f_params() -> LmmParams {
        // 3 forwards, 2 factors, flat 3% with 0.5% displacement
        LmmParams {
            num_forwards: 3,
            num_factors: 2,
            tenors: vec![0.0, 1.0, 2.0, 3.0],
            accrual_factors: vec![1.0, 1.0, 1.0],
            displacements: vec![0.005, 0.005, 0.005],
            vol_times: vec![], // single vol period
            vol_values: vec![vec![
                [0.15, 0.05, 0.0],
                [0.12, 0.08, 0.0],
                [0.10, 0.10, 0.0],
            ]],
            initial_forwards: vec![0.03, 0.03, 0.03],
        }
    }

    #[test]
    fn test_params_validation() {
        let p = simple_2f_params();
        assert_eq!(p.num_forwards, 3);
        assert_eq!(p.num_factors, 2);
    }

    #[test]
    fn test_invalid_factor_count() {
        let result = LmmParams {
            num_forwards: 3,
            num_factors: 5, // invalid
            tenors: vec![0.0, 1.0, 2.0, 3.0],
            accrual_factors: vec![1.0, 1.0, 1.0],
            displacements: vec![0.005, 0.005, 0.005],
            vol_times: vec![],
            vol_values: vec![vec![[0.1, 0.0, 0.0]; 3]],
            initial_forwards: vec![0.03, 0.03, 0.03],
        }
        .validate();
        assert!(result.is_err());
    }

    #[test]
    fn test_dim_and_factors() {
        let p = simple_2f_params();
        let process = LmmProcess::new(p);
        assert_eq!(process.dim(), 3);
        assert_eq!(process.num_factors(), 2);
    }

    #[test]
    fn test_drift_terminal_forward_zero() {
        // The terminal forward (N-1) has no drift correction under terminal measure
        let p = simple_2f_params();
        let process = LmmProcess::new(p);
        let x = vec![0.03, 0.03, 0.03];
        let mut drift = vec![0.0; 3];
        process.drift(0.0, &x, &mut drift);

        // Terminal forward (index 2) should have zero drift (no j > 2)
        assert!((drift[2]).abs() < 1e-15);

        // Forward 0 has fixed; the remaining non-terminal forward has drift.
        assert_eq!(drift[0], 0.0);
        assert!(drift[1].abs() > 1e-10);
    }

    #[test]
    fn test_diffusion_matrix() {
        let p = simple_2f_params();
        let process = LmmProcess::new(p);
        let x = vec![0.03, 0.03, 0.03];
        let mut diff = vec![0.0; 6]; // 3 forwards × 2 factors
        process
            .diffusion(0.0, &x, &mut diff)
            .expect("valid diffusion");

        // The forward fixing at t=0 is frozen; later forwards diffuse.
        assert_eq!(diff[0], 0.0);
        assert_eq!(diff[1], 0.0);
        // First live loading for the 3.5% displaced forward.
        assert!((diff[2] - 0.0042).abs() < 1e-12);
        assert!((diff[3] - 0.0028).abs() < 1e-12);
    }

    #[test]
    fn test_populate_path_state() {
        let p = simple_2f_params();
        let process = LmmProcess::new(p);
        let x = vec![0.03, 0.035, 0.04];
        let mut state = PathState::new(0, 0.0);
        process.populate_path_state(&x, &mut state);

        assert!((state.get("spot_0").expect("set") - 0.03).abs() < 1e-12);
        assert!((state.get("spot_1").expect("set") - 0.035).abs() < 1e-12);
        assert!((state.get("spot_2").expect("set") - 0.04).abs() < 1e-12);

        // Numeraire should be product of discount factors
        let num = state.get("lmm_numeraire").expect("set");
        let expected = 0.9019637554884494;
        assert!((num - expected).abs() < 1e-10);
    }

    #[test]
    fn test_first_alive() {
        let p = simple_2f_params();
        let process = LmmProcess::new(p);
        assert_eq!(process.first_alive(0.0), 1);
        assert_eq!(process.first_alive(0.5), 1); // T_0=0.0 < 0.5 → forward 0 dead
        assert_eq!(process.first_alive(1.0), 2); // Both forwards 0 and 1 have fixed.
        assert_eq!(process.first_alive(1.5), 2);
    }

    #[test]
    fn grid_must_include_fixing_and_volatility_knots() {
        let mut params = simple_2f_params();
        params.vol_times = vec![0.4];
        params.vol_values.push(params.vol_values[0].clone());
        let process = LmmProcess::new(params);
        let aligned = finstack_quant_core::math::time_grid::TimeGrid::from_times(vec![
            0.0, 0.4, 1.0, 2.0, 3.0,
        ])
        .expect("valid grid");
        assert!(process.validate_time_grid(&aligned).is_ok());
        for times in [vec![0.0, 1.0, 2.0, 3.0], vec![0.0, 0.4, 2.0, 3.0]] {
            let grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(times)
                .expect("valid grid");
            assert!(process.validate_time_grid(&grid).is_err());
        }
    }

    #[test]
    fn near_volatility_knot_cannot_select_stale_coefficients_for_the_next_step() {
        let mut params = simple_2f_params();
        params.vol_times = vec![0.3];
        params.vol_values = vec![vec![[0.0; 3]; 3], vec![[0.2, 0.0, 0.0]; 3]];
        let process = LmmProcess::new(params);
        for offset in [-1e-15, 1e-15] {
            let near = 0.3 + offset;
            let grid =
                finstack_quant_core::math::time_grid::TimeGrid::from_times(vec![0.0, near, 1.0])
                    .expect("valid grid");
            assert!(process.validate_time_grid(&grid).is_err());
        }
        assert!(!process.step_is_aligned(0.3 - 1e-15, 0.7));
        let exact = finstack_quant_core::math::time_grid::TimeGrid::from_times(vec![0.0, 0.3, 1.0])
            .expect("valid grid");
        assert!(process.validate_time_grid(&exact).is_ok());
        assert_eq!(process.params.factor_loadings(1, 0.3)[0], 0.2);
    }

    #[test]
    fn validate_rejects_invalid_lmm_domains() {
        let mut params = simple_2f_params();
        params.initial_forwards[0] = -0.01;
        assert!(params.validate().is_err());
        let mut params = simple_2f_params();
        params.vol_values[0][0][0] = f64::NAN;
        assert!(params.validate().is_err());
        let mut params = simple_2f_params();
        params.displacements[0] = f64::INFINITY;
        assert!(params.validate().is_err());
        let mut params = simple_2f_params();
        params.vol_times = vec![f64::NAN];
        params.vol_values.push(params.vol_values[0].clone());
        assert!(params.validate().is_err());
    }

    #[test]
    fn test_vol_period_selection() {
        let p = LmmParams {
            num_forwards: 2,
            num_factors: 2,
            tenors: vec![0.0, 1.0, 2.0],
            accrual_factors: vec![1.0, 1.0],
            displacements: vec![0.005, 0.005],
            vol_times: vec![0.5], // breakpoint at 0.5y
            vol_values: vec![
                vec![[0.20, 0.05, 0.0], [0.18, 0.06, 0.0]], // period 0: [0, 0.5)
                vec![[0.15, 0.04, 0.0], [0.13, 0.05, 0.0]], // period 1: [0.5, ∞)
            ],
            initial_forwards: vec![0.03, 0.03],
        };
        assert_eq!(p.vol_period(0.25), 0);
        assert_eq!(p.vol_period(0.5), 1);
        assert_eq!(p.vol_period(0.75), 1);
    }

    #[test]
    fn drift_contraction_falls_back_on_underflow_and_overflow_and_preserves_pos_zero() {
        // Underflow guard: w_j * lam_j would underflow to 0.0 in unguarded contraction,
        // whereas pairwise computes (lam_i · lam_j) * w_j = 1e-200 != 0.
        let underflow_params = LmmParams {
            num_forwards: 2,
            num_factors: 2,
            tenors: vec![1.0, 2.0, 3.0],
            accrual_factors: vec![1.0, 1.0],
            displacements: vec![1.0, 1e-200],
            vol_times: vec![],
            vol_values: vec![vec![[1e200, 0.0, 0.0], [1e-200, 0.0, 0.0]]],
            initial_forwards: vec![0.0, 0.0],
        };
        let proc_u = LmmProcess::new(underflow_params);
        let mut drift_u = [0.0; 2];
        let mut ref_u = [0.0; 2];
        proc_u.compute_drift_rates_for_regime(0, 0, &[0.0, 0.0], &mut drift_u);
        proc_u.compute_drift_rates_pairwise(
            0,
            &proc_u.params().vol_values[0],
            &[0.0, 0.0],
            &mut ref_u,
        );
        assert_eq!(drift_u[0].to_bits(), ref_u[0].to_bits());
        assert_eq!(drift_u[0], -1e-200);
        assert_eq!(drift_u[1].to_bits(), 0.0_f64.to_bits());

        // Overflow guard: large opposite loadings cancel pairwise to 0.0.
        let overflow_params = LmmParams {
            num_forwards: 2,
            num_factors: 2,
            tenors: vec![1.0, 2.0, 3.0],
            accrual_factors: vec![1.0, 1.0],
            displacements: vec![1.0, 1.0],
            vol_times: vec![],
            vol_values: vec![vec![[1e150, 1e150, 0.0], [1e150, -1e150, 0.0]]],
            initial_forwards: vec![0.0, 0.0],
        };
        let proc_o = LmmProcess::new(overflow_params);
        let mut drift_o = [0.0; 2];
        proc_o.compute_drift_rates_for_regime(0, 0, &[0.0, 0.0], &mut drift_o);
        assert!(drift_o.iter().all(|v| v.is_finite()));
        assert_eq!(drift_o[0].to_bits(), 0.0_f64.to_bits());

        // Signed-zero contract: all-zero loadings with negative weight must return +0.0 bits.
        let zero_params = LmmParams {
            num_forwards: 3,
            num_factors: 3,
            tenors: vec![1.0, 2.0, 3.0, 4.0],
            accrual_factors: vec![1.0, 1.0, 1.0],
            displacements: vec![0.01, 0.01, -0.05],
            vol_times: vec![],
            vol_values: vec![vec![[0.0; 3], [0.0; 3], [0.0; 3]]],
            initial_forwards: vec![0.02, 0.02, 0.02],
        };
        let proc_z = LmmProcess::new(zero_params);
        let mut drift_z = [0.0; 3];
        proc_z.compute_drift_rates_for_regime(0, 0, &[0.02, 0.02, 0.02], &mut drift_z);
        for d in drift_z {
            assert_eq!(d.to_bits(), 0.0_f64.to_bits());
        }

        // NaN and Inf inputs do not panic and match pairwise fallback semantics.
        let mut drift_nan = [0.0; 3];
        proc_z.compute_drift_rates_for_regime(0, 0, &[0.02, f64::NAN, 0.02], &mut drift_nan);
        assert_eq!(drift_nan[2].to_bits(), 0.0_f64.to_bits());

        let nonzero_params = LmmParams {
            num_forwards: 3,
            num_factors: 2,
            tenors: vec![1.0, 2.0, 3.0, 4.0],
            accrual_factors: vec![0.5, 0.5, 0.5],
            displacements: vec![0.01, 0.01, 0.01],
            vol_times: vec![],
            vol_values: vec![vec![[0.2, 0.1, 0.0], [0.18, 0.12, 0.0], [0.15, 0.15, 0.0]]],
            initial_forwards: vec![0.02, 0.02, 0.02],
        };
        let proc_nz = LmmProcess::new(nonzero_params);
        let mut nz_fast = [0.0; 3];
        let mut nz_ref = [0.0; 3];
        let x_nan = [0.02, f64::NAN, 0.02];
        proc_nz.compute_drift_rates_for_regime(0, 0, &x_nan, &mut nz_fast);
        proc_nz.compute_drift_rates_pairwise(
            0,
            &proc_nz.params().vol_values[0],
            &x_nan,
            &mut nz_ref,
        );
        assert!(nz_fast[0].is_nan() && nz_ref[0].is_nan());
        assert_eq!(nz_fast[1].to_bits(), nz_ref[1].to_bits());
        assert_eq!(nz_fast[2].to_bits(), 0.0_f64.to_bits());

        let x_inf = [0.02, f64::INFINITY, 0.02];
        proc_nz.compute_drift_rates_for_regime(0, 0, &x_inf, &mut nz_fast);
        proc_nz.compute_drift_rates_pairwise(
            0,
            &proc_nz.params().vol_values[0],
            &x_inf,
            &mut nz_ref,
        );
        assert!(nz_fast[0].is_nan() && nz_ref[0].is_nan());
        assert_eq!(nz_fast[2].to_bits(), 0.0_f64.to_bits());

        // 3-factor contraction parity vs pairwise across 12 forwards.
        let n = 12;
        let three_f = LmmParams {
            num_forwards: n,
            num_factors: 3,
            tenors: vec![0.5, 1., 1.5, 2., 2.5, 3., 3.5, 4., 4.5, 5., 5.5, 6., 6.5],
            accrual_factors: vec![0.5; n],
            displacements: vec![0.01; n],
            vol_times: vec![],
            vol_values: vec![vec![
                [0.13, -0.045, 0.077],
                [0.14, -0.04, 0.074],
                [0.15, -0.035, 0.071],
                [0.16, -0.03, 0.068],
                [0.17, -0.025, 0.065],
                [0.18, -0.02, 0.062],
                [0.19, -0.015, 0.059],
                [0.20, -0.01, 0.056],
                [0.21, -0.005, 0.053],
                [0.22, 0.0, 0.05],
                [0.23, 0.005, 0.047],
                [0.24, 0.01, 0.044],
            ]],
            initial_forwards: vec![
                0.025, 0.027, 0.029, 0.031, 0.033, 0.035, 0.037, 0.039, 0.041, 0.043, 0.045, 0.047,
            ],
        };
        let x3 = three_f.initial_forwards.clone();
        let proc_3 = LmmProcess::new(three_f);
        let mut fast = vec![0.0; n];
        let mut slow = vec![0.0; n];
        proc_3.compute_drift_rates_for_regime(0, 0, &x3, &mut fast);
        proc_3.compute_drift_rates_pairwise(0, &proc_3.params().vol_values[0], &x3, &mut slow);
        // NumPy terminal-measure drift: strictly upper triangle of the
        // factor Gram matrix contracted against displaced accrual weights.
        let expected = [
            -0.0076792790795187195,
            -0.00762458453200405,
            -0.0074860507340353735,
            -0.00725075922615922,
            -0.006904771358393571,
            -0.006433132048997142,
            -0.00581987352552789,
            -0.005048019048292087,
            -0.0040995866162845725,
            -0.0029555926557201604,
            -0.0015960556912554956,
            0.0,
        ];
        for i in 0..n {
            assert!((fast[i] - expected[i]).abs() <= 64.0 * f64::EPSILON);
            assert!((slow[i] - expected[i]).abs() <= 64.0 * f64::EPSILON);
            assert!((fast[i] - slow[i]).abs() <= 64.0 * f64::EPSILON);
        }
    }
}
