//! SABR model: Hagan expansions for the lognormal and normal implied volatility.
//!
//! Implements the SABR (Stochastic Alpha Beta Rho) model, the market standard
//! for swaption and cap/floor volatility smile modeling. Uses the Hagan et al.
//! (2002) analytical approximation for implied volatility.
//!
//! # Mathematical Foundation
//!
//! The SABR model describes the joint dynamics of a forward rate and its
//! stochastic volatility:
//!
//! ```text
//! dF = σ * F^β * dW₁
//! dσ = ν * σ * dW₂
//! E[dW₁ * dW₂] = ρ * dt
//!
//! where:
//!   F = forward rate
//!   σ = instantaneous volatility (alpha at t=0)
//!   β = CEV exponent (controls backbone; 0=normal, 1=lognormal)
//!   ν = vol-of-vol (controls smile curvature)
//!   ρ = correlation (controls skew direction)
//! ```
//!
//! # Parameters
//!
//! | Parameter | Symbol | Typical Range | Market Role |
//! |-----------|--------|---------------|-------------|
//! | Alpha (α) | `alpha` | 0.01–0.50 | ATM volatility level |
//! | Beta (β) | `beta` | 0.0–1.0 | Backbone/CEV exponent |
//! | Rho (ρ) | `rho` | (-1, 1) | Skew direction |
//! | Nu (ν) | `nu` | 0.01–1.50 | Smile curvature (vol-of-vol) |
//!
//! # Common Calibration Choices
//!
//! - **β = 0.5** (CMS market convention): Square-root dynamics
//! - **β = 0.0** (Normal SABR): Used for negative rate environments
//! - **β = 1.0** (Lognormal SABR): Traditional lognormal dynamics
//!
//! # Approximation Accuracy
//!
//! The Hagan approximation is accurate for:
//! - Options with expiry T < 10Y (shorter is better)
//! - Strikes not too far from ATM (within 2-3 standard deviations)
//! - Moderate vol-of-vol (ν < 1.5)
//!
//! For very long-dated options or deep OTM strikes, consider exact PDE solutions.
//!
//! # References
//!
//! - Hagan, P. S., Kumar, D., Lesniewski, A. S., & Woodward, D. E. (2002).
//!   "Managing Smile Risk." *Wilmott Magazine*, September 2002, 84-108. `docs/REFERENCES.md#hagan-2002-sabr`
//!
//! - Obloj, J. (2008). "Fine-tune your smile: Correction to Hagan et al."
//!   *Wilmott Magazine*, May 2008.
//! - West, G. (2005). "Calibration of the SABR Model in Illiquid Markets."
//!   *Applied Mathematical Finance*, 12(4), 371-385. `docs/REFERENCES.md#hagan-2002-sabr`
//! - QuantLib SABR implementation: `ql/termstructures/volatility/sabr.cpp` `docs/REFERENCES.md#hagan-2002-sabr`
use super::parameters::SabrParameters;
use crate::volatility::VolatilityConvention;
use finstack_quant_core::{Error, Result, market_data::surfaces::VolQuoteType};

pub(super) fn resolve_quote_convention(
    quote_type: VolQuoteType,
    shift: Option<f64>,
) -> Result<VolatilityConvention> {
    match (quote_type, shift) {
        (VolQuoteType::Normal, _) => Ok(VolatilityConvention::Normal),
        (VolQuoteType::BlackLognormal, None) => Ok(VolatilityConvention::Lognormal),
        (VolQuoteType::ShiftedBlackLognormal, Some(shift)) if shift.is_finite() => {
            Ok(VolatilityConvention::ShiftedLognormal { shift })
        }
        _ => Err(Error::Validation(
            "SABR Black quote type disagrees with the model displacement".into(),
        )),
    }
}

impl SabrParameters {
    /// Resolve the selected quote type against the stored SABR displacement.
    ///
    /// # Arguments
    ///
    /// * `quote_type` - Normal, unshifted Black, or shifted Black output in annualized units.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the requested Black type disagrees with shift presence.
    pub fn quote_convention(&self, quote_type: VolQuoteType) -> Result<VolatilityConvention> {
        resolve_quote_convention(quote_type, self.shift)
    }

    /// Evaluate the Hagan SABR expansion in an explicitly selected quote type.
    ///
    /// # Arguments
    ///
    /// * `forward` - Finite forward, in the same price or decimal-rate units as the strike.
    /// * `strike` - Finite option strike before application of the model displacement.
    /// * `time_to_expiry` - Finite positive option expiry, in years.
    /// * `quote_type` - Requested annualized Normal or Black output, with matching Black displacement presence.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the quote type, model, or effective coordinates are invalid.
    pub fn implied_vol(
        &self,
        forward: f64,
        strike: f64,
        time_to_expiry: f64,
        quote_type: VolQuoteType,
    ) -> Result<f64> {
        self.validate_inputs(forward, strike, time_to_expiry)?;
        match self.quote_convention(quote_type)? {
            VolatilityConvention::Normal => {
                self.implied_vol_normal(forward, strike, time_to_expiry)
            }
            _ => self.implied_vol_lognormal(forward, strike, time_to_expiry),
        }
    }

    /// Lognormal ATM implied volatility (Hagan et al. (2002) eq. 2.18).
    #[inline]
    fn atm_lognormal(
        &self,
        forward: f64,
        time_to_expiry: f64,
        beta: f64,
        f_beta: f64,
    ) -> Result<f64> {
        let alpha = self.alpha;
        let nu = self.nu;
        let rho = self.rho;

        let alpha_term = (1.0 - beta).powi(2) / 24.0 * alpha.powi(2) / (f_beta * f_beta);
        let rho_term = 0.25 * rho * beta * nu * alpha / f_beta;
        let nu_term = (2.0 - 3.0 * rho.powi(2)) / 24.0 * nu.powi(2);

        let time_correction = alpha_term + rho_term + nu_term;

        let vol = alpha / f_beta * (1.0 + time_to_expiry * time_correction);

        if vol <= 0.0 || !vol.is_finite() {
            return Err(Error::Validation(format!(
                "SABR ATM volatility calculation produced invalid result={:.6} for forward={:.6}, T={:.4}",
                vol, forward, time_to_expiry
            )));
        }

        Ok(vol)
    }

    /// `z / χ(z)` correction using a Taylor ratio for small `|z|`.
    ///
    /// `chi` must already be `χ(z)` from [`chi`].
    ///
    /// - For `|z| < 1e-5` (the series region of `chi`):
    ///   `z/χ(z) = 1 − (ρ/2)z + ((2−3ρ²)/12)z² + (ρ(5−6ρ²)/24)z³ + O(z⁴)`,
    ///   which avoids 0/0 cancellation.
    /// - Otherwise exact division `z/χ(z)`.
    /// - If `|χ| < 1e-14` while `|z|` is not small, return a validation error
    ///   rather than fabricating `1.0`.
    #[inline]
    pub(crate) fn z_over_chi(&self, z: f64, chi: f64) -> Result<f64> {
        const Z_SERIES: f64 = 1e-5;

        if z.abs() < Z_SERIES {
            let rho = self.rho;
            let z2 = z * z;
            let z3 = z2 * z;
            // z/χ(z) Taylor coefficients from χ(z) = z + (ρ/2)z²
            // + ((3ρ²−1)/6)z³ + (ρ(5ρ²−3)/8)z⁴ via 1/(1+u) inversion.
            return Ok(1.0 - 0.5 * rho * z
                + (2.0 - 3.0 * rho * rho) / 12.0 * z2
                + rho * (5.0 - 6.0 * rho * rho) / 24.0 * z3);
        }

        if chi.abs() < 1e-14 {
            return Err(Error::Validation(format!(
                "SABR z/χ(z) correction is undefined: χ(z)={:.3e} underflowed while \
                 z={:.6e} is not small. Check parameter values (ρ={:.6}).",
                chi, z, self.rho
            )));
        }

        Ok(z / chi)
    }

    /// Whether normal beta=0 dynamics or a displacement permit negative rates.
    pub fn supports_negative_rates(&self) -> bool {
        self.beta == 0.0 || self.shift.is_some_and(|shift| shift > 0.0)
    }

    /// Forward and strike after applying the optional displacement shift.
    ///
    /// # Arguments
    ///
    /// * `forward` - Unshifted forward rate or price.
    /// * `strike` - Unshifted strike in the same units as `forward`.
    pub fn effective_rates(&self, forward: f64, strike: f64) -> (f64, f64) {
        if let Some(shift) = self.shift {
            (forward + shift, strike + shift)
        } else {
            (forward, strike)
        }
    }

    /// Reject non-positive expiry and rates that fall outside the model's
    /// (possibly shifted) domain.
    ///
    /// # Arguments
    ///
    /// * `forward` - Unshifted forward rate or price to be expanded.
    /// * `strike` - Unshifted strike in the same units as `forward`.
    /// * `time_to_expiry` - Expiry in years; must be strictly positive.
    pub fn validate_inputs(&self, forward: f64, strike: f64, time_to_expiry: f64) -> Result<()> {
        if !forward.is_finite() || !strike.is_finite() {
            return Err(Error::Validation(format!(
                "SABR forward and strike must be finite, got: forward={forward}, strike={strike}"
            )));
        }
        if !time_to_expiry.is_finite() || time_to_expiry <= 0.0 {
            return Err(Error::Validation(format!(
                "SABR time_to_expiry must be positive, got: {:.6}",
                time_to_expiry
            )));
        }

        if self.shift.is_none() {
            // Normal SABR (β=0) permits non-positive forwards and strikes.
            let beta_is_zero = self.beta == 0.0;
            if !beta_is_zero && (forward <= 0.0 || strike <= 0.0) {
                return Err(Error::Validation(format!(
                    "Standard SABR with beta={:.4} requires positive rates. \
                     Got forward={:.6}, strike={:.6}. \
                     Use shifted SABR (or beta=0 normal SABR) for negative rates.",
                    self.beta, forward, strike
                )));
            }
        } else if let Some(shift) = self.shift
            && self.beta > 0.0
            && (forward + shift <= 0.0 || strike + shift <= 0.0)
        {
            return Err(Error::Validation(format!(
                "Shifted SABR: effective rates must be positive. \
                     Got forward+shift={:.6}, strike+shift={:.6} (shift={:.6})",
                forward + shift,
                strike + shift,
                shift
            )));
        }

        Ok(())
    }
}

/// Stable Hagan chi function shared by normal and lognormal expansions.
pub(super) fn chi(z: f64, rho: f64) -> Result<f64> {
    if !z.is_finite() || !rho.is_finite() {
        return Err(Error::Validation(format!(
            "SABR chi function requires finite z and rho, got z={z}, rho={rho}"
        )));
    }
    // Fourth-order Taylor series around z = 0:
    // χ(z) = ln((√(1 - 2ρz + z²) + z - ρ)/(1 - ρ))
    //
    // With g(z) = √(1 - 2ρz + z²) = 1 - ρz + (1-ρ²)z²/2 + ρ(1-ρ²)z³/2
    //             + (1-ρ²)(5ρ²-1)z⁴/8 + O(z⁵),
    // (g + z - ρ)/(1 - ρ) = 1 + z + (1+ρ)z²/2 + ρ(1+ρ)z³/2 + (1+ρ)(5ρ²-1)z⁴/8,
    // and ln(1 + w) = w - w²/2 + w³/3 - w⁴/4 gives:
    // χ(z) = z + (ρ/2)z² + ((3ρ² - 1)/6)z³ + (ρ(5ρ² - 3)/8)z⁴ + O(z⁵)
    // (ρ=0 check: χ(z) = asinh(z) = z - z³/6 + O(z⁵))
    let series_chi = |z_val: f64| -> f64 {
        let z2 = z_val * z_val;
        let z3 = z2 * z_val;
        let z4 = z2 * z2;
        let c2 = rho / 2.0;
        let c3 = (3.0 * rho * rho - 1.0) / 6.0;
        let c4 = rho * (5.0 * rho * rho - 3.0) / 8.0;
        z_val + c2 * z2 + c3 * z3 + c4 * z4
    };

    let exact_chi = |z_val: f64| -> Result<f64> {
        let discriminant = 1.0 - 2.0 * rho * z_val + z_val * z_val;

        if discriminant < 0.0 {
            return Err(Error::Validation(format!(
                "SABR chi function: negative discriminant {} for z={:.6}, rho={:.6}",
                discriminant, z_val, rho
            )));
        }

        let sqrt_disc = discriminant.sqrt();

        if (1.0 - rho).abs() < 1e-10 {
            // ρ → 1: discriminant is (1−z)², so for z<1 the limit is
            // χ(z) = −ln(1−z). The formula diverges at z ≥ 1 (SABR density
            // degenerates).
            if z_val >= 1.0 {
                return Err(Error::Validation(format!(
                    "SABR chi function: rho≈1 with z={z_val:.6} ≥ 1 — \
                         Hagan expansion is undefined in this limit"
                )));
            }
            return Ok(-(1.0 - z_val).ln());
        }
        if (1.0 + rho).abs() < 1e-10 {
            // ρ → −1: discriminant is (1+z)², so for z > −1 the limit is
            // χ(z) = ln(1+z). At z ≤ −1 the log argument is non-positive
            // and the Hagan expansion is undefined.
            if z_val <= -1.0 {
                return Err(Error::Validation(format!(
                    "SABR chi function: rho≈-1 with z={z_val:.6} ≤ -1 — \
                         Hagan expansion is undefined in this limit"
                )));
            }
            return Ok((sqrt_disc + z_val + 1.0).ln() - (2.0_f64).ln());
        }

        let numerator = sqrt_disc + z_val - rho;
        let denominator = 1.0 - rho;

        if numerator <= 0.0 {
            return Err(Error::Validation(format!(
                "SABR chi function: non-positive log argument {} for z={:.6}, rho={:.6}",
                numerator, z_val, rho
            )));
        }

        Ok((numerator / denominator).ln())
    };

    let abs_z = z.abs();
    let z_low = 1e-5;
    let z_high = 1e-3;

    if abs_z < z_low {
        Ok(series_chi(z))
    } else if abs_z > z_high {
        exact_chi(z)
    } else {
        let t = (abs_z - z_low) / (z_high - z_low);
        let blend = t * t * (3.0 - 2.0 * t); // Hermite smoothstep
        let series_val = series_chi(z);
        let exact_val = exact_chi(z)?;
        Ok((1.0 - blend) * series_val + blend * exact_val)
    }
}

impl SabrParameters {
    /// Normal (Bachelier) implied volatility using Hagan's approximation.
    ///
    /// Returns the normal/Bachelier implied volatility. This is useful for
    /// negative rate environments (EUR, CHF, JPY post-2014).
    ///
    /// # Arguments
    ///
    /// * `f` - Forward rate (may be negative)
    /// * `k` - Strike rate (may be negative)
    /// * `t` - Time to expiry in years
    ///
    /// # Returns
    ///
    /// Normal/Bachelier implied volatility, or `f64::NAN` for non-positive
    /// expiry, a χ(z) breakdown, or cross-zero inputs (`f·k ≤ 0` after any
    /// configured shift) with `beta > 0` — the CEV backbone is not
    /// shift-invariant, so such quotes require an explicit
    /// [`new_with_shift`](Self::new_with_shift). β = 0 (normal SABR) is shift-invariant
    /// and prices cross-zero quotes directly. Guard with `is_finite()` or use
    /// the checked [`implied_vol_normal`](Self::implied_vol_normal)
    /// on pricing paths.
    fn implied_vol_normal_unchecked(&self, f: f64, k: f64, t: f64) -> f64 {
        let alpha = self.alpha;
        let beta = self.beta;
        let rho = self.rho;
        let nu = self.nu;

        if beta == 0.0 {
            return normal_beta_zero(alpha, nu, rho, f, k, t);
        }

        let (f, k) = if let Some(s) = self.shift {
            (f + s, k + s)
        } else {
            (f, k)
        };

        if t <= 0.0 {
            return f64::NAN;
        }
        if beta > 0.0 && (f <= 0.0 || k <= 0.0) {
            return f64::NAN;
        }

        // No special-case for ν → 0: as in the lognormal expansion, the general
        // formula is continuous in ν (z → 0, z/χ(z) → 1) and retains the full
        // (1 + [...]T) correction in the CEV limit.

        // ATM case
        if (f - k).abs() < 1e-12 * f.abs().max(1e-10) {
            return self.atm_vol_normal(f, t);
        }

        let fk = f * k;
        let one_minus_beta = 1.0 - beta;

        let fk_mid = fk.powf(one_minus_beta / 2.0);
        let log_fk = (f / k).ln();

        // z = (ν/α) * (FK)^((1-β)/2) * ln(F/K)
        let z = (nu / alpha) * fk_mid * log_fk;
        let chi_z = chi(z, rho).unwrap_or(f64::NAN);

        let z_over_chi = self.z_over_chi(z, chi_z).unwrap_or(f64::NAN);

        // Normal vol (Hagan 2002, eq. 2.17b):
        //   σ_N = α·(FK)^(β/2) · [numerator series] / [denominator series]
        //         · (z/χ(z)) · [1 + correction·T]
        let fk_beta_half = fk.powf(beta / 2.0);

        let omb2 = one_minus_beta * one_minus_beta;
        let log_fk_sq = log_fk * log_fk;

        // Numerator series (β-independent):
        //   1 + (1/24)ln²(F/K) + (1/1920)ln⁴(F/K)
        let numer_series = 1.0 + log_fk_sq / 24.0 + log_fk_sq * log_fk_sq / 1920.0;
        // Denominator series:
        //   1 + ((1-β)²/24)ln²(F/K) + ((1-β)⁴/1920)ln⁴(F/K)
        let denom_series =
            1.0 + omb2 / 24.0 * log_fk_sq + omb2 * omb2 / 1920.0 * log_fk_sq * log_fk_sq;

        // First-order time correction. The leading term uses the normal-SABR
        // coefficient −β(2−β)/24 (eq. 2.17b), NOT the lognormal (1−β)²/24.
        let fk_omb = fk.powf(one_minus_beta);
        let correction = 1.0
            + (-beta * (2.0 - beta) / 24.0 * alpha * alpha / fk_omb
                + 0.25 * rho * beta * nu * alpha / fk_mid
                + (2.0 - 3.0 * rho * rho) / 24.0 * nu * nu)
                * t;

        alpha * fk_beta_half * numer_series / denom_series * z_over_chi * correction
    }

    /// Lognormal SABR implied volatility with checked error semantics.
    ///
    /// # Errors
    ///
    /// Returns a [`Validation`](finstack_quant_core::Error::Validation) error naming the
    /// offending input when the shifted forward or strike is non-positive, the
    /// expiry is not strictly positive, or the expansion yields a non-finite or
    /// non-positive volatility.
    ///
    /// # Arguments
    ///
    /// * `f` - Unshifted forward in decimal rate or price units, strictly positive after any configured shift.
    /// * `k` - Unshifted strike in the same units as `f`, strictly positive after the shift.
    /// * `t` - Finite, strictly positive option expiry in years.
    pub fn implied_vol_lognormal(
        &self,
        f: f64,
        k: f64,
        t: f64,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        let (effective_f, effective_k) = match self.shift {
            Some(shift) => (f + shift, k + shift),
            None => (f, k),
        };

        if !effective_f.is_finite()
            || !effective_k.is_finite()
            || !t.is_finite()
            || effective_f <= 0.0
            || effective_k <= 0.0
            || t <= 0.0
        {
            return Err(Error::Validation(format!(
                "SABR lognormal expansion requires positive effective forward/strike and expiry; \
                 got forward={f:.6}, strike={k:.6}, T={t:.4}"
            )));
        }

        PreparedLognormal::new(self, f, k, t).evaluate(self)
    }

    /// Normal SABR implied volatility with checked error semantics.
    ///
    /// # Errors
    ///
    /// - Returns a [`Validation`](finstack_quant_core::Error::Validation) error when
    ///   `f·k ≤ 0` (after any configured shift) with `beta > 0`: the CEV
    ///   backbone is not shift-invariant, so cross-zero quotes require an
    ///   explicit shift via [`new_with_shift`](Self::new_with_shift).
    /// - Returns [`Error::Validation`]
    ///   when the underlying expansion yields a non-finite volatility.
    ///
    /// # Arguments
    ///
    /// * `f` - Unshifted forward in decimal rate or price units; negative values require beta zero or a sufficient configured shift.
    /// * `k` - Unshifted strike in the same units as `f`, with the same positivity condition.
    /// * `t` - Finite, strictly positive option expiry in years.
    pub fn implied_vol_normal(&self, f: f64, k: f64, t: f64) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        let shift = self.shift.unwrap_or(0.0);
        let (sf, sk) = (f + shift, k + shift);
        if !sf.is_finite() || !sk.is_finite() || !t.is_finite() || t <= 0.0 {
            return Err(Error::Validation(
                "SABR requires finite effective rates and positive expiry".into(),
            ));
        }
        if (sf <= 0.0 || sk <= 0.0) && self.beta > 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SABR implied_vol_normal: forward or strike <= 0 (F={sf}, K={sk} after shift) with \
                 beta = {} > 0. The CEV backbone is not shift-invariant; configure an explicit \
                 shift via SabrParameters::with_shift for negative/cross-zero rates.",
                self.beta
            )));
        }
        let v = self.implied_vol_normal_unchecked(f, k, t);
        if v.is_finite() && v > 0.0 {
            Ok(v)
        } else {
            Err(finstack_quant_core::Error::Validation(
                "normal SABR expansion produced a non-finite or nonpositive volatility".to_string(),
            ))
        }
    }

    /// ATM normal volatility (simplified formula when F ≈ K).
    fn atm_vol_normal(&self, f: f64, t: f64) -> f64 {
        let alpha = self.alpha;
        let beta = self.beta;
        let rho = self.rho;
        let nu = self.nu;

        let omb = 1.0 - beta;
        let f_beta = f.powf(beta);
        let f_omb = f.powf(omb);

        let base = alpha * f_beta;

        // Normal-SABR leading coefficient is −β(2−β)/24 (Hagan 2.17b at F=K),
        // NOT the lognormal (1−β)²/24. The two series cancel at ATM.
        let correction = 1.0
            + (-beta * (2.0 - beta) / 24.0 * alpha * alpha / (f_omb * f_omb)
                + 0.25 * rho * beta * nu * alpha / f_omb
                + (2.0 - 3.0 * rho * rho) / 24.0 * nu * nu)
                * t;

        base * correction
    }
}

/// Hagan's beta-zero normal limit (B.70a), independent of the rate origin.
pub(super) fn normal_beta_zero(alpha: f64, nu: f64, rho: f64, f: f64, k: f64, t: f64) -> f64 {
    let z = nu / alpha * (f - k);
    let ratio = if z.abs() < 1e-6 {
        1.0 - 0.5 * rho * z + (2.0 - 3.0 * rho * rho) * z * z / 12.0
    } else {
        z / chi(z, rho).unwrap_or(f64::NAN)
    };
    alpha * ratio * (1.0 + (2.0 - 3.0 * rho * rho) * nu * nu * t / 24.0)
}

#[cfg(test)]
mod performance_tests {
    use super::*;

    type GradientReference = (f64, f64, f64, f64, f64, f64, [f64; 3]);

    #[derive(serde::Deserialize)]
    struct DerivativeReferences {
        chi: Vec<(f64, f64, f64, f64)>,
        ratio: Vec<(bool, f64, f64, f64, f64)>,
        grid: Vec<GradientReference>,
        boundaries: Vec<GradientReference>,
    }

    fn derivative_references() -> DerivativeReferences {
        serde_json::from_str(include_str!(
            "../../../tests/fixtures/sabr_derivative_references.json"
        ))
        .expect("independent references")
    }

    fn check_gradient_references(cases: &[GradientReference]) {
        for &(alpha, beta, nu, rho, forward, strike, expected) in cases {
            let parameters = SabrParameters::new(alpha, beta, nu, rho).expect("parameters");
            let actual = PreparedSabrStrike::new(
                &parameters,
                forward,
                strike,
                2.0,
                if beta == 0.0 {
                    VolQuoteType::Normal
                } else if parameters.shift.is_some() {
                    VolQuoteType::ShiftedBlackLognormal
                } else {
                    VolQuoteType::BlackLognormal
                },
            )
            .expect("prepare")
            .gradient(&parameters)
            .expect("gradient");
            for (a, e) in actual.into_iter().zip(expected) {
                assert!(
                    (a - e).abs() < 2e-8 + 2e-6 * e.abs(),
                    "alpha={alpha} beta={beta} nu={nu} rho={rho} strike={strike}: actual={actual:?} expected={expected:?}"
                );
            }
        }
    }

    #[test]
    fn sabr_gradients_match_high_precision_grid() {
        let references = derivative_references();
        assert!(references.grid.len() > 900);
        check_gradient_references(&references.grid);
    }

    #[test]
    fn prepared_sabr_gradients_match_independent_difference_steps() {
        for beta in [0.0, 0.00005, 0.0001, 0.5, 0.99995, 1.0] {
            for alpha in [0.02, 0.3] {
                for nu in [0.5, 1.999] {
                    for rho in [-0.3, 0.0] {
                        let parameters =
                            SabrParameters::new(alpha, beta, nu, rho).expect("parameters");
                        for relative in [-0.5, -1e-4, -1e-7, 0.0, 1e-7, 1e-4, 0.5] {
                            let strike = 0.02 * (1.0 + relative);
                            let prepared = PreparedSabrStrike::new(
                                &parameters,
                                0.02,
                                strike,
                                2.0,
                                if beta == 0.0 {
                                    VolQuoteType::Normal
                                } else if parameters.shift.is_some() {
                                    VolQuoteType::ShiftedBlackLognormal
                                } else {
                                    VolQuoteType::BlackLognormal
                                },
                            )
                            .expect("prepare");
                            if prepared.evaluate(&parameters).is_err() {
                                continue;
                            }
                            let gradient = prepared.gradient(&parameters).expect("gradient");
                            for j in 0..3 {
                                let mut matches = 0;
                                for h in [1e-3, 3e-4, 1e-4, 3e-5] {
                                    let scale = [alpha, nu.max(0.1), 1.0][j];
                                    let step = h * scale;
                                    let mut up = parameters.clone();
                                    let mut down = parameters.clone();
                                    match j {
                                        0 => {
                                            up.alpha += step;
                                            down.alpha -= step;
                                        }
                                        1 => {
                                            up.nu += step;
                                            down.nu -= step;
                                        }
                                        _ => {
                                            up.rho += step;
                                            down.rho -= step;
                                        }
                                    }
                                    let (Ok(u), Ok(d)) =
                                        (prepared.evaluate(&up), prepared.evaluate(&down))
                                    else {
                                        continue;
                                    };
                                    let mut far_up = up.clone();
                                    let mut far_down = down.clone();
                                    match j {
                                        0 => {
                                            far_up.alpha += step;
                                            far_down.alpha -= step;
                                        }
                                        1 => {
                                            far_up.nu += step;
                                            far_down.nu -= step;
                                        }
                                        _ => {
                                            far_up.rho += step;
                                            far_down.rho -= step;
                                        }
                                    }
                                    let (Ok(uu), Ok(dd)) =
                                        (prepared.evaluate(&far_up), prepared.evaluate(&far_down))
                                    else {
                                        continue;
                                    };
                                    let finite = (-uu + 8.0 * u - 8.0 * d + dd) / (12.0 * step);
                                    let tolerance =
                                        2e-6 * finite.abs().max(gradient[j].abs()) + 2e-8;
                                    if (finite - gradient[j]).abs() <= tolerance {
                                        matches += 1;
                                    }
                                }
                                assert!(
                                    matches >= 2,
                                    "beta={beta} alpha={alpha} nu={nu} rho={rho} relative={relative} j={j} gradient={gradient:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    // Independent 80-decimal central differences (h=1e-25) of the
    // Hagan chi/Taylor/smoothstep definitions, on both sides of each seam.
    #[test]
    fn chi_derivatives_match_high_precision_seam_references() {
        let references = derivative_references();
        let cases = &references.chi;
        for &(z, rho, dz, drho) in cases {
            let actual = chi_partials(z, rho).expect("chi partials");
            assert!(
                (actual.0 - dz).abs() < 2e-10,
                "z={z} rho={rho} dz={actual:?} expected={dz}"
            );
            assert!(
                (actual.1 - drho).abs() < 2e-12,
                "z={z} rho={rho} drho={actual:?} expected={drho}"
            );
        }
    }
    #[test]
    fn sabr_gradients_match_inward_differences_at_fit_bounds() {
        // Independent 80-digit inward differences avoid f64 cancellation at low nu.
        let references = derivative_references();
        assert!(references.boundaries.len() >= 30);
        check_gradient_references(&references.boundaries);
    }

    #[test]
    fn chi_seam_derivatives_match_each_one_sided_branch() {
        for z in [-1e-3, -1e-5, 1e-5, 1e-3] {
            for rho in [-0.99, 0.0, 0.99] {
                let expected = chi_partials(z, rho).expect("partial").0;
                for h in [-1e-7, 1e-7] {
                    let finite = (-3.0 * chi(z, rho).expect("base")
                        + 4.0 * chi(z + h, rho).expect("one")
                        - chi(z + 2.0 * h, rho).expect("two"))
                        / (2.0 * h);
                    assert!(
                        (finite - expected).abs() < 1e-6,
                        "z={z} rho={rho} h={h}: {finite} vs {expected}"
                    );
                }
            }
        }
    }
    #[test]
    fn ratio_derivatives_match_high_precision_seam_references() {
        let references = derivative_references();
        let cases = &references.ratio;
        for &(normal, z, rho, dz, drho) in cases {
            let (_, az, ar) = ratio_partials(z, rho, normal).expect("ratio partials");
            assert!(
                (az - dz).abs() < 2e-7,
                "normal={normal} z={z} rho={rho} dz={az} expected={dz}"
            );
            assert!(
                (ar - drho).abs() < 2e-9,
                "normal={normal} z={z} rho={rho} drho={ar} expected={drho}"
            );
        }
    }

    // Independent Decimal(80) derivatives at two cancellation-sensitive cases.
    #[test]
    fn sabr_small_nu_gradients_match_high_precision_reference() {
        for (alpha, beta, nu, rho, forward, strike, expected) in [
            (
                0.02,
                0.0,
                0.0011,
                0.0,
                0.02,
                0.01,
                [
                    1.0000001512499996,
                    9.166667204347227e-6,
                    -5.500000415937412e-6,
                ],
            ),
            (
                0.1,
                0.5,
                0.001,
                0.99,
                0.01,
                0.005,
                [
                    12.885403567964877,
                    -0.0036341904249088245,
                    -4.20867446750879e-6,
                ],
            ),
        ] {
            let parameters = SabrParameters::new(alpha, beta, nu, rho).expect("parameters");
            let actual = PreparedSabrStrike::new(
                &parameters,
                forward,
                strike,
                2.0,
                if beta == 0.0 {
                    VolQuoteType::Normal
                } else if parameters.shift.is_some() {
                    VolQuoteType::ShiftedBlackLognormal
                } else {
                    VolQuoteType::BlackLognormal
                },
            )
            .expect("prepare")
            .gradient(&parameters)
            .expect("gradient");
            for (a, e) in actual.into_iter().zip(expected) {
                assert!(
                    (a - e).abs() < 2e-8 + 2e-6 * e.abs(),
                    "actual={actual:?} expected={expected:?}"
                );
            }
        }
    }

    #[test]
    fn sabr_preparation_value_snapshot() {
        let mut bits = Vec::new();
        for beta in [0.0, 0.00005, 0.0001, 0.5, 0.99995, 1.0] {
            for alpha in [1e-15, 0.02, 0.3] {
                for nu in [0.001, 0.5, 2.0] {
                    for rho in [-0.99, -0.3, 0.0, 0.99] {
                        for shift in [None, Some(0.03)] {
                            let parameters = if let Some(shift) = shift {
                                SabrParameters::new_with_shift(alpha, beta, nu, rho, shift)
                            } else {
                                SabrParameters::new(alpha, beta, nu, rho)
                            }
                            .expect("valid parameters");
                            let forward = if shift.is_some() { -0.01 } else { 0.02 };
                            for relative in [-0.7, -1e-4, -1e-7, -1e-9, 0.0, 1e-9, 1e-7, 1e-4, 0.7]
                            {
                                let strike = forward + 0.02 * relative;
                                for t in [0.01, 1.0, 10.0] {
                                    let result = parameters.implied_vol(
                                        forward,
                                        strike,
                                        t,
                                        if beta == 0.0 {
                                            VolQuoteType::Normal
                                        } else if parameters.shift.is_some() {
                                            VolQuoteType::ShiftedBlackLognormal
                                        } else {
                                            VolQuoteType::BlackLognormal
                                        },
                                    );
                                    let prepared = PreparedSabrStrike::new(
                                        &parameters,
                                        forward,
                                        strike,
                                        t,
                                        if beta == 0.0 {
                                            VolQuoteType::Normal
                                        } else if parameters.shift.is_some() {
                                            VolQuoteType::ShiftedBlackLognormal
                                        } else {
                                            VolQuoteType::BlackLognormal
                                        },
                                    )
                                    .and_then(|prepared| prepared.evaluate(&parameters));
                                    assert_eq!(
                                        result
                                            .as_ref()
                                            .map(|v| v.to_bits())
                                            .map_err(ToString::to_string),
                                        prepared
                                            .as_ref()
                                            .map(|v| v.to_bits())
                                            .map_err(ToString::to_string)
                                    );
                                    bits.push(match result {
                                        Ok(value) => format!("{:016x}", value.to_bits()),
                                        Err(error) => format!("error:{error}"),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        let text = serde_json::to_string_pretty(&bits).expect("snapshot");
        if let Ok(path) = std::env::var("FQ_SABR_SNAPSHOT") {
            std::fs::write(path, &text).expect("write snapshot");
        }
        if let Ok(path) = std::env::var("FQ_SABR_BITWISE_REFERENCE") {
            let expected: Vec<String> =
                serde_json::from_str(&std::fs::read_to_string(path).expect("read snapshot"))
                    .expect("reference");
            assert_eq!(bits, expected, "same-build SABR value and error semantics");
        }
        assert_eq!(bits.len(), 11664);
    }
}

#[derive(Clone, Debug)]
pub(super) struct PreparedLognormal {
    f: f64,
    k: f64,
    effective_f: f64,
    t: f64,
    beta: f64,
    beta_is_one: bool,
    f_mid_beta: f64,
    f_mid_power: f64,
    log_moneyness: f64,
    correction_term: f64,
    atm: bool,
    atm_f_beta: f64,
}

impl PreparedLognormal {
    fn new(parameters: &SabrParameters, f: f64, k: f64, t: f64) -> Self {
        let (effective_f, effective_k) = parameters.effective_rates(f, k);
        let beta = parameters.beta;
        let beta_is_one = beta.to_bits() == 1.0_f64.to_bits();
        let relative_diff =
            (effective_f - effective_k).abs() / effective_f.abs().max(effective_k.abs());
        if relative_diff < 1e-8 {
            let atm_f_beta = effective_f.powf(1.0 - beta);
            return Self {
                f,
                k,
                effective_f,
                t,
                beta,
                beta_is_one,
                f_mid_beta: 0.0,
                f_mid_power: 0.0,
                log_moneyness: 0.0,
                correction_term: 0.0,
                atm: true,
                atm_f_beta,
            };
        }
        let f_mid = (effective_f * effective_k).sqrt();
        let (f_mid_beta, f_mid_power) = if beta_is_one {
            (1.0, 1.0)
        } else {
            (f_mid.powf(1.0 - beta), f_mid.powf(2.0 * (1.0 - beta)))
        };
        let log_moneyness = (effective_f / effective_k).ln();
        let correction_term = 1.0
            + (1.0 - beta).powi(2) / 24.0 * log_moneyness.powi(2)
            + (1.0 - beta).powi(4) / 1920.0 * log_moneyness.powi(4);
        Self {
            f,
            k,
            effective_f,
            t,
            beta,
            beta_is_one,
            f_mid_beta,
            f_mid_power,
            log_moneyness,
            correction_term,
            atm: false,
            atm_f_beta: 0.0,
        }
    }

    fn evaluate(&self, parameters: &SabrParameters) -> Result<f64> {
        let Self {
            f,
            k,
            effective_f,
            t,
            beta,
            beta_is_one,
            f_mid_beta,
            f_mid_power,
            log_moneyness,
            correction_term,
            atm,
            atm_f_beta,
        } = *self;
        let alpha = parameters.alpha;
        let nu = parameters.nu;
        let rho = parameters.rho;
        if atm {
            return parameters.atm_lognormal(effective_f, t, beta, atm_f_beta);
        }
        // Obloj (2008) correction: use geometric-mean-based z for the z/χ(z)
        // ratio: z = (ν/α) * f_mid^{1-β} * ln(F/K).
        let z_corrected = if beta_is_one {
            (nu / alpha) * log_moneyness
        } else {
            (nu / alpha) * f_mid_beta * log_moneyness
        };

        let x = chi(z_corrected, parameters.rho)?;

        let factor1 = alpha / (f_mid_beta * correction_term);

        let factor2 = parameters.z_over_chi(z_corrected, x)?;

        let time_correction = (1.0 - beta).powi(2) / 24.0 * alpha.powi(2) / f_mid_power
            + 0.25 * rho * beta * nu * alpha / f_mid_beta
            + (2.0 - 3.0 * rho.powi(2)) / 24.0 * nu.powi(2);

        let factor3 = 1.0 + t * time_correction;

        let volatility = factor1 * factor2 * factor3;

        if volatility <= 0.0 || !volatility.is_finite() {
            return Err(Error::Validation(format!(
                "SABR produced invalid volatility={:.6} for forward={:.6}, strike={:.6}, T={:.4}. \
                 Check parameter values.",
                volatility, f, k, t
            )));
        }

        Ok(volatility)
    }
}

#[derive(Clone, Debug)]
pub(super) enum PreparedSabrStrike {
    Normal {
        forward: f64,
        strike: f64,
        time: f64,
    },
    Lognormal(PreparedLognormal),
}

impl PreparedSabrStrike {
    pub(super) fn new(
        parameters: &SabrParameters,
        forward: f64,
        strike: f64,
        time: f64,
        quote_type: VolQuoteType,
    ) -> Result<Self> {
        parameters.validate_inputs(forward, strike, time)?;
        Ok(if quote_type == VolQuoteType::Normal {
            Self::Normal {
                forward,
                strike,
                time,
            }
        } else {
            Self::Lognormal(PreparedLognormal::new(parameters, forward, strike, time))
        })
    }

    pub(super) fn evaluate(&self, parameters: &SabrParameters) -> Result<f64> {
        match self {
            Self::Lognormal(prepared) => prepared.evaluate(parameters),
            Self::Normal {
                forward,
                strike,
                time,
            } => parameters.implied_vol_normal(*forward, *strike, *time),
        }
    }
}

// Partials of the existing piecewise chi approximation, in z/rho order.
// The fitting transform confines rho to [-0.99, 0.99], away from the
// separate degenerate-rho limits of the public expansion.
fn chi_partials(z: f64, rho: f64) -> Result<(f64, f64)> {
    if !z.is_finite() || !rho.is_finite() || rho.abs() > 0.99 {
        return Err(Error::Validation(
            "SABR derivative outside fitting domain".into(),
        ));
    }
    let z2 = z * z;
    let z3 = z2 * z;
    let z4 = z2 * z2;
    let c2 = rho / 2.0;
    let c3 = (3.0 * rho * rho - 1.0) / 6.0;
    let c4 = rho * (5.0 * rho * rho - 3.0) / 8.0;
    let series = z + c2 * z2 + c3 * z3 + c4 * z4;
    let series_z = 1.0 + 2.0 * c2 * z + 3.0 * c3 * z2 + 4.0 * c4 * z3;
    let series_rho = 0.5 * z2 + rho * z3 + (15.0 * rho * rho - 3.0) / 8.0 * z4;
    if z.abs() < 1e-5 {
        return Ok((series_z, series_rho));
    }
    let root = (1.0 - 2.0 * rho * z + z2).sqrt();
    let numerator = root + z - rho;
    let exact = (numerator / (1.0 - rho)).ln();
    let exact_z = 1.0 / root;
    let exact_rho = (-z / root - 1.0) / numerator + 1.0 / (1.0 - rho);
    if z.abs() > 1e-3 {
        return Ok((exact_z, exact_rho));
    }
    let t = (z.abs() - 1e-5) / (1e-3 - 1e-5);
    let blend = t * t * (3.0 - 2.0 * t);
    let blend_z = 6.0 * t * (1.0 - t) * z.signum() / (1e-3 - 1e-5);
    Ok((
        (1.0 - blend) * series_z + blend * exact_z + blend_z * (exact - series),
        (1.0 - blend) * series_rho + blend * exact_rho,
    ))
}

fn ratio_partials(z: f64, rho: f64, normal: bool) -> Result<(f64, f64, f64)> {
    let cutoff = if normal { 1e-6 } else { 1e-5 };
    if z.abs() < cutoff {
        let a = (2.0 - 3.0 * rho * rho) / 12.0;
        let b = if normal {
            0.0
        } else {
            rho * (5.0 - 6.0 * rho * rho) / 24.0
        };
        return Ok((
            1.0 - 0.5 * rho * z + a * z * z + b * z * z * z,
            -0.5 * rho + 2.0 * a * z + 3.0 * b * z * z,
            -0.5 * z - 0.5 * rho * z * z
                + if normal {
                    0.0
                } else {
                    (5.0 - 18.0 * rho * rho) / 24.0 * z * z * z
                },
        ));
    }
    let value = chi(z, rho)?;
    let (dz, drho) = chi_partials(z, rho)?;
    Ok((
        z / value,
        (value - z * dz) / (value * value),
        -z * drho / (value * value),
    ))
}

impl PreparedSabrStrike {
    // Physical partials in alpha, nu, rho order; beta and strike state are fixed.
    pub(super) fn gradient(&self, parameters: &SabrParameters) -> Result<[f64; 3]> {
        self.evaluate(parameters)?;
        let alpha = parameters.alpha;
        let nu = parameters.nu;
        let rho = parameters.rho;
        let gradient = match self {
            Self::Normal {
                forward,
                strike,
                time,
            } => {
                let m = forward - strike;
                let z = nu / alpha * m;
                let (ratio, rz, rr) = ratio_partials(z, rho, true)?;
                let correction = 1.0 + (2.0 - 3.0 * rho * rho) * nu * nu * time / 24.0;
                [
                    ratio * correction - alpha * rz * z / alpha * correction,
                    alpha * rz * m / alpha * correction
                        + alpha * ratio * (2.0 - 3.0 * rho * rho) * nu * time / 12.0,
                    alpha * rr * correction - alpha * ratio * rho * nu * nu * time / 4.0,
                ]
            }
            Self::Lognormal(p) => {
                let (denominator, a, b, ratio, rz, rr, z, z_nu) = if p.atm {
                    let f_beta = p.atm_f_beta;
                    (
                        f_beta,
                        (1.0 - p.beta).powi(2) / 24.0 / (f_beta * f_beta),
                        0.25 * p.beta / f_beta,
                        1.0,
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                    )
                } else {
                    let z = if p.beta_is_one {
                        (nu / alpha) * p.log_moneyness
                    } else {
                        (nu / alpha) * p.f_mid_beta * p.log_moneyness
                    };
                    let (ratio, rz, rr) = ratio_partials(z, rho, false)?;
                    (
                        p.f_mid_beta * p.correction_term,
                        (1.0 - p.beta).powi(2) / 24.0 / p.f_mid_power,
                        0.25 * p.beta / p.f_mid_beta,
                        ratio,
                        rz,
                        rr,
                        z,
                        if p.beta_is_one {
                            p.log_moneyness / alpha
                        } else {
                            p.f_mid_beta * p.log_moneyness / alpha
                        },
                    )
                };
                let c = (2.0 - 3.0 * rho * rho) / 24.0;
                let correction =
                    1.0 + p.t * (a * alpha * alpha + b * rho * nu * alpha + c * nu * nu);
                let factor = alpha / denominator;
                [
                    ratio * correction / denominator - factor * rz * z / alpha * correction
                        + factor * ratio * p.t * (2.0 * a * alpha + b * rho * nu),
                    factor * rz * z_nu * correction
                        + factor * ratio * p.t * (b * rho * alpha + 2.0 * c * nu),
                    factor * rr * correction
                        + factor * ratio * p.t * (b * nu * alpha - rho * nu * nu / 4.0),
                ]
            }
        };
        if gradient.iter().all(|v| v.is_finite()) {
            Ok(gradient)
        } else {
            Err(Error::Validation("SABR derivative is non-finite".into()))
        }
    }
}
