//! Small path and lattice captures, sampling settings and estimator examples.

use crate::capture::{
    CaptureRequest, CapturedPath, DistributionSummary, PathDataset, PathRecorder, PathRequest,
    PricingCapture, TreeDataset, TreeEdge, TreeNode, TreeWindow,
};
use crate::monte_carlo::{
    estimate::{Estimate, independent_estimator_stats},
    greeks::gbm_european::{GbmEuropeanFdSpec, finite_diff_delta},
    payoff::asian::{AsianFixing, AveragingMethod},
    pricer::{
        heston::HestonMcSettings,
        lsmc::{LsmcResult, LsmcSettings},
        path_dependent::AsianMcSettings,
    },
    results::{MoneyEstimate, MonteCarloResult},
    simulate::TimeGridSpec,
};
use crate::types::OptionType;
use finstack_quant_core::{
    Error, Result, config::RoundingMode, currency::Currency, money::Money, schema::example,
};
use serde_json::Value;

pub(super) fn capture_request() -> Result<Vec<Value>> {
    example(&CaptureRequest {
        paths: Some(PathRequest::sample(2, 42)),
        tree: None,
    })
}

pub(super) fn path_request() -> Result<Vec<Value>> {
    example(&PathRequest::sample(2, 42))
}

pub(super) fn tree_window() -> Result<Vec<Value>> {
    example(&TreeWindow::default())
}

fn captured_paths() -> Result<PathDataset> {
    // A one-year call struck at 100 with no discounting.
    let outcomes = [(90.0, 0.0), (110.0, 10.0)];
    let mut recorder = PathRecorder::new(
        PathRequest::sample(2, 42),
        outcomes.len(),
        Currency::USD,
        "gbm",
        &["spot"],
    )?;
    for (id, (spot, pv)) in outcomes.into_iter().enumerate() {
        let mut path = CapturedPath::new(id);
        path.point(0.0, &[100.0], None);
        path.point(1.0, &[spot], None);
        path.pv = pv;
        recorder.push(path);
    }
    let capture = recorder.finish();
    if let Some(error) = capture.error {
        return Err(Error::Internal(error));
    }
    capture
        .paths
        .ok_or_else(|| Error::Internal("missing sample paths".into()))
}

pub(super) fn pricing_capture() -> Result<Vec<Value>> {
    example(&PricingCapture {
        paths: Some(captured_paths()?),
        ..Default::default()
    })
}

pub(super) fn path_dataset() -> Result<Vec<Value>> {
    example(&captured_paths()?)
}

pub(super) fn tree_dataset() -> Result<Vec<Value>> {
    let terminal = |index, spot, value| TreeNode {
        step: 1,
        index,
        time: 1.0,
        spot: Some(spot),
        value: Some(value),
        ..Default::default()
    };
    example(&TreeDataset {
        model: "normal_futures".into(),
        total_steps: 1,
        start_step: 0,
        end_step: 1,
        truncated: false,
        root_value: Some(5.0),
        quantity: Some(1.0),
        currency: Some("USD".into()),
        basis: None,
        reference_price: None,
        settlement_discount_factor: None,
        pre_settlement_pv: None,
        nodes: vec![
            TreeNode {
                spot: Some(100.0),
                value: Some(5.0),
                ..Default::default()
            },
            terminal(0, 90.0, 0.0),
            terminal(1, 110.0, 10.0),
        ],
        edges: (0..2)
            .map(|child| TreeEdge {
                step: 0,
                parent: 0,
                child,
                probability: 0.5,
                log_probability: None,
            })
            .collect(),
    })
}

// A one-year digital paying USD 10 above 100. Four independent groups
// keep SD = 5 and SE = 2.5 exact after schema example rounding.
const PAYOFFS: [f64; 4] = [0.0, 0.0, 0.0, 10.0];

fn payoffs_distribution() -> Result<DistributionSummary> {
    DistributionSummary::from_values(&mut PAYOFFS.clone(), Currency::USD, "estimator_groups")
}

pub(super) fn distribution_summary() -> Result<Vec<Value>> {
    example(&payoffs_distribution()?)
}

pub(super) fn lsmc_result() -> Result<Vec<Value>> {
    example(&LsmcResult {
        estimate: MoneyEstimate::deterministic(Money::from_model_value(10.0, Currency::USD)?),
        capture: None,
        exercise_boundary: Vec::new(),
        training_groups: 0,
        training_simulated_paths: 0,
        exercised_at_start: true,
        deterministic_step: Some(0),
        pricing_start: None,
        basis_degree: 2,
        rank_tolerance: 1e-10,
    })
}

pub(super) fn lsmc_settings() -> Result<Vec<Value>> {
    example(&LsmcSettings {
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps: 12,
        },
        exercise_at_start: true,
        training_paths: 1024,
        num_paths: 2048,
        seed: 42,
        antithetic: true,
        use_parallel: false,
        basis_degree: 2,
        rank_tolerance: 1e-10,
        max_iterations: 100,
        currency: Currency::USD,
    })
}

pub(super) fn heston_mc_settings() -> Result<Vec<Value>> {
    example(&HestonMcSettings {
        num_paths: 2048,
        seed: 42,
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps: 52,
        },
        currency: Currency::USD,
        antithetic: false,
        use_parallel: false,
        capture: None,
    })
}

pub(super) fn asian_mc_settings() -> Result<Vec<Value>> {
    example(&AsianMcSettings {
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps: 2,
        },
        averaging: AveragingMethod::Arithmetic,
        fixings: vec![
            AsianFixing {
                step: 1,
                multiplier: 1.0,
            },
            AsianFixing {
                step: 2,
                multiplier: 1.0,
            },
        ],
        history: Vec::new(),
    })
}

pub(super) fn averaging_method() -> Result<Vec<Value>> {
    example(&AveragingMethod::Arithmetic)
}

fn sample_estimate() -> Result<Estimate> {
    Estimate::from_stats(&independent_estimator_stats(&PAYOFFS, false)?)
}

fn price() -> Result<MoneyEstimate> {
    let mut price = MoneyEstimate::from_estimate(sample_estimate()?, Currency::USD)?;
    // Money travels as decimal strings. Publish the Student-t interval
    // to cents so platform-specific low bits cannot change those strings.
    if let Some((lo, hi)) = price.ci_95 {
        price.ci_95 = Some((
            lo.round_to_scale(2, RoundingMode::Bankers)?,
            hi.round_to_scale(2, RoundingMode::Bankers)?,
        ));
    }
    Ok(price)
}

pub(super) fn estimate() -> Result<Vec<Value>> {
    example(&sample_estimate()?)
}

fn fd_spec() -> GbmEuropeanFdSpec {
    GbmEuropeanFdSpec {
        spot: 100.0,
        strike: 100.0,
        rate: 0.0,
        dividend_yield: 0.0,
        volatility: 0.2,
        time_to_expiry: 1.0,
        num_paths: 2048,
        seed: 42,
        bump_fraction: 0.01,
        option_type: OptionType::Call,
        currency: Currency::USD,
        antithetic: false,
        use_parallel: false,
    }
}

pub(super) fn gbm_european_fd_spec() -> Result<Vec<Value>> {
    example(&fd_spec())
}

pub(super) fn finite_diff_estimate() -> Result<Vec<Value>> {
    // Zero volatility gives the same exact secant on each of the two paths.
    example(&finite_diff_delta(GbmEuropeanFdSpec {
        volatility: 0.0,
        num_paths: 2,
        ..fd_spec()
    })?)
}

pub(super) fn lrm_greeks() -> Result<Vec<Value>> {
    use crate::monte_carlo::pricer::path_dependent::{
        PathDependentPricer, PathDependentPricerConfig,
    };
    // A deep OTM call gives a stable zero sample across target math libraries.
    let pricer = PathDependentPricer::new(PathDependentPricerConfig::new(4, 42, false, false));
    example(&pricer.price_with_lrm_greeks(
        &crate::types::OptionMarketParams {
            spot: 100.,
            strike: 10000.,
            rate: 0.,
            dividend_yield: 0.,
            volatility: 0.2,
            time_to_expiry: 1.,
            option_type: OptionType::Call,
        },
        &AsianMcSettings {
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.,
                num_steps: 1,
            },
            averaging: AveragingMethod::Arithmetic,
            fixings: vec![AsianFixing {
                step: 1,
                multiplier: 1.,
            }],
            history: vec![],
        },
        Currency::USD,
    )?)
}

pub(super) fn monte_carlo_result() -> Result<Vec<Value>> {
    example(&MonteCarloResult::new(price()?).with_run_metadata(
        crate::monte_carlo::results::RunMetadata {
            seed: None,
            use_parallel: false,
            antithetic: false,
            chunk_size: 100,
            num_steps: 1,
            times: vec![0., 1.],
        },
    ))
}
