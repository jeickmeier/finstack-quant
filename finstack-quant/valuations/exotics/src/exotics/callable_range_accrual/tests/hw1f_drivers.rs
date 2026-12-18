//! End-to-end HW1F pricing and capture with the production note payoff.
//!
//! Offline references use Random123 Philox4x32-10 (seed 42), midpoint
//! uniforms and Box-Muller pairs. NumPy Cholesky on the full covariance of
//! Gaussian rate and bank integrals supplies the joint paths. A quadratic
//! fit on the training population gives the issuer decisions on the disjoint
//! pricing population. Compare to this fixed sample in USD, allowing up to
//! 1e-12 for unit values and 1e-7 on millions for binary64 accumulation and
//! independent regression rounding. These are numerical, not sampling, errors.

use super::{CallableRangeAccrualPayoff, principal_note};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff};
use finstack_quant_models::rates::hull_white::HullWhiteParams;
use finstack_quant_models::rates::hw1f::{
    FittedHullWhite, Hw1fLsmcPricer, Hw1fMcConfig, Hw1fMcPricer,
};
use std::sync::Arc;
use time::macros::date;

const THREE_PERCENT_DF: f64 = 0.7408182206817179;
const NEGATIVE_TWO_PERCENT_DF: f64 = 1.2214027581601699;

fn fitted(sigma: f64, df_10y: f64) -> FittedHullWhite {
    let as_of = date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("USD")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (10.0, df_10y)])
        .build()
        .unwrap();
    FittedHullWhite::new(
        HullWhiteParams::constant(0.05, sigma).unwrap(),
        Arc::new(curve),
        as_of,
    )
    .unwrap()
}

fn unit_note() -> CallableRangeAccrualPayoff {
    principal_note(1, date!(2026 - 01 - 01), 1.0, &[], 0.03)
}

#[test]
fn principal_requires_a_payment_bank_account() {
    let mut note = unit_note();
    assert!(note.value(Currency::USD).is_err());
    assert!(note.on_event(&mut PathState::new(1, 1.0)).is_err());
}

#[test]
fn unit_redemption_converges_to_the_flat_discount() {
    let pricer = |sigma| Hw1fMcPricer {
        model: fitted(sigma, THREE_PERCENT_DF),
        terminal_time: 1.0,
        event_times: vec![1.0],
        sampling_times: Vec::new(),
        config: Hw1fMcConfig::default(),
        currency: Currency::USD,
    };
    // The deterministic discount and the small but measurable stochastic
    // premium are independent samples of the two limiting regimes.
    for (sigma, premium, stderr) in [
        (0.0, 0.9704455335485082, 0.0),
        (1e-5, 0.970445533548702, 2.2418482728166073e-13),
    ] {
        let value = pricer(sigma).price(unit_note, None).unwrap().estimate;
        assert!((value.mean.amount() - premium).abs() < 1e-12);
        assert!((value.stderr.unwrap() - stderr).abs() < 1e-16);
    }
    // With positive sigma this small, the antithetic standard error falls
    // below one ULP of the mean. A collapsed positive-error interval must
    // be rejected by the production estimate validator.
    let error = pricer(1e-12)
        .price(unit_note, None)
        .expect_err("unresolved confidence interval");
    assert!(
        matches!(error,finstack_quant_core::Error::Validation(ref message)
        if message.contains("95% interval must strictly bracket"))
    );
}

#[test]
fn direct_capture_records_the_payment_bank_and_discount() {
    let pricer = Hw1fMcPricer {
        model: fitted(0.01, THREE_PERCENT_DF),
        terminal_time: 1.0,
        event_times: vec![1.0],
        sampling_times: vec![0.25, 0.5],
        config: Hw1fMcConfig::default(),
        currency: Currency::USD,
    };
    let plain = pricer.price(unit_note, None).unwrap();
    let observed = pricer
        .price(unit_note, Some(PathRequest::sample(5, 7)))
        .unwrap();
    observed.validate().unwrap();
    assert_eq!(observed.estimate, plain.estimate);
    assert!((observed.estimate.mean.amount() - 0.9704454365708449).abs() < 1e-12);
    assert!((observed.estimate.stderr.unwrap() - 2.1750576620065892e-7).abs() < 1e-12);
    let data = observed.capture.unwrap().paths.unwrap();
    let rows = [
        (2671, 1.0394984906227867, 0.9620023588498697),
        (6752, 1.026953592594586, 0.9737538358218426),
        (9913, 1.0306410464539022, 0.9702699144776661),
        (11150, 1.0288302038680548, 0.9719776851810309),
        (19092, 1.0263995599023086, 0.9742794512647479),
    ];
    assert_eq!(data.paths.len(), rows.len());
    for (path, (id, bank, df)) in data.paths.iter().zip(rows) {
        assert_eq!(path.path_id, id);
        assert_eq!(path.times, [0.0, 0.25, 0.5, 1.0]);
        assert_eq!(path.states[1], 1.0);
        assert!((path.states[7] - bank).abs() < 1e-12);
        assert!((path.pv - df).abs() < 1e-12);
        assert_eq!(path.cashflows.len(), 2);
        assert_eq!(path.cashflows[0].amount.amount(), 0.0);
        let principal = &path.cashflows[1];
        assert_eq!(principal.component, "redemption");
        assert_eq!(principal.amount.amount(), 1.0);
        assert!((principal.discount_factor.unwrap() - df).abs() < 1e-12);
    }
}

#[test]
fn equal_simulation_budgets_count_antithetic_pairs_once() {
    for (num_paths, antithetic, mean, stderr) in [
        (2000, true, 0.9704460618846609, 4.871786702110243e-7),
        (4000, false, 0.9704479199558047, 8.726132934273648e-5),
    ] {
        let pricer = Hw1fMcPricer {
            model: fitted(0.01, THREE_PERCENT_DF),
            terminal_time: 1.0,
            event_times: vec![1.0],
            sampling_times: Vec::new(),
            config: Hw1fMcConfig {
                num_paths,
                antithetic,
                ..Default::default()
            },
            currency: Currency::USD,
        };
        let value = pricer.price(unit_note, None).unwrap().estimate;
        assert_eq!(value.num_paths, num_paths);
        assert_eq!(value.num_simulated_paths, 4000);
        assert!((value.mean.amount() - mean).abs() < 1e-12);
        assert!((value.stderr.unwrap() - stderr).abs() < 1e-12);
    }
}

#[test]
fn par_note_statistics_exclude_training_groups() {
    let maturity = date!(2027 - 01 - 01);
    let calls = [(date!(2026 - 01 - 01), 1.0), (maturity, 1.0)];
    let note = principal_note(2, maturity, 1_000_000.0, &calls, 0.03);
    // Unequal training and pricing counts expose either population leaking
    // into the other. Issuer LSMC always holds out its pricing population.
    for (training_groups, config, groups, legs, mean, stderr) in [
        (
            10000,
            Hw1fMcConfig::default(),
            10000,
            20000,
            941764.561239101,
            0.01660008347783,
        ),
        (
            1000,
            Hw1fMcConfig {
                num_paths: 400,
                antithetic: false,
                oos_lsmc: true,
                ..Default::default()
            },
            400,
            400,
            941765.7925563419,
            77.161022594692,
        ),
    ] {
        let pricer = Hw1fLsmcPricer {
            model: fitted(0.001, THREE_PERCENT_DF),
            training_groups,
            rank_tolerance: 1e-12,
            svd_iterations: 1000,
            terminal_time: 2.0,
            sampling_times: Vec::new(),
            event_times: vec![1.0, 2.0],
            exercise_times: vec![1.0, 2.0],
            config,
            currency: Currency::USD,
        };
        let value = pricer.price(|| note.clone(), None).unwrap().estimate;
        assert_eq!(value.num_paths, groups);
        assert_eq!(value.num_simulated_paths, legs);
        assert!((value.mean.amount() - mean).abs() < 1e-7);
        assert!((value.stderr.unwrap() - stderr).abs() < 1e-7);
    }
}

#[test]
fn heldout_single_call_agrees_with_bond_less_issuer_option() {
    let pricer = Hw1fLsmcPricer {
        model: fitted(0.02, THREE_PERCENT_DF),
        training_groups: 10000,
        rank_tolerance: 1e-12,
        svd_iterations: 1000,
        terminal_time: 5.0,
        sampling_times: Vec::new(),
        event_times: vec![2.0, 5.0],
        exercise_times: vec![2.0],
        config: Hw1fMcConfig::default(),
        currency: Currency::USD,
    };
    let note = principal_note(
        2,
        date!(2029 - 12 - 31),
        100.0,
        &[(date!(2027 - 01 - 01), 0.96)],
        0.03,
    );
    let value = pricer.price(|| note.clone(), None).unwrap().estimate;
    assert!((value.mean.amount() - 85.04967877354225).abs() < 1e-10);
    assert!((value.stderr.unwrap() - 0.018419111952604286).abs() < 1e-10);
    // QuantLib HullWhite discountBondOption, strike 96%, expiry 2Y
    // and maturity 5Y. Four independent sample errors plus USD 0.01
    // for the quadratic exercise approximation.
    assert!((value.mean.amount() - 85.05252309759936).abs() < 0.083677);
}

#[test]
fn issuer_capture_separates_call_and_maturity_cashflows() {
    let maturity = date!(2027 - 01 - 01);
    let call_date = date!(2026 - 07 - 03);
    // The coupon is fully earned on the past observation. The issuer
    // pays it together with par upon exercise or at final maturity.
    for (df, rate, mean, stderr, decision, end, termination, settlement_date, flows, rows) in [
        (
            NEGATIVE_TWO_PERCENT_DF,
            -0.02,
            1082006.9187350948,
            0.008237385472680143,
            "call",
            1.5013698630136987,
            Some(2),
            call_date,
            &[("call", 1050000.0)][..],
            [
                (
                    844,
                    20844.0,
                    1060231.0899988532,
                    0.9707258777435704,
                    1.0301569402110475,
                    1081664.7872216,
                ),
                (
                    9751,
                    29751.0,
                    1060201.1244784312,
                    0.9726491554610576,
                    1.028119948889461,
                    1079525.946333934,
                ),
                (
                    16452,
                    36452.0,
                    1060620.1104007757,
                    0.9713429105052354,
                    1.029502546613388,
                    1080977.6739440574,
                ),
            ],
        ),
        (
            THREE_PERCENT_DF,
            0.03,
            988852.7956703247,
            0.017539948917484085,
            "continue",
            2.0,
            None,
            maturity,
            &[("coupon", 50000.0), ("redemption", 1000000.0)][..],
            [
                (
                    844,
                    20844.0,
                    1034124.719151055,
                    1.062450821026967,
                    0.9412200359856638,
                    988281.0377849471,
                ),
                (
                    9751,
                    29751.0,
                    1034095.4914801415,
                    1.0646208357889173,
                    0.9393015488551553,
                    986266.6262979131,
                ),
                (
                    16452,
                    36452.0,
                    1034504.1605932812,
                    1.0629573961724208,
                    0.9407714773902297,
                    987810.0512597412,
                ),
            ],
        ),
    ] {
        let mut note = principal_note(3, maturity, 1000000.0, &[(call_date, 1.0)], rate);
        note.coupon_rate = 0.05;
        note.past_in_range = 1;
        let pricer = Hw1fLsmcPricer {
            model: fitted(0.001, df),
            training_groups: 10000,
            rank_tolerance: 1e-12,
            svd_iterations: 1000,
            terminal_time: 2.0,
            sampling_times: Vec::new(),
            event_times: vec![1.0, 1.5013698630136987, 2.0],
            exercise_times: vec![1.5013698630136987],
            config: Hw1fMcConfig::default(),
            currency: Currency::USD,
        };
        let price = || {
            pricer
                .price(|| note.clone(), None)
                .map(|result| result.estimate)
        };
        let plain = price().unwrap();
        let request = CaptureRequest {
            paths: Some(PathRequest::sample(3, 12).with_payoffs()),
            tree: None,
        };
        let (value, capture) = with_capture(Some(&request), price).unwrap();
        assert_eq!(value, plain);
        assert!((value.mean.amount() - mean).abs() < 1e-7);
        assert!((value.stderr.unwrap() - stderr).abs() < 1e-7);
        let dataset = capture.unwrap().paths.unwrap();
        assert_eq!(dataset.num_paths_total, 20000);
        assert_eq!(dataset.paths.len(), 3);
        for (path, (id, physical, continuation, bank, discount, pv)) in
            dataset.paths.iter().zip(rows)
        {
            assert_eq!(path.path_id, id);
            assert_eq!(path.outcomes["simulation_path_id"], physical);
            assert_eq!(path.times.last(), Some(&end));
            assert_eq!(path.termination_step, termination);
            assert_eq!(path.payoffs.last().copied().flatten(), Some(1050000.0));
            assert_eq!(path.settlement, Some(1050000.0));
            assert!((path.states.last().unwrap() - bank).abs() < 1e-12);
            let event = path.events.last().unwrap();
            assert_eq!(event.kind, decision);
            assert_eq!(event.exercise, Some(1050000.0));
            assert!((event.continuation.unwrap() - continuation).abs() < 1e-7);
            assert_eq!(path.cashflows.len(), flows.len());
            for (payment, (component, amount)) in path.cashflows.iter().zip(flows) {
                assert_eq!(&payment.component, component);
                assert_eq!(payment.amount.amount(), *amount);
                assert_eq!(payment.payment_time, Some(end));
                assert_eq!(payment.payment_date, Some(settlement_date));
                assert!((payment.discount_factor.unwrap() - discount).abs() < 1e-12);
            }
            assert!((path.pv - pv).abs() < 1e-8);
        }
    }
}
