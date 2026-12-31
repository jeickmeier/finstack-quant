//! Model prices and laws against closed forms, quadrature and NumPy simulation.
//!
//! `generate_model_prices.py`, beside the data, writes `model_prices.json`. The
//! band of each simulated case comes from the reference samples, so the engine's
//! own standard error plays no part in it.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::fractional::HurstExponent;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::math::stable_positive_log_ratio;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::Money;
use finstack_quant_goldens::data_path;
use finstack_quant_goldens::suite::{GoldenSuite, load_suite_from_path};
use finstack_quant_models::credit::migration::{GeneratorMatrix, MigrationSimulator, RatingScale};
use finstack_quant_models::credit::pool::{MonthlyControls, StochasticPrepaySpec};
use finstack_quant_models::fourier::cos::{CosConfig, vg_cos_price};
use finstack_quant_models::monte_carlo::discretization::cheyette_rough::CheyetteRoughFrozenAmplitude;
use finstack_quant_models::monte_carlo::discretization::credit_line::CreditLineDiscretization;
use finstack_quant_models::monte_carlo::discretization::exact::ExactGbm;
use finstack_quant_models::monte_carlo::discretization::qe_cir::QeCir;
use finstack_quant_models::monte_carlo::engine::{McEngine, McEngineConfig, McPricingInputs};
use finstack_quant_models::monte_carlo::payoff::autocallable::{
    AutocallObservation, AutocallableParams, AutocallablePayoff, FinalPayoffType, TriggerConvention,
};
use finstack_quant_models::monte_carlo::payoff::vanilla::European;
use finstack_quant_models::monte_carlo::process::cheyette_rough::{
    BaseVolatility, CheyetteRoughVolParams, CheyetteRoughVolProcess,
};
use finstack_quant_models::monte_carlo::process::cir::{CirParams, CirProcess};
use finstack_quant_models::monte_carlo::process::credit_line::{
    CreditLineProcess, CreditLineProcessParams, CreditSpreadParams, InterestRateSpec,
    UtilizationParams,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_models::monte_carlo::process::ou::HullWhite1FParams;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::{
    Discretization, PathState, Payoff, StochasticProcess,
};
use finstack_quant_models::pde::{BoundaryCondition, Grid1D, PdeProblem1D, ThetaStepper};
use finstack_quant_models::rates::clock::ModelDiscountCurve;
use finstack_quant_models::rates::hull_white::{HullWhiteParams, hw1f_cap_floor_price};
use finstack_quant_models::rates::hw1f::{
    ExerciseBoundaryPayoff, FittedHullWhite, Hw1fLsmcPricer, Hw1fSampling, ShortRateBasis,
};
use finstack_quant_models::trees::short_rate_tree::{ShortRateTree, ShortRateTreeConfig};
use finstack_quant_models::trees::tree_framework::{
    LatticeSpread, NodeClaim, NodeState, TreeValuator,
};
use finstack_quant_models::types::{OptionContractParams, OptionType};
use finstack_quant_models::volatility::svi::SviParams;
use finstack_quant_models::volatility::variance_replication::{
    VarianceWings, carr_madan_forward_variance,
};
use serde::Deserialize;
use std::sync::Arc;
use time::macros::date;

const SEED: u64 = 42;

#[derive(Deserialize)]
#[serde(tag = "model", rename_all = "snake_case", deny_unknown_fields)]
enum Case {
    HullWhiteCapFloor(CapFloor),
    RefinancingBurnoutExpectedSmm(Prepayment),
    VarianceGamma(VarianceGamma),
    Autocallable(Autocallable),
    CirCall(CirCall),
    CreditLineCall(CreditLineCall),
    CheyetteRoughCall(CheyetteCall),
    Migration(Migration),
    ImplicitHeatStep(HeatStep),
    LatticeBond(LatticeBond),
    VarianceReplication(VarianceStrip),
    HullWhiteCallable(Callable),
}

/// Cases of one kind, after a check that the fixture holds `count` of them.
fn cases<T>(count: usize, select: impl Fn(Case) -> Option<T>) -> Vec<T> {
    let suite: GoldenSuite<Case> =
        load_suite_from_path(data_path("models/model_prices.json")).expect("golden suite");
    assert_eq!(suite.meta.suite_id, "model_prices");
    assert_eq!(suite.cases.len(), 16);
    let selected: Vec<T> = suite.cases.into_iter().filter_map(select).collect();
    assert_eq!(selected.len(), count);
    selected
}

fn assert_within(actual: f64, expected: f64, bound: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= bound,
        "{label}: got {actual}, expected {expected} within {bound}"
    );
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CapFloor {
    kappa: f64,
    vol_times: Vec<f64>,
    vols: Vec<f64>,
    discount_knots: Vec<(f64, f64)>,
    strike: f64,
    accrual: f64,
    periods: usize,
    cap: f64,
    floor: f64,
    tolerance: f64,
}

#[test]
fn hull_white_cap_and_floor_strips_match_black_on_bond_ratios() {
    for case in cases(1, |c| match c {
        Case::HullWhiteCapFloor(c) => Some(c),
        _ => None,
    }) {
        let as_of = date!(2025 - 01 - 01);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .knots(case.discount_knots)
            .build()
            .expect("discount curve");
        let curve = ModelDiscountCurve::new(&curve, as_of).expect("model curve");
        let params = HullWhiteParams::piecewise(case.kappa, case.vol_times, case.vols)
            .expect("Hull-White parameters");
        // Fixing, start, end and payment times, and the accrual.
        let periods: Vec<_> = (1..=case.periods)
            .map(|i| {
                let start = case.accrual * i as f64;
                let end = start + case.accrual;
                (start, start, end, end, case.accrual)
            })
            .collect();
        let df = |t: f64| curve.get_df(t);
        for (is_cap, expected) in [(true, case.cap), (false, case.floor)] {
            let price = hw1f_cap_floor_price(&params, &df, &df, &periods, case.strike, is_cap)
                .expect("strip price");
            assert_within(price, expected, case.tolerance, &format!("cap {is_cap}"));
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Prepayment {
    base_cpr: f64,
    refi_sensitivity: f64,
    refi_slope: f64,
    pool_coupon: f64,
    burnout_rate: f64,
    log_loading: f64,
    expected: Vec<f64>,
    tolerance: f64,
}

#[test]
fn refinancing_burnout_expected_rates_match_gauss_hermite() {
    for case in cases(1, |c| match c {
        Case::RefinancingBurnoutExpectedSmm(c) => Some(c),
        _ => None,
    }) {
        let controls = MonthlyControls {
            cutoff: 10.0,
            tail_budget: 1e-20,
            order: 16,
            tolerance: 1e-12,
            max_depth: 24,
            max_evaluations: 20_000,
        };
        let model = StochasticPrepaySpec::RefinancingBurnout {
            base_cpr: case.base_cpr,
            refi_sensitivity: case.refi_sensitivity,
            refi_slope: case.refi_slope,
            pool_coupon: case.pool_coupon,
            burnout_rate: case.burnout_rate,
            initial_burnout: 1.0,
            baseline_controls: Some(controls),
            log_loading: case.log_loading,
        }
        .build()
        .expect("prepayment specification")
        .expect("stochastic model");
        assert_eq!(case.expected.len(), 60);
        for (month, expected) in (1..).zip(case.expected) {
            let rate = model
                .expected_smm(month, Some(controls))
                .expect("expected rate")
                .rate;
            assert_within(rate, expected, case.tolerance, &format!("month {month}"));
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VarianceGamma {
    spot: f64,
    strike: f64,
    rate: f64,
    dividend_yield: f64,
    expiry: f64,
    vol: f64,
    theta: f64,
    nu: f64,
    expected: f64,
    tolerance: f64,
}

#[test]
fn variance_gamma_matches_the_gamma_clock_mixture_at_small_nu() {
    let config = CosConfig::new(64, 10.0, 1e-8).expect("COS controls");
    for case in cases(2, |c| match c {
        Case::VarianceGamma(c) => Some(c),
        _ => None,
    }) {
        let contract = OptionContractParams {
            spot: case.spot,
            strike: case.strike,
            rate: case.rate,
            dividend_yield: case.dividend_yield,
            time_to_expiry: case.expiry,
            option_type: OptionType::Call,
        };
        let price = vg_cos_price(&contract, case.vol, case.theta, case.nu, &config)
            .expect("variance-gamma price");
        assert_within(
            price,
            case.expected,
            case.tolerance,
            &format!("theta {}", case.theta),
        );
    }
}

/// Mean discounted payoff of a serial engine run on `grid`.
fn simulated_price<P: StochasticProcess>(
    grid: TimeGrid,
    paths: usize,
    process: &P,
    disc: &(impl Discretization<P> + Clone),
    initial_state: &[f64],
    payoff: &impl Payoff,
    discount_factor: f64,
) -> f64 {
    McEngine::new(McEngineConfig {
        num_paths: paths,
        time_grid: grid,
        use_parallel: false,
        chunk_size: None,
        seed: None,
        settlement_date: None,
        capture: None,
        process_params: None,
        antithetic: false,
    })
    .price(McPricingInputs {
        rng: &PhiloxRng::with_stream(SEED, 0),
        process,
        disc,
        initial_state,
        payoff,
        currency: Currency::USD,
        discount_factor,
    })
    .expect("Monte Carlo price")
    .estimate
    .mean
    .amount()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Autocallable {
    spot: f64,
    rate: f64,
    dividend_yield: f64,
    vol: f64,
    observation_times: Vec<f64>,
    payment_df_ratios: Vec<f64>,
    discount_factor: f64,
    autocall_barrier: f64,
    coupon_barrier: f64,
    coupon: f64,
    final_barrier: f64,
    notional: f64,
    paths: usize,
    expected: f64,
    tolerance: f64,
}

#[test]
fn autocallable_matches_numpy_paths() {
    for case in cases(1, |c| match c {
        Case::Autocallable(c) => Some(c),
        _ => None,
    }) {
        let count = case.observation_times.len();
        let grid = TimeGrid::uniform(3.0, count).expect("quarterly grid");
        let payoff = AutocallablePayoff::new(AutocallableParams {
            trigger_convention: TriggerConvention::Binary,
            observation_dates: case.observation_times,
            observations: vec![
                AutocallObservation {
                    call: Some(case.autocall_barrier),
                    coupon: Some((case.coupon_barrier, case.coupon)),
                };
                count
            ],
            memory_coupons: true,
            final_payoff_type: FinalPayoffType::KnockInPut {
                strike_ratio: 1.0,
                final_barrier: case.final_barrier,
            },
            notional: Money::new(case.notional, Currency::USD).expect("notional"),
            initial_spot: case.spot,
            payment_df_ratios: case.payment_df_ratios,
        })
        .expect("autocallable terms");
        let process = GbmProcess::new(
            GbmParams::new(case.rate, case.dividend_yield, case.vol).expect("GBM parameters"),
        );
        let price = simulated_price(
            grid,
            case.paths,
            &process,
            &ExactGbm::new(),
            &[case.spot],
            &payoff,
            case.discount_factor,
        );
        assert_within(price, case.expected, case.tolerance, "autocallable");
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CirCall {
    kappa: f64,
    theta: f64,
    vol: f64,
    initial: f64,
    strike: f64,
    discount_factor: f64,
    steps: usize,
    paths: usize,
    expected: f64,
    tolerance: f64,
}

#[test]
fn cir_call_matches_the_noncentral_chi_square_law() {
    for case in cases(1, |c| match c {
        Case::CirCall(c) => Some(c),
        _ => None,
    }) {
        let process = CirProcess::new(
            CirParams::new(case.kappa, case.theta, case.vol).expect("CIR parameters"),
        );
        let price = simulated_price(
            TimeGrid::uniform(1.0, case.steps).expect("grid"),
            case.paths,
            &process,
            &QeCir::new(),
            &[case.initial],
            // The process publishes its square-root state as the short rate.
            &European::on_short_rate(OptionType::Call, case.strike, 1.0, case.steps)
                .expect("call terms"),
            case.discount_factor,
        );
        assert_within(price, case.expected, case.tolerance, "CIR call");
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reversion {
    kappa: f64,
    theta: f64,
    vol: f64,
    #[serde(default)]
    spread_sensitivity: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreditLineCall {
    utilization: Reversion,
    spread: Reversion,
    initial_utilization: f64,
    initial_spread: f64,
    rate: f64,
    correlation: [[f64; 3]; 3],
    strike: f64,
    discount_factor: f64,
    steps: usize,
    paths: usize,
    expected: f64,
    tolerance: f64,
}

#[test]
fn credit_line_utilization_call_matches_fine_step_numpy_paths() {
    for case in cases(1, |c| match c {
        Case::CreditLineCall(c) => Some(c),
        _ => None,
    }) {
        let drawn = &case.utilization;
        let utilization = UtilizationParams::new(drawn.kappa, drawn.theta, drawn.vol)
            .and_then(|u| u.with_spread_sensitivity(drawn.spread_sensitivity))
            .expect("utilization parameters");
        let rate = InterestRateSpec::Floating {
            params: HullWhite1FParams::new(0.10, 0.01, case.rate).expect("rate parameters"),
            initial: case.rate,
        };
        let spread = CreditSpreadParams::new(
            case.spread.kappa,
            case.spread.theta,
            case.spread.vol,
            case.initial_spread,
        )
        .expect("spread parameters");
        let params = CreditLineProcessParams::new(utilization, rate, spread)
            .with_correlation(case.correlation);
        let initial_state = params
            .initial_state(case.initial_utilization)
            .expect("initial state");
        let price = simulated_price(
            TimeGrid::uniform(1.0, case.steps).expect("grid"),
            case.paths,
            &CreditLineProcess::new(params),
            &CreditLineDiscretization::new(Some(&case.correlation)).expect("scheme"),
            &initial_state,
            &European::on_utilization(OptionType::Call, case.strike, 1.0, case.steps)
                .expect("call terms"),
            case.discount_factor,
        );
        assert_within(price, case.expected, case.tolerance, "utilization call");
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheyetteCall {
    kappa: f64,
    base_vol: f64,
    hurst: f64,
    eta: f64,
    rho: f64,
    forward_rate: f64,
    strike: f64,
    steps: usize,
    paths: usize,
    expected: f64,
    tolerance: f64,
}

#[test]
fn cheyette_rough_volatility_call_matches_exact_volterra_paths() {
    for case in cases(1, |c| match c {
        Case::CheyetteRoughCall(c) => Some(c),
        _ => None,
    }) {
        let params = CheyetteRoughVolParams::new(
            case.kappa,
            BaseVolatility::flat(case.base_vol).expect("base volatility"),
            HurstExponent::new(case.hurst).expect("Hurst exponent"),
            case.eta,
            case.rho,
            &[(0.0, case.forward_rate)],
        )
        .expect("Cheyette parameters");
        let process = CheyetteRoughVolProcess::new(params);
        let grid = TimeGrid::uniform(1.0, case.steps).expect("grid");
        let scheme = CheyetteRoughFrozenAmplitude::new(&process, &grid).expect("scheme");
        let price = simulated_price(
            grid,
            case.paths,
            &process,
            &scheme,
            &[0.0, 0.0],
            &European::on_short_rate(OptionType::Call, case.strike, 1.0, case.steps)
                .expect("call terms"),
            1.0,
        );
        assert_within(price, case.expected, case.tolerance, "short-rate call");
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Migration {
    generator: Vec<f64>,
    states: usize,
    horizon: f64,
    paths: usize,
    expected: Vec<Vec<f64>>,
    band: Vec<Vec<f64>>,
}

#[test]
fn simulated_rating_frequencies_match_the_matrix_exponential() {
    for case in cases(2, |c| match c {
        Case::Migration(c) => Some(c),
        _ => None,
    }) {
        let labels = (1..case.states)
            .map(|i| format!("R{i}"))
            .chain(["D".to_string()])
            .collect();
        let scale = RatingScale::custom(labels, Some("D")).expect("rating scale");
        let generator = GeneratorMatrix::new(scale, &case.generator).expect("generator");
        let rows = MigrationSimulator::new(generator, case.horizon)
            .expect("simulator")
            .simulated_transition_matrix(case.paths, SEED, 0, 10_000_000)
            .expect("empirical matrix")
            .to_rows();
        assert_eq!(rows.len(), case.states);
        for (from, row) in rows.iter().enumerate() {
            assert_eq!(row.len(), case.states);
            for (to, &frequency) in row.iter().enumerate() {
                assert_within(
                    frequency,
                    case.expected[from][to],
                    case.band[from][to],
                    &format!("{} states, {from} to {to}", case.states),
                );
            }
        }
    }
}

struct Heat;

impl PdeProblem1D for Heat {
    fn diffusion(&self, _x: f64, _t: f64) -> f64 {
        1.0
    }

    fn convection(&self, _x: f64, _t: f64) -> f64 {
        0.0
    }

    fn reaction(&self, _x: f64, _t: f64) -> f64 {
        0.0
    }

    fn terminal_condition(&self, x: f64) -> f64 {
        x.sin()
    }

    fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
        BoundaryCondition::Dirichlet(0.0)
    }

    fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
        BoundaryCondition::Dirichlet(0.0)
    }

    fn is_time_homogeneous(&self) -> bool {
        true
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HeatStep {
    points: usize,
    dt: f64,
    expected: Vec<f64>,
    tolerance: f64,
}

#[test]
fn implicit_step_damps_a_sine_mode_by_its_discrete_eigenvalue() {
    for case in cases(2, |c| match c {
        Case::ImplicitHeatStep(c) => Some(c),
        _ => None,
    }) {
        let grid = Grid1D::uniform(0.0, std::f64::consts::PI, case.points + 2).expect("grid");
        let mut values: Vec<f64> = grid.points()[1..=case.points]
            .iter()
            .map(|&x| Heat.terminal_condition(x))
            .collect();
        ThetaStepper::implicit(1)
            .step(&Heat, &grid, &mut values, case.dt, 0.0, 0)
            .expect("implicit step");
        assert_eq!(values.len(), case.expected.len());
        for (i, (value, expected)) in values.iter().zip(&case.expected).enumerate() {
            assert_within(*value, *expected, case.tolerance, &format!("point {i}"));
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LatticeBond {
    zero_rates: Vec<(f64, f64)>,
    coupon: f64,
    maturity: usize,
    steps: usize,
    expected: f64,
    tolerance: f64,
}

/// Cash paid at each lattice step, with no exercise.
struct Payments(Vec<f64>);

impl TreeValuator for Payments {
    fn claim_at_maturity(&self, state: &NodeState) -> finstack_quant_core::Result<NodeClaim> {
        Ok(NodeClaim::settled(self.0[state.step]))
    }

    fn claim_at_node(
        &self,
        state: &NodeState,
        continuation_value: f64,
        _dt: f64,
    ) -> finstack_quant_core::Result<NodeClaim> {
        Ok(NodeClaim {
            hold: continuation_value,
            cashflow: self.0[state.step],
            ..NodeClaim::settled(0.0)
        })
    }
}

#[test]
fn calibrated_short_rate_lattices_price_a_bond_off_the_curve() {
    for case in cases(1, |c| match c {
        Case::LatticeBond(c) => Some(c),
        _ => None,
    }) {
        let curve = DiscountCurve::from_zero_rates(
            "USD-OIS",
            date!(2025 - 01 - 01),
            &case.zero_rates,
            Compounding::Continuous,
            DayCount::Act365F,
            InterpStyle::LogLinear,
            ExtrapolationPolicy::Extend,
        )
        .expect("discount curve");
        let mut payments = vec![0.0; case.steps + 1];
        for year in 1..=case.maturity {
            payments[year * case.steps / case.maturity] = case.coupon;
        }
        payments[case.steps] = 1.0 + case.coupon;
        let payments = Payments(payments);
        for (label, config) in [
            ("Ho-Lee", ShortRateTreeConfig::ho_lee(case.steps, 0.01)),
            ("BDT", ShortRateTreeConfig::bdt(case.steps, 0.20)),
            (
                "Black-Karasinski",
                ShortRateTreeConfig::black_karasinski(case.steps, 0.20, 0.03),
            ),
        ] {
            let mut tree = ShortRateTree::new(config);
            tree.calibrate(&curve, case.maturity as f64)
                .expect("calibrated lattice");
            let price = tree
                .price(LatticeSpread::continuous(0.0), &payments)
                .expect("bond price");
            assert_within(price, case.expected, case.tolerance, label);
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Svi {
    a: f64,
    b: f64,
    rho: f64,
    m: f64,
    sigma: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VarianceStrip {
    svi: Svi,
    forward: f64,
    expiry: f64,
    strikes: Vec<f64>,
    expected: f64,
    tolerance: f64,
}

#[test]
fn variance_replication_matches_erfc_premiums_on_a_skewed_smile() {
    for case in cases(2, |c| match c {
        Case::VarianceReplication(c) => Some(c),
        _ => None,
    }) {
        let smile = SviParams::new(
            case.svi.a,
            case.svi.b,
            case.svi.rho,
            case.svi.m,
            case.svi.sigma,
        )
        .expect("SVI smile");
        let variance = carr_madan_forward_variance(
            &case.strikes,
            case.forward,
            case.expiry,
            VarianceWings::FlatBlack,
            |strike| {
                smile.implied_vol(
                    stable_positive_log_ratio(strike, case.forward)?,
                    case.expiry,
                )
            },
        )
        .expect("replicated variance")
        .variance;
        assert_within(
            variance,
            case.expected,
            case.tolerance,
            &format!("{} strikes", case.strikes.len()),
        );
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Callable {
    kappa: f64,
    vol: f64,
    rate: f64,
    call_interval: f64,
    calls: usize,
    amount: f64,
    groups: usize,
    expected: f64,
    tolerance: f64,
}

/// A fixed amount paid on the call date, or at the last event with no call.
#[derive(Clone)]
struct FixedAmount {
    amount: f64,
    last_event: usize,
    basis: ShortRateBasis,
}

impl Payoff for FixedAmount {
    fn on_event(&mut self, _state: &mut PathState) -> finstack_quant_core::Result<()> {
        Ok(())
    }

    fn value(&self, _currency: Currency) -> finstack_quant_core::Result<Money> {
        Err(finstack_quant_core::Error::Validation(
            "the pricer settles the scheduled cash".into(),
        ))
    }

    fn reset(&mut self) {}
}

impl ExerciseBoundaryPayoff for FixedAmount {
    fn scheduled_cash(
        &self,
        event_idx: usize,
        _log_bank: f64,
        currency: Currency,
    ) -> finstack_quant_core::Result<Option<Money>> {
        (event_idx == self.last_event)
            .then(|| Money::new(self.amount, currency))
            .transpose()
    }

    fn intrinsic_at(
        &self,
        _exercise_idx: usize,
        _short_rate: f64,
        currency: Currency,
    ) -> finstack_quant_core::Result<Money> {
        Money::new(self.amount, currency)
    }

    fn continuation_basis(&self, _exercise_idx: usize, _t_years: f64, short_rate: f64) -> Vec<f64> {
        self.basis.row(short_rate)
    }
}

#[test]
fn an_issuer_call_on_twelve_dates_matches_numpy_regression() {
    for case in cases(1, |c| match c {
        Case::HullWhiteCallable(c) => Some(c),
        _ => None,
    }) {
        let as_of = date!(2025 - 01 - 01);
        let curve = DiscountCurve::flat("USD-OIS", as_of, case.rate, DayCount::Act365F)
            .expect("discount curve");
        let model = FittedHullWhite::new(
            HullWhiteParams::constant(case.kappa, case.vol).expect("Hull-White parameters"),
            Arc::new(curve),
            as_of,
        )
        .expect("fitted model");
        let dates = |count: usize| -> Vec<f64> {
            (1..=count).map(|i| case.call_interval * i as f64).collect()
        };
        let pricer = Hw1fLsmcPricer {
            model,
            training_groups: case.groups,
            rank_tolerance: 1e-12,
            svd_iterations: 1_000,
            terminal_time: case.call_interval * (case.calls + 1) as f64,
            sampling_times: Vec::new(),
            event_times: dates(case.calls + 1),
            exercise_times: dates(case.calls),
            config: Hw1fSampling {
                num_paths: case.groups,
                seed: SEED,
                antithetic: true,
            },
            currency: Currency::USD,
        };
        let price = pricer
            .price(
                || FixedAmount {
                    amount: case.amount,
                    last_event: case.calls,
                    basis: ShortRateBasis::new(2).expect("quadratic basis"),
                },
                None,
            )
            .expect("callable price")
            .estimate;
        assert_within(
            price.mean.amount(),
            case.expected,
            case.tolerance,
            "callable",
        );
    }
}
