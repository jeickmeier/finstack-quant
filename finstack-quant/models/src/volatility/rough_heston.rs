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
    /// * `d_trajectory` - D values at each grid point (from [`solve_d`](Self::solve_d))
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
    /// * `d_trajectory` - D values at each grid point (from [`solve_d`](Self::solve_d))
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
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
#[derive(Debug, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(try_from = "RawControls")]
#[cfg_attr(feature = "json-schema", schemars(!try_from, deny_unknown_fields))]
pub struct RoughHestonControls {
    /// Positive absolute tolerance in discounted premium per unit.
    #[cfg_attr(feature = "json-schema", schemars(extend("exclusiveMinimum"=0.0)))]
    price_abs_tol: f64,
    /// Relative tolerance strictly between zero and one, applied to time value.
    #[cfg_attr(feature = "json-schema", schemars(extend("exclusiveMinimum"=0.0, "exclusiveMaximum"=1.0)))]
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
mod tests {
    use super::*;
    fn price(
        params: &RoughHestonFourierParams,
        spot: f64,
        strike: f64,
        rate: f64,
        dividend_yield: f64,
        time_to_expiry: f64,
        call: bool,
    ) -> f64 {
        let contract = crate::types::OptionContractParams {
            spot,
            strike,
            rate,
            dividend_yield,
            time_to_expiry,
            option_type: crate::types::OptionType::from(call),
        };
        let controls = RoughHestonControls::new(1e-3, 1e-3).unwrap();
        params.price_european(&contract, &controls).unwrap()
    }

    #[test]
    fn implicit_riccati_is_finite_across_stiff_lewis_contour() {
        let solver = FractionalRiccatiSolver::new(0.1, 10.0, 200).expect("valid Riccati grid");
        for frequency in [0.1, 1.0, 10.0, 50.0, 100.0, 200.0] {
            let trajectory = solver
                .solve_d(Complex64::new(frequency, -0.5), 10.0, 0.3, -0.7)
                .unwrap();
            assert!(trajectory.iter().all(|value| value.is_finite()));
        }
    }

    #[test]
    fn stiff_rough_heston_price_matches_refined_native_solver() {
        let params = RoughHestonFourierParams::new(0.04, 10.0, 0.04, 0.3, -0.7, 0.1)
            .expect("valid stiff parameters");
        let price = price(&params, 100.0, 100.0, 0.0, 0.0, 10.0, true);
        let refined = 100.0 - 100.0 * params.lewis_grid(10.0, 0.0, 1600, 16, 256.0).unwrap().0 / PI;
        assert!(price > 20.0 && price < 30.0, "stiff ATM call: {price}");
        assert!(
            (price - refined).abs() < 1e-3,
            "price={price}, refined={refined}"
        );
    }

    #[test]
    fn deterministic_variance_limit_matches_gaussian_characteristic_and_black_price() {
        let params = RoughHestonFourierParams::new(0.04, 10.0, 0.04, 1e-8, 0.0, 0.1)
            .expect("valid deterministic limit");
        let frequency = Complex64::new(1.0, 0.0);
        let actual = params.char_func(frequency, 0.0, 0.0, 10.0);
        let gaussian =
            (-0.5 * 0.04 * 10.0 * (frequency * frequency + Complex64::i() * frequency)).exp();
        assert!(
            (actual - gaussian).norm() < 2e-6,
            "actual={actual}, gaussian={gaussian}"
        );
        let price = price(&params, 100.0, 100.0, 0.0, 0.0, 10.0, true);
        let black = crate::closed_form::black_call(100.0, 100.0, 0.2, 10.0);
        assert!((price - black).abs() < 1e-4, "rough={price}, Black={black}");
    }

    #[test]
    fn failed_rough_heston_nodes_remain_visible() {
        let base = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1)
            .expect("valid base parameters");
        let params = RoughHestonFourierParams {
            vol_of_vol: f64::INFINITY,
            ..base
        };
        let contract = crate::types::OptionContractParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.0,
            dividend_yield: 0.0,
            time_to_expiry: 1.0,
            option_type: crate::types::OptionType::Call,
        };
        assert!(
            params
                .price_european(&contract, &RoughHestonControls::new(1e-4, 1e-4).unwrap())
                .is_err()
        );
    }

    #[test]
    fn valid_params() {
        assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).is_ok());
    }

    #[test]
    fn rejects_invalid_v0() {
        assert!(RoughHestonFourierParams::new(0.0, 2.0, 0.04, 0.3, -0.7, 0.1).is_err());
        assert!(RoughHestonFourierParams::new(-0.01, 2.0, 0.04, 0.3, -0.7, 0.1).is_err());
        assert!(RoughHestonFourierParams::new(f64::NAN, 2.0, 0.04, 0.3, -0.7, 0.1).is_err());
    }

    #[test]
    fn rejects_invalid_kappa() {
        assert!(RoughHestonFourierParams::new(0.04, 0.0, 0.04, 0.3, -0.7, 0.1).is_err());
        assert!(RoughHestonFourierParams::new(0.04, -1.0, 0.04, 0.3, -0.7, 0.1).is_err());
    }

    #[test]
    fn rejects_invalid_theta() {
        assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.0, 0.3, -0.7, 0.1).is_err());
    }

    #[test]
    fn rejects_invalid_sigma() {
        assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.0, -0.7, 0.1).is_err());
    }

    #[test]
    fn rejects_invalid_rho() {
        assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -1.0, 0.1).is_err());
        assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, 1.0, 0.1).is_err());
    }

    #[test]
    fn rejects_invalid_hurst() {
        assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.0).is_err());
        assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.5).is_err());
        assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, -0.1).is_err());
        assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.6).is_err());
        assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, f64::NAN).is_err());
    }

    #[test]
    fn rough_heston_params_serde_validates_on_deserialize() {
        // Valid JSON round-trips.
        let p = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
        let json = serde_json::to_string(&p).expect("serialize");
        let back: RoughHestonFourierParams = serde_json::from_str(&json).expect("round-trip");
        assert_eq!(p, back);

        // Out-of-range rho rejected.
        let bad_rho = r#"{"v0":0.04,"kappa":2.0,"theta":0.04,"sigma":0.3,"rho":1.5,"hurst":0.1}"#;
        assert!(serde_json::from_str::<RoughHestonFourierParams>(bad_rho).is_err());

        // Out-of-range hurst rejected (H must be in (0, 0.5)).
        let bad_hurst =
            r#"{"v0":0.04,"kappa":2.0,"theta":0.04,"sigma":0.3,"rho":-0.7,"hurst":0.7}"#;
        assert!(serde_json::from_str::<RoughHestonFourierParams>(bad_hurst).is_err());

        // Unknown field rejected.
        let unknown =
            r#"{"v0":0.04,"kappa":2.0,"theta":0.04,"sigma":0.3,"rho":-0.7,"hurst":0.1,"x":1}"#;
        assert!(serde_json::from_str::<RoughHestonFourierParams>(unknown).is_err());
    }

    #[test]
    fn riccati_grid_validates_inputs_and_preserves_positive_integral_order() {
        for hurst in [0.0, 0.5, f64::NAN, f64::INFINITY] {
            assert!(FractionalRiccatiSolver::new(hurst, 1.0, 4).is_err());
        }
        assert!(FractionalRiccatiSolver::new(0.1, 1.0, 0).is_err());
        assert!(FractionalRiccatiSolver::new(0.1, f64::NAN, 4).is_err());
        assert!(FractionalRiccatiSolver::new(0.1, f64::from_bits(1), 4).is_err());
        assert!(FractionalRiccatiSolver::new(0.1, 1.0, usize::MAX).is_err());
        let solver = FractionalRiccatiSolver::new(0.5_f64.next_down(), 1.0, 4)
            .expect("valid near-classical integral order");
        let constant = Complex64::new(1.0, 0.0);
        let integral = solver.fractional_integral_d(&[constant; 5]);
        assert!((integral - constant).norm() < 1e-12);
    }

    #[test]
    fn riccati_initial_condition() {
        let solver = FractionalRiccatiSolver::new(0.1, 1.0, 100).expect("valid Riccati grid");
        let u = Complex64::new(1.0, 0.0);
        let d = solver.solve_d(u, 2.0, 0.3, -0.7).unwrap();
        assert_eq!(d[0], Complex64::new(0.0, 0.0), "D(0) must be zero");
    }

    #[test]
    fn riccati_trajectory_length() {
        let n = 50;
        let solver = FractionalRiccatiSolver::new(0.1, 1.0, n).expect("valid Riccati grid");
        let u = Complex64::new(1.0, 0.0);
        let d = solver.solve_d(u, 2.0, 0.3, -0.7).unwrap();
        assert_eq!(d.len(), n + 1);
    }

    #[test]
    fn riccati_values_finite() {
        let solver = FractionalRiccatiSolver::new(0.1, 1.0, 200).expect("valid Riccati grid");
        let u = Complex64::new(5.0, 0.0);
        let d = solver.solve_d(u, 2.0, 0.3, -0.7).unwrap();
        for (j, val) in d.iter().enumerate() {
            assert!(val.is_finite(), "D[{j}] is not finite: {val}");
        }
    }

    #[test]
    fn riccati_c_zero_for_zero_d() {
        let solver = FractionalRiccatiSolver::new(0.1, 1.0, 100).expect("valid Riccati grid");
        let d_zero = vec![Complex64::new(0.0, 0.0); 101];
        let c = solver.solve_c(&d_zero, 2.0, 0.04);
        assert!(c.norm() < 1e-15, "C should be zero for zero D trajectory");
    }

    /// Regression: the Riccati constant term must satisfy a(−i) = 0, so
    /// D(−i, ·) ≡ 0 along the whole trajectory. This is the martingale
    /// condition E[S_T/F] = 1; the old sign error gave a(−i) = 1.
    #[test]
    fn riccati_martingale_condition_d_at_minus_i_is_zero() {
        let solver = FractionalRiccatiSolver::new(0.1, 1.0, 200).expect("valid Riccati grid");
        let d = solver
            .solve_d(Complex64::new(0.0, -1.0), 2.0, 0.3, -0.7)
            .unwrap();
        for (j, val) in d.iter().enumerate() {
            assert!(
                val.norm() < 1e-12,
                "martingale condition violated: D(−i)[{j}] = {val}"
            );
        }
    }

    /// `I^{1−α}D` reduces to plain trapezoidal-like integration sanity: for a
    /// constant trajectory D ≡ c, I^{1−α}D(T) = c·T^{1−α}/Γ(2−α) exactly.
    #[test]
    fn fractional_integral_constant_trajectory() {
        let hurst = 0.1;
        let t = 1.5;
        let solver = FractionalRiccatiSolver::new(hurst, t, 200).expect("valid Riccati grid");
        let c = Complex64::new(0.7, -0.3);
        let traj = vec![c; 201];

        let alpha = hurst + 0.5;
        let expected = c * t.powf(1.0 - alpha)
            / ln_gamma(2.0 - alpha)
                .expect("positive Gamma argument")
                .exp();
        let actual = solver.fractional_integral_d(&traj);
        assert!(
            (actual - expected).norm() < 1e-12,
            "I^{{1−α}} of a constant must be exact: got {actual}, expected {expected}"
        );
    }

    #[test]
    fn char_func_at_zero() {
        let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
        let phi_0 = params.char_func(Complex64::new(0.0, 0.0), 0.05, 0.0, 1.0);
        // φ(0) = 1 for characteristic functions
        assert!(
            (phi_0.re - 1.0).abs() < 1e-6,
            "φ(0) should be ~1, got {phi_0}"
        );
        assert!(phi_0.im.abs() < 1e-6, "Im(φ(0)) should be ~0, got {phi_0}");
    }

    #[test]
    fn char_func_real_frequency_converges_to_refined_solution() {
        let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1)
            .expect("valid ordinary parameters");
        let frequency = Complex64::new(10.0, 0.0);
        let actual = params.char_func(frequency, 0.05, 0.0, 1.0);
        let solver = FractionalRiccatiSolver::new(0.1, 1.0, 6400).expect("valid Riccati grid");
        let refined = params
            .demeaned_char_func(&solver, frequency)
            .expect("refined characteristic function")
            * (Complex64::i() * frequency * 0.05).exp();
        assert!(actual.is_finite());
        assert!(
            (actual - refined).norm() < CHARACTERISTIC_TOLERANCE,
            "actual={actual}, refined={refined}"
        );
    }

    #[test]
    fn char_func_bounded() {
        let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
        for u_re in [0.1, 1.0, 5.0, 10.0, 20.0] {
            let phi = params.char_func(Complex64::new(u_re, 0.0), 0.05, 0.0, 1.0);
            // Allow small numerical overshoot from the Adams scheme
            assert!(
                phi.norm() <= 1.0 + 1e-2,
                "|φ({u_re})| should be ≤ 1 (within tolerance), got {:.6}",
                phi.norm()
            );
        }
    }

    /// Regression: φ(−i, T) = E[S_T/S_0] = e^{(r−q)T} (martingale
    /// property of the discounted spot). With the correct Riccati constant
    /// term D(−i, ·) ≡ 0 so this holds essentially exactly.
    #[test]
    fn char_func_martingale_property() {
        let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
        let r = 0.05;
        let q = 0.02;
        let t = 1.0;
        let phi = params.char_func(Complex64::new(0.0, -1.0), r, q, t);
        let expected = ((r - q) * t).exp();
        assert!(
            (phi.re - expected).abs() < 1e-10 && phi.im.abs() < 1e-10,
            "φ(−i) should equal e^{{(r−q)T}} = {expected}, got {phi}"
        );
    }

    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn call_price_positive_and_bounded() {
        let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
        let call = price(&params, 100.0, 100.0, 0.05, 0.0, 1.0, true);
        assert!(call > 0.0, "Call should be positive, got {call}");
        assert!(call < 100.0, "Call should be < spot, got {call}");
    }

    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn put_price_positive_and_bounded() {
        let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
        let put = price(&params, 100.0, 100.0, 0.05, 0.0, 1.0, false);
        assert!(put > 0.0, "Put should be positive, got {put}");
        assert!(put < 100.0, "Put should be < strike, got {put}");
    }

    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn put_call_parity() {
        let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
        let s = 100.0;
        let k = 100.0;
        let r = 0.05;
        let q = 0.02;
        let t = 1.0;

        let call = price(&params, s, k, r, q, t, true);
        let put = price(&params, s, k, r, q, t, false);

        let lhs = call - put;
        let rhs = s * (-q * t).exp() - k * (-r * t).exp();

        assert!(
            (lhs - rhs).abs() < 0.05,
            "Put-call parity violated: C−P = {lhs:.6}, Se^{{-qT}} − Ke^{{-rT}} = {rhs:.6}"
        );
    }

    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn moneyness_ordering() {
        let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
        let itm = price(&params, 100.0, 90.0, 0.05, 0.0, 1.0, true);
        let atm = price(&params, 100.0, 100.0, 0.05, 0.0, 1.0, true);
        let otm = price(&params, 100.0, 110.0, 0.05, 0.0, 1.0, true);

        assert!(itm > atm, "ITM > ATM: {itm:.4} vs {atm:.4}");
        assert!(atm > otm, "ATM > OTM: {atm:.4} vs {otm:.4}");
    }

    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn prices_non_negative() {
        let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
        for &k in &[80.0, 90.0, 100.0, 110.0, 120.0] {
            let call = price(&params, 100.0, k, 0.05, 0.0, 1.0, true);
            let put = price(&params, 100.0, k, 0.05, 0.0, 1.0, false);
            assert!(call >= 0.0, "Negative call for K={k}: {call}");
            assert!(put >= 0.0, "Negative put for K={k}: {put}");
        }
    }

    #[test]
    fn expired_option() {
        let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
        let itm_call = price(&params, 100.0, 90.0, 0.05, 0.0, 0.0, true);
        assert!(
            (itm_call - 10.0).abs() < 1e-10,
            "Expired ITM call: {itm_call}"
        );
        let otm_call = price(&params, 100.0, 110.0, 0.05, 0.0, 0.0, true);
        assert!(otm_call.abs() < 1e-10, "Expired OTM call: {otm_call}");
    }

    // Black-Scholes limit golden values (σ → 0, B1/M7 regression)

    /// With vanishing vol-of-vol and v₀ = θ the variance is deterministic at
    /// θ, so the model degenerates to Black-Scholes at vol √θ. This is a
    /// genuine external reference (no circularity): the pre-fix pricer
    /// returned 34.22 / 12.66 / 0.00 against the true 24.59 / 10.45 / 3.25.
    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn bs_limit_call_prices_across_moneyness() {
        let vol = 0.2;
        let params = RoughHestonFourierParams::new(vol * vol, 2.0, vol * vol, 1e-3, 0.0, 0.1)
            .expect("valid");
        let spot: f64 = 100.0;
        let r: f64 = 0.05;
        let q: f64 = 0.0;
        let t: f64 = 1.0;
        let forward = spot * ((r - q) * t).exp();
        let df = (-r * t).exp();

        // Bound both absolute and relative error in the deterministic-variance
        // limit. The pre-fix pricer was off by 10-40% here; the implicit time
        // solver and origin-resolved Fourier grid also remove its later bias.
        for &strike in &[80.0, 100.0, 120.0] {
            let rough = price(&params, spot, strike, r, q, t, true);
            let bs = df * crate::closed_form::black_call(forward, strike, vol, t);
            let abs_err = (rough - bs).abs();
            let rel = abs_err / bs;
            assert!(
                abs_err < 1e-2 && rel < 2e-2,
                "σ→0 rough Heston call (K={strike}) must match Black-Scholes: \
                 rough={rough:.6}, bs={bs:.6}, abs={abs_err:.2e}, rel={rel:.2e}"
            );
        }
    }

    /// Direct put pricing against the same Black-Scholes limit — guards the
    /// put leg independently rather than only through put-call parity.
    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn bs_limit_put_prices_across_moneyness() {
        let vol = 0.2;
        let params = RoughHestonFourierParams::new(vol * vol, 2.0, vol * vol, 1e-3, 0.0, 0.1)
            .expect("valid");
        let spot: f64 = 100.0;
        let r: f64 = 0.05;
        let q: f64 = 0.0;
        let t: f64 = 1.0;
        let forward = spot * ((r - q) * t).exp();
        let df = (-r * t).exp();

        for &strike in &[80.0, 100.0, 120.0] {
            let rough = price(&params, spot, strike, r, q, t, false);
            let bs = df * crate::closed_form::black_put(forward, strike, vol, t);
            let abs_err = (rough - bs).abs();
            let rel = abs_err / bs;
            assert!(
                abs_err < 1e-2 && rel < 2e-2,
                "σ→0 rough Heston put (K={strike}) must match Black-Scholes: \
                 rough={rough:.6}, bs={bs:.6}, abs={abs_err:.2e}, rel={rel:.2e}"
            );
        }
    }

    // Convergence to standard Heston at H → 0.5

    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn matches_standard_heston_near_h_half_across_moneyness() {
        // With H close to 0.5 (α → 1) the fractional Riccati reduces to the
        // classical Heston Riccati and I^{1−α}D → D(T), so rough Heston must
        // agree with the classical Heston pricer tightly — across moneyness,
        // not just ATM. The pre-fix suite used a 15% ATM-only tolerance that
        // could not see B1/M7.
        let v0 = 0.04;
        let kappa = 2.0;
        let theta = 0.04;
        let sigma = 0.3;
        let rho = -0.5;

        let rough =
            RoughHestonFourierParams::new(v0, kappa, theta, sigma, rho, 0.499).expect("valid");
        let standard = crate::volatility::heston::HestonParams::new(v0, kappa, theta, sigma, rho)
            .expect("valid");

        let spot = 100.0;
        let r = 0.05;
        let q = 0.0;
        let t = 1.0;

        for &strike in &[80.0, 90.0, 100.0, 110.0, 120.0] {
            let rough_price = price(&rough, spot, strike, r, q, t, true);
            let heston_price = {
                let dynamics = &crate::monte_carlo::process::heston::HestonProcessParams {
                    r,
                    q,
                    model: standard,
                };
                crate::closed_form::heston_call_price_fourier(
                    &crate::types::OptionContractParams {
                        spot,
                        strike,
                        rate: dynamics.r,
                        dividend_yield: dynamics.q,
                        time_to_expiry: t,
                        option_type: crate::types::OptionType::Call,
                    },
                    &dynamics.model,
                    None,
                )
            }
            .expect("checked Heston price");
            let rel_diff = (rough_price - heston_price).abs() / heston_price;
            assert!(
                rel_diff < 5e-3,
                "Rough Heston (H≈0.5, K={strike}) must match standard Heston: \
                 rough={rough_price:.6}, heston={heston_price:.6}, rel_diff={rel_diff:.4e}"
            );
        }
    }

    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn price_increases_with_vol_of_vol() {
        // Higher sigma generally increases OTM option value
        let base = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.2, -0.7, 0.3).expect("valid");
        let high = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.6, -0.7, 0.3).expect("valid");

        let base_price = price(&base, 100.0, 100.0, 0.05, 0.0, 1.0, true);
        let high_price = price(&high, 100.0, 100.0, 0.05, 0.0, 1.0, true);

        // For OTM puts, vol-of-vol effect is clearly visible
        let base_otm = price(&base, 100.0, 80.0, 0.05, 0.0, 1.0, false);
        let high_otm = price(&high, 100.0, 80.0, 0.05, 0.0, 1.0, false);

        assert!(
            high_otm > base_otm,
            "Higher sigma should increase OTM put: base={base_otm:.6}, high={high_otm:.6}"
        );

        assert!(
            base_price > 0.0,
            "Base ATM call should be positive: {base_price}"
        );
        assert!(
            high_price > 0.0,
            "High ATM call should be positive: {high_price}"
        );
    }

    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn price_increases_with_time() {
        let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
        let short_t = price(&params, 100.0, 100.0, 0.05, 0.0, 0.25, true);
        let long_t = price(&params, 100.0, 100.0, 0.05, 0.0, 1.0, true);

        assert!(
            long_t > short_t,
            "Longer maturity should have higher ATM call: short={short_t:.4}, long={long_t:.4}"
        );
    }

    #[test]
    fn finite_roughness_matches_independent_fractional_reference() {
        // Independent fractional product-integration refinement benchmark,
        // MODELS-ANALYTIC rough-Heston record, unit ATM with finite vol-of-vol.
        let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).unwrap();
        let contract = crate::types::OptionContractParams {
            spot: 1.0,
            strike: 1.0,
            rate: 0.0,
            dividend_yield: 0.0,
            time_to_expiry: 1.0,
            option_type: crate::types::OptionType::Call,
        };
        let tol = RoughHestonControls::new(1e-6, 1e-4).unwrap();
        let value = params.price_european(&contract, &tol).unwrap();
        assert!(
            (value - 0.075750688498).abs() < 1e-6,
            "finite-H premium {value}"
        );
    }

    #[test]
    fn short_expiry_frequency_truncation_cannot_hide_behind_time_convergence() {
        let params = RoughHestonFourierParams::new(0.01, 2.0, 0.01, 1e-8, 0.0, 0.1).unwrap();
        let c = crate::types::OptionContractParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.0,
            dividend_yield: 0.0,
            time_to_expiry: 1.0 / 365.0,
            option_type: crate::types::OptionType::Call,
        };
        let result = params.price_european(&c, &RoughHestonControls::new(1e-4, 1e-3).unwrap());
        match result {
            Ok(p) => assert!((p - 0.2088157).abs() < 1e-4),
            Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::SolverConvergenceFailed { .. },
            )) => (),
            Err(other) => panic!("unexpected error: {other}"),
        }
    }
}
