//! Linear conditional quantiles via the sparse dual of the check-loss problem.
//!
//! Fit each probability on a common standardized design and verify the resulting
//! solution in the original units. Independent optimization can produce crossings, which
//! prediction reports without reordering the fitted curves.

use crate::{
    BootstrapFit, BootstrapSpec, check_names, check_workspace, regression, regression::bootstrap,
};
use clarabel::{
    algebra::CscMatrix,
    solver::{DefaultSettingsBuilder, DefaultSolver, IPSolver, SolverStatus, SupportedConeT},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        stats::{DesignOptions, PreparedDesign, median},
        summation::{neumaier_sum, scaled_dot},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const CHECK_TOLERANCE: f64 = 1e-8;

fn clarabel_tolerance(tau: f64) -> f64 {
    (1e-3 * tau.min(1.0 - tau)).clamp(1e-13, 1e-11)
}

/// Linear conditional quantiles on a common estimation sample.
///
/// The same design is used at each probability. A requested pairs bootstrap preserves
/// dependence between the estimates by resampling each row or group once per draw.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantileSpec {
    /// Unique slope labels in predictor order, excluding the implicit intercept.
    pub names: Vec<String>,
    /// Estimate a separate constant for each probability.
    pub intercept: bool,
    /// Strictly increasing probabilities in (0, 1). Supply 0.5 for the median.
    pub quantiles: Vec<f64>,
    /// Use [`crate::BootstrapSpec`] to resample rows or whole clusters together across
    /// probabilities. Omit to skip uncertainty estimation.
    pub bootstrap: Option<BootstrapSpec>,
}

/// Results ordered by increasing requested probability. Fits are unconstrained across quantiles.
///
/// The first matrix axis indexes `quantiles`. The second indexes `names` for
/// coefficients and training rows for fitted values and residuals. Check `crossings`
/// before interpreting different fits as ordered distribution points.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantileFit {
    /// Coefficient labels, starting with "intercept" when a constant was fitted.
    pub names: Vec<String>,
    /// Whether each coefficient vector includes a leading constant.
    pub intercept: bool,
    /// Probability associated with each row of coefficients and fitted values.
    pub quantiles: Vec<f64>,
    /// Coefficients in original units, by quantile then term.
    pub coefficients: Vec<Vec<f64>>,
    /// Conditional quantiles in response units, by quantile then training observation.
    pub fitted: Vec<Vec<f64>>,
    /// Observed minus fitted responses, by quantile then training observation.
    pub residuals: Vec<Vec<f64>>,
    /// Number of observations used for every fit.
    pub n_obs: usize,
    /// Total adjacent quantile inversions over the fitted observations, excluding numerical ties.
    pub crossings: usize,
    /// Summed asymmetric absolute losses in original response units, one per quantile.
    pub objectives: Vec<f64>,
    /// Interior point iterations in quantile order, zero for exact intercept-only fits.
    pub iterations: Vec<u32>,
    /// Absolute difference between the realized loss and its dual bound, in response units.
    pub duality_gaps: Vec<f64>,
    /// Largest normalized constraint violation per quantile, including the residual decomposition.
    pub feasibility: Vec<f64>,
    /// Absent unless resampling was requested. Summaries list all terms for the first
    /// probability, then all terms for the next. Draw statuses survive failed inference.
    pub uncertainty: Option<BootstrapFit>,
}

/// Predicted conditional quantiles without rearrangement.
///
/// The outer dimension follows the fitted probabilities. Each inner vector follows the
/// new rows. An inversion can make two independently fitted curves unsuitable as
/// interval endpoints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantilePrediction {
    /// Responses in original units, by quantile then new observation.
    pub predictions: Vec<Vec<f64>>,
    /// Adjacent inversions summed over observations, excluding numerical ties.
    pub crossings: usize,
}

fn check_quantiles(probabilities: &[f64]) -> Result<()> {
    if probabilities.is_empty()
        || probabilities.iter().any(|&p| !(0.0 < p && p < 1.0))
        || probabilities.windows(2).any(|w| w[1] <= w[0])
    {
        return Err(Error::Validation(
            "quantiles must be strictly increasing probabilities between zero and one".into(),
        ));
    }
    Ok(())
}

pub(crate) fn check_loss(residuals: &[f64], tau: f64) -> Result<f64> {
    neumaier_sum(
        residuals
            .iter()
            .map(|&e| if e >= 0.0 { tau * e } else { (tau - 1.0) * e }),
    )
}

// With just a constant the solution is an order statistic. If the minimizers
// span an interval, choose its midpoint. Sorting in original units preserves
// distinctions between small values even with an arbitrarily large outlier.
fn empirical_estimate(sorted: &[f64], tau: f64) -> f64 {
    let index = tau * sorted.len() as f64;
    let rounded = index.round();
    let nearest = rounded as usize;
    if nearest > 0
        && nearest < sorted.len()
        && (index - rounded).abs() <= 16.0 * f64::EPSILON * rounded
    {
        sorted[nearest - 1].midpoint(sorted[nearest])
    } else {
        sorted[(index.floor() as usize).min(sorted.len() - 1)]
    }
}

fn empirical(y: &[f64], fit: &mut QuantileFit) -> Result<()> {
    let mut sorted = y.to_vec();
    sorted.sort_unstable_by(f64::total_cmp);
    for &tau in &fit.quantiles {
        let estimate = empirical_estimate(&sorted, tau);
        let residuals: Vec<_> = y.iter().map(|v| v - estimate).collect();
        fit.objectives.push(check_loss(&residuals, tau)?);
        fit.coefficients.push(vec![estimate]);
        fit.fitted.push(vec![estimate; y.len()]);
        fit.residuals.push(residuals);
        fit.iterations.push(0);
        fit.duality_gaps.push(0.0);
        fit.feasibility.push(0.0);
    }
    Ok(())
}

fn empirical_coefficients(y: &[f64], quantiles: &[f64]) -> Vec<f64> {
    let mut sorted = y.to_vec();
    sorted.sort_unstable_by(f64::total_cmp);
    quantiles
        .iter()
        .map(|&tau| empirical_estimate(&sorted, tau))
        .collect()
}

// With an intercept, centring also keeps the solver tolerance independent of
// a large common offset. Through-origin models only permit rescaling.
struct Scale {
    origin: f64,
    span: f64,
}

impl Scale {
    fn new(values: impl Iterator<Item = f64>, center: bool) -> Self {
        let (lo, hi) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        });
        let origin = if center { lo.midpoint(hi) } else { 0.0 };
        let span = (hi - origin).max(origin - lo);
        Self {
            origin,
            span: if span == 0.0 { 1.0 } else { span },
        }
    }

    fn normalize(&self, value: f64) -> f64 {
        (value - self.origin) / self.span
    }
}

// Minimize -y'a subject to X'a = 0 and tau - 1 <= a <= tau. The
// multipliers for the equalities are the regression coefficients, and the
// two sets of bound multipliers are positive and negative residual parts.
// This needs n variables and at most n*(k+2) stored matrix entries.
struct Problem {
    scaled: Vec<f64>,
    y_norm: Vec<f64>,
    objective: Vec<f64>,
    predictors: Vec<Scale>,
    response: Scale,
    center: f64,
    typical: f64,
}

/// Solve a symmetric positive-definite `k × k` system `A x = b` via Cholesky
/// factorization, with a closed-form path for `k == 1`.
struct SymFactor {
    k: usize,
    /// Lower-triangular Cholesky factor stored row-major (`k × k`).
    chol: Vec<f64>,
}

impl SymFactor {
    fn factor(a: &[f64], k: usize) -> Option<Self> {
        if k == 1 {
            let d = a[0];
            if !(d > 0.0 && d.is_finite()) {
                return None;
            }
            return Some(Self {
                k,
                chol: vec![d.sqrt()],
            });
        }
        let mut chol = vec![0.0_f64; k * k];
        for i in 0..k {
            for j in 0..=i {
                let mut sum = a[i * k + j];
                for p in 0..j {
                    sum -= chol[i * k + p] * chol[j * k + p];
                }
                if i == j {
                    if !(sum > 0.0 && sum.is_finite()) {
                        return None;
                    }
                    chol[i * k + i] = sum.sqrt();
                } else {
                    let v = sum / chol[j * k + j];
                    if !v.is_finite() {
                        return None;
                    }
                    chol[i * k + j] = v;
                }
            }
        }
        Some(Self { k, chol })
    }

    fn solve(&self, b: &[f64], out: &mut [f64]) -> bool {
        let k = self.k;
        if k == 1 {
            let v = b[0] / (self.chol[0] * self.chol[0]);
            out[0] = v;
            return v.is_finite();
        }
        for i in 0..k {
            let mut sum = b[i];
            for p in 0..i {
                sum -= self.chol[i * k + p] * out[p];
            }
            out[i] = sum / self.chol[i * k + i];
        }
        for i in (0..k).rev() {
            let mut sum = out[i];
            for p in i + 1..k {
                sum -= self.chol[p * k + i] * out[p];
            }
            out[i] = sum / self.chol[i * k + i];
        }
        out.iter().all(|v| v.is_finite())
    }
}

struct RawQuantileSolution<'a> {
    beta_scaled: &'a [f64],
    dual_a: &'a [f64],
    pos: &'a [f64],
    neg: &'a [f64],
    r_prim: f64,
    r_dual: f64,
    obj_val: f64,
    obj_val_dual: f64,
    iterations: u32,
}

fn max_step(vals: &[f64], deltas: &[f64], neg_deltas: bool) -> f64 {
    let mut alpha = 1.0_f64;
    for (&val, &del) in vals.iter().zip(deltas) {
        let step = if neg_deltas { -del } else { del };
        if step < 0.0 {
            alpha = alpha.min(-val / step);
        }
    }
    alpha
}

struct FrischNewtonState {
    tau: f64,
    one_minus_tau: f64,
    target_d: Vec<f64>,
    beta: Vec<f64>,
    u: Vec<f64>,
    v: Vec<f64>,
    d: Vec<f64>,
    s: Vec<f64>,
    w: Vec<f64>,
    f_vec: Vec<f64>,
    h: Vec<f64>,
    rhs: Vec<f64>,
    r_a: Vec<f64>,
    d_beta: Vec<f64>,
    d_d_aff: Vec<f64>,
    d_u_aff: Vec<f64>,
    d_v_aff: Vec<f64>,
    d_d: Vec<f64>,
    d_u: Vec<f64>,
    d_v: Vec<f64>,
}

impl FrischNewtonState {
    fn advance(&mut self, step_damp: f64) -> Option<()> {
        let ap = (step_damp
            * max_step(&self.u, &self.d_u, false).min(max_step(&self.v, &self.d_v, false)))
        .min(1.0);
        let ad = (step_damp
            * max_step(&self.d, &self.d_d, false).min(max_step(&self.s, &self.d_d, true)))
        .min(1.0);
        if !(ap > 0.0 && ad > 0.0 && ap.is_finite() && ad.is_finite()) {
            return None;
        }
        for j in 0..self.beta.len() {
            self.beta[j] += ap * self.d_beta[j];
        }
        for i in 0..self.u.len() {
            self.u[i] += ap * self.d_u[i];
            self.v[i] += ap * self.d_v[i];
            self.d[i] += ad * self.d_d[i];
            self.s[i] -= ad * self.d_d[i];
            if !(self.u[i] > 0.0 && self.v[i] > 0.0 && self.d[i] > 0.0 && self.s[i] > 0.0) {
                return None;
            }
        }
        Some(())
    }
}

struct IterMetrics {
    r_dual_norm: f64,
    mu: f64,
    rel_gap: f64,
    p_obj: f64,
    d_obj: f64,
    iterations: u32,
}

impl Problem {
    fn new(rows: &[f64], y: &[f64], k: usize, intercept: bool) -> Result<Self> {
        let n = y.len();
        let predictors: Vec<_> = (0..k)
            .map(|j| Scale::new(rows.chunks_exact(k).map(|row| row[j]), intercept && j != 0))
            .collect();
        let response = Scale::new(y.iter().copied(), intercept);
        let center = if intercept {
            median(y)?.unwrap_or(0.0)
        } else {
            0.0
        };
        let magnitudes: Vec<_> = y.iter().map(|v| (v - center).abs()).collect();
        let typical = median(&magnitudes)?
            .filter(|v| *v > 0.0)
            .unwrap_or_else(|| {
                magnitudes
                    .into_iter()
                    .filter(|v| *v > 0.0)
                    .reduce(f64::min)
                    .unwrap_or(1.0)
            });
        let y_norm: Vec<f64> = y.iter().map(|&v| response.normalize(v)).collect();
        let objective = y_norm.iter().map(|&v| -v).collect();
        let mut scaled = Vec::with_capacity(n * k);
        for row in rows.chunks_exact(k) {
            for (&v, scale) in row.iter().zip(&predictors) {
                scaled.push(scale.normalize(v));
            }
        }
        // Apply Core's full-rank policy independently of the response.
        PreparedDesign::new(&scaled, n, k, None, DesignOptions::core_ols(false))?;
        Ok(Self {
            scaled,
            y_norm,
            objective,
            predictors,
            response,
            center,
            typical,
        })
    }

    fn build_clarabel_constraints(&self, n: usize, k: usize) -> CscMatrix<f64> {
        let mut ptr = Vec::with_capacity(n + 1);
        let mut index = Vec::with_capacity(n * (k + 2));
        let mut values = Vec::with_capacity(n * (k + 2));
        ptr.push(0);
        for (i, row) in self.scaled.chunks_exact(k).enumerate() {
            for (j, &x) in row.iter().enumerate() {
                if x != 0.0 {
                    index.push(j);
                    values.push(x);
                }
            }
            index.extend([k + i, k + n + i]);
            values.extend([1.0, -1.0]);
            ptr.push(values.len());
        }
        CscMatrix::new(k + 2 * n, n, ptr, index, values)
    }

    fn coefficients(&self, beta: &[f64], intercept: bool) -> Result<Vec<f64>> {
        let mut coefficients: Vec<_> = beta
            .iter()
            .zip(&self.predictors)
            .map(|(&b, scale)| b * self.response.span / scale.span)
            .collect();
        if intercept {
            let adjustment = coefficients
                .iter()
                .zip(&self.predictors)
                .skip(1)
                .map(|(b, scale)| -b * scale.origin);
            coefficients[0] = neumaier_sum(
                [coefficients[0], self.response.origin]
                    .into_iter()
                    .chain(adjustment),
            )?;
        }
        if coefficients.iter().any(|v| !v.is_finite()) {
            return Err(Error::Computation(
                "quantile coefficients exceed finite range".into(),
            ));
        }
        Ok(coefficients)
    }

    fn verify_solution(
        &self,
        tau: f64,
        rows: &[f64],
        y: &[f64],
        intercept: bool,
        raw: RawQuantileSolution<'_>,
    ) -> Result<SolvedQuantile> {
        let n = y.len();
        let beta = self.coefficients(raw.beta_scaled, intercept)?;
        let fitted = regression::fitted(rows, &beta)?;
        let mut residuals = Vec::with_capacity(n);
        let mut feasibility = raw.r_prim.max(raw.r_dual);
        for (i, &prediction) in fitted.iter().enumerate() {
            let residual = y[i] - prediction;
            let bound = if residual >= 0.0 { tau } else { tau - 1.0 };
            let slack = (residual * (raw.dual_a[i] - bound)).abs();
            let scale = (y[i] - self.center).abs().max(self.typical);
            if slack > CHECK_TOLERANCE * scale {
                return Err(Error::Computation(format!(
                    "quantile {tau} has unresolved complementary slackness at row {i}"
                )));
            }
            let positive = raw.pos[i];
            let negative = raw.neg[i];
            feasibility = feasibility
                .max(-positive)
                .max(-negative)
                .max(raw.dual_a[i] - tau)
                .max(tau - 1.0 - raw.dual_a[i])
                .max((residual / self.response.span - (positive - negative)).abs());
            residuals.push(residual);
        }
        let loss = check_loss(&residuals, tau)?;
        let normalized = loss / self.response.span;
        let gap = (normalized + raw.obj_val).abs();
        let objective_error = gap.max((normalized + raw.obj_val_dual).abs());
        if !objective_error.is_finite()
            || objective_error > CHECK_TOLERANCE * (1.0 + normalized)
            || feasibility > CHECK_TOLERANCE
            || !(gap * self.response.span).is_finite()
        {
            return Err(Error::Computation(format!(
                "quantile {tau} failed feasibility or duality checks"
            )));
        }
        Ok(SolvedQuantile {
            beta,
            fitted,
            residuals,
            iterations: raw.iterations,
            loss,
            duality_gap: gap * self.response.span,
            feasibility,
        })
    }

    /// Portnoy–Koenker (1997) Frisch–Newton Mehrotra predictor–corrector solver
    /// forming only the tiny `k × k` normal matrix `Xᵀ W X`. Returns `None` on
    /// any numerical difficulty or if verification does not meet `CHECK_TOLERANCE`,
    /// letting the caller fall back to Clarabel.
    fn try_frisch_newton(
        &self,
        tau: f64,
        rows: &[f64],
        y: &[f64],
        intercept: bool,
    ) -> Option<SolvedQuantile> {
        const MAX_ITERS: usize = 60;
        const STEP_DAMP: f64 = 0.9995;
        let tol = 1e-11_f64.min(1e-3 * tau.min(1.0 - tau));
        let k = self.predictors.len();
        let mut state = self.initial_state(tau)?;

        for iter in 1..=MAX_ITERS {
            let metrics = self.update_weights(&mut state, iter as u32)?;
            if metrics.mu <= tol && metrics.r_dual_norm <= tol && metrics.rel_gap <= tol {
                return self.verify_frisch_newton(&state, rows, y, intercept, &metrics);
            }
            self.build_normal_matrix(&mut state)?;
            let factor = SymFactor::factor(&state.h, k)?;
            self.solve_direction(&mut state, &factor, metrics.mu)?;
            state.advance(STEP_DAMP)?;
        }
        None
    }

    fn warm_start_beta(&self, h: &mut [f64], rhs: &mut [f64]) -> Option<Vec<f64>> {
        let k = self.predictors.len();
        for (i, row) in self.scaled.chunks_exact(k).enumerate() {
            let yi = self.y_norm[i];
            for j in 0..k {
                let xij = row[j];
                rhs[j] += xij * yi;
                for m in 0..=j {
                    h[j * k + m] += xij * row[m];
                }
            }
        }
        let mut beta = vec![0.0_f64; k];
        if !SymFactor::factor(h, k)?.solve(rhs, &mut beta) {
            return None;
        }
        Some(beta)
    }

    fn initial_state(&self, tau: f64) -> Option<FrischNewtonState> {
        let n = self.y_norm.len();
        let k = self.predictors.len();
        let one_minus_tau = 1.0 - tau;
        let mut x_sum = vec![0.0_f64; k];
        for row in self.scaled.chunks_exact(k) {
            for j in 0..k {
                x_sum[j] += row[j];
            }
        }
        let target_d: Vec<f64> = x_sum.iter().map(|&s| one_minus_tau * s).collect();

        // Warm-start beta from unweighted OLS via normal equations.
        let mut h = vec![0.0_f64; k * k];
        let mut rhs = vec![0.0_f64; k];
        let beta = self.warm_start_beta(&mut h, &mut rhs)?;

        let pad = 0.01_f64;
        let mut u = vec![0.0_f64; n];
        let mut v = vec![0.0_f64; n];
        for (i, row) in self.scaled.chunks_exact(k).enumerate() {
            let r = self.y_norm[i] - scaled_dot(row, &beta).ok()?;
            if r >= 0.0 {
                u[i] = r + pad;
                v[i] = pad;
            } else {
                u[i] = pad;
                v[i] = -r + pad;
            }
        }

        Some(FrischNewtonState {
            tau,
            one_minus_tau,
            target_d,
            beta,
            u,
            v,
            d: vec![one_minus_tau; n],
            s: vec![tau; n],
            w: vec![0.0_f64; n],
            f_vec: vec![0.0_f64; n],
            h,
            rhs,
            r_a: vec![0.0_f64; k],
            d_beta: vec![0.0_f64; k],
            d_d_aff: vec![0.0_f64; n],
            d_u_aff: vec![0.0_f64; n],
            d_v_aff: vec![0.0_f64; n],
            d_d: vec![0.0_f64; n],
            d_u: vec![0.0_f64; n],
            d_v: vec![0.0_f64; n],
        })
    }

    fn update_weights(
        &self,
        state: &mut FrischNewtonState,
        iterations: u32,
    ) -> Option<IterMetrics> {
        let n = self.y_norm.len();
        let k = self.predictors.len();
        let mut gap_sum = 0.0_f64;
        let mut p_obj = 0.0_f64;
        let mut d_obj = 0.0_f64;
        state.r_a.copy_from_slice(&state.target_d);
        state.h.fill(0.0);
        state.rhs.fill(0.0);

        for (i, row) in self.scaled.chunks_exact(k).enumerate() {
            let ui = state.u[i];
            let vi = state.v[i];
            let di = state.d[i];
            let si = state.s[i];
            let wi = 1.0 / (ui / si + vi / di);
            if !wi.is_finite() || wi <= 0.0 {
                return None;
            }
            state.w[i] = wi;
            gap_sum += ui * si + vi * di;
            p_obj += state.tau * ui + state.one_minus_tau * vi;
            d_obj += self.y_norm[i] * (di - state.one_minus_tau);
            for j in 0..k {
                state.r_a[j] -= row[j] * di;
            }
        }
        let r_dual_norm = state.r_a.iter().fold(0.0_f64, |m, &val| m.max(val.abs()));
        let mu = gap_sum / (2.0 * n as f64);
        let rel_gap = (p_obj - d_obj).abs() / (1.0 + p_obj.abs());
        Some(IterMetrics {
            r_dual_norm,
            mu,
            rel_gap,
            p_obj,
            d_obj,
            iterations,
        })
    }

    fn verify_frisch_newton(
        &self,
        state: &FrischNewtonState,
        rows: &[f64],
        y: &[f64],
        intercept: bool,
        metrics: &IterMetrics,
    ) -> Option<SolvedQuantile> {
        let k = self.predictors.len();
        let dual_a: Vec<f64> = state.d.iter().map(|&di| di - state.one_minus_tau).collect();
        let mut r_prim_max = 0.0_f64;
        for (i, row) in self.scaled.chunks_exact(k).enumerate() {
            let xb = scaled_dot(row, &state.beta).ok()?;
            r_prim_max = r_prim_max.max((self.y_norm[i] - xb - (state.u[i] - state.v[i])).abs());
        }
        self.verify_solution(
            state.tau,
            rows,
            y,
            intercept,
            RawQuantileSolution {
                beta_scaled: &state.beta,
                dual_a: &dual_a,
                pos: &state.u,
                neg: &state.v,
                r_prim: r_prim_max,
                r_dual: metrics.r_dual_norm,
                obj_val: -metrics.d_obj,
                obj_val_dual: -metrics.p_obj,
                iterations: metrics.iterations,
            },
        )
        .ok()
    }

    // Build H = Xᵀ W X and affine RHS = Xᵀ W (y - X beta) - r_a.
    fn build_normal_matrix(&self, state: &mut FrischNewtonState) -> Option<()> {
        let k = self.predictors.len();
        for (i, row) in self.scaled.chunks_exact(k).enumerate() {
            let wi = state.w[i];
            let fi = self.y_norm[i] - scaled_dot(row, &state.beta).ok()?;
            state.f_vec[i] = fi;
            let wfi = wi * fi;
            for j in 0..k {
                let xij = row[j];
                state.rhs[j] += xij * wfi;
                let wxij = wi * xij;
                for m in 0..=j {
                    state.h[j * k + m] += wxij * row[m];
                }
            }
        }
        for j in 0..k {
            state.rhs[j] -= state.r_a[j];
        }
        Some(())
    }

    // Compute the Mehrotra affine predictor, centering term, and corrector step
    // reusing the Cholesky factor of H = Xᵀ W X.
    fn solve_direction(
        &self,
        state: &mut FrischNewtonState,
        factor: &SymFactor,
        mu: f64,
    ) -> Option<()> {
        let n = self.y_norm.len();
        let k = self.predictors.len();
        if !factor.solve(&state.rhs, &mut state.d_beta) {
            return None;
        }
        for (i, row) in self.scaled.chunks_exact(k).enumerate() {
            let ddi = state.w[i] * (state.f_vec[i] - scaled_dot(row, &state.d_beta).ok()?);
            state.d_d_aff[i] = ddi;
            state.d_u_aff[i] = state.u[i] * (ddi / state.s[i] - 1.0);
            state.d_v_aff[i] = -state.v[i] * (ddi / state.d[i] + 1.0);
        }
        let ap_aff = max_step(&state.u, &state.d_u_aff, false)
            .min(max_step(&state.v, &state.d_v_aff, false))
            .min(1.0);
        let ad_aff = max_step(&state.d, &state.d_d_aff, false)
            .min(max_step(&state.s, &state.d_d_aff, true))
            .min(1.0);
        let mut aff_gap = 0.0_f64;
        for i in 0..n {
            let un = state.u[i] + ap_aff * state.d_u_aff[i];
            let vn = state.v[i] + ap_aff * state.d_v_aff[i];
            let dn = state.d[i] + ad_aff * state.d_d_aff[i];
            let sn = state.s[i] - ad_aff * state.d_d_aff[i];
            aff_gap += un * sn + vn * dn;
        }
        let mu_aff = aff_gap / (2.0 * n as f64);
        let ratio = if mu > 0.0 {
            (mu_aff / mu).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let sigma_mu = ratio * ratio * ratio * mu;

        state.rhs.fill(0.0);
        for (i, row) in self.scaled.chunks_exact(k).enumerate() {
            // delta_s_aff = -delta_d_aff
            let cu = sigma_mu + state.d_u_aff[i] * state.d_d_aff[i];
            let cv = sigma_mu - state.d_v_aff[i] * state.d_d_aff[i];
            // The affine step leaves beta unchanged. Reuse the residual
            // already checked when building the normal equations.
            let fi = state.f_vec[i] - cu / state.s[i] + cv / state.d[i];
            state.f_vec[i] = fi;
            let wfi = state.w[i] * fi;
            for j in 0..k {
                state.rhs[j] += row[j] * wfi;
            }
        }
        for j in 0..k {
            state.rhs[j] -= state.r_a[j];
        }
        if !factor.solve(&state.rhs, &mut state.d_beta) {
            return None;
        }
        for (i, row) in self.scaled.chunks_exact(k).enumerate() {
            let ddi = state.w[i] * (state.f_vec[i] - scaled_dot(row, &state.d_beta).ok()?);
            state.d_d[i] = ddi;
            let cu = sigma_mu + state.d_u_aff[i] * state.d_d_aff[i];
            let cv = sigma_mu - state.d_v_aff[i] * state.d_d_aff[i];
            state.d_u[i] = (cu - state.u[i] * state.s[i] + state.u[i] * ddi) / state.s[i];
            state.d_v[i] = (cv - state.v[i] * state.d[i] - state.v[i] * ddi) / state.d[i];
        }
        Some(())
    }

    fn solve_clarabel(
        &self,
        tau: f64,
        rows: &[f64],
        y: &[f64],
        intercept: bool,
    ) -> Result<SolvedQuantile> {
        let n = y.len();
        let k = self.predictors.len();
        let constraints = self.build_clarabel_constraints(n, k);
        let mut bounds = vec![0.0; k];
        bounds.resize(k + n, tau);
        bounds.resize(k + 2 * n, 1.0 - tau);
        let cones = [
            SupportedConeT::ZeroConeT(k),
            SupportedConeT::NonnegativeConeT(2 * n),
        ];
        let tol = clarabel_tolerance(tau);
        let settings = DefaultSettingsBuilder::default()
            .verbose(false)
            .tol_gap_abs(tol)
            .tol_gap_rel(tol)
            .tol_feas(tol)
            .build()
            .map_err(|e| Error::Internal(format!("invalid quantile solver settings: {e}")))?;
        let mut solver = DefaultSolver::new(
            &CscMatrix::zeros((n, n)),
            &self.objective,
            &constraints,
            &bounds,
            &cones,
            settings,
        )
        .map_err(|e| Error::Computation(format!("quantile solver initialization failed: {e}")))?;
        solver.solve();
        let result = &solver.solution;
        if result.status != SolverStatus::Solved
            || result.x.iter().chain(&result.z).any(|x| !x.is_finite())
            || ![
                result.r_prim,
                result.r_dual,
                result.obj_val,
                result.obj_val_dual,
            ]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err(Error::Computation(format!(
                "quantile {tau} has no finite optimum ({:?})",
                result.status
            )));
        }

        self.verify_solution(
            tau,
            rows,
            y,
            intercept,
            RawQuantileSolution {
                beta_scaled: &result.z[..k],
                dual_a: &result.x,
                pos: &result.z[k..k + n],
                neg: &result.z[k + n..k + 2 * n],
                r_prim: result.r_prim,
                r_dual: result.r_dual,
                obj_val: result.obj_val,
                obj_val_dual: result.obj_val_dual,
                iterations: result.iterations,
            },
        )
    }

    fn solve_coefficients(
        &self,
        tau: f64,
        rows: &[f64],
        y: &[f64],
        intercept: bool,
    ) -> Result<SolvedQuantile> {
        if let Some(solved) = self.try_frisch_newton(tau, rows, y, intercept) {
            return Ok(solved);
        }
        self.solve_clarabel(tau, rows, y, intercept)
    }

    fn solve(&self, tau: f64, rows: &[f64], y: &[f64], fit: &mut QuantileFit) -> Result<()> {
        let solved = self.solve_coefficients(tau, rows, y, fit.intercept)?;
        fit.coefficients.push(solved.beta);
        fit.fitted.push(solved.fitted);
        fit.residuals.push(solved.residuals);
        fit.iterations.push(solved.iterations);
        fit.objectives.push(solved.loss);
        fit.duality_gaps.push(solved.duality_gap);
        fit.feasibility.push(solved.feasibility);
        Ok(())
    }
}

struct SolvedQuantile {
    beta: Vec<f64>,
    fitted: Vec<f64>,
    residuals: Vec<f64>,
    iterations: u32,
    loss: f64,
    duality_gap: f64,
    feasibility: f64,
}

// The training residual scale is invariant to translations of the response.
// Also allow rounding error from representing the two predictions at their levels.
fn crossings(values: &[Vec<f64>], fit: &QuantileFit) -> Result<usize> {
    let errors = fit
        .residuals
        .get(values.len() / 2)
        .filter(|r| !r.is_empty() && r.len() == fit.n_obs)
        .ok_or_else(|| Error::Validation("missing quantile residuals for crossing check".into()))?;
    check_workspace(errors.len().saturating_mul(3))?;
    let tolerance = CHECK_TOLERANCE
        * median(&errors.iter().map(|v| v.abs()).collect::<Vec<_>>())?
            .ok_or_else(|| Error::Validation("invalid quantile residuals".into()))?;
    Ok(values
        .windows(2)
        .map(|pair| {
            pair[0]
                .iter()
                .zip(&pair[1])
                .filter(|&(&lo, &hi)| {
                    lo - hi > tolerance + 32.0 * f64::EPSILON * lo.abs().max(hi.abs())
                })
                .count()
        })
        .sum())
}

// Budget sparse solver factors, work vectors and all returned quantile rows.
pub(crate) fn workspace_per_row(k: usize, n_quantiles: usize) -> usize {
    k.saturating_mul(32)
        .saturating_add(256)
        .saturating_add(8usize.saturating_mul(n_quantiles))
}

fn prepare_design<'a>(
    x: &'a [f64],
    y: &[f64],
    spec: &QuantileSpec,
    storage: &'a mut Vec<f64>,
) -> Result<(usize, usize, usize, &'a [f64])> {
    let n = y.len();
    let width = spec.names.len();
    let k = width + usize::from(spec.intercept);
    if k == 0 || n <= k || y.iter().any(|v| !v.is_finite()) {
        return Err(Error::Validation(
            "quantile regression needs at least one term and more finite outcomes than coefficients".into(),
        ));
    }
    check_workspace(n.saturating_mul(workspace_per_row(k, spec.quantiles.len())))?;
    let rows = regression::design::design_into(x, n, width, spec.intercept, storage)?;
    Ok((n, width, k, rows))
}

fn estimate(x: &[f64], y: &[f64], spec: &QuantileSpec) -> Result<QuantileFit> {
    let mut storage = Vec::new();
    let (n, width, k, rows) = prepare_design(x, y, spec, &mut storage)?;
    let mut fit = QuantileFit {
        names: crate::with_intercept_name(&spec.names, spec.intercept),
        intercept: spec.intercept,
        quantiles: spec.quantiles.clone(),
        coefficients: vec![],
        fitted: vec![],
        residuals: vec![],
        n_obs: n,
        crossings: 0,
        objectives: vec![],
        iterations: vec![],
        duality_gaps: vec![],
        feasibility: vec![],
        uncertainty: None,
    };
    if width == 0 {
        empirical(y, &mut fit)?;
    } else {
        let problem = Problem::new(rows, y, k, spec.intercept)?;
        for &tau in &spec.quantiles {
            problem.solve(tau, rows, y, &mut fit)?;
        }
    }
    fit.crossings = crossings(&fit.fitted, &fit)?;
    Ok(fit)
}

fn estimate_coefficients(
    x: &[f64],
    y: &[f64],
    spec: &QuantileSpec,
    storage: &mut Vec<f64>,
) -> Result<Vec<f64>> {
    let (_, width, k, rows) = prepare_design(x, y, spec, storage)?;
    if width == 0 {
        return Ok(empirical_coefficients(y, &spec.quantiles));
    }
    let problem = Problem::new(rows, y, k, spec.intercept)?;
    let mut flat = Vec::with_capacity(k * spec.quantiles.len());
    for &tau in &spec.quantiles {
        let beta = problem
            .solve_coefficients(tau, rows, y, spec.intercept)?
            .beta;
        flat.extend(beta);
    }
    Ok(flat)
}

/// Fit conditional quantiles by minimizing summed asymmetric absolute deviations.
///
/// An intercept-only fit uses exact order statistics and the midpoint of any
/// interval of minimizers. Other fits use a sparse linear program and return
/// one optimal coefficient vector when the minimizing set is nonunique.
///
/// # Arguments
///
/// * `x` - Finite training matrix flattened by observation, one row per response and one
///   column per slope in `spec.names` order. Exclude any constant. Pass an empty slice for
///   an intercept-only model.
/// * `y` - Finite responses in observation order. Every requested probability uses these
///   same rows. Supply more observations than coefficients, including any intercept, and a
///   full-rank design.
/// * `spec` - Set the column names and intercept in [`crate::QuantileSpec`]. Provide one or
///   more strictly increasing probabilities in (0, 1), such as 0.5 for the median. Omit
///   `bootstrap` for point estimates alone or request paired resampling of individual rows
///   or whole groups.
///
/// # Returns
///
/// A [`crate::QuantileFit`] containing one solution and verification diagnostics per
/// probability. If bootstrap inference is requested, failed draws preserve their status
/// and can suppress intervals without invalidating the original estimates.
///
/// # Errors
///
/// Rejects invalid data, rank deficiency, excessive workspaces and invalid bootstrap
/// settings. Returns a calculation error for a failed or numerically unresolved solve.
///
/// # References
///
/// * Koenker and Bassett (1978), [Regression Quantiles](https://doi.org/10.2307/1913643).
///   Defines the check-loss target.
/// * Portnoy and Koenker (1997), [The Gaussian Hare and the Laplacian Tortoise: Computability
///   of Squared-Error Versus Absolute-Error Estimators](https://doi.org/10.1214/ss/1030037960).
///   The slope model uses a primal-dual interior-point solver. Intercept-only fits use order
///   statistics.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{QuantileSpec, quantile, predict_quantile};
///
/// let spec = QuantileSpec {
///     names: vec![], intercept: true, quantiles: vec![0.5], bootstrap: None,
/// };
/// let fit = quantile(&[], &[3., 8., 1., 5., 2.], &spec)?;
/// let prediction = predict_quantile(&fit, &[], &[])?;
/// assert_eq!(prediction.predictions, [vec![3.]]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn quantile(x: &[f64], y: &[f64], spec: &QuantileSpec) -> Result<QuantileFit> {
    check_names(&spec.names, spec.intercept)?;
    check_quantiles(&spec.quantiles)?;
    let mut fit = estimate(x, y, spec)?;
    if let Some(settings) = &spec.bootstrap {
        fit.uncertainty = Some(bootstrap::bootstrap(
            x,
            y,
            spec.names.len(),
            settings,
            fit.names.len() * fit.quantiles.len(),
            workspace_per_row(fit.names.len(), fit.quantiles.len()),
            |sample, outcomes, storage| estimate_coefficients(sample, outcomes, spec, storage),
        )?);
    }
    Ok(fit)
}

/// Predict conditional quantiles in the fitted order and count adjacent inversions.
///
/// # Arguments
///
/// * `fit` - A [`crate::QuantileFit`] from [`crate::quantile()`] with the coefficient
///   vectors in fitted probability order. Each vector is applied to the same new rows.
/// * `x` - One or more finite observation-major predictor rows in training units, one column
///   per slope and no constant. For a constant-only fit an empty slice requests one
///   prediction at each probability.
/// * `names` - Column labels of `x` matching the fitted slope labels exactly in spelling and
///   order. Omit the constant and use an empty list for an intercept-only fit.
///
/// # Returns
///
/// A [`crate::QuantilePrediction`] with a probability-by-observation matrix in response
/// units and the total count of adjacent inversions across those observations.
///
/// # Errors
///
/// Rejects malformed coefficient axes, incompatible labels, incomplete or nonfinite
/// rows and predictions outside finite range.
pub fn predict_quantile(
    fit: &QuantileFit,
    x: &[f64],
    names: &[String],
) -> Result<QuantilePrediction> {
    check_quantiles(&fit.quantiles)?;
    if fit.n_obs == 0
        || fit.coefficients.len() != fit.quantiles.len()
        || fit.residuals.len() != fit.quantiles.len()
        || fit
            .residuals
            .iter()
            .any(|row| row.len() != fit.n_obs || row.iter().any(|v| !v.is_finite()))
    {
        return Err(Error::Validation(
            "expected one coefficient and residual row per quantile on nonempty training data"
                .into(),
        ));
    }
    let design = regression::design::PredictionDesign::new(
        x,
        names,
        &fit.names,
        fit.intercept,
        fit.quantiles.len(),
    )?;
    let predictions = fit
        .coefficients
        .iter()
        .map(|beta| design.predict(beta))
        .collect::<Result<Vec<_>>>()?;
    Ok(QuantilePrediction {
        crossings: crossings(&predictions, fit)?,
        predictions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frisch_newton_solves_two_predictor_median_regression() {
        // Non-collinear 2-predictor noisy median regression; exact LP solution
        // verified independently via Mehrotra Frisch-Newton with u/s + v/d weights.
        let x = [
            0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 1.0, 1.0, 2.0, 3.0, 0.5, 0.5, 3.0,
        ];
        let y = [1.1, 2.8, 0.55, 2.65, 4.4, 2.02, 6.7, 0.6];
        let rows = regression::design(&x, y.len(), 2, true).expect("design");
        let problem = Problem::new(&rows, &y, 3, true).expect("problem");
        let solved = problem
            .try_frisch_newton(0.5, &rows, &y, true)
            .expect("Frisch-Newton should converge directly");
        for (got, expected) in solved.beta.iter().zip([1.018, 1.972, -0.468]) {
            assert!((got - expected).abs() < 1e-7, "{got} != {expected}");
        }
    }

    #[test]
    fn clarabel_matches_r_quantreg_with_and_without_an_intercept() {
        // quantreg 6.1 rq in the quantile.R worksheet of the econ goldens.
        // Coefficients, fitted values and objective at each quantile.
        let x = [
            -3.2, -0.1, -2.9, -1.2, -1.7, 1.7, -1.5, 0.9, -0.8, -2.3, 0.2, 1.8, 0.5, 1.5, 0.9, 1.4,
            1.4, -0.7, 1.7, -1.9, 2.6, 0.3, 3.1, -0.6, 3.7, 0.9,
        ];
        let y = [
            -4.8, -2.1, -0.9, -0.8, 2.4, 1.3, 1.7, 4.8, 3.7, 1.9, 5.6, 4.6, 7.9,
        ];
        for (intercept, expected) in [
            (
                true,
                [
                    (
                        &[0.1421360643745427, 1.5296269202633503, 0.4732991953182152][..],
                        [
                            -4.800000000000001,
                            -4.861741038771031,
                            -1.6536210680321872,
                            -1.726335040234089,
                            -2.1701536210680326,
                            1.3,
                            1.6168983174835407,
                            2.181419166057059,
                            1.9523043160204823,
                            1.8432333577176294,
                            4.2611558156547185,
                            4.6000000000000005,
                            6.227724945135333,
                        ],
                        1.6529114850036584,
                    ),
                    (
                        &[1.5487804878048783, 1.390243902439024, -0.29268292682926844][..],
                        [
                            -2.870731707317072,
                            -2.131707317073169,
                            -1.312195121951219,
                            -0.7999999999999994,
                            1.1097560975609764,
                            1.3,
                            1.8048780487804879,
                            2.390243902439024,
                            3.6999999999999997,
                            4.468292682926829,
                            5.075609756097561,
                            6.034146341463414,
                            6.429268292682926,
                        ],
                        6.087804878048781,
                    ),
                    (
                        &[3.3781120331950207, 2.0010373443983402, -0.27074688796680485][..],
                        [
                            -2.998132780082988,
                            -2.1,
                            -0.4839211618257258,
                            0.132883817427386,
                            2.3999999999999995,
                            3.29097510373444,
                            3.972510373443983,
                            4.800000000000001,
                            6.36908713692946,
                            7.294294605809128,
                            8.499585062240666,
                            9.743775933609959,
                            10.538278008298755,
                        ],
                        2.615933609958506,
                    ),
                ],
            ),
            (
                false,
                [
                    (
                        &[1.5894736842105261, 0.5456140350877193][..],
                        [
                            -5.1408771929824555,
                            -5.2642105263157895,
                            -1.7745614035087718,
                            -1.8931578947368417,
                            -2.5264912280701752,
                            1.3,
                            1.6131578947368421,
                            2.1943859649122808,
                            1.8433333333333328,
                            1.665438596491228,
                            4.296315789473684,
                            4.6,
                            6.372105263157894,
                        ],
                        1.8014561403508775,
                    ),
                    (
                        &[1.5894736842105261, 0.5456140350877192][..],
                        [
                            -5.1408771929824555,
                            -5.264210526315789,
                            -1.774561403508772,
                            -1.8931578947368417,
                            -2.5264912280701752,
                            1.2999999999999998,
                            1.613157894736842,
                            2.1943859649122803,
                            1.843333333333333,
                            1.6654385964912282,
                            4.296315789473684,
                            4.6,
                            6.372105263157894,
                        ],
                        9.007280701754386,
                    ),
                    (
                        &[1.7371428571428569, 0.5542857142857143][..],
                        [
                            -5.614285714285714,
                            -5.702857142857142,
                            -2.0108571428571422,
                            -2.1068571428571428,
                            -2.6645714285714286,
                            1.3451428571428572,
                            1.6999999999999997,
                            2.339428571428571,
                            2.0439999999999996,
                            1.8999999999999992,
                            4.682857142857142,
                            5.052571428571428,
                            6.926285714285714,
                        ],
                        16.165942857142856,
                    ),
                ],
            ),
        ] {
            let rows = regression::design(&x, y.len(), 2, intercept).unwrap();
            let problem = Problem::new(&rows, &y, 2 + usize::from(intercept), intercept).unwrap();
            for (tau, (coefficients, fitted, objective)) in
                [0.1, 0.5, 0.9].into_iter().zip(expected)
            {
                let solved = problem.solve_clarabel(tau, &rows, &y, intercept).unwrap();
                assert_eq!(solved.beta.len(), coefficients.len());
                assert_eq!(solved.fitted.len(), fitted.len());
                for (&got, &expected) in solved.beta.iter().zip(coefficients) {
                    assert!(
                        (got - expected).abs() <= 1e-10 + 1e-8 * expected.abs(),
                        "beta mismatch at tau={tau}: {got} vs {expected}"
                    );
                }
                for (&got, &expected) in solved.fitted.iter().zip(&fitted) {
                    assert!(
                        (got - expected).abs() <= 1e-10 + 1e-8 * expected.abs(),
                        "fitted mismatch at tau={tau}: {got} vs {expected}"
                    );
                }
                assert!(
                    (solved.loss - objective).abs() <= 1e-10 + 1e-8 * objective.abs(),
                    "objective mismatch at tau={tau}: {} vs {objective}",
                    solved.loss
                );
                assert!(solved.feasibility <= CHECK_TOLERANCE);
                assert!(solved.duality_gap < CHECK_TOLERANCE * (1.0 + objective));
            }
        }
    }

    #[test]
    fn clarabel_tolerance_floors_extreme_tails() {
        assert_eq!(clarabel_tolerance(0.5), 1e-11);
        assert!((clarabel_tolerance(1e-9) - 1e-12).abs() <= 1e-26);
        assert_eq!(clarabel_tolerance(1e-15), 1e-13);
        assert_eq!(clarabel_tolerance(1.0 - 1e-15), 1e-13);
    }

    #[test]
    fn sym_factor_handles_large_two_by_two_diagonals_without_overflow() {
        let a = [1e160, 0.0, 0.0, 1e160];
        let b = [2e160, -3e160];
        let factor = SymFactor::factor(&a, 2).expect("Cholesky handles 1e160 diagonal");
        let mut out = [0.0; 2];
        assert!(factor.solve(&b, &mut out));
        assert_eq!(out, [2.0, -3.0]);
    }
}
