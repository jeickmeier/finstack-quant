//! Convenience pricer for European-style payoffs under GBM dynamics.
//!
//! This module wraps [`crate::monte_carlo::engine::McEngine`] for the common case of pricing
//! a European payoff under [`crate::monte_carlo::process::gbm::GbmProcess`] with
//! [`crate::monte_carlo::discretization::exact::ExactGbm`]. Use it when you want a compact
//! API and do not need custom process / discretization combinations.

use super::super::engine::{McEngine, McEngineConfig, McPricingInputs};
use super::super::results::MonteCarloResult;
use super::super::traits::Payoff;
use crate::monte_carlo::discretization::exact::ExactGbm;
use crate::monte_carlo::payoff::vanilla::European;
use crate::monte_carlo::process::gbm::GbmProcess;
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::simulate::TimeGridSpec;
use crate::types::OptionMarketParams;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::time_grid::TimeGrid;

/// Compact GBM-only pricer for European-style contracts.
///
/// The pricer always uses exact GBM transitions and delegates the simulation
/// loop to [`crate::monte_carlo::engine::McEngine`]. Its simulation vocabulary is
/// deliberately a subset of [`McEngineConfig`] (`num_paths`, `seed`,
/// `use_parallel`, `antithetic`) carried inline rather than through a separate config
/// struct, so there is one obvious way to describe a European run.
#[derive(Debug, Clone)]
pub struct EuropeanPricer {
    num_paths: usize,
    seed: u64,
    use_parallel: bool,
    antithetic: bool,
    capture: Option<crate::capture::PathRequest>,
}

impl EuropeanPricer {
    /// Create a fixed-budget Philox pricer with exact GBM transitions.
    ///
    /// # Arguments
    ///
    /// * `num_paths` - Independent estimators in `2..=10_000_000`, counting each pair once.
    /// * `seed` - Root Philox stream key, including zero.
    /// * `use_parallel` - Execute ordered chunks on native threads. WASM requires false.
    /// * `antithetic` - Average one ordinary and one reflected leg per estimator.
    ///
    /// # Errors
    ///
    /// Returns a validation error for unsupported execution or estimator counts.
    pub fn new(num_paths: usize, seed: u64, use_parallel: bool, antithetic: bool) -> Result<Self> {
        crate::monte_carlo::convenience::validate_estimator_count(num_paths)?;
        if cfg!(target_arch = "wasm32") && use_parallel {
            return Err(finstack_quant_core::Error::Validation(
                "parallel execution is unavailable on WASM".into(),
            ));
        }
        Ok(Self {
            num_paths,
            seed,
            use_parallel,
            antithetic,
            capture: None,
        })
    }

    /// Whether one estimator averages two reflected trajectories.
    pub fn antithetic(&self) -> bool {
        self.antithetic
    }

    /// Retain selected physical paths from each valuation.
    ///
    /// # Arguments
    ///
    /// * `request` - Selection and payload settings, independent of the pricing seed.
    #[must_use]
    pub fn with_capture(mut self, request: crate::capture::PathRequest) -> Self {
        self.capture = Some(request);
        self
    }

    /// Requested number of Monte Carlo paths.
    pub fn num_paths(&self) -> usize {
        self.num_paths
    }

    /// Root RNG seed for deterministic replay.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Whether parallel execution was requested.
    pub fn use_parallel(&self) -> bool {
        self.use_parallel
    }

    /// Price a European-style payoff under GBM.
    ///
    /// # Arguments
    ///
    /// * `process` - GBM process supplying the risk-neutral drift and volatility.
    /// * `initial_spot` - Spot level at time `0`.
    /// * `time_grid` - Simulation grid from `0` to maturity (in years), for
    ///   example [`TimeGrid::uniform`]`(maturity, num_steps)`.
    /// * `payoff` - European-style payoff evaluated at
    ///   `maturity_step = time_grid.get_num_steps()`.
    /// * `currency` - Currency for the returned estimate.
    /// * `discount_factor` - Present-value multiplier for the payoff horizon.
    ///   Build it with
    ///   [`finstack_quant_core::cashflow::flat_discount_factor`] when working
    ///   from a flat continuously compounded rate and a year fraction.
    ///
    /// # Returns
    ///
    /// A discounted Monte Carlo estimate in `currency`, run metadata and requested path diagnostics.
    ///
    /// # Errors
    ///
    /// Returns an error when the underlying engine rejects the runtime
    /// configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::math::time_grid::TimeGrid;
    /// use finstack_quant_models::monte_carlo::payoff::vanilla::European;
    /// use finstack_quant_models::types::OptionType;
    /// use finstack_quant_models::monte_carlo::pricer::european::EuropeanPricer;
    /// use finstack_quant_models::monte_carlo::process::gbm::GbmProcess;
    ///
    /// let pricer = EuropeanPricer::new(25_000, 19, false, false)
    ///     .expect("positive path count");
    /// let process = finstack_quant_models::monte_carlo::process::gbm::GbmParams::new(0.03, 0.01, 0.20).map(GbmProcess::new).unwrap();
    /// let payoff = European::new(OptionType::Call, 100.0, 1.0, 252).expect("valid payoff");
    /// let discount_factor = 0.9704455335485082;
    ///
    /// let grid = TimeGrid::uniform(1.0, 252).expect("valid grid");
    /// let result = pricer
    ///     .price(&process, 100.0, grid, &payoff, Currency::USD, discount_factor)
    ///     .expect("pricing should succeed");
    ///
    /// // Independent Philox4x32-10 and log-GBM path average, allowing binary64 roundoff.
    /// assert!((result.estimate.mean.amount() - 8.811515247896688).abs() < 1e-10);
    /// ```
    pub fn price<P>(
        &self,
        process: &GbmProcess,
        initial_spot: f64,
        time_grid: TimeGrid,
        payoff: &P,
        currency: Currency,
        discount_factor: f64,
    ) -> Result<MonteCarloResult>
    where
        P: Payoff,
    {
        let mut engine_config = McEngineConfig::new(
            self.num_paths,
            time_grid,
            self.use_parallel,
            self.antithetic,
        );
        engine_config.seed = Some(self.seed);
        engine_config.capture = self.capture;
        let engine = McEngine::new(engine_config.with_process(process));

        let rng = PhiloxRng::with_stream(self.seed, 0);
        let disc = ExactGbm::new();
        let initial_state = [initial_spot];

        engine.price(McPricingInputs {
            rng: &rng,
            process,
            disc: &disc,
            initial_state: &initial_state,
            payoff,
            currency,
            discount_factor,
        })
    }

    /// Price a European option under risk-neutral GBM with flat continuous
    /// discounting `exp(-rT)`.
    ///
    /// # Arguments
    ///
    /// * `params` - Call/put direction, spot at time `0`, strike in spot units,
    ///   continuously compounded decimal annual rate and dividend yield,
    ///   nonnegative annual decimal volatility and positive expiry in years.
    /// * `time_grid` - Explicit uniform or strictly increasing grid of model
    ///   years from zero to the exact expiry. A single step is sufficient for
    ///   this terminal payoff. Zero volatility gives deterministic carry.
    /// * `currency` - ISO currency of the unit payoff and estimate.
    ///
    /// # Errors
    ///
    /// Returns an error when the market or grid fails validation,
    /// GBM parameters fail validation, the grid is invalid, or the
    /// underlying engine rejects the run.
    pub fn price_gbm(
        &self,
        params: &OptionMarketParams,
        time_grid: &TimeGridSpec,
        currency: Currency,
    ) -> Result<MonteCarloResult> {
        params.validate()?;
        let process = crate::monte_carlo::process::gbm::GbmParams::new(
            params.rate,
            params.dividend_yield,
            params.volatility,
        )
        .map(GbmProcess::new)?;
        let discount_factor = finstack_quant_core::cashflow::flat_discount_factor(
            params.rate,
            params.time_to_expiry,
        )?;
        let grid = crate::monte_carlo::convenience::pricing_grid(
            time_grid,
            params.time_to_expiry,
            self.num_paths,
            self.antithetic,
            1,
            0,
        )?;
        let payoff = European::new(params.option_type, params.strike, 1.0, grid.get_num_steps())?;
        let mut result = self.price(
            &process,
            params.spot,
            grid,
            &payoff,
            currency,
            discount_factor,
        )?;
        result.replay = crate::monte_carlo::results::PricingReplay::ExactGbmEuropean {
            market: params.clone(),
        };
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::payoff::vanilla::European;
    use crate::monte_carlo::process::gbm::GbmParams;
    use crate::types::OptionType;

    #[test]
    fn gbm_checks_market_and_grid_before_simulation() {
        let market = OptionMarketParams {
            spot: 110.0,
            strike: 100.0,
            rate: 0.0,
            dividend_yield: 0.0,
            volatility: 0.0,
            time_to_expiry: 1.0,
            option_type: OptionType::Call,
        };
        let pricer = EuropeanPricer::new(12, 42, true, false).unwrap();
        let grid = TimeGridSpec::Times {
            times: vec![0.0, 0.3, 1.0],
        };
        let price = pricer.price_gbm(&market, &grid, Currency::USD).unwrap();
        assert_eq!(price.estimate.mean.amount(), 10.0);
        assert_eq!(price.estimate.stderr, Some(0.0));
        let wire = serde_json::to_value(&price).unwrap();
        assert_eq!(wire["replay"]["type"], "exact_gbm_european");
        assert_eq!(
            wire["replay"]["market"],
            serde_json::to_value(&market).unwrap()
        );
        let restored: MonteCarloResult = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(price.replay, restored.replay);
        for (key, invalid) in [
            ("/replay/market/time_to_expiry", serde_json::json!(2.0)),
            ("/replay/market/volatility", serde_json::json!(-1.0)),
            ("/run/seed", serde_json::Value::Null),
        ] {
            let mut malformed = wire.clone();
            *malformed.pointer_mut(key).unwrap() = invalid;
            assert!(serde_json::from_value::<MonteCarloResult>(malformed).is_err());
        }
        for invalid in [
            OptionMarketParams {
                spot: -1.0,
                ..market
            },
            OptionMarketParams {
                strike: 0.0,
                ..market
            },
            OptionMarketParams {
                volatility: -0.1,
                ..market
            },
            OptionMarketParams {
                time_to_expiry: 1.5,
                ..market
            },
        ] {
            assert!(pricer.price_gbm(&invalid, &grid, Currency::USD).is_err());
        }
        for steps in [0, usize::MAX, 100_000_000] {
            assert!(
                pricer
                    .price_gbm(
                        &market,
                        &TimeGridSpec::Uniform {
                            expiry: 1.0,
                            num_steps: steps
                        },
                        Currency::USD
                    )
                    .is_err()
            );
        }
    }

    fn grid(t_max: f64, num_steps: usize) -> TimeGrid {
        TimeGrid::uniform(t_max, num_steps).expect("valid grid")
    }

    #[test]
    fn european_pricer_requires_two_independent_estimators() {
        for num_paths in [0, 1] {
            assert!(EuropeanPricer::new(num_paths, 42, true, false).is_err());
        }
        let pricer = EuropeanPricer::new(2, 42, false, false).expect("two independent estimators");
        let gbm = GbmProcess::new(GbmParams::new(0.05, 0.0, 0.2).unwrap());
        let call = European::new(OptionType::Call, 100.0, 1.0, 1).expect("valid payoff");
        let result = pricer
            .price(&gbm, 100.0, grid(1.0, 1), &call, Currency::USD, 0.95)
            .expect("minimum-size estimate");
        assert_eq!(result.estimate.num_paths, 2);
        assert_eq!(
            result.replay,
            crate::monte_carlo::results::PricingReplay::Unavailable
        );
        assert!(result.estimate.stderr.expect("standard error").is_finite());
        assert!(
            result
                .estimate
                .ci_95
                .expect("confidence interval")
                .0
                .amount()
                .is_finite()
        );
        assert!(
            result
                .estimate
                .ci_95
                .expect("confidence interval")
                .1
                .amount()
                .is_finite()
        );
    }

    #[test]
    fn gbm_price_records_selected_discounted_values_and_grid() {
        let process = GbmProcess::new(GbmParams::new(0.03, 0.0, 0.2).unwrap());
        let call = European::new(OptionType::Call, 80.0, 1.0, 2).expect("valid payoff");
        let pricer = EuropeanPricer::new(14, 12, true, false).unwrap();
        let grid = TimeGrid::from_times(vec![0., 0.13, 1.]).unwrap();
        let plain = pricer
            .price(&process, 100., grid.clone(), &call, Currency::USD, 0.95)
            .unwrap();
        let result = pricer
            .with_capture(crate::capture::PathRequest::sample(3, 7).with_payoffs())
            .price(&process, 100., grid.clone(), &call, Currency::USD, 0.95)
            .unwrap();
        assert_eq!(plain.estimate, result.estimate);
        let data = result.capture.unwrap().paths.unwrap();
        assert_eq!(data.paths.len(), 3);
        assert_eq!(data.run.unwrap().seed, Some(12));
        // Independent NumPy GBM on the irregular grid with Philox4x32-10
        // seed 12. Compare spot, expiry cash and PV to binary64 roundoff.
        assert!((plain.estimate.mean.amount() - 20.979531878172086).abs() < 1e-12);
        assert!((plain.estimate.stderr.unwrap() - 4.183295413399131).abs() < 1e-12);
        let expected = [
            (
                0,
                124.74347877838971,
                44.743478778389715,
                42.506304839470225,
            ),
            (4, 87.03012379643216, 7.030123796432164, 6.678617606610556),
            (7, 88.91587846939674, 8.915878469396745, 8.470084545926907),
        ];
        for (path, (id, spot, cash, pv)) in data.paths.into_iter().zip(expected) {
            assert_eq!(path.path_id, id);
            assert_eq!(path.times, grid.get_times());
            assert_eq!(path.states.first(), Some(&100.));
            assert_eq!(path.payoffs[2], path.settlement.map(|v| v.amount()));
            assert!((path.states[2] - spot).abs() < 1e-12);
            assert!((path.settlement.unwrap().amount() - cash).abs() < 1e-12);
            assert!((path.pv - pv).abs() < 1e-12);
        }
    }

    #[test]
    fn gbm_capture_reconciles_each_settlement_before_export_and_on_restore() {
        use crate::capture::{PathDataset, PathRequest};
        use finstack_quant_core::money::Money;

        let process = GbmProcess::new(GbmParams::new(0.03, 0., 0.2).unwrap());
        let call = European::new(OptionType::Call, 40., 1., 2).expect("valid payoff");
        let price = |request, df| {
            EuropeanPricer::new(8, 12, false, false)
                .unwrap()
                .with_capture(request)
                .price(&process, 100., grid(1., 2), &call, Currency::USD, df)
        };
        let full = PathRequest::all().with_payoffs();
        let scalar = PathRequest {
            states: false,
            events: false,
            cashflows: false,
            ..PathRequest::all()
        };
        // MC-01 rejects zero discount even for a fully retained run.
        assert!(price(full, 0.).is_err());
        for df in [0.95, 1., 1.02] {
            let result = price(full, df).unwrap();
            assert!(result.capture.as_ref().unwrap().paths.is_some());
            let wire = serde_json::to_string(&result).unwrap();
            serde_json::from_str::<MonteCarloResult>(&wire).unwrap();
        }
        let reject = |request, mutate: fn(&mut PathDataset)| {
            let mut result = price(request, 0.95).unwrap();
            let data = result.capture.as_mut().unwrap().paths.as_mut().unwrap();
            mutate(data);
            assert!(data.validate().is_err());
            assert!(serde_json::to_value(&*data).is_err());
            assert!(serde_json::to_value(&result).is_err());
        };
        for request in [scalar, full] {
            reject(request, |data| {
                let [a, b, ..] = &mut data.paths[..] else {
                    unreachable!()
                };
                assert_ne!(a.pv, b.pv);
                std::mem::swap(&mut a.pv, &mut b.pv);
            });
            let mut wire = serde_json::to_value(price(request, 0.95).unwrap()).unwrap();
            let data = &mut wire["capture"]["paths"];
            let first = data["paths"][0]["pv"].take();
            data["paths"][0]["pv"] = data["paths"][1]["pv"].take();
            data["paths"][1]["pv"] = first;
            assert!(serde_json::from_value::<PathDataset>(data.clone()).is_err());
            assert!(serde_json::from_value::<MonteCarloResult>(wire).is_err());
        }
        reject(full, |data| data.paths[0].settlement = None);
        reject(scalar, |data| {
            data.paths[0].settlement = Some(Money::zero(Currency::EUR));
        });
        reject(full, |data| {
            data.paths[0].cashflows[0].amount = Money::zero(Currency::USD);
        });
        reject(full, |data| {
            data.paths[0].cashflows[0].discount_factor = Some(0.8)
        });
        reject(full, |data| {
            data.parameters.remove("settlement_discount_factor");
        });
    }

    #[test]
    fn test_european_pricer_basic() {
        let pricer = EuropeanPricer::new(1000, 42, false, false).expect("positive path count");

        let gbm = GbmProcess::new(GbmParams::new(0.05, 0.0, 0.2).unwrap());
        let call = European::new(OptionType::Call, 100.0, 1.0, 10).expect("valid payoff");

        let result = pricer
            .price(&gbm, 100.0, grid(1.0, 10), &call, Currency::USD, 0.95)
            .expect("should succeed");

        // Independent NumPy Philox4x32-10 sample with exact GBM increments.
        // Tolerance covers binary64 transcendentals and reduction order.
        assert!((result.estimate.mean.amount() - 10.221966857895925).abs() < 1e-10);
        assert!((result.estimate.stderr.unwrap() - 0.4464999688010781).abs() < 1e-12);
        assert_eq!(result.estimate.num_paths, 1000);
    }

    #[test]
    fn test_european_pricer_atm_call() {
        let pricer = EuropeanPricer::new(10000, 42, false, false).expect("positive path count");

        let gbm = GbmProcess::new(GbmParams::new(0.05, 0.02, 0.2).unwrap());
        let call = European::new(OptionType::Call, 100.0, 1.0, 252).expect("valid payoff");

        let result = pricer
            .price(&gbm, 100.0, grid(1.0, 252), &call, Currency::USD, 1.0)
            .expect("should succeed");

        // Independent NumPy Philox4x32-10 sample with exact GBM increments.
        // Tolerance covers binary64 transcendentals and reduction order.
        assert!((result.estimate.mean.amount() - 9.543904293843852).abs() < 1e-10);
        assert!((result.estimate.stderr.unwrap() - 0.14511883442802273).abs() < 1e-12);
    }

    #[test]
    fn test_european_pricer_deep_itm() {
        let pricer = EuropeanPricer::new(10000, 42, false, false).expect("positive path count");

        let gbm = GbmProcess::new(GbmParams::new(0.0, 0.0, 0.01).unwrap());
        let call = European::new(OptionType::Call, 50.0, 1.0, 100).expect("valid payoff");

        let result = pricer
            .price(&gbm, 100.0, grid(1.0, 100), &call, Currency::USD, 1.0)
            .expect("should succeed");

        // Independent NumPy Philox4x32-10 sample with exact GBM increments.
        // Tolerance covers binary64 transcendentals and reduction order.
        assert!((result.estimate.mean.amount() - 49.981300017734725).abs() < 1e-10);
        assert!((result.estimate.stderr.unwrap() - 0.010004321886655999).abs() < 1e-12);
        assert!((result.estimate.mean.amount() - 50.0).abs() < 5.0);
    }

    #[test]
    fn test_philox_exact_gbm_european_prices_match_black_scholes() {
        struct Case {
            name: &'static str,
            expected: f64,
            seeded_stderr: f64,
            is_call: bool,
            spot: f64,
            strike: f64,
            rate: f64,
            div_yield: f64,
            vol: f64,
            expiry: f64,
        }

        let cases = [
            Case {
                name: "atm_call_with_dividend",
                expected: 9.227005508154036,
                seeded_stderr: 0.0622513417515096,
                is_call: true,
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                div_yield: 0.02,
                vol: 0.20,
                expiry: 1.0,
            },
            Case {
                name: "atm_put_with_dividend",
                expected: 6.3300806275499255,
                seeded_stderr: 0.04098825512318496,
                is_call: false,
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                div_yield: 0.02,
                vol: 0.20,
                expiry: 1.0,
            },
            Case {
                name: "short_dated_otm_call",
                expected: 0.4185954246224117,
                seeded_stderr: 0.010301861791747063,
                is_call: true,
                spot: 80.0,
                strike: 100.0,
                rate: 0.01,
                div_yield: 0.0,
                vol: 0.30,
                expiry: 0.25,
            },
            Case {
                name: "long_dated_itm_put",
                expected: 27.71022661847274,
                seeded_stderr: 0.10838224940690311,
                is_call: false,
                spot: 80.0,
                strike: 100.0,
                rate: 0.03,
                div_yield: 0.01,
                vol: 0.35,
                expiry: 3.0,
            },
        ];

        let pricer = EuropeanPricer::new(50_000, 42, false, false).expect("positive path count");

        for case in cases {
            let option_type = crate::types::OptionType::from(case.is_call);
            let result = pricer
                .price_gbm(
                    &OptionMarketParams {
                        option_type,
                        spot: case.spot,
                        strike: case.strike,
                        rate: case.rate,
                        dividend_yield: case.div_yield,
                        volatility: case.vol,
                        time_to_expiry: case.expiry,
                    },
                    &TimeGridSpec::Uniform {
                        expiry: case.expiry,
                        num_steps: 1,
                    },
                    Currency::USD,
                )
                .expect("pricing should succeed");
            // Independent Black-Scholes values use Python NormalDist. The
            // NumPy sample SE uses Random123 Philox4x32-10 and Box-Muller.
            // Six sampling errors cover MC noise, 1e-12 covers reduction roundoff.
            let expected = case.expected;
            assert!(
                (result.estimate.stderr.expect("standard error") - case.seeded_stderr).abs()
                    < 1e-12
            );
            assert!(
                result.estimate.stderr.expect("standard error").is_finite()
                    && result.estimate.stderr.expect("standard error") > 0.0,
                "{}: expected a finite positive standard error, got {}",
                case.name,
                result.estimate.stderr.expect("standard error")
            );
            let error = (result.estimate.mean.amount() - expected).abs();
            let tolerance = 6.0 * result.estimate.stderr.expect("standard error");
            assert!(
                error <= tolerance,
                "{}: MC={} BS={} error={} exceeds 6*stderr={}",
                case.name,
                result.estimate.mean.amount(),
                expected,
                error,
                tolerance
            );
        }
    }
}
