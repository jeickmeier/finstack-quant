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
/// // Per-year drift and per-root-year diffusion at spot 90, evaluated by hand.
/// assert!((drift[0] - 1.8).abs() < 1e-12);
/// assert!((diffusion[0] - 27.0).abs() < 1e-12);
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
            .take_while(|t| **t < time_grid.get_t_max())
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
    use crate::monte_carlo::{
        discretization::euler::LogEuler,
        engine::{McEngine, McEngineConfig, McPricingInputs},
        payoff::vanilla::European,
        rng::philox::PhiloxRng,
    };
    use crate::types::OptionType;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::surfaces::{
        VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };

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

    // Gatheral–Jacquier SSVI, sigma_ATM = .20, rho = -.50, eta = .60,
    // phi(theta) = eta / sqrt(theta). Python math, 2% carry, expiry-major.
    const FORWARDS: [f64; 3] = [101.00501670841679, 102.02013400267558, 103.0454533953517];
    const VOLS: [f64; 15] = [
        0.25366238269215174,
        0.22625749595913022,
        0.20214287875801765,
        0.18417332557246094,
        0.1749731540207581,
        0.23952217792146557,
        0.21999622427919158,
        0.20304235256459668,
        0.18949367416327675,
        0.18014667170338636,
        0.2334892712382906,
        0.21755029406224027,
        0.20373689353672958,
        0.1923744528861475,
        0.1837779606073402,
    ];

    fn skewed_surface() -> VolSurface {
        VolSurface::from_grid(
            "SSVI",
            &[0.5, 1.0, 1.5],
            &[80.0, 90.0, 100.0, 110.0, 120.0],
            &VOLS,
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("SSVI grid")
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
        let paths = simulate(flat.clone(), SchemeSpec::Default, expiry, 20, 50_000, 11);
        assert_eq!(paths.factor_names, ["spot"]);
        assert!(paths.values.iter().all(|spot| *spot > 0.0));

        let process =
            LocalVolProcess::new(LocalVolParams::new(RATE, DIV_YIELD, flat).unwrap()).unwrap();
        let engine = McEngine::new(
            McEngineConfig::uniform(50_000, expiry, 20)
                .unwrap()
                .antithetic(true),
        );
        // Undiscounted QuantLib blackFormula calls at 20% volatility and 2% carry.
        for (strike, exact) in [
            (80.0, 22.998248998864366),
            (100.0, 9.096153179328212),
            (120.0, 2.598377580981136),
        ] {
            let estimate = engine
                .price(McPricingInputs {
                    rng: &PhiloxRng::new(11),
                    process: &process,
                    disc: &LogEuler::new(),
                    initial_state: &[SPOT],
                    payoff: &European::new(OptionType::Call, strike, 1.0, 20),
                    currency: Currency::USD,
                    discount_factor: 1.0,
                })
                .expect("priced call")
                .estimate;
            let price = estimate.mean.amount();
            let stderr = estimate.stderr.expect("paired standard error");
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
        let local = LocalVolSurface::calibrate(
            &skewed_surface(),
            SPOT,
            &FORWARDS,
            &[0.9851119396030626, 0.9704455335485082, 0.9559974818331],
            0.01,
        )
        .expect("arbitrage-free surface extracts");
        let process =
            LocalVolProcess::new(LocalVolParams::new(RATE, DIV_YIELD, local).unwrap()).unwrap();
        let controls = IvControls::new(5.0, 1e-13, 100, 0.0, 1e-9).expect("controls");
        // Undiscounted QuantLib blackFormula puts and calls on the quoted grid.
        // The price bands correspond to the 25 bp IV budget, rounded up to mills.
        for ((expiry, steps, forward, quotes), vols) in [
            (
                0.5,
                50,
                FORWARDS[0],
                [
                    (80.0, false, 0.7323136365070262, 0.028),
                    (90.0, false, 2.0989665492201435, 0.052),
                    (100.0, false, 5.237600472299904, 0.071),
                    (110.0, true, 2.112440678247138, 0.061),
                    (120.0, true, 0.5067751211480434, 0.030),
                ],
            ),
            (
                1.0,
                100,
                FORWARDS[1],
                [
                    (80.0, false, 1.7435465136992576, 0.054),
                    (90.0, false, 3.7213822536444203, 0.081),
                    (100.0, false, 7.197391298512371, 0.100),
                    (110.0, true, 4.633681659121999, 0.098),
                    (120.0, true, 1.993012861309692, 0.074),
                ],
            ),
            (
                1.5,
                150,
                FORWARDS[2],
                [
                    (80.0, false, 2.662316301254103, 0.075),
                    (90.0, false, 4.989298023257575, 0.103),
                    (100.0, false, 8.629715002678585, 0.123),
                    (110.0, true, 6.891597825176165, 0.125),
                    (120.0, true, 3.705978832214533, 0.108),
                ],
            ),
        ]
        .into_iter()
        .zip(VOLS.as_chunks::<5>().0)
        {
            let engine = McEngine::new(
                McEngineConfig::uniform(100_000, expiry, steps)
                    .unwrap()
                    .antithetic(true),
            );
            for ((strike, is_call, premium, tolerance), &target) in quotes.into_iter().zip(vols) {
                let estimate = engine
                    .price(McPricingInputs {
                        rng: &PhiloxRng::new(2024),
                        process: &process,
                        disc: &LogEuler::new(),
                        initial_state: &[SPOT],
                        payoff: &European::new(OptionType::from(is_call), strike, 1.0, steps),
                        currency: Currency::USD,
                        discount_factor: 1.0,
                    })
                    .expect("priced option")
                    .estimate;
                let price = estimate.mean.amount();
                assert!(
                    (price - premium).abs() < tolerance,
                    "T={expiry} K={strike}: {price} vs {premium}"
                );
                let model = OptionModel::Black76 {
                    forward,
                    strike,
                    expiry,
                    is_call,
                };
                let vol = implied_vol(&model, price, &controls).expect("Monte Carlo price inverts");
                assert!(
                    (vol - target).abs() < 0.0025,
                    "T={expiry} K={strike}: {vol} vs {target}"
                );
            }
        }
    }

    #[test]
    fn calibrated_skew_evolves_on_hidden_tenor_boundaries() {
        let local = LocalVolSurface::calibrate(&skewed_surface(), SPOT, &FORWARDS, &[1.0; 3], 0.03)
            .expect("calibration");
        assert!(LocalVolParams::new(0.04, DIV_YIELD, local.clone()).is_err());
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
        assert!(simulate_paths(&spec(vec![0.0, 1.5], 101.0)).is_err());
        let coarse = simulate_paths(&spec(vec![0.0, 1.5], SPOT)).expect("internal tenor splitting");
        let split = simulate_paths(&spec(vec![0.0, 0.5, 1.0, 1.5], SPOT)).expect("explicit knots");
        assert_eq!(coarse.times, vec![0.0, 1.5]);
        for (c, s) in coarse
            .values
            .as_chunks::<2>()
            .0
            .iter()
            .zip(split.values.as_chunks::<4>().0)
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
