//! SVI (Stochastic Volatility Inspired) parameterization for implied variance.
//!
//! The raw SVI parameterization (Gatheral 2004) provides a parsimonious,
//! arbitrage-controllable model of the implied volatility smile. It is widely
//! used for equity and FX volatility surface construction, especially for wing
//! extrapolation beyond observed market strikes.
//!
//! # Mathematical Foundation
//!
//! The raw SVI parameterization expresses total implied variance as:
//!
//! ```text
//! w(k) = a + b × (ρ(k - m) + √((k - m)² + σ²))
//! ```
//!
//! where:
//!   - `w = σ²T` — total implied variance
//!   - `k = ln(K/F)` — log-moneyness
//!   - `a` — overall variance level
//!   - `b` — slope of the wings (b ≥ 0)
//!   - `ρ` — rotation/asymmetry, in (-1, 1)
//!   - `m` — translation (shift of minimum variance)
//!   - `σ` — smoothing (minimum curvature at vertex), must be > 0
//!
//! # No-Arbitrage Conditions
//!
//! These shape constraints are necessary, but a slice can still have negative density:
//! - `b ≥ 0`
//! - `|ρ| < 1`
//! - `σ > 0`
//! - `a + b × σ × √(1 - ρ²) ≥ 0` (non-negative variance at minimum)
//!
//! The left wing slope must be at most two, the right strictly below two.
//! Check the Durrleman factor separately for negative density.
//!
//! # References
//!
//! - Gatheral, J. (2004). "A parsimonious arbitrage-free implied volatility
//!   parameterization with application to the valuation of volatility derivatives."
//!   *Presentation at Global Derivatives & Risk Management*, Madrid. `docs/REFERENCES.md#gatheral-2004-svi` `docs/REFERENCES.md#carr-lee-2009`
//!
//! - Gatheral, J., & Jacquier, A. (2014). "Arbitrage-free SVI volatility surfaces."
//!   *Quantitative Finance*, 14(1), 59-71. `docs/REFERENCES.md#gatheral-jacquier-2014-svi` `docs/REFERENCES.md#gatheral-volatility-surface`
//!

/// SVI (Stochastic Volatility Inspired) raw parameterization.
///
/// Represents one slice of the volatility surface at a fixed expiry
/// using five parameters that control the shape of the smile.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_models::volatility::svi::SviParams;
///
/// let params = SviParams::new(0.04, 0.4, -0.4, 0.0, 0.1).expect("valid SVI params");
///
/// let w = params.total_variance(0.0); // ATM total variance
/// assert!(w > 0.0);
///
/// let vol = params.implied_vol(0.0, 1.0).expect("valid checked inputs"); // ATM implied vol at T=1
/// assert!(vol > 0.0);
/// ```
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawSviParams")]
pub struct SviParams {
    /// Overall variance level.
    a: f64,
    /// Slope of the wings (must be ≥ 0).
    b: f64,
    /// Rotation / asymmetry parameter, in (-1, 1).
    rho: f64,
    /// Translation (shift of minimum variance point).
    m: f64,
    /// Smoothing parameter (minimum curvature at vertex), must be > 0.
    sigma: f64,
}

/// Raw deserialization state of [`SviParams`].
///
/// Mirrors the serialized field layout exactly so the wire format is
/// unchanged; conversion runs [`SviParams::validate`] (no-arbitrage and range
/// checks) and rejects unknown fields.
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawSviParams {
    /// Overall variance level.
    a: f64,
    /// Slope of the wings.
    b: f64,
    /// Rotation / asymmetry parameter.
    rho: f64,
    /// Translation.
    m: f64,
    /// Smoothing parameter.
    sigma: f64,
}

impl TryFrom<RawSviParams> for SviParams {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawSviParams) -> finstack_quant_core::Result<Self> {
        Self::new(raw.a, raw.b, raw.rho, raw.m, raw.sigma)
    }
}

impl SviParams {
    /// Overall total variance intercept.
    pub fn a(&self) -> f64 {
        self.a
    }

    /// Base slope of the total variance wings.
    pub fn b(&self) -> f64 {
        self.b
    }

    /// Dimensionless skew parameter.
    pub fn rho(&self) -> f64 {
        self.rho
    }

    /// Horizontal translation in log-forward moneyness.
    pub fn m(&self) -> f64 {
        self.m
    }

    /// Smoothing width in log-forward moneyness.
    pub fn sigma(&self) -> f64 {
        self.sigma
    }

    /// Build validated raw-SVI parameters.
    ///
    /// # Arguments
    ///
    /// * `a` - Overall total-variance level (variance x years); with the other
    ///   parameters it must keep the minimum total variance non-negative.
    /// * `b` - Wing slope; finite and `>= 0`.
    /// * `rho` - Rotation / asymmetry; strictly inside `(-1, 1)`.
    /// * `m` - Log-moneyness translation of the variance minimum; finite.
    /// * `sigma` - Curvature at the vertex; finite and `> 0`.
    ///
    /// # Errors
    ///
    /// Returns the [`Self::validate`] error when a parameter is out of range or
    /// the slice violates the Roger Lee / no-negative-variance bounds.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_models::volatility::svi::SviParams;
    ///
    /// let params = SviParams::new(0.04, 0.4, -0.4, 0.0, 0.1)?;
    /// assert!(params.total_variance(0.0) > 0.0);
    /// assert!(SviParams::new(0.04, -0.1, 0.0, 0.0, 0.1).is_err());
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn new(a: f64, b: f64, rho: f64, m: f64, sigma: f64) -> finstack_quant_core::Result<Self> {
        let params = Self {
            a,
            b,
            rho,
            m,
            sigma,
        };
        params.validate()?;
        Ok(params)
    }

    /// Compute the total implied variance `w(k) = σ²T` at log-moneyness `k`.
    ///
    /// # Arguments
    ///
    /// * `k` — log-moneyness, `ln(K/F)`
    ///
    /// # Formula
    ///
    /// ```text
    /// w(k) = a + b × (ρ(k - m) + √((k - m)² + σ²))
    /// ```
    #[inline]
    pub fn total_variance(&self, k: f64) -> f64 {
        if self.b == 0.0 {
            return self.a;
        }
        // The wing is homogeneous of degree one. Leave headroom for both
        // k - m and R + |k - m|, which can overflow before a tiny b is applied.
        // A power of two preserves the represented geometry and b is at most 2.
        let km = k - self.m;
        let (km, sigma, slope) = if km.abs().max(self.sigma) > f64::MAX / 4.0 {
            (k / 8.0 - self.m / 8.0, self.sigma / 8.0, self.b * 8.0)
        } else {
            (km, self.sigma, self.b)
        };
        let radius = km.hypot(sigma);
        let level = if self.rho * km < 0.0 {
            // R - |rho*x| = (1-|rho|)|x| + s²/(R+|x|).
            (1.0 - self.rho.abs()).mul_add(km.abs(), sigma * (sigma / (radius + km.abs())))
        } else {
            self.rho.mul_add(km, radius)
        };
        let variance = slope.mul_add(level, self.a);
        if self.a < 0.0
            && variance.abs() <= f64::EPSILON.sqrt() * self.a.abs()
            && let Some(precise) = self.variance_near_minimum(k, slope, radius)
        {
            // Near cancellation rationalize bR+c, where c=a+b*rho*x. Only
            // the positive denominator needs the rounded square root.
            return precise;
        }
        variance
    }

    fn variance_near_minimum(&self, k: f64, slope: f64, radius: f64) -> Option<f64> {
        use num_rational::BigRational;
        use num_traits::ToPrimitive;
        let exact = BigRational::from_float;
        let x = exact(k)? - exact(self.m)?;
        let b = exact(self.b)?;
        let c = exact(self.a)? + &b * exact(self.rho)? * &x;
        let numerator = b.pow(2) * (x.pow(2) + exact(self.sigma)?.pow(2)) - c.pow(2);
        let denominator = exact(slope)? * exact(radius)? - c;
        num_traits::CheckedDiv::checked_div(&numerator, &denominator)?.to_f64()
    }

    /// Compute the Black-Scholes implied volatility from SVI total variance.
    ///
    /// # Arguments
    ///
    /// * `k` — log-moneyness, `ln(K/F)`
    /// * `t` — time to expiry in years (must be > 0)
    ///
    /// # Returns
    ///
    /// Implied volatility `σ = √(w(k) / T)` with checked error semantics.
    ///
    /// The result is annualized Black-Scholes volatility in decimal units. It
    /// is meaningful only when the parameterization represents non-negative
    /// total variance at the requested log-moneyness; this method checks that
    /// local condition but does not run the full SVI butterfly-arbitrage test.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `k` or `t` is non-finite, `t <= 0`, or the
    /// calculated total variance is negative or non-finite.
    pub fn implied_vol(&self, k: f64, t: f64) -> finstack_quant_core::Result<f64> {
        if !k.is_finite() || !t.is_finite() || t <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "SVI implied vol: log-moneyness must be finite and time-to-expiry must be positive"
                    .into(),
            ));
        }
        let w = self.total_variance(k);
        if !w.is_finite() || w < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SVI negative total variance w={w:.6} at k={k:.4}"
            )));
        }
        let sigma = w.sqrt() / t.sqrt();
        if !sigma.is_finite() || (w > 0.0 && sigma == 0.0) {
            return Err(finstack_quant_core::Error::Validation(
                "SVI implied volatility is outside the representable range".into(),
            ));
        }
        Ok(sigma)
    }

    /// Validate SVI parameters against necessary no-arbitrage constraints.
    ///
    /// # Butterfly Arbitrage
    ///
    /// A butterfly arbitrage exists when the implied density (second derivative
    /// of call prices with respect to strike) becomes negative, allowing a
    /// riskless profit via a butterfly spread. The constraints below are
    /// **necessary but not sufficient** to prevent this: they rule out the
    /// most common violations but do not guarantee non-negative density
    /// everywhere along the smile.
    ///
    /// Full absence of butterfly arbitrage requires verifying that the
    /// local variance density `g(k) >= 0` for all log-moneyness `k`, per
    /// Gatheral & Jacquier (2014) Theorem 4.1. That check is computationally
    /// expensive and is **not** performed here. This is standard industry
    /// practice — most production SVI implementations enforce only these
    /// necessary conditions.
    ///
    /// # Conditions Checked
    ///
    /// 1. `b ≥ 0` — non-negative wing slope
    /// 2. `σ > 0` — positive smoothing (controls curvature at the vertex)
    /// 3. `|ρ| < 1` — correlation in valid range
    /// 4. `a + b × σ × √(1 - ρ²) ≥ 0` — non-negative minimum variance,
    ///    ensuring `w(k) ≥ 0` at the vertex where total variance is minimized
    /// 5. Left slope ≤ 2 and right slope < 2, to keep the limiting forward call premium at zero.
    /// 6. All parameters are finite
    ///
    /// # References
    ///
    /// - Gatheral, J., & Jacquier, A. (2014). "Arbitrage-free SVI volatility
    ///   surfaces." *Quantitative Finance*, 14(1), 59-71. Theorem 4.1.
    /// - Lee, R. (2004). "The Moment Formula for Implied Volatility at Extreme
    ///   Strikes." *Mathematical Finance*, 14(3), 469-480.
    ///
    /// # Errors
    ///
    /// Returns a validation error describing which constraint failed.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if !self.a.is_finite()
            || !self.b.is_finite()
            || !self.rho.is_finite()
            || !self.m.is_finite()
            || !self.sigma.is_finite()
        {
            return Err(finstack_quant_core::Error::Validation(
                "SVI parameters must be finite".to_string(),
            ));
        }
        if self.b < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SVI b must be >= 0, got {}",
                self.b
            )));
        }
        if self.sigma <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SVI sigma must be > 0, got {}",
                self.sigma
            )));
        }
        if self.rho <= -1.0 || self.rho >= 1.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SVI rho must be in (-1, 1), got {}",
                self.rho
            )));
        }
        // Compare the represented parameters exactly. A near-boundary slope
        // may round to two and a negative minimum may round to zero.
        use num_rational::BigRational;
        let exact = |x: f64| {
            BigRational::from_float(x).ok_or_else(|| {
                finstack_quant_core::Error::Validation("nonfinite SVI parameter".into())
            })
        };
        let b = exact(self.b)?;
        let rho = exact(self.rho)?;
        let left = &b * (exact(1.0)? - &rho);
        let right = &b * (exact(1.0)? + rho);
        if left > exact(2.0)? || right >= exact(2.0)? {
            return Err(finstack_quant_core::Error::Validation(
                "SVI Roger Lee bound requires left slope <= 2 and right slope < 2".into(),
            ));
        }
        if self.a < 0.0 && exact(self.a)?.pow(2) > left * right * exact(self.sigma)?.pow(2) {
            return Err(finstack_quant_core::Error::Validation(
                "SVI minimum total variance is negative".into(),
            ));
        }
        Ok(())
    }

    /// Durrleman's butterfly-arbitrage function `g(k)`.
    ///
    /// At a positive-variance point, a negative value indicates a negative
    /// implied density. A finite set of point checks cannot certify the whole smile.
    ///
    /// ```text
    /// g(k) = (1 − k·w′/(2w))² − (w′²/4)·(1/w + 1/4) + w″/2
    /// ```
    ///
    /// where `w(k)` is total variance and derivatives are taken in `k`. For
    /// raw SVI the derivatives are closed-form:
    ///
    /// ```text
    /// R    = √((k − m)² + σ²)
    /// w′   = b·(ρ + (k − m)/R)
    /// w″   = b·σ²/R³
    /// ```
    ///
    /// Returns `f64::NEG_INFINITY` when `w(k)` is nonpositive or nonfinite.
    ///
    /// # References
    ///
    /// - Gatheral, J., & Jacquier, A. (2014). "Arbitrage-free SVI volatility
    ///   surfaces." *Quantitative Finance*, 14(1), 59-71. Eq. (2.2) and
    ///   Theorem 2.1 (Durrleman's condition).
    #[must_use]
    pub fn durrleman_g(&self, k: f64) -> f64 {
        let km = k - self.m;
        let r = km.hypot(self.sigma);
        let w = self.total_variance(k);
        if !w.is_finite() || w <= 0.0 {
            return f64::NEG_INFINITY;
        }
        let wp = self.b * (self.rho + km / r);
        // sigma/r is bounded by one. Form the half-curvature without
        // squaring the width or cubing the radius at their original scale.
        let half_wpp = self.b * (self.sigma / r).powi(2) / (2.0 * r);
        if wp == 0.0 {
            return 1.0 + half_wpp;
        }
        let t1 = 1.0 - k * wp / (2.0 * w);
        t1 * t1 - 0.25 * wp * wp * (1.0 / w + 0.25) + half_wpp
    }

    /// Evaluate this slice by strike: log-moneyness, implied volatility and
    /// Durrleman's `g`.
    ///
    /// # Arguments
    ///
    /// * `strikes` - Positive strikes in the forward's price units, in row order.
    /// * `forward` - Positive forward at the slice's expiry; `k = ln(K / F)`.
    /// * `t` - Positive time to expiry in years used to annualize the total variance.
    ///
    /// # Returns
    ///
    /// One row per strike with columns `strike`, `log_moneyness`, `vol`
    /// (annualized Black volatility as a decimal) and `durrleman_g`.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a non-positive or non-finite strike or
    /// forward, or the errors of [`Self::implied_vol`].
    pub fn smile_table(
        &self,
        strikes: &[f64],
        forward: f64,
        t: f64,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableEnvelope};
        if !forward.is_finite() || forward <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SVI smile_table forward must be finite and positive, got {forward}"
            )));
        }
        let mut moneyness = Vec::with_capacity(strikes.len());
        let mut vols = Vec::with_capacity(strikes.len());
        let mut g = Vec::with_capacity(strikes.len());
        for &strike in strikes {
            if !strike.is_finite() || strike <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "SVI smile_table strikes must be finite and positive, got {strike}"
                )));
            }
            let k = (strike / forward).ln();
            vols.push(self.implied_vol(k, t)?);
            g.push(self.durrleman_g(k));
            moneyness.push(k);
        }
        TableEnvelope::new(
            vec![
                TableColumn::float64("strike", strikes.iter().copied()),
                TableColumn::float64("log_moneyness", moneyness),
                TableColumn::float64("vol", vols),
                TableColumn::float64("durrleman_g", g),
            ],
            Default::default(),
        )
    }
}

/// Calibrate SVI parameters to market-implied volatilities at a single expiry.
///
/// Uses Levenberg-Marquardt least squares minimization to fit the five SVI
/// parameters to observed (strike, vol) pairs. Acceptance requires native
/// quote replay and a finite Durrleman scan at the observed log-moneyness
/// points and a 201-point grid spanning the observed range plus one log unit
/// per wing. This check cannot certify density between samples or in the tails.
///
/// # Arguments
///
/// * `strikes` — at least five finite positive cash strikes with distinct log forward moneyness.
/// * `vols` — positive annual Black implied volatilities in decimal units, aligned with `strikes`.
/// * `forward` — finite positive forward price in the same units as the strikes.
/// * `expiry` — finite positive time to expiry in years.
/// * `max_vol_error` — finite nonnegative maximum absolute annual Black volatility error for each quote.
///
/// # Returns
///
/// Calibrated [`SviParams`] fitted by least squares to quoted total variances.
///
/// # Errors
///
/// Returns an error if:
/// - Input arrays have different lengths
/// - Fewer than 5 data points (5 free parameters)
/// - Calibration fails to converge, quote replay exceeds its tolerance, or a
///   density sample is undefined or below the dimensionless limit `-1e-10`
///
/// # Example
///
/// ```rust
/// use finstack_quant_models::volatility::svi::{calibrate_svi, SviParams};
///
/// let forward = 100.0;
/// let expiry = 1.0;
/// let strikes = &[80.0, 90.0, 95.0, 100.0, 105.0, 110.0, 120.0];
/// let vols = &[0.30, 0.25, 0.22, 0.20, 0.21, 0.23, 0.28];
///
/// let params = calibrate_svi(strikes, vols, forward, expiry, 0.01)
///     .expect("calibration should succeed");
/// params.validate().expect("calibrated params should be valid");
///
/// // ATM vol should be close to input
/// let atm_vol = params.implied_vol(0.0, expiry).expect("valid checked inputs");
/// assert!((atm_vol - 0.20).abs() < 0.02);
/// ```
///
/// # Reference
///
/// Gatheral, J. (2004). "A parsimonious arbitrage-free implied volatility
/// parameterization with application to the valuation of volatility derivatives." `docs/REFERENCES.md#gatheral-2004-svi` `docs/REFERENCES.md#carr-lee-2009`
pub fn calibrate_svi(
    strikes: &[f64],
    vols: &[f64],
    forward: f64,
    expiry: f64,
    max_vol_error: f64,
) -> finstack_quant_core::Result<SviParams> {
    let solver =
        finstack_quant_core::math::solver_multi::LevenbergMarquardtSolver::new(1e-12, 1e-12, 300)?;
    calibrate_svi_with_solver(strikes, vols, forward, expiry, max_vol_error, &solver, &[])
        .map(|(params, _)| params)
}

/// Fit an SVI slice with an explicit solver and return the actual iteration count.
///
/// # Arguments
///
/// * `strikes` - At least five finite positive cash strikes with distinct log forward moneyness.
/// * `vols` - Positive decimal Black-Scholes implied volatilities, aligned with `strikes`.
/// * `forward` - Finite, positive forward price in the strike units.
/// * `expiry` - Finite, positive time to expiry in years.
/// * `max_vol_error` - Finite nonnegative limit on each absolute model-minus-observed annual Black volatility.
/// * `solver` - Levenberg-Marquardt settings, including stopping tolerance and iteration limit.
/// * `additional_scan_strikes` - Additional positive cash strikes in forward
///   units to sample for density and include in the scan range. They do not
///   contribute to the fit objective; pass an empty slice for quote-only coverage.
///
/// # Returns
///
/// Calibrated parameters and the solver's executed iteration count.
///
/// # Errors
///
/// Rejects invalid inputs or solver settings, failed convergence, invalid parameters,
/// and fits exceeding the SVI quote or sampled-density acceptance thresholds.
pub fn calibrate_svi_with_solver(
    strikes: &[f64],
    vols: &[f64],
    forward: f64,
    expiry: f64,
    max_vol_error: f64,
    solver: &finstack_quant_core::math::solver_multi::LevenbergMarquardtSolver,
    additional_scan_strikes: &[f64],
) -> finstack_quant_core::Result<(SviParams, usize)> {
    if !max_vol_error.is_finite() || max_vol_error < 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "SVI maximum annual volatility error must be finite and nonnegative".into(),
        ));
    }

    if strikes.len() != vols.len() {
        return Err(finstack_quant_core::Error::Validation(
            "strikes and vols must have the same length".to_string(),
        ));
    }
    if strikes.len() < 5 {
        return Err(finstack_quant_core::Error::Validation(
            "Need at least 5 strike/vol pairs for SVI calibration (5 free parameters)".to_string(),
        ));
    }
    if !forward.is_finite() || forward <= 0.0 || !expiry.is_finite() || expiry <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "forward and expiry must be finite and positive; got forward={forward}, expiry={expiry}"
        )));
    }
    for (idx, &strike) in strikes.iter().enumerate() {
        if !strike.is_finite() || strike <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SVI strike at index {idx} must be finite and positive; got {strike}"
            )));
        }
    }
    for (idx, &vol) in vols.iter().enumerate() {
        if !vol.is_finite() || vol <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SVI vol at index {idx} must be finite and positive; got {vol}"
            )));
        }
    }

    let ks: Vec<f64> = strikes.iter().map(|&k| (k / forward).ln()).collect();
    let mut sorted_k = ks.clone();
    sorted_k.sort_by(f64::total_cmp);
    if sorted_k.iter().any(|k| !k.is_finite()) || sorted_k.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(finstack_quant_core::Error::Validation(
            "SVI optimizer strikes must have distinct finite log forward moneyness".into(),
        ));
    }
    let density_grid = fit_density_grid(sorted_k, additional_scan_strikes, forward)?;

    let ws: Vec<f64> = vols.iter().map(|&v| v * v * expiry).collect();

    // Initial guesses from data:
    // a ≈ ATM total variance
    // b ≈ slope from wing variance difference
    // rho ≈ 0 (no asymmetry initially)
    // m ≈ 0 (centered)
    // sigma ≈ 0.1
    let atm_idx = ks
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            a.abs()
                .partial_cmp(&b.abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, _)| i)
        .unwrap_or(0);

    let a_init = ws[atm_idx];
    let b_init = 0.1_f64;
    let rho_init = 0.0_f64;
    let m_init = 0.0_f64;
    let sigma_init = 0.1_f64;

    let n_points = ks.len();

    // Unconstrained parametrisation:
    // x[0] = a (unconstrained)
    // x[1] = ln(b + epsilon) → b = exp(x[1]) > 0
    // x[2] = atanh(rho) → rho = tanh(x[2]) ∈ (-1, 1)
    // x[3] = m (unconstrained)
    // x[4] = ln(sigma) → sigma = exp(x[4]) > 0
    let residuals = |x: &[f64], resid: &mut [f64]| {
        let a = x[0];
        let b = x[1].exp();
        let rho = x[2].tanh();
        let m = x[3];
        let sigma = x[4].exp();

        let params = SviParams {
            a,
            b,
            rho,
            m,
            sigma,
        };

        for (i, (&k, &w_mkt)) in ks.iter().zip(ws.iter()).enumerate() {
            let w_model = params.total_variance(k);
            resid[i] = w_model - w_mkt;
        }
        Ok(())
    };

    let x0 = [
        a_init,
        (b_init.max(1e-6)).ln(),
        rho_init.clamp(-0.999, 0.999).atanh(),
        m_init,
        sigma_init.ln(),
    ];

    let sol = solver
        .solve_least_squares(residuals, &x0, n_points)
        .map_err(|e| {
            finstack_quant_core::Error::Validation(format!("SVI calibration failed: {e}"))
        })?;

    let a = sol.params[0];
    let b = sol.params[1].exp();
    let rho = sol.params[2].tanh();
    let m = sol.params[3];
    let sigma = sol.params[4].exp();

    if !a.is_finite()
        || !b.is_finite()
        || !rho.is_finite()
        || !m.is_finite()
        || !sigma.is_finite()
        || sigma <= 0.0
    {
        return Err(finstack_quant_core::Error::Validation(
            "SVI calibration produced non-finite or degenerate transformed parameters".to_string(),
        ));
    }

    let params = SviParams {
        a,
        b,
        rho,
        m,
        sigma,
    };

    params.validate()?;

    check_fitted_quotes(&params, &ks, strikes, vols, expiry, max_vol_error)?;
    check_fitted_density(&params, &density_grid)?;
    Ok((params, sol.stats.iterations))
}

fn fit_density_grid(
    mut points: Vec<f64>,
    additional_strikes: &[f64],
    forward: f64,
) -> finstack_quant_core::Result<Vec<f64>> {
    const CELLS: u32 = 200;
    for &strike in additional_strikes {
        let k = (strike / forward).ln();
        if !k.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SVI density scan strike {strike} has no finite log-moneyness at forward {forward}"
            )));
        }
        points.push(k);
    }
    points.sort_by(f64::total_cmp);
    let lo = points[0] - 1.0;
    let hi = points[points.len() - 1] + 1.0;
    let step = (hi - lo) / f64::from(CELLS);
    points.extend((0..CELLS).map(|i| step.mul_add(f64::from(i), lo)));
    points.push(hi);
    points.sort_by(f64::total_cmp);
    points.dedup_by(|a, b| (*a).partial_cmp(b) == Some(std::cmp::Ordering::Equal));
    if points.len() < 2
        || points.iter().any(|k| !k.is_finite())
        || points.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(finstack_quant_core::Error::Validation(
            "SVI density scan requires at least two finite, increasing log-moneyness points".into(),
        ));
    }
    Ok(points)
}

fn check_fitted_density(params: &SviParams, grid: &[f64]) -> finstack_quant_core::Result<()> {
    const TOLERANCE: f64 = 1e-10;
    let mut worst = (0.0, f64::INFINITY);
    for &k in grid {
        let g = params.durrleman_g(k);
        if !g.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SVI density scan is incomplete: Durrleman g(k) is undefined or non-finite at k={k}"
            )));
        }
        if g < worst.1 {
            worst = (k, g);
        }
    }
    let (k, g) = worst;
    if g < -TOLERANCE {
        return Err(finstack_quant_core::Error::Validation(format!(
            "SVI sampled negative density: Durrleman g(k)={g} at k={k} is below -{TOLERANCE}"
        )));
    }
    Ok(())
}

fn check_fitted_quotes(
    params: &SviParams,
    ks: &[f64],
    strikes: &[f64],
    vols: &[f64],
    expiry: f64,
    max_vol_error: f64,
) -> finstack_quant_core::Result<()> {
    for ((&strike, &k), &observed) in strikes.iter().zip(ks).zip(vols) {
        let fitted = params.implied_vol(k, expiry)?;
        let error = fitted - observed;
        if error.abs() > max_vol_error {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SVI annual Black volatility error {error} at strike {strike} exceeds the absolute cap {max_vol_error}"
            )));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_domain_distinguishes_asymmetric_wings_and_exact_minimum() {
        let zero_minimum = SviParams::new(-1.0, 1.0, 0.0, 0.0, 1.0).expect("zero minimum");
        assert_eq!(
            zero_minimum.total_variance(9.094947017729282e-13),
            4.1359030627651384e-25
        );
        assert!(SviParams::new(-1e-15, 0.0, 0.0, 0.0, 0.1).is_err());
        // A tiny negative skew keeps the right slope below two. Its left slope
        // exceeds two even when the rounded f64 product would equal two.
        assert!(SviParams::new(0.04, 2.0, -1e-20, 0.0, 0.1).is_err());
        assert!(SviParams::new(0.04, 2.0, 0.0, 0.0, 0.1).is_err());
        assert!(SviParams::new(0.04, 2.0_f64.next_down(), 0.0, 0.0, 0.1).is_ok());
        assert!(SviParams::new(0.04, 2.0_f64.next_up(), 0.0, 0.0, 0.1).is_err());
        assert!(SviParams::new(-1.0, 1.0, 0.0, 0.0, 1.0).is_ok());
        assert!(SviParams::new((-1.0_f64).next_down(), 1.0, 0.0, 0.0, 1.0).is_err());
    }

    #[test]
    fn smile_table_reads_each_strike_at_its_log_moneyness() {
        // At the forward k = 0: w = a + b * sigma = 0.06, vol = sqrt(0.06);
        // w' = b * rho = -0.03, w''/2 = b / (2 sigma) = 0.25, so
        // g = 1 - 0.25 * 0.0009 * (1 / 0.06 + 0.25) + 0.25 = 1.24619375.
        use finstack_quant_core::table::TableColumnData;
        let params = SviParams::new(0.04, 0.1, -0.3, 0.0, 0.2).expect("params");
        let table = params.smile_table(&[100.0], 100.0, 1.0).expect("table");
        let value = |name: &str| match &table.column(name).expect(name).data {
            TableColumnData::Float64(values) => values[0],
            _ => panic!("{name}"),
        };
        assert_eq!(value("log_moneyness"), 0.0);
        assert!((value("vol") - 0.2449489742783178).abs() < 1e-15);
        assert!((value("durrleman_g") - 1.24619375).abs() < 1e-12);
        assert!(params.smile_table(&[0.0], 100.0, 1.0).is_err());
        assert!(params.smile_table(&[100.0], -1.0, 1.0).is_err());
    }

    #[test]
    fn svi_wide_geometry_scales_before_adding_the_wings() {
        // At k=0, m=sigma and b*sigma ≈ 1, w(0) = sqrt(2) - rho.
        for (rho, expected, vol) in [
            (0.5, 0.9142135623730951, 0.9561451575849219),
            (-0.5, 1.9142135623730951, 1.3835510696656972),
        ] {
            let params = SviParams::new(0.0, 1e-308, rho, 1e308, 1e308).expect("wide smile");

            assert!((params.total_variance(0.0) - expected).abs() < 1e-15);
            assert!((params.implied_vol(0.0, 1.0).expect("IV") - vol).abs() < 1e-15);
        }
    }

    #[test]
    fn svi_thin_positive_minimum_survives_cancellation() {
        // The rounded b*s*sqrt(1-rho^2) loses the positive margin over -a.
        let params =
            SviParams::new(-0.009165151389911681, 0.1, 0.4, 0.0, 0.1).expect("valid slice");
        let k = -0.043643578047198484;
        let variance = params.total_variance(k);
        assert!((variance / 1.2940725391415044e-20 - 1.0).abs() < 1e-12);
        assert!(params.implied_vol(k, 1.0).expect("positive variance") > 0.0);
    }

    #[test]
    fn svi_total_variance_at_minimum() {
        let params = SviParams {
            a: 0.04,
            b: 0.4,
            rho: -0.4,
            m: 0.0,
            sigma: 0.1,
        };
        params.validate().expect("params should be valid");

        // At k = m, w(m) = a + b * sigma
        let w_at_m = params.total_variance(0.0);
        let expected = 0.08;
        assert!(
            (w_at_m - expected).abs() < 1e-12,
            "w(0) = {w_at_m}, expected {expected}"
        );
    }

    #[test]
    fn svi_implied_vol_positive() {
        let params = SviParams {
            a: 0.04,
            b: 0.4,
            rho: -0.3,
            m: 0.0,
            sigma: 0.1,
        };
        params.validate().expect("params should be valid");

        for k in [-0.5, -0.2, 0.0, 0.2, 0.5] {
            let vol = params.implied_vol(k, 1.0).expect("valid checked inputs");
            assert!(
                vol > 0.0 && vol.is_finite(),
                "vol at k={k} should be positive and finite: {vol}"
            );
        }
    }

    #[test]
    fn svi_wing_behavior() {
        // With negative rho, left wing should be steeper
        let params = SviParams {
            a: 0.04,
            b: 0.4,
            rho: -0.5,
            m: 0.0,
            sigma: 0.1,
        };
        params.validate().expect("params should be valid");

        let w_left = params.total_variance(-0.5);
        let w_right = params.total_variance(0.5);

        // Negative rho means left wing (negative k) has higher variance
        assert!(
            w_left > w_right,
            "Left wing should have higher variance with rho < 0: w(-0.5)={w_left}, w(0.5)={w_right}"
        );
    }

    #[test]
    fn svi_validate_rejects_invalid() {
        // Negative b
        let bad_b = SviParams {
            a: 0.04,
            b: -0.1,
            rho: 0.0,
            m: 0.0,
            sigma: 0.1,
        };
        assert!(bad_b.validate().is_err());

        // sigma = 0
        let bad_sigma = SviParams {
            a: 0.04,
            b: 0.4,
            rho: 0.0,
            m: 0.0,
            sigma: 0.0,
        };
        assert!(bad_sigma.validate().is_err());

        // rho = 1
        let bad_rho = SviParams {
            a: 0.04,
            b: 0.4,
            rho: 1.0,
            m: 0.0,
            sigma: 0.1,
        };
        assert!(bad_rho.validate().is_err());

        // No-arbitrage violation: a too negative
        let bad_arb = SviParams {
            a: -0.5,
            b: 0.1,
            rho: 0.0,
            m: 0.0,
            sigma: 0.1,
        };
        assert!(bad_arb.validate().is_err());

        // Roger Lee moment bound violation: b*(1+|rho|) > 2
        let bad_lee = SviParams {
            a: 0.04,
            b: 1.5,
            rho: 0.5,
            m: 0.0,
            sigma: 0.1,
        };
        let err = bad_lee.validate().expect_err("Lee bound should fail");
        assert!(
            err.to_string().contains("Roger Lee"),
            "Expected Lee bound error, got: {err}"
        );
    }

    #[test]
    fn svi_implied_vol_nan_for_bad_inputs() {
        let params = SviParams {
            a: 0.04,
            b: 0.4,
            rho: 0.0,
            m: 0.0,
            sigma: 0.1,
        };
        assert!(params.implied_vol(0.0, 0.0).is_err());
        assert!(params.implied_vol(0.0, -1.0).is_err());
    }

    #[test]
    fn annual_fit_cap_is_enforced_per_quote_at_every_expiry() {
        for (expiry, variance) in [(0.01, 0.000441), (1.0, 0.0441), (5.0, 0.2205)] {
            let params = SviParams::new(variance, 0.0, 0.0, 0.0, 0.1).expect("flat variance");
            let vols = [0.21, 0.21, 0.20, 0.21, 0.21];
            let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
            let ks = [
                -0.22314355131420976,
                -0.1053605156578263,
                0.0,
                0.09531017980432487,
                0.18232155679395462,
            ];
            assert!(check_fitted_quotes(&params, &ks, &strikes, &vols, expiry, 0.005).is_err());
            check_fitted_quotes(&params, &ks, &strikes, &vols, expiry, 0.011)
                .expect("all quotes within cap");
        }
    }

    #[test]
    fn duplicate_strikes_are_rejected_by_the_direct_fit() {
        let result = calibrate_svi(&[90., 90., 100., 110., 110.], &[0.2; 5], 100., 1., 0.005);
        assert!(
            result
                .expect_err("unidentified smile")
                .to_string()
                .contains("distinct")
        );
    }

    #[test]
    fn calibrate_svi_from_independent_quotes() {
        // 45-digit Decimal, Gatheral raw SVI (0.04,0.3,-0.3,0.02,0.15).
        // The 0.005 quote cap is the explicit fit acceptance contract.
        let forward = 100.0;
        let expiry = 1.0;
        let strikes: Vec<f64> = vec![
            70.0, 80.0, 85.0, 90.0, 95.0, 100.0, 105.0, 110.0, 120.0, 130.0,
        ];

        let vols = [
            0.4421918590358244,
            0.384174342067153,
            0.3567928396121787,
            0.33155484732535373,
            0.3102266070295903,
            0.2952934774952956,
            0.2884965555211746,
            0.2890939243315724,
            0.30281348413608217,
            0.32201760881369157,
        ];
        let log_strikes = [
            -0.3566749439387324,
            -0.22314355131420976,
            -0.1625189294977749,
            -0.1053605156578263,
            -0.051293294387550536,
            0.0,
            0.048790164169432,
            0.09531017980432487,
            0.18232155679395462,
            0.26236426446749106,
        ];
        let solver = finstack_quant_core::math::solver_multi::LevenbergMarquardtSolver::new(
            1e-12, 1e-12, 300,
        )
        .expect("valid solver");
        let (calibrated, iterations) =
            calibrate_svi_with_solver(&strikes, &vols, forward, expiry, 0.005, &solver, &[])
                .expect("calibration should succeed");
        assert!(iterations > 1 && iterations <= 300);
        let limited =
            finstack_quant_core::math::solver_multi::LevenbergMarquardtSolver::new(1e-12, 1e-12, 1)
                .expect("valid solver");
        assert!(
            calibrate_svi_with_solver(&strikes, &vols, forward, expiry, 0.005, &limited, &[])
                .is_err()
        );

        for ((&k, &mkt_vol), log_k) in strikes.iter().zip(vols.iter()).zip(log_strikes) {
            let cal_vol = calibrated
                .implied_vol(log_k, expiry)
                .expect("valid checked inputs");
            assert!(
                (cal_vol - mkt_vol).abs() < 0.005,
                "Vol mismatch at K={k}: calibrated={cal_vol:.4}, market={mkt_vol:.4}"
            );
        }
    }

    #[test]
    fn fitted_svi_acceptance_checks_density_after_quote_replay() {
        // Offline 48-digit Decimal evaluation of raw SVI at the cash
        // strikes below, F=100 and T=1. The first slice
        // (a,b,rho,m,s)=(.015,.24,-.6,-.1,.08) has g(-.3)=-.10423954389629727.
        let strikes = [70., 80., 85., 90., 95., 100., 105., 110., 120., 130.];
        let steep = [
            0.3413003847784486,
            0.2607224399150625,
            0.21993237968878285,
            0.18712287052604928,
            0.17454175278194373,
            0.17701693800220836,
            0.1847112505559283,
            0.19372554771589506,
            0.21159076750251338,
            0.227774382272971,
        ];
        let error = calibrate_svi(&strikes, &steep, 100.0, 1.0, 1e-6)
            .expect_err("quote replay alone cannot justify a negative-density fit");
        assert!(
            error.to_string().contains("sampled negative density"),
            "{error}"
        );

        let mild = [
            0.27846653300188673,
            0.2583459473600293,
            0.25012737623651476,
            0.2434924508790843,
            0.2387971226633578,
            0.23640798644188987,
            0.2365886887071132,
            0.23936490100854804,
            0.25136668546866014,
            0.2683673334706128,
        ];
        let fitted = calibrate_svi(&strikes, &mild, 100.0, 1.0, 1e-6).expect("mild slice");
        assert!((fitted.durrleman_g(0.5) - 0.3396500480137886).abs() < 1e-6);
    }

    #[test]
    fn fitted_svi_density_gate_distinguishes_undefined_samples() {
        let slice = SviParams::new(-1.0, 1.0, 0.0, 0.0, 1.0).expect("zero minimum is admissible");
        let error = check_fitted_density(&slice, &[-0.5, 0.0, 0.5])
            .expect_err("the middle sample has zero total variance");
        assert!(error.to_string().contains("scan is incomplete"), "{error}");
    }

    #[test]
    fn calibrate_svi_rejects_insufficient_data() {
        let strikes = &[90.0, 100.0, 110.0, 120.0]; // only 4 points for 5 params
        let vols = &[0.25, 0.20, 0.21, 0.23];
        let result = calibrate_svi(strikes, vols, 100.0, 1.0, 0.005);
        assert!(result.is_err());
    }

    #[test]
    fn calibrate_svi_rejects_mismatched_lengths() {
        let strikes = &[90.0, 100.0, 110.0, 120.0, 130.0];
        let vols = &[0.25, 0.20, 0.21];
        let result = calibrate_svi(strikes, vols, 100.0, 1.0, 0.005);
        assert!(result.is_err());
    }

    #[test]
    fn calibrate_svi_rejects_noisy_non_svi_slice() {
        let strikes = &[80.0, 90.0, 100.0, 110.0, 120.0, 130.0, 140.0];
        let vols = &[0.20, 0.26, 0.19, 0.27, 0.18, 0.28, 0.17];

        let result = calibrate_svi(strikes, vols, 100.0, 1.0, 0.005);
        assert!(
            result.is_err(),
            "alternating smile should be rejected as a poor SVI fit"
        );
    }

    #[test]
    fn calibrate_svi_rejects_moderate_fit_error() {
        // Same independent slice with opposing three-vol-point dislocations.
        let strikes = &[80.0, 90.0, 95.0, 100.0, 105.0, 110.0, 120.0];
        let vols = [
            0.384174342067153,
            0.36155484732535376,
            0.3102266070295903,
            0.2952934774952956,
            0.2884965555211746,
            0.2590939243315724,
            0.30281348413608217,
        ];
        let result = calibrate_svi(strikes, &vols, 100.0, 1.0, 0.005);
        assert!(
            result.is_err(),
            "3 vol-point perturbations should exceed production fit tolerance"
        );
    }

    #[test]
    fn calibrate_svi_rejects_non_positive_strike() {
        let strikes = &[0.0, 90.0, 100.0, 110.0, 120.0];
        let vols = &[0.25, 0.22, 0.20, 0.21, 0.23];

        let err = calibrate_svi(strikes, vols, 100.0, 1.0, 0.005)
            .expect_err("non-positive strikes should be rejected");
        assert!(
            err.to_string().to_lowercase().contains("strike"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn calibrate_svi_rejects_non_finite_vol() {
        let strikes = &[80.0, 90.0, 100.0, 110.0, 120.0];
        let vols = &[0.30, 0.24, f64::NAN, 0.22, 0.27];

        let err = calibrate_svi(strikes, vols, 100.0, 1.0, 0.005)
            .expect_err("non-finite vols should fail");
        assert!(
            err.to_string().to_lowercase().contains("vol"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn svi_params_serde_validates_on_deserialize() {
        // Valid JSON round-trips.
        let p = SviParams {
            a: 0.04,
            b: 0.4,
            rho: -0.4,
            m: 0.0,
            sigma: 0.1,
        };
        let json = serde_json::to_string(&p).expect("serialize");
        let back: SviParams = serde_json::from_str(&json).expect("round-trip");
        assert_eq!(p.a, back.a);
        assert_eq!(p.b, back.b);
        assert_eq!(p.rho, back.rho);
        assert_eq!(p.m, back.m);
        assert_eq!(p.sigma, back.sigma);

        // Out-of-range rho rejected.
        let bad = r#"{"a":0.04,"b":0.4,"rho":1.5,"m":0.0,"sigma":0.1}"#;
        assert!(serde_json::from_str::<SviParams>(bad).is_err());

        // No-arbitrage violation rejected.
        let bad_arb = r#"{"a":-0.5,"b":0.1,"rho":0.0,"m":0.0,"sigma":0.1}"#;
        assert!(serde_json::from_str::<SviParams>(bad_arb).is_err());

        // Unknown field rejected.
        let unknown = r#"{"a":0.04,"b":0.4,"rho":-0.4,"m":0.0,"sigma":0.1,"extra":1.0}"#;
        assert!(serde_json::from_str::<SviParams>(unknown).is_err());
    }

    #[test]
    fn durrleman_at_the_vertex_does_not_cube_the_smoothing_width() {
        for (width, expected) in [(1e-200, 5e198), (1e200, 1.0)] {
            let slice = SviParams::new(0.04, 0.1, 0.0, 0.0, width).expect("valid slice");
            // With zero skew, the first derivative vanishes at the vertex.

            assert!((slice.durrleman_g(0.0) / expected - 1.0).abs() < 1e-14);
        }
        let flat = SviParams::new(1e-310, 0.0, 0.0, 0.0, 0.1).expect("flat slice");
        assert!((flat.durrleman_g(0.0) - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn durrleman_checks_independent_density_and_call_wing_violations() {
        // Gatheral–Jacquier density factor from an offline 45-digit Decimal
        // central difference of total variance with log-strike step 1e-10.
        // 1e-12 absorbs binary64 evaluation and input rounding.
        #[derive(serde::Deserialize)]
        struct References {
            density: Vec<(f64, f64)>,
            wings: Vec<(f64, f64, f64)>,
        }
        let grid: References =
            serde_json::from_str(include_str!("tests/svi_density.json")).unwrap();
        let mild = SviParams::new(0.02, 0.15, 0.3, 0.1, 0.25).unwrap();
        let steep = SviParams::new(0.015, 0.50, 0.6, 0.20, 0.10).unwrap();
        assert_eq!(grid.density.len(), 81);
        assert_eq!(grid.wings.len(), 201);
        for (k, expected) in grid.density {
            let g = mild.durrleman_g(k);
            assert!(g >= 0.0 && (g - expected).abs() < 1e-12, "k={k} g={g}");
        }
        for (k, expected_mild, expected_steep) in grid.wings {
            assert!((mild.durrleman_g(k) - expected_mild).abs() < 1e-12, "k={k}");
            assert!(
                (steep.durrleman_g(k) - expected_steep).abs() < 1e-12,
                "k={k}"
            );
        }
        assert!(steep.durrleman_g(0.5) < 0.0);
    }

    #[test]
    fn svi_symmetric_smile() {
        // With rho = 0, smile should be symmetric around m
        let params = SviParams {
            a: 0.04,
            b: 0.3,
            rho: 0.0,
            m: 0.0,
            sigma: 0.1,
        };
        params.validate().expect("params should be valid");

        let w_left = params.total_variance(-0.2);
        let w_right = params.total_variance(0.2);

        assert!((w_left - 0.10708203932499369).abs() < 1e-12);
        assert!(
            (w_left - w_right).abs() < 1e-12,
            "Symmetric smile expected: w(-0.2)={w_left}, w(0.2)={w_right}"
        );
    }
}
