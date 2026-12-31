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

use finstack_quant_core::math::{
    elementary::hypot,
    scaled::{ScaledFloat as Scale, scaled_float_sum},
    stable_positive_log_ratio,
    stats::exact::{rational, rational_to_scaled_float},
};
use finstack_quant_core::{Error, Result};

/// Result of a finite density scan, without a continuous no-arbitrage claim.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SviDensity {
    /// Smallest checked Durrleman factor, dimensionless.
    pub minimum: f64,
    /// First sampled log-forward moneyness attaining the minimum.
    pub k: f64,
    /// Number of distinct evaluated points.
    pub samples: usize,
    /// Permitted dimensionless downside at each point.
    pub tolerance: f64,
}

impl SviDensity {
    /// Whether a sampled factor is below the negative tolerance.
    pub fn breached(&self) -> bool {
        self.minimum < -self.tolerance
    }
}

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
/// let w = params.total_variance(0.0).unwrap(); // ATM total variance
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
    /// Log-moneyness offset of the rounded vertex.
    m: f64,
    /// Positive smoothing width in log-moneyness units.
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
    /// assert!(params.total_variance(0.0).unwrap() > 0.0);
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
    pub fn total_variance(&self, k: f64) -> Result<f64> {
        self.variance(k)?.checked_value()
    }

    fn radius(&self, k: f64) -> (Scale, Scale) {
        let x = Scale::new(k).add_scaled(Scale::new(-self.m));
        let width = Scale::new(self.sigma);
        let e = if x.significand() == 0.0 {
            width.exponent()
        } else {
            x.exponent().max(width.exponent())
        };
        (
            x,
            Scale::normalize(hypot(x.at_exponent(e), width.at_exponent(e)), e),
        )
    }

    fn variance(&self, k: f64) -> Result<Scale> {
        if !k.is_finite() {
            return Err(Error::Validation("SVI log-moneyness must be finite".into()));
        }
        if self.b == 0.0 {
            return Ok(Scale::new(self.a));
        }
        let (x, r) = self.radius(k);
        let b = Scale::new(self.b);
        let level = if self.rho * x.significand() < 0.0 {
            let s = Scale::new(self.sigma);
            x.abs()
                .mul_scaled(Scale::new(1.0 - self.rho.abs()))
                .add_scaled(s.mul_scaled(s).div_scaled(r.add_scaled(x.abs())))
        } else {
            r.add_scaled(Scale::new(self.rho).mul_scaled(x))
        };
        let w = Scale::new(self.a).add_scaled(b.mul_scaled(level));
        if self.a < 0.0
            && (w.significand() <= 0.0 || w.exponent() < Scale::new(self.a).exponent() - 8)
        {
            // Rationalize a+b*rho*x+b*R. The exact numerator preserves
            // the minimum margin even if both squares individually overflow.
            let x = rational(k)? - rational(self.m)?;
            let b = rational(self.b)?;
            let c = rational(self.a)? + &b * rational(self.rho)? * &x;
            let margin = b.pow(2) * (x.pow(2) + rational(self.sigma)?.pow(2)) - c.pow(2);
            let denominator = Scale::new(self.b)
                .mul_scaled(r)
                .add_scaled(rational_to_scaled_float(&c)?.neg_scaled());
            if denominator.significand() <= 0.0 || margin < rational(0.0)? {
                return Err(Error::Internal("unresolved SVI variance margin".into()));
            }
            return Ok(rational_to_scaled_float(&margin)?.div_scaled(denominator));
        }
        Ok(w)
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
        self.variance(k)?
            .div_scaled(Scale::new(t))
            .sqrt()?
            .checked_value()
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
    /// # Arguments
    ///
    /// * `k` - Finite log-forward moneyness, before subtracting the smile offset.
    ///
    /// # Errors
    ///
    /// Returns an error for zero variance or an unrepresentable factor.
    ///
    /// # References
    ///
    /// - Gatheral, J., & Jacquier, A. (2014). "Arbitrage-free SVI volatility
    ///   surfaces." *Quantitative Finance*, 14(1), 59-71. Eq. (2.2) and
    ///   Theorem 2.1 (Durrleman's condition).
    pub fn durrleman_g(&self, k: f64) -> Result<f64> {
        let w = self.variance(k)?;
        if w.significand() <= 0.0 {
            return Err(Error::Validation(format!(
                "SVI density scan is incomplete: Durrleman g(k) undefined at zero variance, k={k}"
            )));
        }
        if self.b == 0.0 {
            return Ok(1.0);
        }
        let (x, r) = self.radius(k);
        let b = Scale::new(self.b);
        let s = Scale::new(self.sigma);
        let skew = Scale::new(self.rho).mul_scaled(r);
        let mut numerator = x.add_scaled(skew);
        if self.rho * x.significand() < 0.0
            && (numerator.significand() == 0.0 || numerator.exponent() < x.exponent() - 8)
        {
            // x+rho*R loses its leading bits at the minimum.
            let x_exact = rational(k)? - rational(self.m)?;
            let square = x_exact.pow(2);
            let margin =
                &square - rational(self.rho)?.pow(2) * (&square + rational(self.sigma)?.pow(2));
            numerator =
                rational_to_scaled_float(&margin)?.div_scaled(x.add_scaled(skew.neg_scaled()));
        }
        let half_slope = b
            .mul_scaled(numerator)
            .div_scaled(r)
            .mul_scaled(Scale::new(0.5));
        let square = half_slope.mul_scaled(half_slope);
        let t = Scale::new(1.0).add_scaled(Scale::new(-k).mul_scaled(half_slope).div_scaled(w));
        let ratio = s.div_scaled(r);
        let curvature = b
            .mul_scaled(ratio)
            .mul_scaled(ratio)
            .div_scaled(r)
            .mul_scaled(Scale::new(0.5));
        let terms = [
            t.mul_scaled(t),
            square.div_scaled(w).neg_scaled(),
            square.mul_scaled(Scale::new(-0.25)),
            curvature,
        ];
        let g = scaled_float_sum(terms)?;
        if g.significand() == 0.0
            || terms
                .iter()
                .any(|term| term.significand() != 0.0 && term.exponent() > g.exponent() + 20)
        {
            return self.exact_density(k, r, w);
        }
        g.checked_value()
    }

    // Clear the denominators before evaluating a cancellation-prone density.
    // Every factor is a + b*R; products reduce with R² = x² + sigma².
    #[cold]
    fn exact_density(&self, k: f64, r: Scale, w: Scale) -> Result<f64> {
        use num_rational::BigRational as Q;
        type Pair = (Q, Q);
        let x = rational(k)? - rational(self.m)?;
        let s2 = rational(self.sigma)?.pow(2);
        let r2 = x.pow(2) + &s2;
        let b = rational(self.b)?;
        let rho = rational(self.rho)?;
        let product = |(a, b): &Pair, (c, d): &Pair| (a * c + b * d * &r2, a * d + b * c);
        let mul = |(a, b): &Pair, c: &Q| (a * c, b * c);
        let add = |(a, b): &Pair, (c, d): &Pair| (a + c, b + d);
        let radius = (rational(0.)?, rational(1.)?);
        let variance = (rational(self.a)? + &b * &rho * &x, b.clone());
        let slope = (&b * &x, &b * &rho);
        let variance2 = product(&variance, &variance);
        let t = add(
            &mul(&product(&radius, &variance), &rational(2.)?),
            &mul(&slope, &rational(-k)?),
        );
        // 16 R³ w² g = 4 R (2 R w - k p)² - R p²(4 w + w²) + 8 b sigma² w², p=R w'.
        let first = mul(&product(&radius, &product(&t, &t)), &rational(4.)?);
        let middle = product(
            &product(&radius, &product(&slope, &slope)),
            &add(&mul(&variance, &rational(4.)?), &variance2),
        );
        let last = mul(&variance2, &(rational(8.)? * b * s2));
        let (a, c) = add(&add(&first, &mul(&middle, &rational(-1.)?)), &last);
        let u = rational_to_scaled_float(&a)?;
        let v = rational_to_scaled_float(&c)?.mul_scaled(r);
        let numerator = if u.significand() * v.significand() < 0.0 {
            rational_to_scaled_float(&(a.pow(2) - c.pow(2) * r2))?
                .div_scaled(u.add_scaled(v.neg_scaled()))
        } else {
            u.add_scaled(v)
        };
        let denominator = Scale::new(16.0)
            .mul_scaled(r)
            .mul_scaled(r)
            .mul_scaled(r)
            .mul_scaled(w)
            .mul_scaled(w);
        numerator.div_scaled(denominator).checked_value()
    }

    /// Check a supplied finite sample of Durrleman's factor.
    ///
    /// # Arguments
    ///
    /// * `points` - At least two finite, strictly increasing log-forward moneyness coordinates.
    /// * `tolerance` - Finite nonnegative dimensionless downside permitted at each sample.
    pub fn scan_density(&self, points: &[f64], tolerance: f64) -> Result<SviDensity> {
        validate_scan(points, tolerance)?;
        let mut worst = SviDensity {
            minimum: self.durrleman_g(points[0])?,
            k: points[0],
            samples: points.len(),
            tolerance,
        };
        for &k in &points[1..] {
            let g = self.durrleman_g(k)?;
            if g < worst.minimum {
                worst.minimum = g;
                worst.k = k;
            }
        }
        Ok(worst)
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
            let k = stable_positive_log_ratio(strike, forward)?;
            vols.push(self.implied_vol(k, t)?);
            g.push(self.durrleman_g(k)?);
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

fn validate_scan(points: &[f64], tolerance: f64) -> Result<()> {
    if points.len() < 2
        || !tolerance.is_finite()
        || tolerance < 0.0
        || points.iter().any(|k| !k.is_finite())
        || points.windows(2).any(|p| p[0] >= p[1])
    {
        return Err(Error::Validation(
            "SVI density scan requires strictly increasing finite points and nonnegative tolerance"
                .into(),
        ));
    }
    Ok(())
}
/// Explicit settings for a single raw SVI solve and mandatory sampled density test.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SviFitControls {
    /// Raw starting tuple with strictly positive minimum and both slopes in (0,2).
    pub seed: SviParams,
    /// Positive residual norm tolerance in total variance units.
    pub residual_tolerance: f64,
    /// Positive Euclidean step tolerance in transformed coordinates.
    pub step_tolerance: f64,
    /// Number of attempted damped LM steps allowed.
    pub max_iterations: usize,
    /// Strictly ascending log-forward moneyness points spanning the observed strikes.
    pub density_points: Vec<f64>,
    /// Nonnegative dimensionless sampled downside tolerance.
    pub density_tolerance: f64,
}

/// Accepted local fit, including replay of the actual represented raw parameters.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct SviFit {
    /// Validated raw parameters.
    pub parameters: SviParams,
    /// Positive forward in original strike units.
    pub forward: f64,
    /// Time to expiry in years.
    pub expiry: f64,
    /// Full settings including original seed.
    pub controls: SviFitControls,
    /// Supplied absolute tolerance in annual volatility units.
    pub max_vol_error: f64,
    /// Original strikes in caller order.
    pub strikes: Vec<f64>,
    /// Original annual Black volatilities in caller order.
    pub vols: Vec<f64>,
    /// AnalyticFlat or literal LM termination reason.
    pub termination: String,
    /// Number of damped steps attempted by LM.
    pub iterations: usize,
    /// Actual residual callbacks including finite-difference probes.
    pub residual_evaluations: usize,
    /// Number of assembled central Jacobians.
    pub jacobian_evaluations: usize,
    /// Replayed residual norm in total variance.
    pub objective_norm: f64,
    /// Signed model-minus-market annual sigma errors in input order.
    pub quote_errors: Vec<f64>,
    /// Largest absolute replayed annual volatility error.
    pub max_abs_error: f64,
    /// Root mean square error in annual Black volatility.
    pub rmse: f64,
    /// Exact union of supplied and observed log-forward coordinates.
    pub samples: Vec<f64>,
    /// Finite sampled minimum and location.
    pub density: SviDensity,
}

impl SviParams {
    fn interior(&self) -> Result<[f64; 5]> {
        let b = rational(self.b)?;
        let rho = rational(self.rho)?;
        let left = &b * (rational(1.)? - &rho);
        let right = &b * (rational(1.)? + rho);
        let two = rational(2.)?;
        let zero = rational(0.)?;
        if left <= zero || right <= zero || left >= two || right >= two {
            return Err(Error::Validation(
                "SVI fit requires both wing slopes strictly inside (0,2)".into(),
            ));
        }
        let square = &left * &right * rational(self.sigma)?.pow(2);
        let scale = rational_to_scaled_float(&square)?.sqrt()?;
        let minimum = if self.a >= 0.0 {
            scale.add_scaled(Scale::new(self.a))
        } else {
            let margin = square - rational(self.a)?.pow(2);
            rational_to_scaled_float(&margin)?.div_scaled(scale.add_scaled(Scale::new(-self.a)))
        };
        if minimum.significand() <= 0.0 {
            return Err(Error::Validation(
                "SVI fit requires positive minimum variance".into(),
            ));
        }
        let log = |v: Scale| {
            f64::from(v.exponent()).mul_add(std::f64::consts::LN_2, v.significand().ln())
        };
        let logit = |s: num_rational::BigRational| -> Result<f64> {
            Ok(log(rational_to_scaled_float(&s)?) - log(rational_to_scaled_float(&(&two - s))?))
        };
        Ok([
            log(minimum),
            self.sigma.ln(),
            logit(left)?,
            logit(right)?,
            self.m,
        ])
    }

    fn transformed(seed: &[f64; 5], coordinates: &[f64]) -> Result<Self> {
        use finstack_quant_core::math::special_functions::logistic;
        // LM damps each column by its own Jacobian norm. Near a narrow
        // smile, log(width) can have almost no sensitivity and therefore
        // almost no damping. An orthonormal Hadamard basis shares the
        // minimum-variance sensitivity across all four shape directions
        // while preserving the Euclidean log/logit step norm. Centering
        // at the supplied seed avoids a basis round trip on the first call.
        let [x0, x1, x2, x3, m] = coordinates else {
            return Err(Error::Internal("SVI requires five LM coordinates".into()));
        };
        let (sum01, diff01) = (x0 + x1, x0 - x1);
        let (sum23, diff23) = (x2 + x3, x2 - x3);
        let minimum = (seed[0] + 0.5 * (sum01 + sum23)).exp();
        let width = (seed[1] + 0.5 * (diff01 + diff23)).exp();
        let left = 2. * logistic(seed[2] + 0.5 * (sum01 - sum23))?;
        let right = 2. * logistic(seed[3] + 0.5 * (diff01 - diff23))?;
        if !minimum.is_finite()
            || minimum <= 0.
            || !width.is_finite()
            || width <= 0.
            || left <= 0.
            || right <= 0.
            || left >= 2.
            || right >= 2.
        {
            return Err(Error::Internal(
                "SVI transformed coordinates saturated".into(),
            ));
        }
        let b = 0.5 * (left + right);
        let rho = (right - left) / (right + left);
        let q = ((1. - rho) * (1. + rho)).sqrt();
        let a = Scale::new(minimum)
            .add_scaled(
                Scale::new(-b)
                    .mul_scaled(Scale::new(width))
                    .mul_scaled(Scale::new(q)),
            )
            .checked_value()?;
        let params = Self::new(a, b, rho, *m, width)?;
        params.interior()?;
        Ok(params)
    }
}

use finstack_quant_core::math::solver_multi::LevenbergMarquardtSolver;
struct SviInputs {
    solver: LevenbergMarquardtSolver,
    initial: [f64; 5],
    ks: Vec<f64>,
    samples: Vec<f64>,
    rows: Vec<(f64, f64)>,
}

struct SviDiagnostics {
    objective_norm: f64,
    quote_errors: Vec<f64>,
    max_abs_error: f64,
    rmse: f64,
    density: SviDensity,
}

impl SviInputs {
    fn residuals(&self, parameters: &SviParams, out: &mut [f64]) -> Result<()> {
        for (&(k, w), slot) in self.rows.iter().zip(out) {
            *slot = parameters.total_variance(k)? - w;
        }
        Ok(())
    }

    fn replay(
        &self,
        parameters: &SviParams,
        strikes: &[f64],
        vols: &[f64],
        expiry: f64,
        max_vol_error: f64,
        density_tolerance: f64,
    ) -> Result<SviDiagnostics> {
        use finstack_quant_core::math::summation::{scaled_norm, scaled_rms};
        let mut residuals = vec![0.; self.rows.len()];
        self.residuals(parameters, &mut residuals)?;
        let objective_norm = scaled_norm(&residuals)?;
        let quote_errors =
            check_fitted_quotes(parameters, &self.ks, strikes, vols, expiry, max_vol_error)?;
        let max_abs_error = quote_errors.iter().map(|e| e.abs()).fold(0., f64::max);
        let rmse = scaled_rms(&quote_errors)?;
        let density = parameters.scan_density(&self.samples, density_tolerance)?;
        if density.breached() {
            return Err(Error::Validation(format!(
                "SVI sampled negative density: Durrleman g(k)={} at k={} is below -{}",
                density.minimum, density.k, density.tolerance
            )));
        }
        Ok(SviDiagnostics {
            objective_norm,
            quote_errors,
            max_abs_error,
            rmse,
            density,
        })
    }
}

fn prepare_fit(
    strikes: &[f64],
    vols: &[f64],
    forward: f64,
    expiry: f64,
    max_vol_error: f64,
    controls: &SviFitControls,
) -> Result<SviInputs> {
    let solver = LevenbergMarquardtSolver::new(
        controls.residual_tolerance,
        controls.step_tolerance,
        controls.max_iterations,
    )?;
    let initial = controls.seed.interior()?;
    controls
        .max_iterations
        .checked_mul(11)
        .and_then(|n| n.checked_add(2))
        .and_then(|n| n.checked_mul(strikes.len()))
        .ok_or_else(|| Error::Validation("SVI fit work budget overflow".into()))?;
    let points = &controls.density_points;
    validate_scan(points, controls.density_tolerance)?;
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

    let ks: Vec<f64> = strikes
        .iter()
        .map(|&k| stable_positive_log_ratio(k, forward))
        .collect::<Result<_>>()?;
    let mut sorted_k = ks.clone();
    sorted_k.sort_by(f64::total_cmp);
    if sorted_k.iter().any(|k| !k.is_finite()) || sorted_k.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(finstack_quant_core::Error::Validation(
            "SVI optimizer strikes must have distinct finite log forward moneyness".into(),
        ));
    }
    if points[0] > sorted_k[0] || points[points.len() - 1] < sorted_k[sorted_k.len() - 1] {
        return Err(Error::Validation(
            "SVI density points must cover all observed log-moneyness".into(),
        ));
    }
    let mut samples = sorted_k;
    samples
        .try_reserve(points.len())
        .map_err(|_| Error::Validation("SVI scan size overflow".into()))?;
    samples.extend_from_slice(points);
    samples.sort_by(f64::total_cmp);
    samples.dedup_by(|a, b| super::same_number(*a, *b));
    let mut rows = Vec::with_capacity(strikes.len());
    for (&k, &sigma) in ks.iter().zip(vols) {
        let vol = Scale::new(sigma);
        rows.push((
            k,
            vol.mul_scaled(vol)
                .mul_scaled(Scale::new(expiry))
                .checked_value()?,
        ));
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));

    Ok(SviInputs {
        solver,
        initial,
        ks,
        samples,
        rows,
    })
}

/// Fit one expiry in total variance, accepting by annual quote replay and sampled density.
///
/// # Arguments
///
/// * `strikes` - At least five distinct finite positive cash strikes in forward units.
/// * `vols` - Positive annual Black quotes in decimal units, aligned with `strikes`.
/// * `forward` - Positive finite forward at expiry in strike units.
/// * `expiry` - Finite positive time in years on the same clock as the quotes.
/// * `max_vol_error` - Nonnegative absolute annual volatility error cap per original quote.
/// * `controls` - Mandatory seed, LM work and convergence settings, and finite density support.
pub fn calibrate_svi(
    strikes: &[f64],
    vols: &[f64],
    forward: f64,
    expiry: f64,
    max_vol_error: f64,
    controls: &SviFitControls,
) -> Result<SviFit> {
    let inputs = prepare_fit(strikes, vols, forward, expiry, max_vol_error, controls)?;
    let initial = inputs.initial;
    let (parameters, termination, iterations, residual_evaluations, jacobian_evaluations) =
        if vols.iter().all(|v| super::same_number(*v, vols[0])) {
            (
                SviParams::new(inputs.rows[0].1, 0., 0., 0., 1.)?,
                "AnalyticFlat".to_string(),
                0,
                0,
                0,
            )
        } else {
            let solution = inputs.solver.solve_least_squares(
                |x, out| inputs.residuals(&SviParams::transformed(&initial, x)?, out),
                &[0., 0., 0., 0., initial[4]],
                inputs.rows.len(),
            )?;
            let stats = solution.stats;
            (
                SviParams::transformed(&initial, &solution.params)?,
                format!("{:?}", stats.termination_reason),
                stats.iterations,
                stats.residual_evals,
                stats.jacobian_evals,
            )
        };
    let diagnostics = inputs.replay(
        &parameters,
        strikes,
        vols,
        expiry,
        max_vol_error,
        controls.density_tolerance,
    )?;
    Ok(SviFit {
        parameters,
        forward,
        expiry,
        controls: controls.clone(),
        max_vol_error,
        strikes: strikes.to_vec(),
        vols: vols.to_vec(),
        termination,
        iterations,
        residual_evaluations,
        jacobian_evaluations,
        objective_norm: diagnostics.objective_norm,
        quote_errors: diagnostics.quote_errors,
        max_abs_error: diagnostics.max_abs_error,
        rmse: diagnostics.rmse,
        samples: inputs.samples,
        density: diagnostics.density,
    })
}

impl serde::Serialize for SviFit {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for SviFit {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let value = Self::deserialize(deserializer)?;
        value
            .validate_restored()
            .map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

impl SviFit {
    fn validate_restored(&self) -> Result<()> {
        let c = &self.controls;
        let inputs = prepare_fit(
            &self.strikes,
            &self.vols,
            self.forward,
            self.expiry,
            self.max_vol_error,
            c,
        )?;
        let p = &self.parameters;
        let error = || Error::Validation("SVI fit and reported evidence disagree".into());
        if self
            .vols
            .iter()
            .all(|&v| super::same_number(v, self.vols[0]))
        {
            if self.termination != "AnalyticFlat"
                || self.iterations != 0
                || self.residual_evaluations != 0
                || self.jacobian_evaluations != 0
                || !super::same_number(p.a, inputs.rows[0].1)
                || p.b != 0.
                || p.rho != 0.
                || p.m != 0.
                || p.sigma.to_bits() != 1.0_f64.to_bits()
            {
                return Err(error());
            }
        } else {
            p.interior()?;
            if self.iterations > c.max_iterations
                || self.jacobian_evaluations > self.iterations
                || (self.iterations > 0 && self.jacobian_evaluations == 0)
            {
                return Err(error());
            }
            // Core LM evaluates the initial residual, both sides of each
            // of the five coordinates per Jacobian, and each trial except
            // a final step that stopped before the residual callback.
            let trials = match self.termination.as_str() {
                "ConvergedResidualNorm" => self.iterations,
                "MaxIterations" if self.iterations == c.max_iterations => self.iterations,
                "DampingLimit" if self.iterations > 0 => self.iterations,
                "StepTooSmall" if self.iterations > 0 => self.iterations - 1,
                _ => return Err(error()),
            };
            if self.residual_evaluations != 1 + 10 * self.jacobian_evaluations + trials {
                return Err(error());
            }
        }
        if self.samples != inputs.samples || self.quote_errors.len() != self.strikes.len() {
            return Err(error());
        }
        let diagnostics = inputs.replay(
            p,
            &self.strikes,
            &self.vols,
            self.expiry,
            self.max_vol_error,
            c.density_tolerance,
        )?;
        if diagnostics.density != self.density
            || diagnostics.quote_errors != self.quote_errors
            || !super::same_number(diagnostics.objective_norm, self.objective_norm)
            || !super::same_number(diagnostics.max_abs_error, self.max_abs_error)
            || !super::same_number(diagnostics.rmse, self.rmse)
        {
            return Err(error());
        }
        Ok(())
    }
}

fn check_fitted_quotes(
    params: &SviParams,
    ks: &[f64],
    strikes: &[f64],
    vols: &[f64],
    expiry: f64,
    max_vol_error: f64,
) -> Result<Vec<f64>> {
    let mut errors = Vec::with_capacity(ks.len());
    for ((&strike, &k), &observed) in strikes.iter().zip(ks).zip(vols) {
        let fitted = params.implied_vol(k, expiry)?;
        let error = fitted - observed;
        errors.push(error);
        if error.abs() > max_vol_error {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SVI annual Black volatility error {error} at strike {strike} exceeds the absolute cap {max_vol_error}"
            )));
        }
    }

    Ok(errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn controls() -> SviFitControls {
        SviFitControls {
            seed: SviParams::new(0.04, 0.1, 0., 0., 0.1).expect("interior seed"),
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 300,
            density_points: vec![-2., -1., -0.5, -0.3, -0.1, 0., 0.1, 0.3, 0.5, 1., 2.],
            density_tolerance: 1e-10,
        }
    }

    #[test]
    fn constant_slice_requires_coverage_and_replays_without_lm() {
        let strikes = [110., 90., 100., 120., 80.];
        let vols = [0.25; 5];
        let fit = calibrate_svi(&strikes, &vols, 100., 1., 0., &controls()).unwrap();
        assert_eq!(fit.termination, "AnalyticFlat");
        assert_eq!(fit.iterations, 0);
        assert_eq!(fit.parameters.a(), 0.0625);
        assert_eq!(fit.quote_errors, [0.; 5]);
        assert_eq!(fit.density.minimum, 1.);
        assert_eq!(fit.density.samples, 15);
        let mut wire = serde_json::to_value(&fit).unwrap();
        serde_json::from_value::<SviFit>(wire.clone()).unwrap();
        // A constant slice has unit density at every point. The winning
        // coordinate is the first sample, even when the minimum is tied.
        for (field, value) in [("minimum", 2.0), ("k", 0.0)] {
            let mut changed = wire.clone();
            changed["density"][field] = serde_json::json!(value);
            let error = serde_json::from_value::<SviFit>(changed).unwrap_err();
            assert!(
                error.to_string().contains("reported evidence disagree"),
                "{field}: {error}"
            );
        }
        wire["density"]["samples"] = serde_json::json!(0);
        assert!(serde_json::from_value::<SviFit>(wire).is_err());
        let short = SviFitControls {
            density_points: vec![-0.1, 0.1],
            ..controls()
        };
        assert!(calibrate_svi(&strikes, &vols, 100., 1., 0., &short).is_err());
        let invalid = SviFitControls {
            seed: fit.parameters,
            ..controls()
        };
        assert!(calibrate_svi(&strikes, &vols, 100., 1., 0., &invalid).is_err());
    }

    #[test]
    fn annualization_restores_only_the_requested_quantity() {
        // At k=m, b=1, rho=0 and a=s=T=MAX, w=2 MAX and sigma=sqrt(2).
        let large = SviParams::new(f64::MAX, 1.0, 0.0, 0.0, f64::MAX).expect("large");
        assert!(large.total_variance(0.0).is_err());
        assert_eq!(
            large.implied_vol(0.0, f64::MAX).unwrap(),
            std::f64::consts::SQRT_2
        );
        // b=s=T=2^-1022, w=2^-2044 and sigma=2^-511.
        let tiny = SviParams::new(0.0, f64::MIN_POSITIVE, 0.0, 0.0, f64::MIN_POSITIVE).unwrap();
        assert!(tiny.total_variance(0.0).is_err());
        assert_eq!(
            tiny.implied_vol(0.0, f64::MIN_POSITIVE).unwrap(),
            1.4916681462400413e-154
        );
        assert!(tiny.total_variance(f64::NAN).is_err());
    }

    #[test]
    fn explicit_scan_reports_earliest_worst_sample() {
        let flat = SviParams::new(0.04, 0.0, 0.0, 0.0, 1.0).unwrap();
        let report = flat.scan_density(&[-1.0, 0.0, 1.0], 0.0).unwrap();
        assert_eq!(report.minimum, 1.0);
        assert_eq!(report.k, -1.0);
        assert_eq!(report.samples, 3);
        assert!(!report.breached());
        assert!(flat.scan_density(&[1.0, 1.0], 0.0).is_err());
        assert!(flat.scan_density(&[0.0, 1.0], f64::NAN).is_err());
        let zero = SviParams::new(0.0, 0.0, 0.0, 0.0, 1.0).unwrap();
        assert!(zero.durrleman_g(0.0).is_err());
    }

    #[test]
    fn raw_domain_distinguishes_asymmetric_wings_and_exact_minimum() {
        let zero_minimum = SviParams::new(-1.0, 1.0, 0.0, 0.0, 1.0).expect("zero minimum");
        assert_eq!(
            zero_minimum
                .total_variance(9.094947017729282e-13)
                .expect("representable result"),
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

            assert!(
                (params.total_variance(0.0).expect("representable result") - expected).abs()
                    < 1e-15
            );
            assert!((params.implied_vol(0.0, 1.0).expect("IV") - vol).abs() < 1e-15);
        }
    }

    #[test]
    fn svi_thin_positive_minimum_survives_cancellation() {
        // The rounded b*s*sqrt(1-rho^2) loses the positive margin over -a.
        let params =
            SviParams::new(-0.009165151389911681, 0.1, 0.4, 0.0, 0.1).expect("valid slice");
        let k = -0.043643578047198484;
        let variance = params.total_variance(k).expect("representable result");
        assert!((variance / 1.2940725391415044e-20 - 1.0).abs() < 1e-12);
        assert!(params.implied_vol(k, 1.0).expect("positive variance") > 0.0);
    }

    #[test]
    fn svi_total_variance_at_minimum() {
        let params = SviParams::new(0.04, 0.4, -0.4, 0.0, 0.1).expect("valid SVI input");

        // At k = m, w(m) = a + b * sigma
        let w_at_m = params.total_variance(0.0).expect("representable result");
        let expected = 0.08;
        assert!(
            (w_at_m - expected).abs() < 1e-12,
            "w(0) = {w_at_m}, expected {expected}"
        );
    }

    #[test]
    fn svi_implied_vol_positive() {
        let params = SviParams::new(0.04, 0.4, -0.3, 0.0, 0.1).expect("valid SVI input");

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
        let params = SviParams::new(0.04, 0.4, -0.5, 0.0, 0.1).expect("valid SVI input");

        let w_left = params.total_variance(-0.5).expect("representable result");
        let w_right = params.total_variance(0.5).expect("representable result");

        // Negative rho means left wing (negative k) has higher variance
        assert!(
            w_left > w_right,
            "Left wing should have higher variance with rho < 0: w(-0.5)={w_left}, w(0.5)={w_right}"
        );
    }

    #[test]
    fn svi_validate_rejects_invalid() {
        // Negative b
        let bad_b = SviParams::new(0.04, -0.1, 0.0, 0.0, 0.1);
        assert!(bad_b.is_err());

        // sigma = 0
        let bad_sigma = SviParams::new(0.04, 0.4, 0.0, 0.0, 0.0);
        assert!(bad_sigma.is_err());

        // rho = 1
        let bad_rho = SviParams::new(0.04, 0.4, 1.0, 0.0, 0.1);
        assert!(bad_rho.is_err());

        // No-arbitrage violation: a too negative
        let bad_arb = SviParams::new(-0.5, 0.1, 0.0, 0.0, 0.1);
        assert!(bad_arb.is_err());

        // Roger Lee moment bound violation: b*(1+|rho|) > 2
        let bad_lee = SviParams::new(0.04, 1.5, 0.5, 0.0, 0.1);
        let err = bad_lee.expect_err("Lee bound should fail");
        assert!(
            err.to_string().contains("Roger Lee"),
            "Expected Lee bound error, got: {err}"
        );
    }

    #[test]
    fn svi_implied_vol_rejects_nonpositive_expiry() {
        let params = SviParams::new(0.04, 0.4, 0.0, 0.0, 0.1).expect("valid SVI input");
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
        let result = calibrate_svi(
            &[90., 90., 100., 110., 110.],
            &[0.2; 5],
            100.,
            1.,
            0.005,
            &controls(),
        );
        assert!(
            result
                .expect_err("unidentified smile")
                .to_string()
                .contains("distinct")
        );
    }

    #[test]
    fn one_seed_recovers_broad_and_narrow_slices_with_both_skews() {
        // Independent 70-digit Decimal raw SVI. Each row lists a, b, rho,
        // m, sigma and annual Black vols at F=100, T=1. The exact log ratio
        // and square root were evaluated before rounding to binary64.
        let strikes = [70., 82., 92., 100., 110., 122., 140.];
        for (expected, vols) in [
            (
                [0.19, 0.17, 0.3, 0.0, 0.25],
                [
                    0.4958383369916098,
                    0.48388163875983,
                    0.480155253407114,
                    0.4821825380496477,
                    0.490249574933099,
                    0.5044265331899562,
                    0.5276561640814507,
                ],
            ),
            (
                [0.08, 0.07, -0.45, -0.055, 0.06],
                [
                    0.3332170827034913,
                    0.3088741439524563,
                    0.2924725710574995,
                    0.2897672983768784,
                    0.29426898907513854,
                    0.30043779278437527,
                    0.30885542683535455,
                ],
            ),
            (
                [0.09, 0.25, 0.25, 0.12, 0.07],
                [
                    0.4250348702586369,
                    0.38937159066094146,
                    0.36202398388187573,
                    0.3423902889592877,
                    0.32712923238058317,
                    0.34826429306930023,
                    0.40050805377133014,
                ],
            ),
            (
                [0.13, 0.12, -0.15, 0.0, 0.4],
                [
                    0.4480304753580792,
                    0.43261400226477204,
                    0.42489134316815036,
                    0.4219004621945797,
                    0.42145961974833884,
                    0.4242932812431267,
                    0.4320501149715174,
                ],
            ),
        ] {
            let controls = controls();
            let fit = calibrate_svi(&strikes, &vols, 100., 1., 1e-9, &controls)
                .expect("interior SVI smile");
            assert!(fit.iterations > 0 && fit.iterations <= controls.max_iterations);
            assert!(fit.objective_norm < controls.residual_tolerance);
            assert!(fit.max_abs_error <= 1e-9);
            assert!(!fit.density.breached());
            let p = fit.parameters;
            for (actual, reference) in [p.a(), p.b(), p.rho(), p.m(), p.sigma()]
                .into_iter()
                .zip(expected)
            {
                // Parameter recovery allows for the conditioning of the broad,
                // low-curvature slice relative to the 1e-12 residual budget.
                assert!((actual - reference).abs() < 1e-7, "{actual} vs {reference}");
            }
        }
    }

    #[test]
    fn five_observation_fit_agrees_with_independent_conic_interpolation() {
        // At these five k, solve w²+c0 w+c1 kw+c2 k²+c3 k+c4=0 linearly.
        // Expanding (w-a-b rho (k-m))²=b²((k-m)²+sigma²) determines the
        // raw parameters. Offline 90-digit Decimal on the supplied quotes.
        let strikes = [80., 90., 100., 110., 120.];
        let vols = [
            0.44222722492530303,
            0.3837703227118691,
            0.3464101615137755,
            0.33670467074483046,
            0.3450810915063144,
        ];
        let expected: [f64; 5] = [
            0.039999999999997295,
            0.4000000000000053,
            -0.3999999999999915,
            7.416397011230451e-16,
            0.20000000000000392,
        ];
        let p = calibrate_svi(&strikes, &vols, 100., 1., 0.001, &controls())
            .expect("five-point smile")
            .parameters;
        for (actual, reference) in [p.a(), p.b(), p.rho(), p.m(), p.sigma()]
            .into_iter()
            .zip(expected)
        {
            assert!((actual - reference).abs() <= 1e-12_f64.max(1e-9 * reference.abs()));
        }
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
        let fit =
            calibrate_svi(&strikes, &vols, forward, expiry, 0.005, &controls()).expect("SVI fit");
        assert!(fit.iterations > 1 && fit.iterations <= 300);
        let wire = serde_json::to_string(&fit).unwrap();
        let restored: SviFit = serde_json::from_str(&wire).unwrap();
        assert_eq!(serde_json::to_string(&restored).unwrap(), wire);
        let mut changed = serde_json::to_value(&fit).unwrap();
        changed["residual_evaluations"] = serde_json::json!(1);
        assert!(serde_json::from_value::<SviFit>(changed).is_err());
        let mut changed = serde_json::to_value(&fit).unwrap();
        changed["termination"] = serde_json::json!("MaxIterations");
        changed["iterations"] = serde_json::json!(0);
        changed["jacobian_evaluations"] = serde_json::json!(0);
        changed["residual_evaluations"] = serde_json::json!(1);
        assert!(serde_json::from_value::<SviFit>(changed).is_err());
        for field in ["max_abs_error", "rmse", "objective_norm"] {
            let mut changed = serde_json::to_value(&fit).unwrap();
            changed[field] = serde_json::json!(0.001);
            let error = serde_json::from_value::<SviFit>(changed).unwrap_err();
            assert!(
                error.to_string().contains("reported evidence disagree"),
                "{field}: {error}"
            );
        }
        let mut changed = serde_json::to_value(&fit).unwrap();
        changed["quote_errors"][0] = serde_json::json!(0.001);
        changed["max_abs_error"] = serde_json::json!(0.001);
        let error = serde_json::from_value::<SviFit>(changed).unwrap_err();
        assert!(error.to_string().contains("reported evidence disagree"));
        let calibrated = fit.parameters;
        let limited = SviFitControls {
            max_iterations: 1,
            ..controls()
        };
        assert!(calibrate_svi(&strikes, &vols, forward, expiry, 0.005, &limited).is_err());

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
        let error = calibrate_svi(&strikes, &steep, 100.0, 1.0, 1e-6, &controls())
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
        let fitted = calibrate_svi(&strikes, &mild, 100.0, 1.0, 1e-6, &controls())
            .expect("mild slice")
            .parameters;
        assert!(
            (fitted.durrleman_g(0.5).expect("representable result") - 0.3396500480137886).abs()
                < 1e-6
        );
    }

    #[test]
    fn fitted_svi_density_gate_distinguishes_undefined_samples() {
        let slice = SviParams::new(-1.0, 1.0, 0.0, 0.0, 1.0).expect("zero minimum is admissible");
        let error = slice
            .scan_density(&[-0.5, 0.0, 0.5], 1e-10)
            .expect_err("the middle sample has zero total variance");
        assert!(error.to_string().contains("scan is incomplete"), "{error}");
    }

    #[test]
    fn calibrate_svi_rejects_insufficient_data() {
        let strikes = &[90.0, 100.0, 110.0, 120.0]; // only 4 points for 5 params
        let vols = &[0.25, 0.20, 0.21, 0.23];
        let result = calibrate_svi(strikes, vols, 100.0, 1.0, 0.005, &controls());
        assert!(result.is_err());
    }

    #[test]
    fn calibrate_svi_rejects_mismatched_lengths() {
        let strikes = &[90.0, 100.0, 110.0, 120.0, 130.0];
        let vols = &[0.25, 0.20, 0.21];
        let result = calibrate_svi(strikes, vols, 100.0, 1.0, 0.005, &controls());
        assert!(result.is_err());
    }

    #[test]
    fn calibrate_svi_rejects_noisy_non_svi_slice() {
        let strikes = &[80.0, 90.0, 100.0, 110.0, 120.0, 130.0, 140.0];
        let vols = &[0.20, 0.26, 0.19, 0.27, 0.18, 0.28, 0.17];

        let result = calibrate_svi(strikes, vols, 100.0, 1.0, 0.005, &controls());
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
        let result = calibrate_svi(strikes, &vols, 100.0, 1.0, 0.005, &controls());
        assert!(
            result.is_err(),
            "3 vol-point perturbations should exceed production fit tolerance"
        );
    }

    #[test]
    fn calibrate_svi_rejects_non_positive_strike() {
        let strikes = &[0.0, 90.0, 100.0, 110.0, 120.0];
        let vols = &[0.25, 0.22, 0.20, 0.21, 0.23];

        let err = calibrate_svi(strikes, vols, 100.0, 1.0, 0.005, &controls())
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

        let err = calibrate_svi(strikes, vols, 100.0, 1.0, 0.005, &controls())
            .expect_err("non-finite vols should fail");
        assert!(
            err.to_string().to_lowercase().contains("vol"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn svi_params_serde_validates_on_deserialize() {
        // Valid JSON round-trips.
        let p = SviParams::new(0.04, 0.4, -0.4, 0.0, 0.1).expect("valid SVI input");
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

        let duplicate = r#"{"a":0.04,"a":0.04,"b":0.4,"rho":-0.4,"m":0.0,"sigma":0.1}"#;
        assert!(serde_json::from_str::<SviParams>(duplicate).is_err());

        // Unknown field rejected.
        let unknown = r#"{"a":0.04,"b":0.4,"rho":-0.4,"m":0.0,"sigma":0.1,"extra":1.0}"#;
        assert!(serde_json::from_str::<SviParams>(unknown).is_err());
    }

    #[test]
    fn durrleman_at_the_vertex_does_not_cube_the_smoothing_width() {
        for (width, expected) in [(1e-200, 5e198), (1e200, 1.0)] {
            let slice = SviParams::new(0.04, 0.1, 0.0, 0.0, width).expect("valid slice");
            // With zero skew, the first derivative vanishes at the vertex.

            assert!(
                (slice.durrleman_g(0.0).expect("representable result") / expected - 1.0).abs()
                    < 1e-14
            );
        }
        let flat = SviParams::new(1e-310, 0.0, 0.0, 0.0, 0.1).expect("flat slice");
        assert!((flat.durrleman_g(0.0).expect("representable result") - 1.0).abs() < f64::EPSILON);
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
            let g = mild.durrleman_g(k).expect("representable result");
            assert!(g >= 0.0 && (g - expected).abs() < 1e-12, "k={k} g={g}");
        }
        for (k, expected_mild, expected_steep) in grid.wings {
            assert!(
                (mild.durrleman_g(k).expect("representable result") - expected_mild).abs() < 1e-12,
                "k={k}"
            );
            assert!(
                (steep.durrleman_g(k).expect("representable result") - expected_steep).abs()
                    < 1e-12,
                "k={k}"
            );
        }
        assert!(steep.durrleman_g(0.5).expect("representable result") < 0.0);
    }

    #[test]
    fn svi_symmetric_smile() {
        // With rho = 0, smile should be symmetric around m
        let params = SviParams::new(0.04, 0.3, 0.0, 0.0, 0.1).expect("valid SVI input");

        let w_left = params.total_variance(-0.2).expect("representable result");
        let w_right = params.total_variance(0.2).expect("representable result");

        assert!((w_left - 0.10708203932499369).abs() < 1e-12);
        assert!(
            (w_left - w_right).abs() < 1e-12,
            "Symmetric smile expected: w(-0.2)={w_left}, w(0.2)={w_right}"
        );
    }
}
