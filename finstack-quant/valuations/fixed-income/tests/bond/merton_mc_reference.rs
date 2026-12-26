//! Merton Monte Carlo bond engine against the closed-form risky bond.
//!
//! The cases are the `mc_bond` section of the models crate's
//! `tests/golden/data/merton_reference.json`, written by
//! `gen_merton_golden.py` there. That script never calls finstack: the
//! expected price is the closed-form exogenous-recovery risky bond on a
//! survival function taken from N(-d2) (terminal barrier) or QuantLib's
//! Black-Cox hitting probability (first passage). The fixture lives beside the
//! other Merton references; the test lives here because the engine does.
//!
//! # Convention mapping
//!
//! - Prices are dirty, in percent of par. The reference pays each cash coupon
//!   if the firm has survived to its date, `recovery x notional` at the end of
//!   the monitoring step in which default is recognised, and notional at
//!   maturity on survival, all discounted at the flat risk-free rate.
//! - A null `barrier_growth_rate` is the terminal barrier. First-passage cases
//!   use the engine's default Brownian-bridge crossing test, which is exact in
//!   distribution for an exponential barrier, so the estimator is unbiased.
//!
//! # Tolerance
//!
//! Three standard errors. The standard error is not the simulation's own: it
//! is the exact standard deviation of the closed-form outcome distribution
//! over `sqrt(num_paths)`, fixed in the fixture together with the seed and
//! path count before any run. A miss is a finding; do not re-seed.
//!
//! The last test checks the other side: the error the simulation reports for
//! itself, over many seeds.

use std::path::Path;

use finstack_quant_models::credit::{AssetDynamics, MertonBarrierType, MertonModel};
use finstack_quant_test_utils::golden::{GoldenSuite, load_suite_from_path};
use finstack_quant_valuations_fixed_income::MertonMcConfig;
use finstack_quant_valuations_fixed_income::bond::pricing::merton_mc::{
    MertonMcEngine, MertonMcRun,
};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct McExpected {
    dirty_price_pct: f64,
    tolerance_abs: f64,
    default_rate: f64,
    default_rate_tolerance_abs: f64,
}

#[derive(Debug, Deserialize)]
struct McBondCase {
    id: String,
    asset_value: f64,
    asset_vol: f64,
    debt_barrier: f64,
    rate: f64,
    payout_rate: f64,
    /// `None` is the terminal barrier.
    barrier_growth_rate: Option<f64>,
    notional: f64,
    coupon_rate: f64,
    coupon_frequency: usize,
    maturity: f64,
    recovery: f64,
    steps_per_year: usize,
    num_paths: usize,
    seed: u64,
    antithetic: bool,
    expected: McExpected,
}

#[test]
fn merton_mc_bond_matches_closed_form_risky_bond() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/tests/golden/data/merton_reference.json");
    let suite: GoldenSuite<serde_json::Value> =
        load_suite_from_path(path).expect("Failed to load Merton reference suite");
    assert_eq!(suite.meta.suite_id, "merton_reference");

    let cases: Vec<McBondCase> = suite
        .cases
        .into_iter()
        .filter(|case| case["model"] == "mc_bond")
        .map(|case| serde_json::from_value(case).expect("mc_bond case deserializes"))
        .collect();
    // A section that silently stops matching must not pass as "no failures".
    assert_eq!(cases.len(), 4, "unexpected mc_bond case count");

    let mut failures: Vec<String> = Vec::new();
    for case in &cases {
        let barrier = match case.barrier_growth_rate {
            Some(barrier_growth_rate) => MertonBarrierType::FirstPassage {
                barrier_growth_rate,
            },
            None => MertonBarrierType::Terminal,
        };
        let merton = MertonModel::new(
            case.asset_value,
            case.asset_vol,
            case.debt_barrier,
            case.rate,
            Some(case.payout_rate),
            Some(barrier),
            Some(AssetDynamics::GeometricBrownian),
        )
        .expect("valid reference model");
        let config = MertonMcConfig::new(merton, case.recovery)
            .expect("valid recovery")
            .steps_per_year(case.steps_per_year);
        let run = MertonMcRun {
            capture: None,
            num_paths: case.num_paths,
            seed: case.seed,
            antithetic: case.antithetic,
        };
        let result = MertonMcEngine::price(
            case.notional,
            case.coupon_rate,
            case.maturity,
            case.coupon_frequency,
            &config,
            &run,
            case.rate,
        )
        .expect("reference bond prices");

        let checks = [
            (
                "dirty_price_pct",
                result.dirty_price_pct,
                case.expected.dirty_price_pct,
                case.expected.tolerance_abs,
            ),
            (
                "default_rate",
                result.path_statistics.default_rate,
                case.expected.default_rate,
                case.expected.default_rate_tolerance_abs,
            ),
        ];
        for (label, actual, expected, tolerance) in checks {
            let err = (actual - expected).abs();
            // NaN-aware: a NaN error must register as a failure.
            if err.is_nan() || err > tolerance {
                failures.push(format!(
                    "[{}] {label}: expected {expected:.12}, got {actual:.12} \
                     (abs err {err:.3e} > {tolerance:.3e}; engine standard error {:.3e})",
                    case.id, result.standard_error
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} Merton MC reference mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The reported standard error describes the actual one.
///
/// One monthly step to a terminal barrier at 97% of the assets, no coupon and
/// 40% recovery. The closed-form price is
/// `100 exp(-rT) (1 - 0.6 N(-d2))`, evaluated in double precision outside the
/// engine.
///
/// Correct 95% intervals miss in Binomial(100, 0.05) of the seeds, and
/// P(more than 14 misses) is 1.4e-4. Numbering the PCG streams by path left
/// neighbouring paths correlated, and 57 of these intervals missed.
#[test]
fn reported_standard_error_covers_the_closed_form_price() {
    const REFERENCE_PRICE: f64 = 79.764_893_117_351_28;
    let merton = MertonModel::new(
        100.0,
        0.25,
        97.0,
        0.04,
        Some(0.0),
        Some(MertonBarrierType::Terminal),
        Some(AssetDynamics::GeometricBrownian),
    )
    .expect("valid model");
    let config = MertonMcConfig::new(merton, 0.4)
        .expect("valid recovery")
        .steps_per_year(12);
    let misses = (0..100)
        .filter(|&seed| {
            let run = MertonMcRun {
                capture: None,
                num_paths: 100_000,
                seed,
                antithetic: false,
            };
            let result = MertonMcEngine::price(100.0, 0.0, 1.0 / 12.0, 12, &config, &run, 0.04)
                .expect("one-month bond prices");
            let error = result.dirty_price_pct - REFERENCE_PRICE;
            error.abs() > 1.96 * result.standard_error
        })
        .count();
    assert!(misses <= 14, "{misses} of 100 intervals miss");
}
