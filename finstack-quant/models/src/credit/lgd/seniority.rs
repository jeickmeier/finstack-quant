//! Seniority-based recovery rate distributions.
//!
//! Models recovery rates using Beta distributions parameterized by debt
//! seniority class. The embedded versioned scenarios are illustrative.
//!
//! # References
//!
//! - Altman, E. I., Resti, A., & Sironi, A. (2005). "Recovery Risk." Risk Books. `docs/REFERENCES.md#altman-et-al-2005-recovery`
//! - Schuermann, T. (2004). "What Do We Know About Loss Given Default?"
//!   Wharton Financial Institutions Center Working Paper 04-01. `docs/REFERENCES.md#schuermann-2004-lgd`

use finstack_quant_core::InputError;
use finstack_quant_core::Result;
use finstack_quant_core::math::random::Pcg64Rng;
use finstack_quant_core::wire::serde_parse;

/// Debt seniority classification for recovery rate modeling.
///
/// Recovery rates vary significantly by position in the capital structure.
/// The caller selects an explicit class supported by the scenario.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SeniorityClass {
    /// First-lien secured debt with explicit collateral priority.
    #[serde(rename = "1st_lien_secured")]
    FirstLienSecured,
    /// Second-lien secured debt, junior to first-lien secured claims.
    #[serde(rename = "2nd_lien_secured")]
    SecondLienSecured,
    /// First-lien secured debt (bank loans, secured bonds).
    SeniorSecured,
    /// Senior unsecured bonds and loans.
    SeniorUnsecured,
    /// Subordinated debt (mezzanine, second-lien).
    Subordinated,
    /// Junior subordinated and deeply subordinated instruments.
    JuniorSubordinated,
}

/// Beta distribution parameterization for recovery rates.
///
/// The Beta distribution is defined on \[0,1\] and parameterized here by
/// its mean and standard deviation, which map to shape parameters:
///
/// ```text
/// alpha = mean * ((mean * (1 - mean) / variance) - 1)
/// beta = (1 - mean) * ((mean * (1 - mean) / variance) - 1)
/// ```
///
/// Constraint: variance < mean * (1 - mean), ensuring alpha > 0 and beta > 0.
///
/// # References
///
/// - Altman, E. I., Resti, A., & Sironi, A. (2005). "Recovery Risk." Risk Books. `docs/REFERENCES.md#altman-et-al-2005-recovery`
/// - Schuermann, T. (2004). "What Do We Know About Loss Given Default?"
///   Wharton Financial Institutions Center Working Paper 04-01. `docs/REFERENCES.md#schuermann-2004-lgd`
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "BetaRecoveryWire")]
pub struct BetaRecovery {
    /// Mean recovery rate in (0, 1).
    mean: f64,
    /// Standard deviation of recovery rate.
    std_dev: f64,
    /// Precomputed Beta shape parameter alpha.
    #[serde(skip)]
    alpha: f64,
    /// Precomputed Beta shape parameter beta.
    #[serde(skip)]
    beta_param: f64,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct BetaRecoveryWire {
    mean: f64,
    std_dev: f64,
}

impl TryFrom<BetaRecoveryWire> for BetaRecovery {
    type Error = finstack_quant_core::Error;

    fn try_from(wire: BetaRecoveryWire) -> Result<Self> {
        Self::new(wire.mean, wire.std_dev)
    }
}

impl BetaRecovery {
    /// Create a Beta recovery distribution from mean and standard deviation.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - `mean` is not in (0, 1) exclusive
    /// - `std_dev <= 0`
    /// - `std_dev^2 >= mean * (1 - mean)` (Beta shape parameters would be non-positive)
    ///
    /// # Arguments
    ///
    /// * `mean` - Finite distribution mean in the same units as the modeled variable.
    /// * `std_dev` - Strictly positive recovery standard deviation in decimal units,
    ///   small enough for positive shapes and large enough for both shapes to be finite.
    pub fn new(mean: f64, std_dev: f64) -> Result<Self> {
        if !mean.is_finite() || mean <= 0.0 || mean >= 1.0 {
            return Err(finstack_quant_core::Error::Validation(
                "beta distribution mean must be finite and in (0, 1)".to_string(),
            ));
        }
        if !std_dev.is_finite() || std_dev <= 0.0 {
            return Err(InputError::NonPositiveValue.into());
        }
        let variance = std_dev * std_dev;
        let m1m = mean * (1.0 - mean);
        if variance == 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "finite, positive Beta shapes require a representable positive variance".into(),
            ));
        }
        if variance >= m1m {
            return Err(finstack_quant_core::Error::Validation(
                "beta distribution variance must be below mean * (1 - mean)".to_string(),
            ));
        }
        // Divide by the deviation twice for a subnormal variance.
        let common = if variance.is_normal() {
            (m1m - variance) / variance
        } else {
            (m1m / std_dev) / std_dev - 1.0
        };
        let shape = |weight| {
            if common.is_finite() {
                weight * common
            } else {
                // The concentration can overflow even when both shapes fit.
                (weight * (m1m / std_dev)) / std_dev - weight
            }
        };
        let alpha = shape(mean);
        let beta_param = shape(1.0 - mean);
        if !alpha.is_finite() || !beta_param.is_finite() || alpha <= 0.0 || beta_param <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "recovery mean and standard deviation must imply finite, positive Beta shapes"
                    .into(),
            ));
        }
        Ok(Self {
            mean,
            std_dev,
            alpha,
            beta_param,
        })
    }

    /// Mean recovery rate.
    pub fn mean(&self) -> f64 {
        self.mean
    }

    /// Standard deviation of recovery.
    pub fn std_dev(&self) -> f64 {
        self.std_dev
    }

    /// Beta shape parameter alpha.
    pub fn alpha(&self) -> f64 {
        self.alpha
    }

    /// Beta shape parameter beta.
    pub fn beta_param(&self) -> f64 {
        self.beta_param
    }

    /// Variance of the distribution.
    pub fn variance(&self) -> f64 {
        self.std_dev * self.std_dev
    }

    /// Mode of the Beta distribution (valid when alpha > 1 and beta > 1).
    pub fn mode(&self) -> Option<f64> {
        if self.alpha > 1.0 && self.beta_param > 1.0 {
            let a = self.alpha - 1.0;
            let b = self.beta_param - 1.0;
            let scale = a.max(b);
            Some((a / scale) / (a / scale + b / scale))
        } else {
            None
        }
    }

    /// Sample a recovery fraction from the Beta distribution using independent Gamma draws.
    ///
    /// # Errors
    ///
    /// Returns a computation error on malformed generator output, unresolved
    /// sample arithmetic, or rejection-sampler exhaustion.
    ///
    /// # Arguments
    ///
    /// * `rng` - Random-number generator supplying uniform or Gaussian draws for simulation
    pub fn sample(&self, rng: &mut Pcg64Rng) -> Result<f64> {
        finstack_quant_core::math::distributions::sample_beta(rng, self.alpha, self.beta_param)
    }

    /// Sample N recovery rates with a deterministic PCG64 seed.
    ///
    /// # Errors
    ///
    /// Returns a computation error if the result allocation fails or a draw cannot be resolved.
    ///
    /// # Arguments
    ///
    /// * `n_samples` - Number of independent recovery draws to generate.
    /// * `seed` - Initial PCG64 seed used to reproduce the vector.
    /// * `stream` - Explicit PCG64 stream identifier used with the seed.
    pub fn sample_seeded(&self, n_samples: usize, seed: u64, stream: u64) -> Result<Vec<f64>> {
        if n_samples > finstack_quant_core::math::MAX_WORKSPACE_BYTES / std::mem::size_of::<f64>() {
            return Err(finstack_quant_core::Error::Computation(
                "recovery draw vector exceeds allocation budget".into(),
            ));
        }
        let mut rng = Pcg64Rng::new(seed, stream);
        let mut out = Vec::new();
        out.try_reserve_exact(n_samples).map_err(|error| {
            finstack_quant_core::Error::Computation(format!(
                "Cannot allocate {n_samples} recovery draws: {error}"
            ))
        })?;
        for _ in 0..n_samples {
            out.push(self.sample(&mut rng)?);
        }
        Ok(out)
    }

    /// Quantile function (inverse CDF) of the Beta distribution.
    ///
    /// Returns the value x such that P(X <= x) = p.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid probability. Interior
    /// probabilities must yield a strictly interior recovery whose smaller
    /// log-tail residual is at most 1e-8 or a computation error is returned.
    ///
    /// # Arguments
    ///
    /// * `p` - Probability in `[0, 1]` at which to evaluate the Beta recovery quantile.
    pub fn quantile(&self, p: f64) -> Result<f64> {
        finstack_quant_core::math::special_functions::beta_quantile(p, self.alpha, self.beta_param)
    }

    /// LGD = 1 - recovery. Returns mean LGD.
    pub fn mean_lgd(&self) -> f64 {
        1.0 - self.mean
    }
}

/// Frozen recovery scenario for an explicitly identified population.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "SenioritySnapshot")]
pub struct SeniorityCalibration {
    id: String,
    source: String,
    recovery_basis: String,
    population: String,
    classes: Vec<(SeniorityClass, BetaRecovery)>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct SenioritySnapshot {
    id: String,
    source: String,
    recovery_basis: String,
    population: String,
    classes: Vec<(SeniorityClass, BetaRecovery)>,
}

impl TryFrom<SenioritySnapshot> for SeniorityCalibration {
    type Error = finstack_quant_core::Error;
    fn try_from(raw: SenioritySnapshot) -> Result<Self> {
        let selected = Self::from_registry_id(&raw.id)?;
        if raw.source != selected.source
            || raw.recovery_basis != selected.recovery_basis
            || raw.population != selected.population
            || raw.classes.len() != selected.classes.len()
            || raw
                .classes
                .iter()
                .zip(&selected.classes)
                .any(|((c, a), (d, b))| {
                    c != d
                        || a.mean.partial_cmp(&b.mean) != Some(std::cmp::Ordering::Equal)
                        || a.std_dev.partial_cmp(&b.std_dev) != Some(std::cmp::Ordering::Equal)
                })
        {
            return Err(finstack_quant_core::Error::Validation(
                "recovery snapshot does not match the selected version".into(),
            ));
        }
        Ok(selected)
    }
}

impl SeniorityCalibration {
    pub(crate) fn new(
        id: String,
        source: String,
        recovery_basis: String,
        population: String,
        classes: Vec<(SeniorityClass, BetaRecovery)>,
    ) -> Result<Self> {
        let mut seen = std::collections::HashSet::new();
        if [&id, &source, &recovery_basis, &population]
            .iter()
            .any(|field| field.trim().is_empty())
            || id.trim() != id
            || classes.is_empty()
            || classes.iter().any(|(class, _)| !seen.insert(*class))
        {
            return Err(finstack_quant_core::Error::Validation("recovery scenarios require an exact ID, provenance, basis, population and unique classes".into()));
        }
        Ok(Self {
            id,
            source,
            recovery_basis,
            population,
            classes,
        })
    }

    /// Load a seniority recovery calibration from the credit assumptions registry.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact methodology ID, such as `illustrative_recovery_a_v1` or
    ///   `illustrative_recovery_b_v1`. Provider aliases, case changes and whitespace
    ///   are rejected.
    ///
    /// # Errors
    ///
    /// Returns a not-found error for an unknown ID or a validation error for
    /// a malformed registry.
    pub fn from_registry_id(id: &str) -> Result<Self> {
        crate::credit::registry::embedded_registry()?.seniority_calibration(id)
    }

    /// Look up the BetaRecovery for a given seniority class.
    pub fn get(&self, class: SeniorityClass) -> Option<&BetaRecovery> {
        self.classes
            .iter()
            .find(|(c, _)| *c == class)
            .map(|(_, b)| b)
    }
}

/// Return recovery distribution parameters for a class and exact calibration ID.
///
/// # Arguments
///
/// * `seniority` - Debt-seniority label accepted by [`SeniorityClass`], such as `senior_secured`.
/// * `calibration_id` - Exact registry methodology ID, such as `illustrative_recovery_a_v1`
///   or `illustrative_recovery_b_v1`; aliases, whitespace and case variants are rejected.
///
/// # Errors
///
/// Returns a validation error for an unknown seniority class or absent class,
/// and a not-found error for an unknown calibration ID.
pub fn seniority_recovery_stats(
    seniority: &str,
    calibration_id: &str,
) -> finstack_quant_core::Result<BetaRecovery> {
    let class = serde_parse::<SeniorityClass>(seniority)?;
    let calibration = SeniorityCalibration::from_registry_id(calibration_id)?;
    calibration.get(class).copied().ok_or_else(|| {
        finstack_quant_core::Error::Validation("seniority not in calibration".into())
    })
}

/// List the seniority recovery calibration IDs the embedded credit registry holds.
///
/// Each ID is accepted unchanged as the `calibration_id` of
/// [`seniority_recovery_stats`] and [`SeniorityCalibration::from_registry_id`].
/// Authored order carries no default preference.
///
/// # Errors
///
/// Returns a validation error if the embedded registry is malformed.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_models::credit::lgd::seniority_calibration_ids;
///
/// let ids = seniority_calibration_ids()?;
/// assert_eq!(ids[0], "illustrative_recovery_a_v1");
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn seniority_calibration_ids() -> finstack_quant_core::Result<Vec<String>> {
    Ok(crate::credit::registry::embedded_registry()?.seniority_calibration_ids())
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::math::random::Pcg64Rng;
    use finstack_quant_core::wire::serde_parse;

    #[test]
    fn beta_recovery_mean_matches_input() {
        let br = BetaRecovery::new(0.45, 0.20).expect("valid params");
        assert!((br.mean() - 0.45).abs() < 1e-12);
        assert!((br.std_dev() - 0.20).abs() < 1e-12);
    }

    #[test]
    fn seniority_class_label_rejects_noncanonical_spellings() {
        for rejected in [
            "first-lien secured",
            "first_lien_secured",
            "2nd lien secured",
            "sub",
            "SeniorSecured",
        ] {
            let error = serde_parse::<SeniorityClass>(rejected)
                .expect_err("noncanonical seniority should be rejected");
            assert!(error.to_string().contains("unknown variant"));
        }
    }

    #[test]
    fn beta_recovery_alpha_beta_positive() {
        let br = BetaRecovery::new(0.52, 0.25).expect("valid params");
        assert!(br.alpha() > 0.0);
        assert!(br.beta_param() > 0.0);
    }

    #[test]
    fn beta_recovery_shape_parameter_derivation() {
        let mean = 0.40;
        let std_dev = 0.20;
        let br = BetaRecovery::new(mean, std_dev).expect("valid params");
        assert!((br.mean_lgd() - 0.60).abs() < 1e-12);

        // Beta(2,3) has mean 40% and standard deviation 20%.
        assert!((br.alpha() - 2.0).abs() < 1e-12);
        assert!((br.beta_param() - 3.0).abs() < 1e-12);
    }

    #[test]
    fn beta_recovery_validation_rejects_invalid() {
        // mean out of range
        assert!(BetaRecovery::new(0.0, 0.1).is_err());
        assert!(BetaRecovery::new(1.0, 0.1).is_err());
        assert!(BetaRecovery::new(-0.1, 0.1).is_err());
        assert!(BetaRecovery::new(1.1, 0.1).is_err());

        // std_dev non-positive
        assert!(BetaRecovery::new(0.5, 0.0).is_err());
        assert!(BetaRecovery::new(0.5, -0.1).is_err());
        assert!(BetaRecovery::new(0.5, 1e-300).is_err());
        let extreme = BetaRecovery::new(0.5, 3e-155).expect("finite shapes");
        assert_eq!(extreme.mode(), Some(0.5));
        assert!((extreme.alpha() / 1.388888888888889e308 - 1.0).abs() < 1e-14);
        // CREDIT-06 requires a represented variance even if shapes alone would fit.
        assert!(BetaRecovery::new(1e-300, 1e-170).is_err());

        // variance >= mean*(1-mean)
        assert!(BetaRecovery::new(0.5, 0.5).is_err()); // variance = 0.25 = mean*(1-mean)
        assert!(BetaRecovery::new(0.5, 0.6).is_err());
    }

    #[test]
    fn beta_recovery_seeded_failure_returns_no_partial_vector() -> Result<()> {
        // The first draw has the cancelling augmentation pair verified
        // in core's beta_failure_preserves_the_actual_rng_position.
        let model = BetaRecovery::new(0.5425347572686392, 0.49818750930106787)?;
        let failure = model.sample_seeded(4, 42, 0).expect_err("unresolved ratio");
        assert_eq!(failure.kind(), finstack_quant_core::ErrorKind::Computation);
        assert!(model.sample_seeded(usize::MAX, 42, 0).is_err());
        Ok(())
    }

    #[test]
    fn beta_recovery_sampling_in_range() {
        let br = BetaRecovery::new(0.52, 0.25).expect("valid params");
        let mut rng = Pcg64Rng::new(42, 0);

        for _ in 0..1000 {
            let s = br.sample(&mut rng).expect("sampling should succeed");
            assert!((0.0..=1.0).contains(&s), "sample {} out of [0,1]", s);
        }
    }

    #[test]
    fn beta_recovery_sampling_converges_to_mean() {
        let mean = 0.40;
        let br = BetaRecovery::new(mean, 0.20).expect("valid params");
        let n = 50_000;
        let buf = br
            .sample_seeded(n, 12345, 0)
            .expect("sampling should succeed");

        let sample_mean = finstack_quant_core::math::stats::mean(&buf)
            .unwrap()
            .expect("nonempty recoveries");
        assert!(
            (sample_mean - mean).abs() < 0.01,
            "sample mean {} vs expected {}",
            sample_mean,
            mean
        );
    }

    #[test]
    fn beta_recovery_quantile_matches_integrated_density() -> Result<()> {
        // Mean .4 and deviation .2 imply Beta(2,3). Offline 100-digit
        // Decimal bisection of F(x) = 6x² - 8x³ + 3x⁴.
        let recovery = BetaRecovery::new(0.4, 0.2)?;
        for (p, expected) in [
            (0.0001, 0.004093652990366431),
            (0.1, 0.14255931671003072),
            (0.9, 0.6795394162781817),
            (0.9999, 0.9705412504285347),
        ] {
            let actual = recovery.quantile(p)?;
            assert!((actual - expected).abs() <= 1e-12, "p={p}, q={actual}");
        }
        Ok(())
    }

    #[test]
    fn beta_recovery_quantile_ordering() {
        let br = BetaRecovery::new(0.45, 0.20).expect("valid params");
        // quantile(0.5) should be near the median
        let median = br.quantile(0.5).expect("quantile");
        assert!(median > 0.0 && median < 1.0);

        // quantile ordering
        let q10 = br.quantile(0.10).expect("quantile");
        let q50 = br.quantile(0.50).expect("quantile");
        let q90 = br.quantile(0.90).expect("quantile");
        assert!(q10 < q50);
        assert!(q50 < q90);
    }

    #[test]
    fn beta_recovery_quantile_rejects_invalid_probability() {
        let br = BetaRecovery::new(0.45, 0.20).expect("valid params");
        for invalid in [-0.1, 1.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(br.quantile(invalid).is_err());
        }
    }

    #[test]
    fn beta_recovery_deserialization_rejects_inconsistent_shapes() {
        let recovery = BetaRecovery::new(0.45, 0.20).expect("valid params");
        let json = serde_json::to_value(recovery).expect("serialize");
        let restored: BetaRecovery =
            serde_json::from_value(json.clone()).expect("valid round trip");
        assert_eq!(restored.alpha().to_bits(), recovery.alpha().to_bits());
        assert_eq!(
            restored.beta_param().to_bits(),
            recovery.beta_param().to_bits()
        );

        assert_eq!(json, serde_json::json!({"mean":0.45,"std_dev":0.2}));
        let mut json = json;
        json["alpha"] = serde_json::json!(-1.0);
        assert!(serde_json::from_value::<BetaRecovery>(json).is_err());
    }

    #[test]
    fn illustrative_scenario_b_constructs() {
        let cal = SeniorityCalibration::from_registry_id("illustrative_recovery_b_v1")
            .expect("valid calibration");
        assert_eq!(cal.classes.len(), 4);
    }

    #[test]
    fn seniority_recovery_ordering() {
        let cal = SeniorityCalibration::from_registry_id("illustrative_recovery_a_v1")
            .expect("valid calibration");
        assert_eq!(cal.classes.len(), 6);
        assert!(cal.get(SeniorityClass::FirstLienSecured).is_some());
        assert!(cal.get(SeniorityClass::SecondLienSecured).is_some());

        let secured = cal
            .get(SeniorityClass::SeniorSecured)
            .expect("found")
            .mean();
        let unsecured = cal
            .get(SeniorityClass::SeniorUnsecured)
            .expect("found")
            .mean();
        let sub = cal.get(SeniorityClass::Subordinated).expect("found").mean();
        let junior = cal
            .get(SeniorityClass::JuniorSubordinated)
            .expect("found")
            .mean();

        assert!(
            secured > unsecured,
            "secured {} > unsecured {}",
            secured,
            unsecured
        );
        assert!(
            unsecured > sub,
            "unsecured {} > subordinated {}",
            unsecured,
            sub
        );
        assert!(sub > junior, "subordinated {} > junior {}", sub, junior);
    }
}
