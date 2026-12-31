//! Schwartz-Smith two-factor commodity model.
//!
//! Implements a two-factor model for commodity prices that captures both
//! short-term mean-reverting deviations and long-term trends.
//!
//! # SDE
//!
//! ```text
//! dX_t = (-κ_X X_t - λ_X) dt + σ_X dW_X   // Short-term deviation (mean-reverting)
//! dY_t = μ_Y dt + σ_Y dW_Y                // Long-term trend (arithmetic BM on log-price)
//! S_t = exp(X_t + Y_t)                    // Spot price
//! ```
//!
//! where:
//! - X_t: Short-term deviation from long-term trend (OU process)
//! - Y_t: Long-term trend (arithmetic Brownian motion on the log price)
//! - κ_X: Mean reversion speed for short-term component
//! - λ_X: Constant short-term risk-premium drift shift (0 under the physical
//!   measure; Schwartz & Smith (2000) risk-neutralize the short-term factor
//!   by subtracting the constant λ_χ at **unchanged** κ — not by inflating κ)
//! - σ_X, σ_Y: Volatilities
//! - ρ: Correlation between X and Y
//!
//! # References
//!
//! - Schwartz, E. & Smith, J. E. (2000). "Short-Term Variations and Long-Term
//!   Dynamics in Commodity Prices." *Management Science*, 46(7), 893–911. `docs/REFERENCES.md#schwartz-smith-2000`

use super::super::paths::ProcessParams;
use super::super::traits::{StateKey, StochasticProcess};
use crate::monte_carlo::traits::ProcessMetadata;

use super::super::discretization::schwartz_smith::Transition;
use finstack_quant_core::{Error, Result};

/// Validated coefficients under the caller's chosen measure.
/// Neither drift identifies a measure or attests to market calibration.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "Coefficients", deny_unknown_fields)]
pub struct SchwartzSmithParams {
    /// Mean reversion per model year.
    #[schemars(range(min = 0.0))]
    pub(crate) kappa: f64,
    /// Short log volatility per square root of model year.
    #[schemars(range(min = 0.0))]
    pub(crate) sigma_x: f64,
    /// Effective long log drift per model year.
    pub(crate) mu_y: f64,
    /// Long log volatility per square root of model year.
    #[schemars(range(min = 0.0))]
    pub(crate) sigma_y: f64,
    /// Instantaneous Brownian correlation.
    #[schemars(range(min = -1.0, max = 1.0))]
    pub(crate) rho_xy: f64,
    /// Signed constant short drift shift per model year.
    pub(crate) lambda_x: f64,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Coefficients {
    /// Mean reversion per model year.
    #[schemars(range(min = 0.0))]
    kappa: f64,
    /// Short log volatility per square root of model year.
    #[schemars(range(min = 0.0))]
    sigma_x: f64,
    /// Effective long log drift per model year.
    mu_y: f64,
    /// Long log volatility per square root of model year.
    #[schemars(range(min = 0.0))]
    sigma_y: f64,
    /// Instantaneous Brownian correlation.
    #[schemars(range(min = -1.0, max = 1.0))]
    rho_xy: f64,
    /// Signed constant short drift shift per model year.
    lambda_x: f64,
}

impl TryFrom<Coefficients> for SchwartzSmithParams {
    type Error = Error;
    fn try_from(p: Coefficients) -> Result<Self> {
        Self::new(p.kappa, p.sigma_x, p.mu_y, p.sigma_y, p.rho_xy, p.lambda_x)
    }
}

impl SchwartzSmithParams {
    /// Construct finite two-factor coefficients in one model-year clock.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Nonnegative mean reversion per model year.
    /// * `sigma_x` - Nonnegative short log volatility per square root of year.
    /// * `mu_y` - Signed long log drift per year, already measure adjusted.
    /// * `sigma_y` - Nonnegative long log volatility per square root of year.
    /// * `rho_xy` - Instantaneous Brownian correlation in [-1, 1].
    /// * `lambda_x` - Signed short log drift subtracted per year, zero under the physical convention.
    pub fn new(
        kappa: f64,
        sigma_x: f64,
        mu_y: f64,
        sigma_y: f64,
        rho_xy: f64,
        lambda_x: f64,
    ) -> Result<Self> {
        if [kappa, sigma_x, sigma_y]
            .iter()
            .any(|v| !v.is_finite() || *v < 0.0)
            || !(-1.0..=1.0).contains(&rho_xy)
            || !mu_y.is_finite()
            || !lambda_x.is_finite()
        {
            return Err(Error::Validation("Schwartz-Smith requires finite drifts, nonnegative finite speeds and volatilities, and correlation in [-1, 1]".into()));
        }
        Ok(Self {
            kappa,
            sigma_x,
            mu_y,
            sigma_y,
            rho_xy,
            lambda_x,
        })
    }
}

/// Schwartz-Smith two-factor commodity process.
///
/// State: [X_t, Y_t] where X_t is short-term deviation and Y_t is long-term trend
/// Spot price: S_t = exp(X_t + Y_t)
///
/// # State Variables
///
/// - `state[0]` = X_t (short-term deviation)
/// - `state[1]` = Y_t (long-term trend)
///
/// # Factors
///
/// Two correlated Brownian motions with correlation ρ.
#[derive(Debug, Clone)]
pub struct SchwartzSmithProcess {
    params: SchwartzSmithParams,
    /// Initial values [X_0, Y_0]
    initial: [f64; 2],
}

impl SchwartzSmithProcess {
    /// Create a new Schwartz-Smith process.
    ///
    /// # Arguments
    ///
    /// * `params` - Process parameters
    /// * `initial_x` - Initial short-term deviation X_0
    /// * `initial_y` - Initial long-term trend Y_0
    pub fn new(params: SchwartzSmithParams, initial_x: f64, initial_y: f64) -> Result<Self> {
        if !initial_x.is_finite() || !initial_y.is_finite() {
            return Err(Error::Validation(
                "Schwartz-Smith requires two finite initial factors".into(),
            ));
        }
        Ok(Self {
            params,
            initial: [initial_x, initial_y],
        })
    }

    /// Create from spot price and initial state.
    ///
    /// If X_0 = 0 and Y_0 = ln(S_0), then S_0 = exp(X_0 + Y_0) = exp(ln(S_0)) = S_0.
    ///
    /// # Arguments
    ///
    /// * `params` - Process parameters
    /// * `initial_spot` - Initial spot price S_0 (must be finite and positive)
    /// * `initial_x` - Explicit finite short-term log deviation.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if `initial_spot <= 0.0`,
    /// `initial_spot` is non-finite, or `initial_x` is non-finite.
    pub fn from_spot(
        params: SchwartzSmithParams,
        initial_spot: f64,
        initial_x: f64,
    ) -> finstack_quant_core::Result<Self> {
        if !initial_spot.is_finite() || initial_spot <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SchwartzSmithProcess::from_spot requires finite positive initial_spot, got {initial_spot}"
            )));
        }
        let anchor = initial_spot.ln();
        let initial_y = anchor - initial_x;
        if !(initial_x + initial_y).eq(&anchor) {
            return Err(Error::Validation(
                "Schwartz-Smith factor split loses the log spot anchor".into(),
            ));
        }
        Self::new(params, initial_x, initial_y)
    }

    /// Get parameters.
    pub fn params(&self) -> &SchwartzSmithParams {
        &self.params
    }

    /// Get initial state.
    pub fn initial_state(&self) -> [f64; 2] {
        self.initial
    }

    /// Project checked log factors into a positive price in the supplied quote unit.
    ///
    /// # Arguments
    ///
    /// * `state` - Exactly two finite coordinates, short log deviation then long log level.
    pub fn spot_from_state(&self, state: &[f64]) -> Result<f64> {
        let [x, y] = state else {
            return Err(Error::Validation(
                "Schwartz-Smith requires exactly two coordinates".into(),
            ));
        };
        positive_exp(x + y)
    }

    /// Undiscounted log of the conditional spot mean under the supplied drifts.
    ///
    /// # Arguments
    ///
    /// * `tau` - Finite nonnegative horizon in model years from the stored state.
    pub fn log_expected_spot(&self, tau: f64) -> Result<f64> {
        if tau == 0.0 {
            let sum = self.initial[0] + self.initial[1];
            if sum.is_finite() {
                return Ok(sum);
            }
            return Err(Error::Validation("Schwartz-Smith log spot overflow".into()));
        }
        Transition::new(&self.params, tau)?.log_expected_spot(self.initial)
    }

    /// Undiscounted conditional spot mean in quote units. Interpretation as a futures
    /// price requires a qualified pricing measure. A forward also requires the
    /// appropriate discount weighting unless rates are deterministic or independent.
    ///
    /// # Arguments
    ///
    /// * `tau` - Finite nonnegative horizon in model years from the stored state.
    pub fn expected_spot(&self, tau: f64) -> Result<f64> {
        positive_exp(self.log_expected_spot(tau)?)
    }

    /// Solve the effective long drift for one terminal mean, leaving both factors
    /// and the short drift shift unchanged. This does not fit a term structure.
    ///
    /// # Arguments
    ///
    /// * `tau` - Positive finite horizon in model years.
    /// * `target` - Positive finite terminal spot mean in the original quote unit.
    /// * `relative_tolerance` - Maximum absolute relative error in the reconstructed mean.
    pub fn pin_expected_spot(
        mut self,
        tau: f64,
        target: f64,
        relative_tolerance: f64,
    ) -> Result<Self> {
        if !target.is_finite()
            || target <= 0.0
            || !tau.is_finite()
            || tau <= 0.0
            || !relative_tolerance.is_finite()
            || relative_tolerance < 0.0
        {
            return Err(Error::Validation(
                "invalid Schwartz-Smith terminal pin".into(),
            ));
        }
        self.params.mu_y = 0.0;
        let drift = (target.ln() - self.log_expected_spot(tau)?) / tau;
        if !drift.is_finite() {
            return Err(Error::Validation(
                "unrepresentable Schwartz-Smith drift".into(),
            ));
        }
        self.params.mu_y = drift;
        if (self.expected_spot(tau)? - target).abs() / target > relative_tolerance {
            return Err(Error::Validation(
                "Schwartz-Smith terminal pin exceeds tolerance".into(),
            ));
        }
        Ok(self)
    }
}

fn positive_exp(log_price: f64) -> Result<f64> {
    let price = log_price.exp();
    if price.is_finite() && price > 0.0 {
        Ok(price)
    } else {
        Err(Error::Validation(
            "Schwartz-Smith spot projection out of range".into(),
        ))
    }
}

impl StochasticProcess for SchwartzSmithProcess {
    fn dim(&self) -> usize {
        2
    }

    fn num_factors(&self) -> usize {
        2
    }

    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        // dX: -κ_X·X − λ_X (mean reversion plus constant risk-premium shift)
        let drift = (-self.params.kappa).mul_add(x[0], -self.params.lambda_x);
        if !drift.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "unrepresentable short drift".into(),
            ));
        }
        out[0] = drift;
        // dY: μ_Y (constant drift)
        out[1] = self.params.mu_y;
        Ok(())
    }

    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        // Diffusion matrix (diagonal elements)
        // For correlated factors, the discretization will apply Cholesky
        out[0] = self.params.sigma_x;
        out[1] = self.params.sigma_y;
        Ok(())
    }

    fn factor_correlation(&self) -> Option<Vec<f64>> {
        let rho_xy = self.params.rho_xy;
        Some(vec![1.0, rho_xy, rho_xy, 1.0])
    }

    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("exact_schwartz_smith")
    }

    fn validate_initial_domain(&self, initial_state: &[f64]) -> Result<()> {
        if initial_state != self.initial {
            return Err(Error::Validation(
                "Schwartz-Smith opening state differs from process".into(),
            ));
        }
        Ok(())
    }

    fn populate_path_state(
        &self,
        x: &[f64],
        state: &mut super::super::traits::PathState,
    ) -> Result<()> {
        state.set(StateKey::Spot, self.spot_from_state(x)?);
        Ok(())
    }
}

// State layout `[X, Y]`; the spot is `exp(X + Y)`.
impl ProcessMetadata for SchwartzSmithProcess {
    fn metadata(&self) -> ProcessParams {
        let p = &self.params;
        let mut params = ProcessParams::new("SchwartzSmith");
        params.add_param("kappa", p.kappa);
        params.add_param("sigma_x", p.sigma_x);
        params.add_param("mu_y", p.mu_y);
        params.add_param("sigma_y", p.sigma_y);
        params.add_param("rho_xy", p.rho_xy);
        params.add_param("lambda_x", p.lambda_x);
        params
            .with_correlation(vec![1.0, p.rho_xy, p.rho_xy, 1.0])
            .with_factors(vec!["x".to_string(), "y".to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn historical_oil_calibration_distinguishes_pricing_from_physical_drift() {
        // Schwartz & Smith (2000), Table 2 Enron column, 16 May 1996 state,
        // Figures 1–2 and footnote 9. See decision MC-12 for rounding and
        // the independent 75-digit equation (8) Gaussian integral worksheet.
        let pricing = SchwartzSmithProcess::new(
            SchwartzSmithParams::new(1.19, 0.158, 0.016, 0.115, 0.189, 0.05).unwrap(),
            0.119,
            2.857,
        )
        .unwrap();
        let physical = SchwartzSmithProcess::new(
            SchwartzSmithParams::new(1.19, 0.158, 0.03, 0.115, 0.189, 0.0).unwrap(),
            0.119,
            2.857,
        )
        .unwrap();
        // Recover the same pricing curve with the estimated Table 2 short
        // shift and the compensating state split prepared offline.
        let alternate = SchwartzSmithProcess::new(
            SchwartzSmithParams::new(1.19, 0.158, 0.016, 0.115, 0.189, 0.014).unwrap(),
            0.14925210084033613,
            2.826747899159664,
        )
        .unwrap();
        // Published spot in USD/bbl, rounded to cents.
        assert!((pricing.expected_spot(0.).unwrap() - 19.61).abs() < 0.005);
        // Time in years, risk-neutral USD/bbl, physical USD/bbl. The absolute
        // tolerance covers rounded inputs to exp and binary64 moment arithmetic.
        for (years, quote, forecast) in [
            (0.16666666666666666, 19.164080211549944, 19.354597940244595),
            (0.4166666666666667, 18.66969610939689, 19.08992926070895),
            (0.6666666666666666, 18.33191604582656, 18.934545840316517),
            (1.0, 18.053642720968277, 18.851300016017394),
            (1.5, 17.875276453944416, 18.904217861779767),
            (2.0, 17.866523133011423, 19.087942877643485),
            (3.0, 18.09072199393073, 19.653058940835763),
            (5.0, 18.8514169934025, 21.083598179999125),
            (7.0, 19.7161715742336, 22.679146923115006),
            (9.0, 20.627591734888007, 24.4015206744713),
        ] {
            assert!((pricing.expected_spot(years).unwrap() - quote).abs() < 1e-13);
            assert!((alternate.expected_spot(years).unwrap() - quote).abs() < 1e-13);
            assert!((physical.expected_spot(years).unwrap() - forecast).abs() < 1e-13);
        }
    }

    /// Near-zero vols: ln F(0,τ) reduces to the deterministic
    /// e^{−κτ}X₀ + Y₀ + μτ − (1 − e^{−κτ})λ/κ.
    #[test]
    fn test_futures_price_deterministic_limit() {
        let (kappa, mu, lambda, tau) = (1.5, 0.03, 0.02, 2.0);
        let params = SchwartzSmithParams::new(kappa, 1e-9, mu, 1e-9, 0.0, lambda).unwrap();
        let (x0, y0) = (0.1, 4.5);
        let process = SchwartzSmithProcess::new(params, x0, y0).unwrap();

        // Gaussian log-spot moment, independently evaluated at zero variance.
        let expected = 94.8511860782741;
        let f = process.expected_spot(tau).unwrap();
        assert!(
            (f - expected).abs() < 1e-10,
            "futures {f} should match deterministic limit {expected}"
        );
    }

    /// Engine-level pin: under the exact discretization, E[S_τ] must equal
    /// the closed-form futures price within MC stderr — this is the
    /// arbitrage consistency the futures reconstruction exists to provide.
    #[test]
    fn test_simulated_terminal_spot_matches_futures_price() {
        use super::super::super::discretization::schwartz_smith::ExactSchwartzSmith;
        use super::super::super::engine::{McEngine, McEngineConfig};
        use super::super::super::payoff::vanilla::Forward;
        use super::super::super::rng::philox::PhiloxRng;
        use finstack_quant_core::currency::Currency;

        let params = SchwartzSmithParams::new(1.5, 0.30, 0.02, 0.15, -0.4, 0.05).unwrap();
        let process = SchwartzSmithProcess::from_spot(params, 90.0, 0.1).unwrap();
        let disc = ExactSchwartzSmith::new();

        let t = 1.0;
        let steps = 12usize;
        let engine = McEngine::new(
            McEngineConfig::uniform(100_000, t, steps, false, false).expect("valid engine"),
        );
        let payoff = Forward::new(0.0, 1.0, steps).expect("valid payoff");
        let result = engine
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &PhiloxRng::with_stream(7, 0),
                process: &process,
                disc: &disc,
                initial_state: &process.initial_state(),
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: 1.0,
            })
            .expect("pricing")
            .estimate;

        // Analytic lognormal expectation from the OU/Brownian joint moments
        // (Python math, 1Y, X0 = .10, S0 = 90, rho = -.40).
        let futures = 84.13374886166044;
        assert!((process.expected_spot(t).unwrap() - futures).abs() < 1e-10);
        let mean = result.mean.amount();
        let tol = 4.0 * result.stderr.unwrap();
        assert!(
            (mean - futures).abs() < tol,
            "E[S_T] = {mean:.4} should match futures {futures:.4} within {tol:.4}"
        );
    }

    #[test]
    fn one_expiry_pin_matches_the_independent_two_factor_option_benchmark() {
        use crate::monte_carlo::{
            discretization::schwartz_smith::ExactSchwartzSmith,
            engine::{McEngine, McEngineConfig, McPricingInputs},
            payoff::vanilla::European,
            rng::philox::PhiloxRng,
        };
        use finstack_quant_core::currency::Currency;
        // MC-12 independent lognormal benchmark, unit quantity, one year.
        let params = SchwartzSmithParams::new(1., 0.30, 1000., 0.15, 0.30, 0.).unwrap();
        let process = SchwartzSmithProcess::from_spot(params, 100., 0.).unwrap();
        assert!(process.expected_spot(1.).is_err());
        let pinned = process.pin_expected_spot(1., 103., 1e-12).unwrap();
        assert!((pinned.params().mu_y + 0.00967978143).abs() < 1e-10);
        assert!((pinned.expected_spot(1.).unwrap() - 103.).abs() < 1e-10);
        let engine = McEngine::new(McEngineConfig::uniform(100_000, 1., 1, false, false).unwrap());
        let result = engine
            .price(McPricingInputs {
                rng: &PhiloxRng::with_stream(7, 0),
                process: &pinned,
                disc: &ExactSchwartzSmith::new(),
                initial_state: &pinned.initial_state(),
                payoff: &European::new(crate::types::OptionType::Call, 100., 1., 1).unwrap(),
                currency: Currency::USD,
                discount_factor: 0.97,
            })
            .unwrap()
            .estimate;
        // Absolute USD budget of roughly five standard errors under the
        // independent call's truncated-lognormal second moment.
        assert!((result.mean.amount() - 12.48293125517).abs() < 0.35);
    }

    #[test]
    fn signed_drifts_require_explicit_premium_and_a_resolvable_spot_split() {
        let missing_premium = r#"{"kappa":0,"sigma_x":0,"mu_y":0,"sigma_y":0,"rho_xy":1}"#;
        assert!(serde_json::from_str::<SchwartzSmithParams>(missing_premium).is_err());
        let p = SchwartzSmithParams::new(0., 0., 0., 0., 1., 0.).unwrap();
        assert!(SchwartzSmithProcess::from_spot(p.clone(), 100., 1e20).is_err());
        let process = SchwartzSmithProcess::from_spot(p, 100., 0.).unwrap();
        assert!((process.expected_spot(1.).unwrap() - 100.).abs() < 1e-12);
    }

    #[test]
    fn test_schwartz_smith_creation() {
        let params = SchwartzSmithParams::new(2.0, 0.30, 0.02, 0.15, -0.5, 0.0).unwrap();
        let process = SchwartzSmithProcess::new(params, 0.0, 4.5).unwrap();

        assert_eq!(process.dim(), 2);
        assert_eq!(process.num_factors(), 2);
        assert!(process.factor_correlation().is_some());
    }

    #[test]
    fn test_schwartz_smith_from_spot() {
        let params = SchwartzSmithParams::new(2.0, 0.30, 0.02, 0.15, -0.5, 0.0).unwrap();
        let spot_0 = 90.0;
        let process = SchwartzSmithProcess::from_spot(params, spot_0, 0.0).unwrap();

        let state = process.initial_state();
        let computed_spot = process.spot_from_state(&state).unwrap();

        // S_0 = exp(X_0 + Y_0) = exp(0 + ln(90)) = 90
        assert!((computed_spot - spot_0).abs() < 1e-10);
    }

    #[test]
    fn test_schwartz_smith_drift() {
        let params = SchwartzSmithParams::new(2.0, 0.30, 0.02, 0.15, -0.5, 0.0).unwrap();
        let process = SchwartzSmithProcess::new(params, 0.0, 4.5).unwrap();

        let x = [0.1, 4.5];
        let mut drift = [0.0; 2];

        process.drift(0.0, &x, &mut drift).expect("valid drift");

        // dX/dt = -2.0 * 0.1 = -0.2
        assert!((drift[0] - (-0.2)).abs() < 1e-10);
        // dY/dt = 0.02
        assert!((drift[1] - 0.02).abs() < 1e-10);
    }

    #[test]
    fn test_schwartz_smith_diffusion() {
        let params = SchwartzSmithParams::new(2.0, 0.30, 0.02, 0.15, -0.5, 0.0).unwrap();
        let process = SchwartzSmithProcess::new(params, 0.0, 4.5).unwrap();

        let x = [0.1, 4.5];
        let mut diffusion = [0.0; 2];

        process
            .diffusion(0.0, &x, &mut diffusion)
            .expect("valid diffusion");

        assert!((diffusion[0] - 0.30).abs() < 1e-10);
        assert!((diffusion[1] - 0.15).abs() < 1e-10);
    }

    #[test]
    fn test_spot_from_state() {
        let params = SchwartzSmithParams::new(2.0, 0.30, 0.02, 0.15, -0.5, 0.0).unwrap();
        let process = SchwartzSmithProcess::new(params, 0.0, 4.5).unwrap();

        let state = [0.0, 4.5]; // X=0, Y=ln(90)≈4.5
        let spot = process.spot_from_state(&state).unwrap();

        // S = exp(0 + 4.5) ≈ 90
        assert!((spot - 90.0).abs() < 1.0); // Allow small tolerance
    }
}
