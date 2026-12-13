//! Dupire local-volatility process for equity and FX simulation.
//!
//! # Stochastic Differential Equation
//!
//! Under the risk-neutral measure:
//!
//! ```text
//! dS_t = (r − q) S_t dt + σ_loc(t, S_t) S_t dW_t
//! ```
//!
//! where `σ_loc` is a [`LocalVolSurface`] read at calendar time `t` and spot
//! level `S_t`. Use [`LocalVolSurface::calibrate`] to fit original vanilla premiums
//! from inception. Use the same spot and forward curve for simulation.
//!
//! # Discretization
//!
//! There is no exact transition. The canonical scheme is
//! [`LogEuler`](crate::monte_carlo::discretization::euler::LogEuler), which
//! freezes the volatility at the start of each step and keeps the spot
//! positive:
//!
//! ```text
//! S_{t+Δt} = S_t · exp[(r − q − ½σ²)Δt + σ√Δt · Z],   σ = σ_loc(t, S_t)
//! ```
//!
//! Its weak error is first order in `Δt`.
//! [`EulerMaruyama`](crate::monte_carlo::discretization::euler::EulerMaruyama)
//! on the spot is also valid but can cross zero. The diffusion is not
//! proportional to the spot, so the Milstein scheme of this crate, which
//! assumes `∂σ/∂S = σ/S`, does not apply.
//!
//! # References
//!
//! - Dupire, B. (1994). "Pricing with a Smile." *Risk*, 7(1), 18-20.
//!   `docs/REFERENCES.md#dupire-1994`
//! - Gatheral, J. (2006). *The Volatility Surface: A Practitioner's Guide*.
//!   Wiley. Chapter 1. `docs/REFERENCES.md#gatheral-volatility-surface`
//! - Glasserman, P. (2003). *Monte Carlo Methods in Financial Engineering*.
//!   Springer. Section 6.1 (Euler scheme).
//!   `docs/REFERENCES.md#glasserman-2004-monte-carlo`

use super::super::paths::ProcessParams;
use super::super::traits::StochasticProcess;
use crate::monte_carlo::traits::ProcessMetadata;
use crate::volatility::local_vol::LocalVolSurface;
use std::sync::Arc;

/// Local-volatility process parameters.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LocalVolParams {
    /// Risk-free rate, continuously compounded (annualized decimal).
    pub r: f64,
    /// Dividend yield or foreign rate, continuously compounded (annualized
    /// decimal).
    pub q: f64,
    /// Local volatility `σ_loc(t, S)`: expiry axis in years from the
    /// simulation start, strike axis in spot price units. Flat outside its
    /// grid.
    pub surface: LocalVolSurface,
}

impl LocalVolParams {
    /// Create local-volatility parameters with validation.
    ///
    /// # Arguments
    ///
    /// * `r` - Continuously compounded risk-free rate as an annualized
    ///   decimal.
    /// * `q` - Continuously compounded dividend yield (or foreign rate) as an
    ///   annualized decimal.
    /// * `surface` - Local volatility `σ_loc(t, S)` with time in years from
    ///   the simulation start and the spot level in price units; flat outside
    ///   its grid. To reprice a calibrated surface it must use
    ///   forwards `S_0·exp((r − q)·T)`.
    ///
    /// # Errors
    ///
    /// Returns a validation error for non-finite rates, pointwise diagnostic input,
    /// or calibrated forwards inconsistent with `r − q` to 1e-10 in log-forward units.
    pub fn new(r: f64, q: f64, surface: LocalVolSurface) -> finstack_quant_core::Result<Self> {
        for (name, value) in [("r (risk-free rate)", r), ("q (dividend yield)", q)] {
            if !value.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "local-volatility {name} must be finite, got {value}"
                )));
            }
        }
        if surface.kind() == crate::volatility::local_vol::LocalVolGridKind::Pointwise {
            return Err(finstack_quant_core::Error::Validation("pointwise Dupire diagnostics cannot be used as a calibrated diffusion; use LocalVolSurface::calibrate".into()));
        }
        surface.validate_carry(r - q)?;
        Ok(Self { r, q, surface })
    }
}

/// Single-factor local-volatility process.
///
/// State: `[spot]`. Factor: one Brownian motion.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_models::monte_carlo::process::local_vol::{LocalVolParams, LocalVolProcess};
/// use finstack_quant_models::monte_carlo::traits::StochasticProcess;
/// use finstack_quant_models::volatility::local_vol::LocalVolSurface;
///
/// // 30% volatility below 100, 20% above, constant in time.
/// let surface = LocalVolSurface::new(vec![1.0], vec![99.0, 101.0], vec![0.30, 0.20])?;
/// let process = LocalVolProcess::new(LocalVolParams::new(0.03, 0.01, surface)?)?;
///
/// let (mut drift, mut diffusion) = ([0.0], [0.0]);
/// process.drift(0.5, &[90.0], &mut drift);
/// process.diffusion(0.5, &[90.0], &mut diffusion).expect("valid diffusion");
/// assert!((drift[0] - 0.02 * 90.0).abs() < 1e-12);
/// assert!((diffusion[0] - 0.30 * 90.0).abs() < 1e-12);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct LocalVolProcess {
    r: f64,
    q: f64,
    surface: Arc<LocalVolSurface>,
}

impl LocalVolProcess {
    /// Create a local-volatility process.
    ///
    /// # Arguments
    ///
    /// * `params` - Rates and the local volatility surface; see
    ///   [`LocalVolParams::new`] for units and conventions.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid rates, incompatible carry, or pointwise input.
    pub fn new(params: LocalVolParams) -> finstack_quant_core::Result<Self> {
        let params = LocalVolParams::new(params.r, params.q, params.surface)?;
        Ok(Self {
            r: params.r,
            q: params.q,
            surface: Arc::new(params.surface),
        })
    }

    /// Risk-neutral drift rate `r − q`.
    pub fn drift_rate(&self) -> f64 {
        self.r - self.q
    }

    /// The local volatility surface `σ_loc(t, S)`.
    pub fn surface(&self) -> &LocalVolSurface {
        &self.surface
    }
}

impl StochasticProcess for LocalVolProcess {
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        super::validate_initial_spots(initial_state)
    }

    fn dim(&self) -> usize {
        1
    }

    fn num_factors(&self) -> usize {
        1
    }

    #[inline]
    fn drift(&self, _t: f64, x: &[f64], out: &mut [f64]) {
        // μ(S) = (r - q) S
        out[0] = self.drift_rate() * x[0];
    }

    #[inline]
    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        if t == 0.0
            && self
                .surface
                .calibration_spot()
                .is_some_and(|spot| x[0].to_bits() != spot.to_bits())
        {
            return Err(finstack_quant_core::Error::Validation(
                "initial spot differs from the local-volatility calibration spot".into(),
            ));
        }
        // σ(t, S) = σ_loc(t, S) S
        out[0] = self.surface.value(t, x[0]) * x[0];
        Ok(())
    }

    fn validate_time_grid(
        &self,
        time_grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        for &knot in self
            .surface
            .tenor_knots()
            .iter()
            .take_while(|t| **t < time_grid.t_max())
        {
            time_grid.get_index(knot).map_err(|_| {
                finstack_quant_core::Error::Validation(format!(
                    "local-volatility simulation grid must include calibrated tenor {knot}"
                ))
            })?;
        }
        Ok(())
    }
}

impl ProcessMetadata for LocalVolProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("LocalVol");
        params.add_param("r", self.r);
        params.add_param("q", self.q);
        params.with_factors(vec!["spot".to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::closed_form::{IvControls, OptionModel, implied_vol};
    use crate::monte_carlo::simulate::{
        PathSimulationSpec, PathSummary, ProcessSpec, SchemeSpec, TimeGridSpec, simulate_paths,
    };
    use crate::volatility::local_vol::test_support::{SKEWED, forwards, linspace};
    use finstack_quant_core::math::stats::OnlineStats;

    const SPOT: f64 = 100.0;
    const RATE: f64 = 0.03;
    const DIV_YIELD: f64 = 0.01;

    fn simulate(
        surface: LocalVolSurface,
        scheme: SchemeSpec,
        expiry: f64,
        num_steps: usize,
        num_paths: usize,
        seed: u64,
    ) -> PathSummary {
        simulate_paths(&PathSimulationSpec {
            process: ProcessSpec::LocalVol(
                LocalVolParams::new(RATE, DIV_YIELD, surface).expect("valid parameters"),
            ),
            scheme,
            initial_state: vec![SPOT],
            time_grid: TimeGridSpec::Uniform { expiry, num_steps },
            num_paths,
            seed,
            antithetic: true,
            fbm: None,
        })
        .expect("local-volatility simulation")
    }

    /// Mean and standard error of an undiscounted option payoff at grid index
    /// `step`, with each antithetic pair counted as one sample.
    fn forward_price(paths: &PathSummary, step: usize, strike: f64, is_call: bool) -> (f64, f64) {
        let stride = paths.times.len();
        let payoff = |path: usize| {
            let spot = paths.values[path * stride + step];
            if is_call {
                (spot - strike).max(0.0)
            } else {
                (strike - spot).max(0.0)
            }
        };
        let mut stats = OnlineStats::new();
        for stream in 0..paths.num_paths {
            stats
                .update(0.5 * (payoff(2 * stream) + payoff(2 * stream + 1)))
                .expect("finite payoff");
        }
        (
            stats.get_mean().expect("finite mean").expect("non-empty"),
            stats
                .get_stderr()
                .expect("finite stderr")
                .expect("at least 2 paths"),
        )
    }

    #[test]
    fn params_reject_non_finite_rates_and_unknown_fields() {
        let surface = || LocalVolSurface::new(vec![1.0], vec![100.0], vec![0.2]).expect("grid");
        assert!(LocalVolParams::new(f64::NAN, 0.0, surface()).is_err());
        assert!(LocalVolParams::new(0.0, f64::INFINITY, surface()).is_err());
        let params = LocalVolParams::new(0.03, 0.01, surface()).expect("valid");
        let json = serde_json::to_string(&params).expect("serialize");
        let restored: LocalVolParams = serde_json::from_str(&json).expect("round trip");
        assert_eq!(restored.surface, params.surface);
        assert!(serde_json::from_str::<LocalVolParams>(&json.replace("\"q\"", "\"qq\"")).is_err());
        let metadata = LocalVolProcess::new(params)
            .expect("valid process")
            .metadata();
        assert_eq!(metadata.factor_names, ["spot"]);
    }

    /// A flat local volatility is geometric Brownian motion, for which the
    /// log-Euler step is the exact transition: the Monte Carlo European price
    /// is unbiased and must sit within sampling error of Black-Scholes.
    #[test]
    fn flat_surface_reprices_black_scholes() {
        let sigma = 0.2;
        let flat = LocalVolSurface::new(vec![0.5, 1.0], vec![50.0, 150.0], vec![sigma; 4])
            .expect("flat grid");
        let expiry = 1.0;
        let paths = simulate(flat, SchemeSpec::Default, expiry, 20, 50_000, 11);
        assert_eq!(paths.factor_names, ["spot"]);
        assert!(paths.values.iter().all(|spot| *spot > 0.0));

        let forward = SPOT * ((RATE - DIV_YIELD) * expiry).exp();
        for strike in [80.0, 100.0, 120.0] {
            let (price, stderr) = forward_price(&paths, 20, strike, true);
            let exact = crate::closed_form::black_call(forward, strike, sigma, expiry);
            assert!(
                (price - exact).abs() < 4.0 * stderr,
                "K={strike}: MC {price} +/- {stderr}, Black {exact}"
            );
        }
    }

    /// Fit every observed premium and independently recover the 15 implied quotes from
    /// Monte Carlo call/put prices on the three expiry dates.
    #[test]
    fn skewed_surface_reprices_its_implied_vols() {
        let expiries = [0.5, 1.0, 1.5];
        let strikes = linspace(80.0, 120.0, 5);
        let carry = RATE - DIV_YIELD;
        let implied = SKEWED.surface(&expiries, &strikes, &forwards(SPOT, carry, &expiries));
        let local = LocalVolSurface::calibrate(
            &implied,
            SPOT,
            &forwards(SPOT, carry, &expiries),
            &expiries.map(|t| (-RATE * t).exp()),
            0.01,
        )
        .expect("arbitrage-free surface extracts");
        let paths = simulate(local, SchemeSpec::Default, 1.5, 150, 100_000, 2024);

        let mut worst_bp: f64 = 0.0;
        for (step, expiry) in [(50, 0.5), (100, 1.0), (150, 1.5)] {
            let forward = SPOT * (carry * expiry).exp();
            for strike in [80.0, 90.0, 100.0, 110.0, 120.0] {
                let is_call = strike >= forward;
                let (price, stderr) = forward_price(&paths, step, strike, is_call);
                let model = OptionModel::Black76 {
                    forward,
                    strike,
                    expiry,
                    is_call,
                };
                let controls = IvControls::new(5.0, 1e-13, 100, 0.0, 1e-9).expect("controls");
                let vol = implied_vol(&model, price, &controls).expect("Monte Carlo price inverts");
                let target = SKEWED.implied_vol((strike / forward).ln(), expiry);
                // Sampling error of the implied vol: price error over vega.
                let bumped =
                    implied_vol(&model, price + stderr, &controls).expect("bumped price inverts");
                let error_bp = (vol - target) * 1e4;
                let stderr_bp = (bumped - vol) * 1e4;
                println!(
                    "T={expiry} K={strike}: MC {vol:.5} target {target:.5} \
                     error {error_bp:+.1}bp (stderr {stderr_bp:.1}bp)"
                );
                worst_bp = worst_bp.max(error_bp.abs());
                assert!(
                    error_bp.abs() < 25.0,
                    "T={expiry} K={strike}: MC implied vol {vol} vs surface {target} \
                     ({error_bp:+.1}bp, stderr {stderr_bp:.1}bp)"
                );
            }
        }
        println!("worst repricing error {worst_bp:.1}bp");
    }

    #[test]
    fn calibrated_skew_evolves_on_hidden_tenor_boundaries() {
        let expiries = [0.5, 1.0, 1.5];
        let forwards = forwards(SPOT, RATE - DIV_YIELD, &expiries);
        let implied = SKEWED.surface(&expiries, &[80.0, 90.0, 100.0, 110.0, 120.0], &forwards);
        let local = LocalVolSurface::calibrate(&implied, SPOT, &forwards, &[1.0; 3], 0.03)
            .expect("calibration");
        assert!(LocalVolParams::new(RATE + 0.01, DIV_YIELD, local.clone()).is_err());
        let spec = |times: Vec<f64>, spot| PathSimulationSpec {
            process: ProcessSpec::LocalVol(
                LocalVolParams::new(RATE, DIV_YIELD, local.clone()).expect("matched carry"),
            ),
            scheme: SchemeSpec::LogEuler,
            initial_state: vec![spot],
            time_grid: TimeGridSpec::Times { times },
            num_paths: 4,
            seed: 813,
            antithetic: true,
            fbm: None,
        };
        assert!(simulate_paths(&spec(vec![0.0, 1.5], SPOT + 1.0)).is_err());
        let coarse = simulate_paths(&spec(vec![0.0, 1.5], SPOT)).expect("internal tenor splitting");
        let split = simulate_paths(&spec(vec![0.0, 0.5, 1.0, 1.5], SPOT)).expect("explicit knots");
        assert_eq!(coarse.times, vec![0.0, 1.5]);
        for (c, s) in coarse
            .values
            .chunks_exact(2)
            .zip(split.values.chunks_exact(4))
        {
            assert_eq!(c[1], s[3]);
        }
    }

    #[test]
    fn euler_scheme_is_accepted_and_others_are_rejected() {
        let surface =
            || LocalVolSurface::new(vec![0.5, 1.0], vec![50.0, 150.0], vec![0.2; 4]).expect("grid");
        let log_euler = simulate(surface(), SchemeSpec::LogEuler, 1.0, 8, 4, 3);
        let default = simulate(surface(), SchemeSpec::Default, 1.0, 8, 4, 3);
        assert_eq!(log_euler, default);
        let euler = simulate(surface(), SchemeSpec::Euler, 1.0, 8, 4, 3);
        assert_ne!(euler.values, default.values);

        let spec = |scheme: SchemeSpec, spot: f64| PathSimulationSpec {
            process: ProcessSpec::LocalVol(
                LocalVolParams::new(RATE, DIV_YIELD, surface()).expect("valid"),
            ),
            scheme,
            initial_state: vec![spot],
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.0,
                num_steps: 8,
            },
            num_paths: 4,
            seed: 3,
            antithetic: false,
            fbm: None,
        };
        let error = simulate_paths(&spec(SchemeSpec::Milstein, SPOT))
            .expect_err("Milstein assumes proportional diffusion")
            .to_string();
        assert!(
            error.contains("scheme 'milstein' is not available for process 'local_vol'"),
            "{error}"
        );
        assert!(simulate_paths(&spec(SchemeSpec::Default, 0.0)).is_err());
        let mut bad_rate = spec(SchemeSpec::Default, SPOT);
        if let ProcessSpec::LocalVol(params) = &mut bad_rate.process {
            params.r = f64::NAN;
        }
        assert!(simulate_paths(&bad_rate).is_err());
    }
}
