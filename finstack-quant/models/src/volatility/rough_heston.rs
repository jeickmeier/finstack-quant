//! Rough Heston stochastic volatility model via Fourier pricing.
//!
//! Implements the rough Heston model of El Euch & Rosenbaum (2019) for
//! European option pricing using the characteristic function obtained by
//! solving a fractional Riccati equation with the implicit fractional Adams-Moulton
//! method, using step refinement to check numerical convergence.
//!
//! # Mathematical Foundation
//!
//! The rough Heston model replaces the classical Heston mean-reversion SDE
//! for instantaneous variance with a fractional Volterra equation:
//!
//! ```text
//! dS(t) = (r − q) S(t) dt + √v(t) S(t) dW₁(t)
//!
//! v(t) = v₀ + (1/Γ(α)) ∫₀ᵗ (t−s)^{α−1} κ(θ − v(s)) ds
//!        + (1/Γ(α)) ∫₀ᵗ (t−s)^{α−1} σ √v(s) dW₂(s)
//!
//! where α = H + 0.5 and H ∈ (0, 0.5) is the Hurst exponent.
//! ```
//!
//! The characteristic function φ(u, T) = E[e^{iu ln(S_T/S_0)}] is:
//!
//! ```text
//! φ(u, T) = exp(iu(r−q)T + C(u,T) + I^{1−α}D(u,T) · v₀)
//! ```
//!
//! where D(u, t) solves the fractional Riccati ODE, C(u, T) integrates
//! κθ · D over the trajectory, and I^{1−α} is the Riemann-Liouville
//! fractional integral of order 1−α (El Euch & Rosenbaum 2019, Thm 4.1).
//!
//! European option prices are computed via the Lewis (2000) single-integral
//! formula:
//!
//! ```text
//! Call = S e^{−qT} − (K e^{−rT} / π) ∫₀^∞ Re[e^{i(u−i/2)x} ψ(u − i/2) / (u² + 1/4)] du
//! ```
//!
//! where x = ln(F/K), F = S e^{(r−q)T}, and ψ is the characteristic function
//! of the demeaned log return ln(S_T/F).
//!
//! # References
//!
//! - El Euch, O. & Rosenbaum, M. (2019). "The characteristic function of rough
//!   Heston models." *Mathematical Finance*, 29(1), 3–38. `docs/REFERENCES.md#el-euch-rosenbaum-2019`
//! - Diethelm, K., Ford, N. J. & Freed, A. D. (2004). "Detailed error analysis
//!   for a fractional Adams method." *Numerical Algorithms*, 36(1), 31–52.
//! - Lewis, A. L. (2000). *Option Valuation under Stochastic Volatility*.
//!   Finance Press.
//! - Gatheral, J., Jaisson, T. & Rosenbaum, M. (2018). "Volatility is rough."
//!   *Quantitative Finance*, 18(6), 933–949. `docs/REFERENCES.md#gatheral-jaisson-rosenbaum-2018`

use num_complex::Complex64;
use std::f64::consts::PI;

use finstack_quant_core::math::special_functions::ln_gamma;

#[inline]
fn complex_max_abs(z: Complex64) -> f64 {
    z.re.abs().max(z.im.abs())
}

/// Solves the fractional Riccati ODE with implicit fractional Adams-Moulton steps.
///
/// Product integration on a uniform time grid gives a quadratic equation for
/// each new value. Solving that equation, rather than applying one explicit
/// predictor correction, prevents the mean-reversion stiffness from causing
/// the divergent trajectories of the explicit scheme. The fractional ODE for D(u, t):
///
/// ```text
/// D^α_t D(t) = F(D(t))
/// F(x) = −½(u² + iu) + (iuρσ − κ)x + ½σ²x²
/// ```
///
/// is reformulated as a Volterra integral equation and solved with product
/// integration weights.
struct FractionalRiccatiSolver {
    /// Integral order 1 − α = 0.5 − H, positive even when α rounds to one.
    terminal_weights: Vec<f64>,
    /// Coefficient of the final D(T) in the fractional terminal integral.
    terminal_endpoint: f64,
    /// Coefficient of D(0) in the terminal fractional integral.
    terminal_initial: f64,
    /// Number of time discretization steps.
    num_steps: usize,
    /// Uniform step size h = T / num_steps.
    step_size: f64,
    /// Product-integration weights for prior values, stored in reverse lag order
    /// for forward contiguous convolution.
    history_weights_rev: Vec<f64>,
    /// Special product-integration weight on the initial value at each step.
    initial_weights: Vec<f64>,
    /// Coefficient of the implicit endpoint contribution.
    endpoint_weight: f64,
}

// Interior second difference of x^(1+order) centered at lag+1.
// The even binomial terms are positive; subsequent ratios are bounded by d².
fn interior_weight(order: f64, lag: usize) -> f64 {
    if lag == 0 {
        return 2.0 * (order * std::f64::consts::LN_2).exp_m1();
    }
    let x = (lag + 1) as f64;
    let d2 = 1.0 / (x * x);
    let p = 1.0 + order;
    let mut term = 1.0;
    let mut acc = 1.0;
    for k in (2..128).step_by(2) {
        let k = k as f64;
        term *= (p - k) * (p - k - 1.0) * d2 / ((k + 1.0) * (k + 2.0));
        acc += term;
        if term * d2 / (1.0 - d2) <= f64::EPSILON * 0.25 * acc {
            break;
        }
    }
    p * order * x.powf(order - 1.0) * acc
}

// Coefficient of the initial endpoint. Subtract the linear terms before
// multiplication so the small positive weight survives near the classical limit.
fn initial_weight(order: f64, lag: usize) -> f64 {
    if lag == 0 {
        return order;
    }
    let j = lag as f64;
    let x = 1.0 / j;
    let log = x.ln_1p();
    let log_remainder = if x < 1e-3 {
        x * x * (-0.5 + x * (1.0 / 3.0 + x * (-0.25 + x * (0.2 - x / 6.0))))
    } else {
        log - x
    };
    let z = -order * log;
    let exp_remainder = if z.abs() < 1e-3 {
        z * z * (0.5 + z * (1.0 / 6.0 + z * (1.0 / 24.0 + z * (1.0 / 120.0 + z / 720.0))))
    } else {
        z.exp_m1() - z
    };
    (j + 1.0).powf(order) * j * (exp_remainder - order * log_remainder)
}

impl FractionalRiccatiSolver {
    /// Create a new solver for given Hurst exponent, maturity, and step count.
    ///
    /// # Arguments
    ///
    /// * `hurst` - Hurst exponent H ∈ (0, 0.5)
    /// * `maturity` - Time to expiry T > 0
    /// * `num_steps` - Positive number of equally spaced time steps.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid grid inputs, an unrepresentable time step
    /// or weight, or a grid too large to allocate.
    pub fn new(hurst: f64, maturity: f64, num_steps: usize) -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::Error;

        if !(hurst > 0.0 && hurst < 0.5 && maturity.is_finite() && maturity > 0.0 && num_steps > 0)
        {
            return Err(Error::Validation(
                "Riccati solver requires 0 < H < 0.5, finite positive maturity, and positive steps"
                    .into(),
            ));
        }
        let alpha = hurst + 0.5;
        let step_size = maturity / num_steps as f64;
        let endpoint_weight = step_size.powf(alpha) / ln_gamma(alpha + 2.0)?.exp();
        if step_size == 0.0 || endpoint_weight == 0.0 || !endpoint_weight.is_finite() {
            return Err(Error::Internal(
                "unrepresentable Riccati grid weight".into(),
            ));
        }
        let integral_order = 0.5 - hurst;
        let terminal_endpoint =
            step_size.powf(integral_order) / ln_gamma(integral_order + 2.0)?.exp();
        let mut terminal_weights = Vec::new();
        let mut history_weights = Vec::new();
        let mut initial_weights = Vec::new();
        for weights in [
            &mut history_weights,
            &mut initial_weights,
            &mut terminal_weights,
        ] {
            weights
                .try_reserve_exact(num_steps)
                .map_err(|err| Error::Internal(format!("Riccati grid allocation failed: {err}")))?;
        }
        for index in 0..num_steps {
            let history = interior_weight(alpha, index) * endpoint_weight;
            terminal_weights.push(interior_weight(integral_order, index) * terminal_endpoint);
            let initial = initial_weight(alpha, index) * endpoint_weight;
            if !history.is_finite() || !initial.is_finite() {
                return Err(Error::Internal(
                    "non-finite Riccati integration weight".into(),
                ));
            }
            history_weights.push(history);
            initial_weights.push(initial);
        }
        history_weights.reverse();
        Ok(Self {
            terminal_weights,
            terminal_endpoint,
            terminal_initial: initial_weight(integral_order, num_steps - 1) * terminal_endpoint,
            num_steps,
            step_size,
            history_weights_rev: history_weights,
            initial_weights,
            endpoint_weight,
        })
    }

    /// Solve D(u, t_j) into caller-owned scratch buffers for all time grid points
    /// j = 0, ..., num_steps.
    fn solve_d_into(
        &self,
        u: Complex64,
        kappa: f64,
        sigma: f64,
        rho: f64,
        d: &mut Vec<Complex64>,
        f_vals: &mut Vec<Complex64>,
    ) -> finstack_quant_core::Result<()> {
        let n = self.num_steps;

        // Riccati coefficients: F(D) = a + b*D + c*D^2
        let iu = Complex64::i() * u;
        let a = if u.im.to_bits() == (-0.5_f64).to_bits() {
            Complex64::new(-0.5 * (u.re * u.re + 0.25), 0.0)
        } else {
            -0.5 * (u * u + iu)
        };
        let b = iu * rho * sigma - kappa;
        let c = Complex64::new(0.5 * sigma * sigma, 0.0);

        let f = |val: Complex64| -> Complex64 { a + b * val + c * val * val };

        d.resize(n + 1, Complex64::new(0.0, 0.0));
        d.fill(Complex64::new(0.0, 0.0));
        f_vals.resize(n + 1, Complex64::new(0.0, 0.0));
        f_vals[0] = f(d[0]); // f(D(0)) = f(0) = a

        let a_w = a * self.endpoint_weight;
        let b_w = b * self.endpoint_weight;
        let minus_linear = Complex64::new(1.0, 0.0) - b_w;
        let quadratic = c * self.endpoint_weight;
        if sigma > 0.0 && (quadratic.re == 0.0 || !quadratic.is_finite()) {
            return Err(finstack_quant_core::Error::Internal(
                "unrepresentable positive Riccati quadratic coefficient".into(),
            ));
        }
        if !minus_linear.is_finite() || minus_linear.re <= 0.0 {
            return Err(finstack_quant_core::Error::Internal(format!(
                "rough Heston Riccati root or trajectory unresolved at frequency {u}, step 0"
            )));
        }
        let inv_ml = Complex64::new(1.0, 0.0) / minus_linear;
        let chi_scale = (4.0 * quadratic) * (inv_ml * inv_ml);
        let two_inv_ml = 2.0 * inv_ml;
        let rev_len = self.history_weights_rev.len();

        for step in 0..n {
            let mut correction = Complex64::default();
            let mut history = f_vals[0] * self.initial_weights[step];
            let weights_slice = &self.history_weights_rev[rev_len - step..rev_len];
            for (&f_j, &w_j) in f_vals[1..=step].iter().zip(weights_slice) {
                let addend = f_j * w_j - correction;
                let next = history + addend;
                correction = (next - history) - addend;
                history = next;
            }
            let constant = history + a_w;
            let chi = chi_scale * constant;
            if !chi.is_finite() || (chi.im == 0.0 && chi.re >= 1.0) {
                return Err(finstack_quant_core::Error::Internal(format!(
                    "rough Heston Riccati root or trajectory unresolved at frequency {u}, step {step}"
                )));
            }
            let endpoint = (two_inv_ml * constant) / (1.0 + (1.0 - chi).sqrt());
            d[step + 1] = endpoint;
            let linear = b_w * endpoint;
            let quadratic_term = (quadratic * endpoint) * endpoint;
            let diff = endpoint - (constant + linear + quadratic_term);
            let res_max = complex_max_abs(diff);
            let scale_max = complex_max_abs(endpoint)
                + complex_max_abs(constant)
                + complex_max_abs(linear)
                + complex_max_abs(quadratic_term);
            if !res_max.is_finite() || !scale_max.is_finite() {
                return Err(finstack_quant_core::Error::Internal(format!(
                    "rough Heston implicit residual unresolved at frequency {u}, step {step}"
                )));
            }
            if res_max > 32.0 * f64::EPSILON * scale_max {
                let residual = diff.norm();
                let scale =
                    endpoint.norm() + constant.norm() + linear.norm() + quadratic_term.norm();
                if !residual.is_finite()
                    || !scale.is_finite()
                    || residual > 64.0 * f64::EPSILON * scale
                {
                    return Err(finstack_quant_core::Error::Internal(format!(
                        "rough Heston implicit residual unresolved at frequency {u}, step {step}"
                    )));
                }
            }
            let f_next = f(endpoint);
            f_vals[step + 1] = f_next;
            if !endpoint.is_finite() || !f_next.is_finite() {
                return Err(finstack_quant_core::Error::Internal(format!(
                    "rough Heston Riccati root or trajectory unresolved at frequency {u}, step {step}"
                )));
            }
        }

        Ok(())
    }

    /// Solve D(u, t_j) for all time grid points j = 0, ..., num_steps.
    ///
    /// Returns a vector of length `num_steps + 1` with D(u, 0) = 0.
    ///
    /// The Riccati function is F(D) = a + b·D + c·D² where:
    /// - a = −½(u² + iu)
    /// - b = iuρσ − κ
    /// - c = ½σ²
    ///
    /// # Arguments
    ///
    /// * `u` - U used by the algorithm, subject to the enclosing type invariants and documented units.
    /// * `kappa` - Mean-reversion speed of the stochastic volatility or short-rate factor
    /// * `sigma` - Diffusion volatility of the process in decimal annual units
    /// * `rho` - Instantaneous correlation between Brownian drivers, in `[-1, 1]`
    #[cfg(test)]
    pub fn solve_d(
        &self,
        u: Complex64,
        kappa: f64,
        sigma: f64,
        rho: f64,
    ) -> finstack_quant_core::Result<Vec<Complex64>> {
        let mut d = Vec::new();
        let mut f_vals = Vec::new();
        self.solve_d_into(u, kappa, sigma, rho, &mut d, &mut f_vals)?;
        Ok(d)
    }

    /// Compute C(u, T) = κθ · ∫₀ᵀ D(u, s) ds via the trapezoidal rule.
    ///
    /// # Arguments
    ///
    /// * `d_trajectory` - Complex Riccati solution D at each grid point, in chronological order.
    /// * `kappa` - Mean reversion speed
    /// * `theta` - Long-run variance
    pub fn solve_c(&self, d_trajectory: &[Complex64], kappa: f64, theta: f64) -> Complex64 {
        let h = self.step_size;
        let kappa_theta = Complex64::new(kappa * theta, 0.0);

        let mut integral = Complex64::new(0.0, 0.0);
        for j in 0..d_trajectory.len().saturating_sub(1) {
            integral += (d_trajectory[j] + d_trajectory[j + 1]) * 0.5 * h;
        }

        kappa_theta * integral
    }

    /// Compute the Riemann-Liouville fractional integral `I^{1−α}D(T)`:
    ///
    /// ```text
    /// I^{1−α}D(T) = (1/Γ(1−α)) ∫₀ᵀ (T−s)^{−α} D(s) ds
    /// ```
    ///
    /// This is the coefficient of v₀ in the rough Heston characteristic
    /// function (El Euch & Rosenbaum 2019, Thm 4.1). Using `D(T)` instead is
    /// correct only at α = 1 (classical Heston); see .
    ///
    /// The integral is evaluated by product integration: `D` is taken
    /// piecewise-linear on the solver grid and the kernel moments
    /// `∫ τ^{−α} dτ` and `∫ τ^{1−α} dτ` are integrated exactly per segment,
    /// which handles the integrable endpoint singularity at s = T.
    ///
    /// # Arguments
    ///
    /// * `d_trajectory` - Complex Riccati solution D at each grid point, in chronological order.
    pub fn fractional_integral_d(&self, d_trajectory: &[Complex64]) -> Complex64 {
        let Some((&last, earlier)) = d_trajectory.split_last() else {
            return Complex64::default();
        };
        let mut sum = last * self.terminal_endpoint
            + earlier.first().copied().unwrap_or_default() * self.terminal_initial;
        for (&value, &weight) in earlier.iter().skip(1).rev().zip(&self.terminal_weights) {
            sum += value * weight;
        }
        sum
    }
}

/// Rough Heston model parameters for Fourier-based European option pricing.
///
/// # Parameters
///
/// | Parameter | Symbol | Range | Market Role |
/// |-----------|--------|-------|-------------|
/// | v0 | v₀ | > 0 | Initial variance |
/// | kappa | κ | > 0 | Mean reversion speed |
/// | theta | θ | > 0 | Long-run variance |
/// | vol_of_vol | σᵥ | > 0 | Vol-of-vol |
/// | rho | ρ | (−1, 1) | Spot-vol correlation |
/// | hurst | H | (0, 0.5) | Roughness (Hurst exponent) |
///
/// # Examples
///
/// ```rust
/// use finstack_quant_models::volatility::rough_heston::RoughHestonFourierParams;
///
/// let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).unwrap();
/// let contract = finstack_quant_models::types::OptionContractParams {
///     spot: 100.0, strike: 100.0, rate: 0.05, dividend_yield: 0.0,
///     time_to_expiry: 1.0, option_type: finstack_quant_models::types::OptionType::Call,
/// };
/// let controls = finstack_quant_models::volatility::rough_heston::RoughHestonControls::new(0.001, 0.001).unwrap();
/// let call = params.price_european(&contract, &controls).unwrap();
/// assert!(call > 0.0 && call < 100.0);
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(try_from = "RawRoughHestonFourierParams")]
pub struct RoughHestonFourierParams {
    /// Positive initial variance.
    v0: f64,
    /// Positive annual speed of mean reversion.
    kappa: f64,
    /// Positive long-run variance.
    theta: f64,
    /// Positive annual volatility of variance.
    vol_of_vol: f64,
    /// Instantaneous spot–variance correlation in (−1, 1).
    rho: f64,
    /// Hurst exponent (0 < H < 0.5 for rough regime).
    hurst: f64,
}

/// Raw deserialization state of [`RoughHestonFourierParams`].
///
/// Mirrors the serialized (flat) field layout exactly; conversion runs
/// [`RoughHestonFourierParams::new`] validation, including the strictly positive rough-model variance domain.
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawRoughHestonFourierParams {
    /// Initial variance.
    v0: f64,
    /// Mean reversion speed.
    kappa: f64,
    /// Long-run variance.
    theta: f64,
    /// Vol-of-vol.
    vol_of_vol: f64,
    /// Spot-vol correlation.
    rho: f64,
    /// Hurst exponent.
    hurst: f64,
}

impl TryFrom<RawRoughHestonFourierParams> for RoughHestonFourierParams {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawRoughHestonFourierParams) -> finstack_quant_core::Result<Self> {
        Self::new(
            raw.v0,
            raw.kappa,
            raw.theta,
            raw.vol_of_vol,
            raw.rho,
            raw.hurst,
        )
    }
}

/// Explicit error controls for a discounted rough Heston premium.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(try_from = "RawControls")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct RoughHestonControls {
    /// Positive absolute tolerance in discounted premium per unit.
    #[schemars(extend("exclusiveMinimum"=0.0))]
    price_abs_tol: f64,
    /// Relative tolerance strictly between zero and one, applied to time value.
    #[schemars(extend("exclusiveMinimum"=0.0, "exclusiveMaximum"=1.0))]
    price_rel_tol: f64,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawControls {
    price_abs_tol: f64,
    price_rel_tol: f64,
}
impl TryFrom<RawControls> for RoughHestonControls {
    type Error = finstack_quant_core::Error;
    fn try_from(raw: RawControls) -> finstack_quant_core::Result<Self> {
        Self::new(raw.price_abs_tol, raw.price_rel_tol)
    }
}
impl RoughHestonControls {
    /// Construct validated premium tolerances.
    ///
    /// # Arguments
    /// * `price_abs_tol` - Finite positive tolerance in discounted premium units.
    /// * `price_rel_tol` - Fraction of positive time value, strictly between zero and one.
    pub fn new(price_abs_tol: f64, price_rel_tol: f64) -> finstack_quant_core::Result<Self> {
        if !price_abs_tol.is_finite()
            || price_abs_tol <= 0.0
            || !(price_rel_tol > 0.0 && price_rel_tol < 1.0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "rough Heston requires positive finite absolute and (0,1) relative tolerance"
                    .into(),
            ));
        }
        Ok(Self {
            price_abs_tol,
            price_rel_tol,
        })
    }
}

#[cfg(test)]
const INITIAL_RICCATI_STEPS: usize = 200;
#[cfg(test)]
const MAX_CHARACTERISTIC_STEPS: usize = 3200;
#[cfg(test)]
const CHARACTERISTIC_TOLERANCE: f64 = 1e-6;
const GL_ORDER: usize = 16;

impl RoughHestonFourierParams {
    /// Construct validated rough Heston parameters.
    ///
    /// # Arguments
    ///
    /// * `v0` - Positive initial variance level.
    /// * `kappa` - Positive annual mean-reversion speed of variance.
    /// * `theta` - Positive long-run variance level.
    /// * `vol_of_vol` - Positive annualized volatility of variance.
    /// * `rho` - Spot-variance correlation in the open interval `(-1, 1)`.
    /// * `hurst` - Hurst exponent in the open interval `(0, 0.5)`.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - `v0 <= 0` or non-finite
    /// - `kappa <= 0` or non-finite
    /// - `theta <= 0` or non-finite
    /// - `vol_of_vol <= 0` or non-finite
    /// - `rho` not in `(-1, 1)` or non-finite
    /// - `hurst` not in `(0, 0.5)` or non-finite
    pub fn new(
        v0: f64,
        kappa: f64,
        theta: f64,
        vol_of_vol: f64,
        rho: f64,
        hurst: f64,
    ) -> finstack_quant_core::Result<Self> {
        let params = Self {
            v0,
            kappa,
            theta,
            vol_of_vol,
            rho,
            hurst,
        };
        params.validate()?;
        Ok(params)
    }

    fn validate(&self) -> finstack_quant_core::Result<()> {
        for (name, value) in [
            ("v0", self.v0),
            ("kappa", self.kappa),
            ("theta", self.theta),
            ("vol_of_vol", self.vol_of_vol),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "rough Heston Fourier {name} must be strictly positive and finite, got {value}"
                )));
            }
        }
        if !(self.rho > -1.0 && self.rho < 1.0 && self.hurst > 0.0 && self.hurst < 0.5) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rough Heston Fourier requires rho in (-1, 1) and hurst in (0, 0.5), got {} and {}",
                self.rho, self.hurst
            )));
        }
        Ok(())
    }

    /// Compute the risk-neutral characteristic function φ(u, T).
    ///
    /// Returns E[exp(iu · ln(S_T / S_0))] under the risk-neutral measure:
    ///
    /// ```text
    /// φ(u, T) = exp(iu(r−q)T + C(u,T) + I^{1−α}D(u,T) · v₀)
    /// ```
    ///
    /// The v₀ coefficient is the fractional integral `I^{1−α}D(T)`, not
    /// `D(T)` (El Euch & Rosenbaum 2019, Thm 4.1; .
    ///
    /// # Arguments
    ///
    /// * `u` - Fourier frequency (complex)
    /// * `r` - Risk-free rate
    /// * `q` - Dividend yield
    /// * `t` - Finite non-negative time to expiry in years.
    ///
    /// # Returns
    ///
    /// The characteristic function, or complex NaN when inputs are invalid,
    /// any solver value is non-finite, or step refinement does not converge
    /// within 3,200 steps at absolute tolerance `1e-6`.
    #[cfg(test)]
    fn char_func(&self, u: Complex64, r: f64, q: f64, t: f64) -> Complex64 {
        if !u.is_finite() || !r.is_finite() || !q.is_finite() || !t.is_finite() || t < 0.0 {
            return Complex64::new(f64::NAN, f64::NAN);
        }
        if t == 0.0 {
            return Complex64::new(1.0, 0.0);
        }
        let drift = Complex64::i() * u * (r - q) * t;
        let mut previous: Option<Complex64> = None;
        let mut steps = INITIAL_RICCATI_STEPS;
        while steps <= MAX_CHARACTERISTIC_STEPS {
            let Ok(solver) = FractionalRiccatiSolver::new(self.hurst, t, steps) else {
                return Complex64::new(f64::NAN, f64::NAN);
            };
            let value = self
                .demeaned_char_func(&solver, u)
                .ok()
                .map(|value| value * drift.exp());
            if let (Some(current), Some(prior)) = (value, previous)
                && (current - prior).norm() <= CHARACTERISTIC_TOLERANCE
            {
                return current;
            }
            previous = value;
            steps *= 2;
        }
        Complex64::new(f64::NAN, f64::NAN)
    }

    /// Evaluate the demeaned characteristic function without concealing solver failure.
    #[cfg(test)]
    fn demeaned_char_func(
        &self,
        solver: &FractionalRiccatiSolver,
        u: Complex64,
    ) -> finstack_quant_core::Result<Complex64> {
        let mut d = Vec::new();
        let mut f_vals = Vec::new();
        self.demeaned_char_func_with_scratch(solver, u, &mut d, &mut f_vals)
    }

    /// Evaluate the demeaned characteristic function using caller-owned scratch buffers.
    fn demeaned_char_func_with_scratch(
        &self,
        solver: &FractionalRiccatiSolver,
        u: Complex64,
        d: &mut Vec<Complex64>,
        f_vals: &mut Vec<Complex64>,
    ) -> finstack_quant_core::Result<Complex64> {
        solver.solve_d_into(u, self.kappa, self.vol_of_vol, self.rho, d, f_vals)?;
        let exponent =
            solver.solve_c(d, self.kappa, self.theta) + solver.fractional_integral_d(d) * self.v0;
        if !exponent.is_finite() || (u.im.to_bits() == (-0.5_f64).to_bits() && exponent.re > 0.0) {
            return Err(finstack_quant_core::Error::Internal(format!(
                "rough Heston half-contour exponent unresolved at frequency {u}"
            )));
        }
        let value = exponent.exp();
        if value.is_finite() {
            Ok(value)
        } else {
            Err(finstack_quant_core::Error::Internal(format!(
                "rough Heston transform outside range at frequency {u}"
            )))
        }
    }

    /// Price a European option with separate Lewis-tail, quadrature, and time-discretization checks.
    ///
    /// # Arguments
    /// * `contract` - Positive spot and strike, annual continuous rates, expiry in model years and payoff side.
    /// * `controls` - Absolute premium and relative time-value tolerances, checked before native rounding.
    ///
    /// # Errors
    /// Returns an error for invalid inputs, unresolved payoff bounds, or exhaustion of the
    /// 8,192-step, 65,536-node or cumulative 2^32 Riccati-operation budget.
    pub fn price_european(
        &self,
        contract: &crate::types::OptionContractParams,
        controls: &RoughHestonControls,
    ) -> finstack_quant_core::Result<f64> {
        use finstack_quant_core::{Error, InputError};
        use std::collections::BTreeMap;
        contract.validate()?;
        self.validate()?;
        let t = contract.time_to_expiry;
        if t == 0.0 {
            return Ok(contract
                .option_type
                .intrinsic(contract.spot, contract.strike));
        }
        let relative = (contract.spot - contract.strike) / contract.strike;
        let log_ratio = if relative.abs() < 0.5 {
            relative.ln_1p()
        } else {
            contract.spot.ln() - contract.strike.ln()
        };
        let m = log_ratio + (contract.rate - contract.dividend_yield) * t;
        let (large, large_rate) = if m >= 0.0 {
            (contract.spot, contract.dividend_yield)
        } else {
            (contract.strike, contract.rate)
        };
        let scale = if large_rate == 0.0 {
            large
        } else {
            (large.ln() - large_rate * t).exp()
        };
        let small = (-m.abs()).exp();
        let cross = (-0.5 * m.abs()).exp();
        if !m.is_finite() || !scale.is_finite() || scale <= 0.0 || small <= 0.0 {
            return Err(Error::Internal(
                "rough Heston discounted payoff geometry is unresolved".into(),
            ));
        }
        let tau = (controls.price_abs_tol / scale).next_down();
        let mut cutoff: f64 = 8.0;
        let mut nodes = 0_u64;
        let mut work = 0_u64;
        let mut steps = 128_usize;
        let mut panels = 1_usize;
        let failure = |gate: &str, nodes: u64, err: f64, cutoff: f64| {
            Error::from(InputError::SolverConvergenceFailed {
                iterations: nodes as usize,
                residual: err,
                last_x: cutoff,
                reason: format!("rough Heston {gate}"),
            })
        };
        let mut solvers: BTreeMap<usize, FractionalRiccatiSolver> = BTreeMap::new();
        for _ in 0..64 {
            let tail = self.tail_bound(t, cutoff, cross)?;
            if tail > tau / 8.0 {
                cutoff *= 2.0;
                continue;
            }
            let mut cache = BTreeMap::new();
            loop {
                let mut values = [[0.0; 3]; 3];
                let mut time_error = 0.0_f64;
                let mut mesh_error = 0.0_f64;
                let mut mass = 0.0;
                let mut in_bounds = true;
                let mut near_bounds = true;
                for (i, time_level) in [steps, 2 * steps, 4 * steps].into_iter().enumerate() {
                    for (j, mesh_level) in [panels, 2 * panels, 4 * panels].into_iter().enumerate()
                    {
                        let pair = (time_level, mesh_level);
                        let (value, absolute_mass) = if let Some(&cached) = cache.get(&pair) {
                            cached
                        } else {
                            let count = 3 * GL_ORDER as u64 * mesh_level as u64;
                            let n = time_level as u64;
                            let operations = count * (n * (n + 1) / 2 + n);
                            if time_level > 8192
                                || nodes + count > 65536
                                || operations > (1_u64 << 32) - work
                            {
                                return Err(failure(
                                    "exhausted joint time/mesh work budget",
                                    nodes,
                                    tail,
                                    cutoff,
                                ));
                            }
                            nodes += count;
                            work += operations;
                            let solver = match solvers.entry(time_level) {
                                std::collections::btree_map::Entry::Occupied(entry) => {
                                    entry.into_mut()
                                }
                                std::collections::btree_map::Entry::Vacant(entry) => entry.insert(
                                    FractionalRiccatiSolver::new(self.hurst, t, time_level)?,
                                ),
                            };
                            let (sum, abs_sum) =
                                self.lewis_grid_with_solver(solver, m, mesh_level, cutoff)?;
                            let result = (small - cross * sum / PI, small + cross * abs_sum / PI);
                            cache.insert(pair, result);
                            result
                        };
                        values[i][j] = value;
                        mass = absolute_mass;
                        in_bounds &= value > 0.0 && value < small;
                        near_bounds &= value >= -tail && value <= small + tail;
                        if i > 0 {
                            time_error = time_error.max((value - values[i - 1][j]).abs());
                        }
                        if j > 0 {
                            mesh_error = mesh_error.max((value - values[i][j - 1]).abs());
                        }
                    }
                }
                let time_value = values[2][2];
                let error = tail + time_error + mesh_error + 64.0 * f64::EPSILON * mass;
                if in_bounds
                    && error <= tau.min(controls.price_rel_tol * time_value)
                    && error < small - time_value
                {
                    let itm = (contract.option_type == crate::types::OptionType::Call) == (m > 0.0);
                    let intrinsic = if itm { -(-m.abs()).exp_m1() } else { 0.0 };
                    let result = scale * (intrinsic + time_value);
                    if result.is_finite() && result > 0.0 {
                        return Ok(result);
                    }
                    return Err(Error::Internal(
                        "rough Heston native premium out of range".into(),
                    ));
                }
                if tail > time_error && tail > mesh_error && near_bounds {
                    cutoff *= 2.0;
                    break;
                }
                if time_error >= mesh_error {
                    steps *= 2;
                } else {
                    panels *= 2;
                }
            }
        }
        Err(failure(
            "omitted frequency tail unresolved",
            nodes,
            f64::INFINITY,
            cutoff,
        ))
    }

    /// Comparison bound on the normalized Lewis premium beyond the cutoff.
    /// The scalar fractional Riccati comparison gives `-Re(log φ(x-i/2)) ≥ G(x)`
    /// with `G(x)/x` increasing. For `x ≥ u` the modulus is therefore at most
    /// `exp(-G(u) x/u)`. Integrating this exponential with denominator bounded
    /// by `1/u²` gives `cross exp(-G(u))/(π u G(u))`.
    /// See `docs/decisions/financial/models-analytic/rough-heston-riccati.md`, decisions 16–17.
    fn tail_bound(&self, t: f64, u: f64, cross: f64) -> finstack_quant_core::Result<f64> {
        let bt = t.max(t.sqrt());
        let ct = t * t.min(t.sqrt());
        let bu = self.kappa + self.rho.abs() * self.vol_of_vol / 2.0 + self.vol_of_vol * u;
        let s = (1.0 - self.rho) * (1.0 + self.rho) * u * u / 2.0;
        let g = (s * (self.v0 * t + self.kappa * self.theta * ct / 2.0) / (1.0 + 2.0 * bu * bt)
            * (1.0 - 32.0 * f64::EPSILON))
            .next_down();
        if !g.is_finite() || g <= 0.0 {
            return Err(finstack_quant_core::Error::Internal(
                "rough Heston tail enclosure unresolved".into(),
            ));
        }
        let power = (10.0 * g / 7.0).next_down().floor().clamp(0.0, 1022.0) as i32;
        Ok(
            (cross.next_up() * 2.0_f64.powi(-power) / (3.0 * u * g) * (1.0 + 16.0 * f64::EPSILON))
                .next_up(),
        )
    }

    #[cfg(test)]
    fn lewis_grid(
        &self,
        t: f64,
        m: f64,
        steps: usize,
        panels: usize,
        cutoff: f64,
    ) -> finstack_quant_core::Result<(f64, f64)> {
        let solver = FractionalRiccatiSolver::new(self.hurst, t, steps)?;
        self.lewis_grid_with_solver(&solver, m, panels, cutoff)
    }

    fn lewis_grid_with_solver(
        &self,
        solver: &FractionalRiccatiSolver,
        m: f64,
        panels: usize,
        cutoff: f64,
    ) -> finstack_quant_core::Result<(f64, f64)> {
        use finstack_quant_core::math::{
            integration::gauss_legendre_grid, summation::NeumaierAccumulator,
        };
        let mut nodes = Vec::with_capacity(3 * GL_ORDER * panels);
        for (lo, hi) in [(0.0, 1.0), (1.0, 5.0), (5.0, cutoff)] {
            nodes.extend(gauss_legendre_grid(lo, hi, GL_ORDER, panels)?);
        }

        let eval_node = |d: &mut Vec<Complex64>,
                         f_vals: &mut Vec<Complex64>,
                         u: f64,
                         w: f64|
         -> finstack_quant_core::Result<f64> {
            let cf =
                self.demeaned_char_func_with_scratch(solver, Complex64::new(u, -0.5), d, f_vals)?;
            let phase = u * m;
            if !phase.is_finite() || phase.abs() > 1.0 / f64::EPSILON {
                return Err(finstack_quant_core::Error::Internal(
                    "rough Heston oscillatory phase unresolved".into(),
                ));
            }
            let (sin_p, cos_p) = phase.sin_cos();
            let re = cos_p * cf.re - sin_p * cf.im;
            Ok(w * re / (u * u + 0.25))
        };

        let mut sum = NeumaierAccumulator::new();
        let mut mass = NeumaierAccumulator::new();

        #[cfg(not(target_arch = "wasm32"))]
        {
            use rayon::prelude::*;
            let terms = nodes
                .into_par_iter()
                .map_init(
                    || (Vec::new(), Vec::new()),
                    |(d, f_vals), (u, w)| eval_node(d, f_vals, u, w),
                )
                .collect::<finstack_quant_core::Result<Vec<f64>>>()?;
            for term in terms {
                sum.add(term)?;
                mass.add(term.abs())?;
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mut d = Vec::new();
            let mut f_vals = Vec::new();
            for (u, w) in nodes {
                let term = eval_node(&mut d, &mut f_vals, u, w)?;
                sum.add(term)?;
                mass.add(term.abs())?;
            }
        }

        Ok((sum.get_total()?, mass.get_total()?))
    }
}

#[cfg(test)]
#[path = "tests/rough_heston.rs"]
mod tests;
