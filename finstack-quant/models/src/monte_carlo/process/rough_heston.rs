//! Rough Heston stochastic volatility model.
//!
//! The rough Heston model (El Euch & Rosenbaum 2019) generalizes the classical
//! Heston model by replacing the Markovian CIR variance process with a Volterra
//! stochastic integral driven by a singular power-law kernel.  This captures the
//! empirically observed power-law behavior of the at-the-money implied volatility
//! skew at short maturities.
//!
//! # Stochastic Differential Equations
//!
//! Under the risk-neutral measure ℚ:
//!
//! ```text
//! dS_t = √V_t · S_t · dW(t)
//! V_t  = V₀ + (1/Γ(α)) ∫₀ᵗ (t − s)^{α−1} [κ(θ − V_s) ds + σᵥ √V_s dW̃(s)]
//!
//! α = H + 0.5,   H ∈ (0, 0.5)
//! dW · dW̃ = ρ dt
//! ```
//!
//! Unlike the rough Bergomi model the roughness enters through a Volterra
//! integral with a singular kernel, **not** through fractional Brownian motion.
//! The driving noise W̃ is a standard Brownian motion; the fractional memory
//! structure arises from the `(t − s)^{α−1}` kernel.  Consequently the rough
//! Heston engine does **not** require the fBM generator infrastructure — each
//! step consumes three independent standard normals: two Brownian increments
//! and a bridge innovation for the singular near-field kernel integral.
//!
//! # Design Notes
//!
//! Because the variance at time t depends on the entire history of shocks
//! `{V_s, dW̃_s : s ≤ t}`, the standard `drift`/`diffusion` interface cannot
//! express these non-Markovian dynamics.  The formal implementations provided
//! here mirror the classical Heston coefficients for metadata and display
//! purposes; the actual time-stepping is handled by the dedicated
//! [`RoughHestonHybrid`](super::super::discretization::rough_heston::RoughHestonHybrid)
//! discretization, which evaluates the Volterra integral at every step.
//!
//! # References
//!
//! - El Euch, O. & Rosenbaum, M. (2019). "The characteristic function of rough
//!   Heston models." *Mathematical Finance*, 29(1), 3–38. `docs/REFERENCES.md#el-euch-rosenbaum-2019`
//! - El Euch, O. & Rosenbaum, M. (2018). "Perfect hedging in rough Heston
//!   models." *Annals of Applied Probability*, 28(6), 3813–3856. `docs/REFERENCES.md#el-euch-rosenbaum-2019`
//! - Gatheral, J., Jaisson, T. & Rosenbaum, M. (2018). "Volatility is rough."
//!   *Quantitative Finance*, 18(6), 933–949. `docs/REFERENCES.md#gatheral-jaisson-rosenbaum-2018`
//!
//! # Examples
//!
//! ```
//! use finstack_quant_models::monte_carlo::process::rough_heston::{
//!     RoughHestonProcess, RoughHestonParams,
//! };
//! use finstack_quant_models::monte_carlo::traits::StochasticProcess;
//! use finstack_quant_models::volatility::heston::HestonParams;
//! use finstack_quant_core::math::fractional::HurstExponent;
//!
//! let params = RoughHestonParams {
//!     r: 0.05,                                  // r = 5%
//!     q: 0.02,                                  // q = 2%
//!     hurst: HurstExponent::new(0.1).unwrap(),  // H = 0.1 (rough)
//!     // v₀, κ, θ, σᵥ, ρ
//!     model: HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).unwrap(),
//! };
//! params.validate().unwrap();
//!
//! let process = RoughHestonProcess::new(params);
//! assert_eq!(process.dim(), 2);
//! assert_eq!(process.num_factors(), 3);
//! ```

use super::super::paths::ProcessParams;
use super::super::traits::{PathState, StateKey, StochasticProcess};
use crate::monte_carlo::traits::ProcessMetadata;
use crate::volatility::heston::HestonParams;
use finstack_quant_core::math::fractional::HurstExponent;

/// Rough Heston model parameters.
///
/// The variance block (v₀, κ, θ, σᵥ, ρ) is the canonical [`HestonParams`],
/// flattened on the wire. The rough specification requires positive v₀, κ, θ, σᵥ and ρ ∈ (−1, 1). `r` and `q` must be finite.
/// The Hurst exponent is validated by [`HurstExponent`]; a warning is logged
/// when `H ≥ 0.5` (non-rough regime).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(from = "RawRoughHestonParams")]
pub struct RoughHestonParams {
    /// Risk-free rate (annual, continuously compounded).
    pub r: f64,
    /// Dividend yield (annual, continuously compounded).
    pub q: f64,
    /// Hurst exponent H ∈ (0, 0.5) — controls the roughness of the variance.
    pub hurst: HurstExponent,
    /// Variance-process parameters (v₀, κ, θ, σᵥ, ρ).
    #[serde(flatten)]
    pub model: HestonParams,
}

/// Raw deserialization state of [`RoughHestonParams`]: the flat wire layout.
///
/// Flat rather than a flattened [`HestonParams`] because serde's `flatten`
/// ignores unknown fields. Like a struct literal, it does not validate;
/// [`RoughHestonParams::validate`] runs before use.
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawRoughHestonParams {
    /// Risk-free rate (annual, continuously compounded).
    r: f64,
    /// Dividend yield (annual, continuously compounded).
    q: f64,
    /// Hurst exponent H ∈ (0, 0.5) — controls the roughness of the variance.
    hurst: HurstExponent,
    /// Mean reversion speed (κ > 0).
    kappa: f64,
    /// Long-run variance level (θ > 0).
    theta: f64,
    /// Volatility of variance — vol-of-vol (σᵥ > 0).
    vol_of_vol: f64,
    /// Spot–variance correlation ρ ∈ (−1, 1).
    rho: f64,
    /// Initial variance (v₀ > 0).
    v0: f64,
}

impl From<RawRoughHestonParams> for RoughHestonParams {
    fn from(raw: RawRoughHestonParams) -> Self {
        Self {
            r: raw.r,
            q: raw.q,
            hurst: raw.hurst,
            model: HestonParams {
                v0: raw.v0,
                kappa: raw.kappa,
                theta: raw.theta,
                vol_of_vol: raw.vol_of_vol,
                rho: raw.rho,
            },
        }
    }
}

impl RoughHestonParams {
    /// Validate a rough Heston parameter set built from its public fields.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `r` or `q` is
    /// not finite, the variance block fails [`HestonParams::validate`], or rough
    /// variance starts at zero or has zero vol-of-vol.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let Self { r, q, hurst, model } = self;
        if !r.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Rough Heston parameter r must be finite, got {r}"
            )));
        }
        if !q.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Rough Heston parameter q must be finite, got {q}"
            )));
        }
        model.validate()?;
        if model.v0 == 0.0 || model.vol_of_vol == 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "rough Heston requires positive initial variance and vol-of-vol".into(),
            ));
        }

        if !hurst.is_rough() {
            tracing::warn!(
                h = hurst.get_value(),
                "Rough Heston Hurst exponent H = {:.4} is not rough (H >= 0.5). \
                 The model is designed for rough volatility; results may not \
                 match empirical skew behavior.",
                hurst.get_value()
            );
        }
        Ok(())
    }
}

/// Rough Heston stochastic volatility process.
///
/// State: \[S, V\] (spot price and instantaneous variance).
///
/// Noise factors: 3 — spot and variance Brownian increments, plus an
/// independent bridge normal for the near-field kernel integral. The captured
/// state still has two entries; fractional memory lives in the discretization.
#[derive(Debug, Clone)]
pub struct RoughHestonProcess {
    params: RoughHestonParams,
}

impl RoughHestonProcess {
    /// Create a new rough Heston process from validated parameters.
    pub fn new(params: RoughHestonParams) -> Self {
        Self { params }
    }

    /// Get a reference to the process parameters.
    pub fn params(&self) -> &RoughHestonParams {
        &self.params
    }
}

impl StochasticProcess for RoughHestonProcess {
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        super::validate_heston_state(initial_state, self.params.model.v0)
    }

    fn dim(&self) -> usize {
        2 // Spot + variance
    }

    fn num_factors(&self) -> usize {
        3 // Two Brownian motions and one independent kernel bridge innovation
    }

    /// Formal drift — mirrors classical Heston coefficients for metadata.
    ///
    /// The actual variance dynamics are handled by the Volterra discretization.
    fn drift(&self, _t: f64, x: &[f64], out: &mut [f64]) {
        let s = x[0];
        let v = x[1].max(0.0);

        // dS/dt = (r − q) S
        out[0] = (self.params.r - self.params.q) * s;
        // dv/dt = κ(θ − v) — formal; not used by the Volterra discretization
        out[1] = self.params.model.kappa * (self.params.model.theta - v);
    }

    /// Formal diffusion — mirrors classical Heston coefficients for metadata.
    ///
    /// The actual variance dynamics are handled by the Volterra discretization.
    fn diffusion(&self, _t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        let s = x[0];
        let v = x[1].max(0.0);

        // σ_S = √v · S
        out[0] = v.sqrt() * s;
        // σ_v = σᵥ √v — formal
        out[1] = self.params.model.vol_of_vol * v.sqrt();
        Ok(())
    }

    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("rough_heston_hybrid")
    }

    fn populate_path_state(&self, x: &[f64], state: &mut PathState) {
        state.set_key(StateKey::Spot, x[0]);
        state.set_key(StateKey::Variance, x[1]);
    }
}

impl ProcessMetadata for RoughHestonProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("RoughHeston");
        params.add_param("r", self.params.r);
        params.add_param("q", self.params.q);
        params.add_param("H", self.params.hurst.get_value());
        params.add_param("kappa", self.params.model.kappa);
        params.add_param("theta", self.params.model.theta);
        params.add_param("vol_of_vol", self.params.model.vol_of_vol);
        params.add_param("rho", self.params.model.rho);
        params.add_param("v0", self.params.model.v0);

        let correlation = vec![1.0, self.params.model.rho, self.params.model.rho, 1.0];

        params
            .with_correlation(correlation)
            .with_factors(vec!["spot".to_string(), "variance".to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_hurst(h: f64) -> HurstExponent {
        HurstExponent::new(h).expect("valid hurst")
    }

    #[test]
    fn test_valid_params() {
        let params = RoughHestonParams {
            r: 0.05,
            q: 0.02,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.04,
                kappa: 2.0,
                theta: 0.04,
                vol_of_vol: 0.3,
                rho: -0.7,
            },
        }
        .validate();
        assert!(params.is_ok());
    }

    #[test]
    fn parameter_json_rejects_invalid_nested_hurst() {
        let params = RoughHestonParams {
            r: 0.05,
            q: 0.02,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.04,
                kappa: 2.0,
                theta: 0.04,
                vol_of_vol: 0.3,
                rho: -0.7,
            },
        };
        let mut json = serde_json::to_value(&params).expect("serialize parameters");
        let restored: RoughHestonParams =
            serde_json::from_value(json.clone()).expect("valid nested Hurst exponent");
        assert_eq!(restored.hurst, params.hurst);
        for h in [-0.5, 0.0, 1.0, 1.5] {
            json["hurst"]["h"] = serde_json::json!(h);
            assert!(serde_json::from_value::<RoughHestonParams>(json.clone()).is_err());
        }
    }

    #[test]
    fn test_r_must_be_finite() {
        let res = RoughHestonParams {
            r: f64::INFINITY,
            q: 0.02,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.04,
                kappa: 2.0,
                theta: 0.04,
                vol_of_vol: 0.3,
                rho: -0.7,
            },
        }
        .validate();
        assert!(res.is_err());
    }

    #[test]
    fn test_q_must_be_finite() {
        let res = RoughHestonParams {
            r: 0.05,
            q: f64::NAN,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.04,
                kappa: 2.0,
                theta: 0.04,
                vol_of_vol: 0.3,
                rho: -0.7,
            },
        }
        .validate();
        assert!(res.is_err());
    }

    #[test]
    fn test_kappa_must_be_positive() {
        let res = RoughHestonParams {
            r: 0.05,
            q: 0.02,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.04,
                kappa: 0.0,
                theta: 0.04,
                vol_of_vol: 0.3,
                rho: -0.7,
            },
        }
        .validate();
        assert!(res.is_err());
        let res = RoughHestonParams {
            r: 0.05,
            q: 0.02,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.04,
                kappa: -1.0,
                theta: 0.04,
                vol_of_vol: 0.3,
                rho: -0.7,
            },
        }
        .validate();
        assert!(res.is_err());
    }

    #[test]
    fn test_theta_must_be_positive() {
        let res = RoughHestonParams {
            r: 0.05,
            q: 0.02,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.04,
                kappa: 2.0,
                theta: 0.0,
                vol_of_vol: 0.3,
                rho: -0.7,
            },
        }
        .validate();
        assert!(res.is_err());
    }

    #[test]
    fn test_sigma_v_must_be_positive() {
        let res = RoughHestonParams {
            r: 0.05,
            q: 0.02,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.04,
                kappa: 2.0,
                theta: 0.04,
                vol_of_vol: 0.0,
                rho: -0.7,
            },
        }
        .validate();
        assert!(res.is_err());
    }

    #[test]
    fn test_rho_must_be_in_range() {
        let res = RoughHestonParams {
            r: 0.05,
            q: 0.02,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.04,
                kappa: 2.0,
                theta: 0.04,
                vol_of_vol: 0.3,
                rho: 1.5,
            },
        }
        .validate();
        assert!(res.is_err());
        let res = RoughHestonParams {
            r: 0.05,
            q: 0.02,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.04,
                kappa: 2.0,
                theta: 0.04,
                vol_of_vol: 0.3,
                rho: -1.5,
            },
        }
        .validate();
        assert!(res.is_err());
    }

    #[test]
    fn test_v0_must_be_positive() {
        let res = RoughHestonParams {
            r: 0.05,
            q: 0.02,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.0,
                kappa: 2.0,
                theta: 0.04,
                vol_of_vol: 0.3,
                rho: -0.7,
            },
        }
        .validate();
        assert!(res.is_err());
    }

    #[test]
    fn test_rho_boundary_values_are_rejected() {
        // The shared Heston block uses the open interval ρ ∈ (−1, 1).
        for rho in [-1.0, 1.0] {
            assert!(
                RoughHestonParams {
                    r: 0.05,
                    q: 0.02,
                    hurst: make_hurst(0.1),
                    model: HestonParams {
                        v0: 0.04,
                        kappa: 2.0,
                        theta: 0.04,
                        vol_of_vol: 0.3,
                        rho,
                    },
                }
                .validate()
                .is_err()
            );
        }
    }

    #[test]
    fn test_dim_and_factors() {
        let process = RoughHestonProcess::new(RoughHestonParams {
            r: 0.05,
            q: 0.02,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.04,
                kappa: 2.0,
                theta: 0.04,
                vol_of_vol: 0.3,
                rho: -0.7,
            },
        });

        assert_eq!(process.dim(), 2);
        assert_eq!(process.num_factors(), 3);
    }

    #[test]
    fn test_formal_drift_diffusion() {
        let process = RoughHestonProcess::new(RoughHestonParams {
            r: 0.05,
            q: 0.02,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.04,
                kappa: 2.0,
                theta: 0.04,
                vol_of_vol: 0.3,
                rho: -0.7,
            },
        });

        let x = vec![100.0_f64, 0.04_f64];
        let mut drift = vec![0.0_f64; 2];
        let mut diffusion = vec![0.0_f64; 2];

        process.drift(0.0, &x, &mut drift);
        process
            .diffusion(0.0, &x, &mut diffusion)
            .expect("valid diffusion");

        // S drift: (r − q) S = 0.03 × 100 = 3.0
        assert!((drift[0] - 3.0).abs() < 1e-10);
        // v drift: κ(θ − v) = 2.0 × (0.04 − 0.04) = 0
        assert!((drift[1]).abs() < 1e-10);

        // S diffusion: √v · S = 0.2 × 100 = 20
        assert!((diffusion[0] - 20.0).abs() < 1e-10);
        // v diffusion: σᵥ √v = 0.3 × 0.2 = 0.06
        assert!((diffusion[1] - 0.06).abs() < 1e-10);
    }

    #[test]
    fn test_metadata_name() {
        let process = RoughHestonProcess::new(RoughHestonParams {
            r: 0.05,
            q: 0.02,
            hurst: make_hurst(0.1),
            model: HestonParams {
                v0: 0.04,
                kappa: 2.0,
                theta: 0.04,
                vol_of_vol: 0.3,
                rho: -0.7,
            },
        });

        let meta = process.metadata();
        assert_eq!(meta.process_type, "RoughHeston");
    }
}
