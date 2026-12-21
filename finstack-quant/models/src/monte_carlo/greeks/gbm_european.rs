//! Unit European cash payoffs on the exact two-node GBM grid.

use crate::monte_carlo::convenience::check_pricing_work;
use crate::monte_carlo::discretization::exact::ExactGbm;
use crate::monte_carlo::engine::{McEngine, McEngineConfig};
use crate::monte_carlo::greeks::finite_diff::{
    FiniteDiffEstimate, FiniteDiffInputs, finite_diff_delta_from_inputs,
    finite_diff_gamma_from_inputs,
};
use crate::monte_carlo::payoff::vanilla::European;
use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use crate::types::{OptionMarketParams, OptionType, invalid_input};
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::flat_discount_factor;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::time_grid::TimeGrid;

/// Explicit market, contract and fixed-sample controls for one exact GBM step.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GbmEuropeanFdSpec {
    /// Positive initial spot in payoff price units.
    pub spot: f64,
    /// Positive exercise price in the same units as spot.
    pub strike: f64,
    /// Continuously compounded risk-free rate as a signed annual decimal.
    pub rate: f64,
    /// Continuous dividend yield as a signed annual decimal.
    pub dividend_yield: f64,
    /// Annualized GBM volatility as a nonnegative decimal.
    pub volatility: f64,
    /// Positive expiry in years.
    pub time_to_expiry: f64,
    /// Count of independent Philox groups, from two through ten million.
    pub num_paths: usize,
    /// Exact Philox key, transported as an unsigned decimal string.
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub seed: u64,
    /// Relative spot fraction strictly between zero and one.
    pub bump_fraction: f64,
    /// Direction of the unit cash-settled payoff.
    pub option_type: OptionType,
    /// Present-value currency for all scenarios.
    pub currency: Currency,
    /// Average two reflected leg stencils per independent observation.
    pub antithetic: bool,
    /// Request native parallel execution. Must be false on WebAssembly.
    pub use_parallel: bool,
}

/// Estimate the finite endpoint secant in PV currency per unit of spot.
///
/// # Arguments
///
/// * `spec` - Unit European payoff, annual GBM inputs, explicit relative bump,
///   currency and fixed group controls. Zero volatility is deterministic.
///
/// # Errors
///
/// Rejects invalid market inputs, stencils, run budgets or path arithmetic.
pub fn finite_diff_delta(spec: GbmEuropeanFdSpec) -> Result<FiniteDiffEstimate> {
    run_gbm_fd(spec, finite_diff_delta_from_inputs)
}

/// Estimate the quadratic interpolant's curvature in PV currency per spot squared.
///
/// # Arguments
///
/// * `spec` - Unit European payoff, annual GBM inputs, explicit relative bump,
///   currency and fixed group controls. Zero volatility is deterministic.
///
/// # Errors
///
/// Rejects invalid market inputs, stencils, run budgets or path arithmetic.
pub fn finite_diff_gamma(spec: GbmEuropeanFdSpec) -> Result<FiniteDiffEstimate> {
    run_gbm_fd(spec, finite_diff_gamma_from_inputs)
}

type GbmInputs<'a> = FiniteDiffInputs<'a, GbmProcess, ExactGbm, European>;

fn run_gbm_fd(
    spec: GbmEuropeanFdSpec,
    estimate: fn(&GbmInputs<'_>, f64, f64) -> Result<FiniteDiffEstimate>,
) -> Result<FiniteDiffEstimate> {
    OptionMarketParams {
        spot: spec.spot,
        strike: spec.strike,
        rate: spec.rate,
        dividend_yield: spec.dividend_yield,
        volatility: spec.volatility,
        time_to_expiry: spec.time_to_expiry,
        option_type: spec.option_type,
    }
    .validate_allow_zero_vol()?;
    if spec.time_to_expiry <= 0.0 || !(spec.rate - spec.dividend_yield).is_finite() {
        return Err(invalid_input(
            "GBM requires positive expiry and finite net carry",
        ));
    }
    check_pricing_work(spec.num_paths, 1, spec.antithetic, 1, false, 0)?;
    let discount_factor = flat_discount_factor(spec.rate, spec.time_to_expiry)?;
    let gbm = GbmProcess::new(GbmParams::new(
        spec.rate,
        spec.dividend_yield,
        spec.volatility,
    )?);
    let engine = McEngine::new(
        McEngineConfig::new(spec.num_paths, TimeGrid::uniform(spec.time_to_expiry, 1)?)
            .parallel(spec.use_parallel)
            .antithetic(spec.antithetic),
    );
    let inputs = FiniteDiffInputs {
        engine: &engine,
        seed: spec.seed,
        process: &gbm,
        disc: &ExactGbm::new(),
        payoff: &European::new(spec.option_type, spec.strike, 1.0, 1),
        currency: spec.currency,
        discount_factor,
    };
    estimate(&inputs, spec.spot, spec.bump_fraction)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atm_spec() -> GbmEuropeanFdSpec {
        GbmEuropeanFdSpec {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            dividend_yield: 0.0,
            volatility: 0.2,
            time_to_expiry: 1.0,
            num_paths: 2_000,
            seed: 42,
            antithetic: true,
            use_parallel: false,
            bump_fraction: 0.01,
            option_type: OptionType::Call,
            currency: Currency::USD,
        }
    }

    #[test]
    fn finite_diff_delta_gbm_atm_call_is_between_zero_and_one() {
        let est = finite_diff_delta(atm_spec()).expect("delta should succeed");
        assert!(est.mean > 0.0 && est.mean < 1.0, "delta={}", est.mean);
        assert!(est.stderr.is_finite() && est.stderr >= 0.0);
        assert_eq!(est.num_paths, 2_000);
        assert!(est.ci_95.0 <= est.mean && est.mean <= est.ci_95.1);
    }

    // Independent Black-Scholes spot Greeks from the standard normal
    // distribution (Python NormalDist), with the original MC error bounds.
    fn crn_spec(spot: f64, strike: f64, option_type: OptionType) -> GbmEuropeanFdSpec {
        GbmEuropeanFdSpec {
            spot,
            strike,
            num_paths: 8_000,
            seed: 7,
            option_type,
            ..atm_spec()
        }
    }

    #[test]
    fn finite_diff_delta_gbm_matches_black_scholes_atm_and_25d() {
        let (atm_spot, atm_strike) = (100.0, 100.0);
        let est =
            finite_diff_delta(crn_spec(atm_spot, atm_strike, OptionType::Call)).expect("atm delta");
        let bs_delta = 0.636830651175619;
        let tol = (4.0 * est.stderr).max(0.03);
        assert!(
            (est.mean - bs_delta).abs() < tol,
            "ATM call delta {} vs BS {bs_delta} (stderr={}, tol={tol})",
            est.mean,
            est.stderr
        );

        let otm_strike = 120.0;
        let est_25 =
            finite_diff_delta(crn_spec(atm_spot, otm_strike, OptionType::Call)).expect("otm delta");
        let bs_delta_25 = 0.2871916379051271;
        let tol_25 = (4.0 * est_25.stderr).max(0.03);
        assert!(
            (est_25.mean - bs_delta_25).abs() < tol_25,
            "OTM call delta {} vs BS {bs_delta_25} (stderr={}, tol={tol_25})",
            est_25.mean,
            est_25.stderr
        );
    }

    #[test]
    fn finite_diff_gamma_gbm_matches_black_scholes_atm() {
        let spec = crn_spec(100.0, 100.0, OptionType::Call);
        let est = finite_diff_gamma(spec).expect("atm gamma");
        let bs_gamma = 0.018762017345846895;
        let tol = (4.0 * est.stderr).max(0.01);
        assert!(
            (est.mean - bs_gamma).abs() < tol,
            "ATM call gamma {} vs BS {bs_gamma} (stderr={}, tol={tol})",
            est.mean,
            est.stderr
        );
    }

    /// Reference values use the Philox integer specification and the closed-form
    /// GBM terminal spot on each antithetic path. The central payoff difference
    /// and its sample standard error are computed over the resulting path payoffs.
    #[test]
    fn paired_finite_diff_greeks_match_seeded_terminal_payoffs() {
        let put = || crn_spec(100.0, 110.0, OptionType::Put);
        for (estimate, mean, stderr) in [
            (
                finite_diff_delta(put()),
                -0.5457244775663593,
                0.002747080461811759,
            ),
            (
                finite_diff_gamma(put()),
                0.0190969375680929,
                0.0008769435975753434,
            ),
        ] {
            let estimate = estimate.expect("paired finite differences");
            // Allow the final rounding difference between exact stored cash
            // contrasts and the independent binary64 terminal reference.
            assert!(
                (estimate.mean - mean).abs() <= 2e-15,
                "mean {} vs {mean}",
                estimate.mean
            );
            assert!(
                (estimate.stderr - stderr).abs() <= 2e-15,
                "stderr {} vs {stderr}",
                estimate.stderr
            );
        }
    }

    // MC25 integrates the two reflected terminal payoffs against one
    // standard normal at the actual nodes 99, 100 and 101. This checks the
    // finite target and paired group dispersion independently of local Greeks.
    #[test]
    fn paired_gbm_matches_integrated_finite_target_and_group_dispersion() {
        let spec = GbmEuropeanFdSpec {
            dividend_yield: 0.02,
            num_paths: 16_000,
            ..atm_spec()
        };
        for (estimate, target, group_sd, sd_tolerance) in [
            (
                finite_diff_delta(spec.clone()).unwrap(),
                0.586780115041,
                0.08846568,
                0.005,
            ),
            (
                finite_diff_gamma(spec).unwrap(),
                0.018947785514,
                0.07516269,
                0.006,
            ),
        ] {
            assert!((estimate.mean - target).abs() < 5.0 * estimate.stderr);
            assert!((estimate.std_dev - group_sd).abs() < sd_tolerance);
        }
    }

    #[test]
    fn finite_diff_put_delta_is_negative() {
        let est = finite_diff_delta(crn_spec(100.0, 100.0, OptionType::Put)).expect("put delta");
        assert!(est.mean < 0.0 && est.mean > -1.0, "put delta={}", est.mean);
    }

    #[test]
    fn represented_widths_and_complete_work_are_reported() {
        let spec = GbmEuropeanFdSpec {
            spot: 4_503_599_627_370_496.0,
            strike: 1.0,
            rate: 0.0,
            volatility: 0.0,
            bump_fraction: 1.3877787807814457e-16,
            num_paths: 3,
            seed: u64::MAX,
            ..atm_spec()
        };
        let delta = finite_diff_delta(spec.clone()).unwrap();
        let gamma = finite_diff_gamma(spec).unwrap();
        assert_eq!((delta.down_width, delta.up_width), (0.5, 1.0));
        assert_eq!((delta.mean, gamma.mean), (1.0, 0.0));
        assert_eq!(delta.grid, [0.0, 1.0]);
        assert_eq!(delta.ci_95, (1.0, 1.0));
        assert_eq!(gamma.ci_95, (0.0, 0.0));
        // Without volatility every spot node prices identically on every
        // path, so separate draws would add no error either.
        assert_eq!(
            (delta.independent_stderr, gamma.independent_stderr),
            (0.0, 0.0)
        );
        assert_eq!((delta.num_paths, delta.num_simulated_paths), (3, 6));
        assert_eq!((delta.num_valuations, gamma.num_valuations), (12, 18));
        let mut wire = serde_json::to_value(&gamma).unwrap();
        assert_eq!(
            serde_json::from_value::<FiniteDiffEstimate>(wire.clone()).unwrap(),
            gamma
        );
        wire["num_valuations"] = serde_json::json!(6);
        assert!(serde_json::from_value::<FiniteDiffEstimate>(wire).is_err());
    }

    #[test]
    fn zero_volatility_strike_kink_retains_finite_bump_dependence() {
        for (bump_fraction, expected) in [(0.01, 1.0), (0.005, 2.0)] {
            let spec = GbmEuropeanFdSpec {
                volatility: 0.0,
                rate: 0.0,
                bump_fraction,
                num_paths: 2,
                antithetic: false,
                ..atm_spec()
            };
            let delta = finite_diff_delta(spec.clone()).unwrap();
            let gamma = finite_diff_gamma(spec).unwrap();
            assert_eq!(delta.ci_95, (0.5, 0.5));
            assert_eq!(gamma.ci_95, (expected, expected));
            assert_eq!(gamma.num_valuations, 6);
        }
    }

    #[test]
    fn rejects_collapsed_stencil_invalid_market_and_unbounded_work() {
        for spec in [
            GbmEuropeanFdSpec {
                spot: 1e9,
                bump_fraction: 1e-18,
                ..atm_spec()
            },
            GbmEuropeanFdSpec {
                bump_fraction: 1.0,
                ..atm_spec()
            },
            GbmEuropeanFdSpec {
                strike: f64::NAN,
                ..atm_spec()
            },
            GbmEuropeanFdSpec {
                strike: 0.0,
                ..atm_spec()
            },
            GbmEuropeanFdSpec {
                volatility: -0.01,
                ..atm_spec()
            },
            GbmEuropeanFdSpec {
                time_to_expiry: 0.0,
                ..atm_spec()
            },
            GbmEuropeanFdSpec {
                num_paths: usize::MAX,
                ..atm_spec()
            },
        ] {
            assert!(finite_diff_gamma(spec).is_err());
        }
    }

    #[test]
    fn failed_work_or_uncertainty_checks_cannot_be_bypassed_on_the_wire() {
        use serde::Deserialize;
        let mut result = finite_diff_delta(GbmEuropeanFdSpec {
            num_paths: 3,
            ..atm_spec()
        })
        .unwrap();
        assert!(result.stderr > 0.);
        let valid = serde_json::to_value(&result).unwrap();
        for (field, replacement) in [
            ("num_valuations", serde_json::json!(1)),
            ("independent_stderr", serde_json::json!(-1.0)),
            ("std_dev", serde_json::json!(0.37119038407985977)),
            (
                "ci_95",
                serde_json::json!([-41.34905713150283, 42.65094286849717]),
            ),
        ] {
            let mut malformed = valid.clone();
            malformed[field] = replacement;
            assert!(
                FiniteDiffEstimate::deserialize(malformed).is_err(),
                "{field}"
            );
        }
        result.num_valuations = 1;
        assert!(serde_json::to_string(&result).is_err());
    }

    #[test]
    fn interval_uses_student_t_on_independent_groups() {
        let delta = finite_diff_delta(GbmEuropeanFdSpec {
            num_paths: 3,
            ..atm_spec()
        })
        .unwrap();
        // Independent three-pair Philox worksheet with the two-degree
        // Student interval. Allow 1e-8 in the inverse-CDF bounds.
        assert!((delta.mean - 0.6509428684971749).abs() < 1e-14);
        assert!((delta.stderr - 0.10715343408455381).abs() < 1e-14);
        assert!((delta.std_dev - 0.18559519203992988).abs() < 1e-14);
        assert!((delta.ci_95.0 - 0.18989885283118269).abs() < 1e-8);
        assert!((delta.ci_95.1 - 1.111986884163167).abs() < 1e-8);
    }

    #[test]
    fn shared_draws_beat_independent_repricing() {
        // A smooth payoff priced at two nearby spots on the same draws moves
        // almost one for one, so the paired stencil is far less noisy than
        // the same stencil on independent draws.
        let spec = GbmEuropeanFdSpec {
            num_paths: 2_000,
            ..atm_spec()
        };
        for estimate in [
            finite_diff_delta(spec.clone()).unwrap(),
            finite_diff_gamma(spec).unwrap(),
        ] {
            assert!(estimate.independent_stderr > 10.0 * estimate.stderr);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn serial_and_parallel_reduce_groups_identically() {
        let serial = finite_diff_delta(atm_spec()).unwrap();
        let parallel = finite_diff_delta(GbmEuropeanFdSpec {
            use_parallel: true,
            ..atm_spec()
        })
        .unwrap();
        assert_eq!(
            parallel,
            FiniteDiffEstimate {
                use_parallel: true,
                ..serial
            }
        );
    }
}
