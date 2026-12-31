use super::asian::{Asian, AveragingMethod};
use super::cliquet::{CliquetCallParams, CliquetCallPayoff, CliquetPayoffType};
use super::lookback::{FloatingStrikeLookback, Lookback};
use super::range_accrual::RangeAccrualPayoff;
use super::vanilla::{Digital, European};
use crate::capture::{CapturedPath, PathRequest};
use crate::monte_carlo::pricer::path_dependent::{PathDependentPricer, PathDependentPricerConfig};
use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use crate::monte_carlo::traits::{PathState, Payoff, StateKey};
use crate::types::OptionType;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::Money;

fn replay(mut payoff: impl Payoff) -> CapturedPath {
    let mut path = CapturedPath::new(0);
    let request = crate::capture::PathRequest::all();
    let budget = std::sync::atomic::AtomicUsize::new(8192);
    let mut writer =
        crate::monte_carlo::traits::PayoffCapture::new(&mut path, &request, &budget, Some(0.97));
    for (step, spot) in [100.0, 140.0, 80.0].into_iter().enumerate() {
        let mut node = PathState::new(step, [0., 0.5, 1.][step]);
        node.set(StateKey::Spot, spot);
        payoff.on_event(&mut node).unwrap();
        payoff.capture(&node, Currency::USD, &mut writer).unwrap();
    }
    let amount = payoff.value(Currency::USD).unwrap();
    payoff
        .capture_settlement(2, 1.0, amount, &mut writer)
        .unwrap();
    assert_eq!(path.cashflows[0].discount_factor, Some(0.97));
    assert_eq!(path.cashflows.len(), 1);
    assert_eq!(path.cashflows[0].amount, amount);
    path
}

#[test]
fn density_scores_exclude_origin_fixings_and_bridge_extrema() {
    assert!(
        !European::new(OptionType::Call, 1.0, 1.0, 0)
            .unwrap()
            .supports_lrm_greeks()
    );
    assert!(
        Digital::call(1.0, Money::from((25_i64, Currency::USD)), 1)
            .unwrap()
            .supports_lrm_greeks()
    );
    assert!(
        !Asian::new(
            OptionType::Call,
            1.0,
            1.0,
            AveragingMethod::Arithmetic,
            vec![0, 1]
        )
        .unwrap()
        .supports_lrm_greeks()
    );
    assert!(
        Asian::with_history(
            OptionType::Call,
            1.0,
            1.0,
            AveragingMethod::Arithmetic,
            vec![1],
            &[1.0]
        )
        .unwrap()
        .supports_lrm_greeks()
    );
    assert!(
        !Lookback::new(OptionType::Call, 1.0, 1.0, 2)
            .with_continuous_monitoring(0.2)
            .unwrap()
            .supports_lrm_greeks()
    );
}

#[test]
fn capture_preserves_tied_fixings_and_origin_observations() {
    let asian = Asian::new(
        OptionType::Call,
        100.0,
        1.0,
        AveragingMethod::Arithmetic,
        vec![0, 1, 1],
    )
    .unwrap()
    .with_fixing_multipliers(&[1.0, 1.0, 0.5])
    .unwrap();
    let path = replay(asian);
    assert_eq!(
        path.events
            .iter()
            .map(|e| (e.step, e.value))
            .collect::<Vec<_>>(),
        [(0, Some(100.0)), (1, Some(140.0)), (1, Some(70.0))]
    );
    let range = RangeAccrualPayoff::new(
        vec![0.5, 0.5],
        50.0,
        100.0,
        0.02,
        Money::from((1000_i64, Currency::USD)),
    )
    .unwrap()
    .with_observation_multipliers(&[1.0, 0.5])
    .unwrap();
    let path = replay(range);
    assert_eq!(path.events[0].kind, "out_of_range");
    assert_eq!(path.events[1].kind, "in_range");
    assert_eq!(path.cashflows[0].amount.amount(), 10.0);
}

#[test]
fn capture_records_exercise_extrema_and_capped_returns() {
    let put = replay(European::new(OptionType::Put, 90.0, 1.0, 2).expect("valid payoff"));
    assert_eq!(put.events[0].kind, "exercise");
    let digital = replay(Digital::call(80.0, Money::new(5.0, Currency::USD).unwrap(), 2).unwrap());
    assert_eq!(digital.events[0].kind, "digital_miss");
    assert_eq!(digital.cashflows[0].amount.amount(), 0.0);
    let fixed = replay(Lookback::new(OptionType::Call, 100.0, 1.0, 2));
    assert_eq!(fixed.events[2].value, Some(140.0));
    let floating = replay(FloatingStrikeLookback::new(OptionType::Call, 1.0, 2));
    assert_eq!(floating.events[2].value, Some(80.0));
    let cliquet = replay(
        CliquetCallPayoff::new(CliquetCallParams {
            reset_dates: vec![0.5, 1.0],
            local_cap: 0.1,
            local_floor: 0.0,
            global_cap: 0.3,
            global_floor: 0.0,
            notional: Money::from((1000_i64, Currency::USD)),
            initial_spot: 100.0,
            payoff_type: CliquetPayoffType::Additive,
        })
        .unwrap(),
    );
    assert_eq!(cliquet.events[0].value, Some(0.1));
    assert_eq!(cliquet.events[1].value, Some(0.0));
}

#[test]
fn captured_asian_events_and_cashflows_are_the_ones_priced() {
    let process = GbmProcess::new(GbmParams::new(0.01, 0.0, 0.2).unwrap());
    let payoff = Asian::new(
        OptionType::Call,
        100.0,
        1.0,
        AveragingMethod::Arithmetic,
        vec![0, 1, 2],
    )
    .unwrap();
    let payment_date = time::macros::date!(2027 - 04 - 02);
    let price = |capture| {
        PathDependentPricer::new(PathDependentPricerConfig {
            capture,
            ..PathDependentPricerConfig::new(16, 42, false, true)
        })
        .with_settlement_date(payment_date)
        .price(
            &process,
            100.0,
            TimeGrid::uniform(1.0, 2).unwrap(),
            &payoff,
            Currency::USD,
            0.97,
        )
        .unwrap()
    };
    let plain = price(None);
    // Independent Random123 GBM worksheet. Seed 42 samples three OTM
    // legs, while seed 17 includes two positive settlements. Allow 1e-12
    // for the different order of the three-fixing average.
    assert!((plain.estimate.mean.amount() - 3.5909538284832263).abs() < 1e-12);
    for (seed, rows) in [
        (42, [(4, 0., 0.), (6, 0., 0.), (24, 0., 0.)]),
        (
            17,
            [
                (3, 3.15741875405007, 3.062696191428568),
                (11, 0., 0.),
                (17, 2.3847887083982755, 2.313245047146327),
            ],
        ),
    ] {
        let captured = price(Some(PathRequest::sample(3, seed).with_payoffs()));
        assert_eq!(plain.estimate.mean, captured.estimate.mean);
        assert_eq!(plain.estimate.stderr, captured.estimate.stderr);
        let paths = captured.capture.unwrap().paths.unwrap().paths;
        assert_eq!(paths.len(), 3);
        for (p, (id, cash, pv)) in paths.into_iter().zip(rows) {
            assert_eq!(p.path_id, id);
            assert!((p.settlement.unwrap().amount() - cash).abs() < 1e-12);
            assert!((p.pv - pv).abs() < 1e-12);
            assert_eq!(p.events.len(), 3);
            for (step, e) in p.events.iter().enumerate() {
                assert_eq!(e.value, Some(p.states[step]));
            }
            assert_eq!(p.cashflows.len(), 1);
            assert_eq!(p.cashflows[0].payment_date, Some(payment_date));
            assert_eq!(p.cashflows[0].discount_factor, Some(0.97));
            assert_eq!(Some(p.cashflows[0].amount), p.settlement);
            assert_eq!(p.payoffs[2], p.settlement.map(|v| v.amount()));
        }
    }
}

#[test]
fn capture_pair_keeps_the_target_at_final_fixing_before_payment() {
    let process = GbmProcess::new(GbmParams::new(0.01, 0.0, 0.20).unwrap());
    let dates = vec![
        Some(time::macros::date!(2026 - 01 - 02)),
        None,
        Some(time::macros::date!(2026 - 07 - 02)),
        None,
        Some(time::macros::date!(2027 - 01 - 02)),
    ];
    let payoff = Asian::new(
        OptionType::Call,
        100.0,
        2.0,
        AveragingMethod::Arithmetic,
        vec![0, 2],
    )
    .unwrap()
    .with_observation_dates(dates.clone());
    let pricer = PathDependentPricer::new(PathDependentPricerConfig {
        capture: Some(PathRequest::all().with_payoffs()),
        ..PathDependentPricerConfig::new(16, 42, false, false)
    });
    let grid = TimeGrid::uniform(1.0, 4).unwrap();
    let target = pricer
        .price(&process, 100.0, grid.clone(), &payoff, Currency::USD, 0.97)
        .unwrap();
    let (_, pair) = pricer
        .price_asian_pair(&process, 100.0, grid, &payoff, Currency::USD, 0.97)
        .unwrap();
    let targets = target.capture.unwrap().paths.unwrap();
    let paired = pair.unwrap().paths.unwrap();
    assert_eq!(paired.paths.len(), 16);
    // Same seed and stream convention as the arithmetic capture above.
    let cash_and_control = [
        (2.9269546812070217, 2.8186695001749054),
        (0.0, 0.0),
        (0.0, 0.0),
        (0.0, 0.0),
        (23.757115718318246, 21.817580543722762),
        (0.0, 0.0),
        (0.0, 0.0),
        (7.465743610539491, 7.111429971701612),
        (0.0, 0.0),
        (4.366067926575852, 4.18984162879308),
        (12.318042399232823, 11.601601251972884),
        (10.156395991719918, 9.61350936380352),
        (0.0, 0.0),
        (0.0, 0.0),
        (30.954193300608523, 28.004324711517775),
        (0.0, 0.0),
    ];
    assert_eq!(targets.paths.len(), 16);
    for ((p, expected), (cash, control)) in paired
        .paths
        .iter()
        .zip(&targets.paths)
        .zip(cash_and_control)
    {
        assert!((p.settlement.unwrap().amount() - cash).abs() < 1e-12);
        assert!((p.control.unwrap() - control).abs() < 1e-12);
        assert_eq!(p.dates, dates);
        assert_eq!(p.payoffs, expected.payoffs);
        assert_eq!(
            p.payoffs,
            [
                None,
                None,
                p.settlement.map(|v| v.amount()),
                p.settlement.map(|v| v.amount()),
                p.settlement.map(|v| v.amount())
            ]
        );
        assert!(p.control.is_some());
    }
}

#[test]
fn capture_autocall_knock_in_and_final_observation_follow_each_physical_leg() {
    use super::autocallable::{
        AutocallObservation, AutocallableParams, AutocallablePayoff, FinalPayoffType,
        TriggerConvention,
    };
    use time::macros::date;
    let process = GbmProcess::new(GbmParams::new(0.01, 0.0, 0.25).unwrap());
    let dates = vec![
        Some(date!(2026 - 01 - 02)),
        None,
        Some(date!(2026 - 07 - 02)),
        None,
        Some(date!(2027 - 01 - 02)),
    ];
    let payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates: vec![0.5, 1.0],
        observations: vec![
            AutocallObservation {
                call: Some(1.0),
                coupon: Some((0.01, 0.02)),
            },
            AutocallObservation {
                call: Some(2.0),
                coupon: Some((0.01, 0.03)),
            },
        ],
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::KnockInPut {
            final_barrier: 1.0,
            strike_ratio: 1.0,
        },
        notional: Money::from((100_000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0421052631578949, 1.0],
    })
    .unwrap()
    .with_payment_schedule(
        vec![
            Some((date!(2026 - 07 - 06), 0.99)),
            Some((date!(2027 - 01 - 06), 0.95)),
        ],
        date!(2027 - 01 - 06),
        vec![(
            date!(2026 - 01 - 03),
            rust_decimal::Decimal::new(1, 2),
            0.999,
        )],
    )
    .unwrap()
    .with_observation_dates(dates.clone());
    let price = |prior_min, capture| {
        let seeded = payoff
            .clone()
            .with_seasoned_state(
                prior_min,
                rust_decimal::Decimal::ZERO,
                // USD 1,000 payable at 0.999, expressed at the 0.95 reference.
                Money::from_decimal_str("1051.5789473684210526315789474", Currency::USD).unwrap(),
            )
            .unwrap();
        PathDependentPricer::new(PathDependentPricerConfig {
            capture,
            ..PathDependentPricerConfig::new(16, 42, false, true)
        })
        .price(
            &process,
            100.0,
            TimeGrid::uniform(1.0, 4).unwrap(),
            &seeded,
            Currency::USD,
            0.95,
        )
        .unwrap()
    };
    let request = Some(PathRequest::all().with_payoffs());
    let actual = price(None, request);
    assert_eq!(actual.estimate, price(None, None).estimate);
    let wire = serde_json::to_string(&actual).unwrap();
    let restored: crate::monte_carlo::results::MonteCarloResult =
        serde_json::from_str(&wire).unwrap();
    let capture = actual.capture.unwrap();
    assert!(capture.error.is_none(), "{:?}", capture.error);
    let data = capture.paths.unwrap();
    let replay = restored.capture.unwrap().paths.unwrap();
    assert_eq!(replay.paths.len(), data.paths.len());
    for (expected, recovered) in data.paths.iter().zip(&replay.paths) {
        assert_eq!(recovered.settlement, expected.settlement);
        assert_eq!(recovered.pv, expected.pv);
    }
    assert!(data.paths.iter().any(|p| p.termination_step == Some(2)));
    assert!(data.paths.iter().any(|p| p.termination_step.is_none()));
    // Physical legs in stream order. NumPy lognormal levels from
    // Random123 seed 42 and the contractual payment schedule give the
    // final event step, redemption cash and full PV (including coupons).
    // 1e-8 USD bounds roundoff on a 100,000 USD face amount.
    let ledger = [
        (2, 100000.0, 101979.0),
        (4, 100000.0, 100829.0),
        (4, 100000.0, 100829.0),
        (2, 100000.0, 101979.0),
        (4, 56431.866757984004, 59439.2734200848),
        (2, 100000.0, 101979.0),
        (4, 86234.47107237758, 87751.7475187587),
        (2, 100000.0, 101979.0),
        (2, 100000.0, 101979.0),
        (4, 80055.23474657183, 81881.47300924324),
        (4, 84155.71249970504, 85776.92687471978),
        (4, 100000.0, 100829.0),
        (4, 66507.7903156927, 69011.40079990806),
        (2, 100000.0, 101979.0),
        (2, 100000.0, 101979.0),
        (4, 75511.67575636624, 77565.09196854793),
        (4, 89199.4264663149, 90568.45514299914),
        (2, 100000.0, 101979.0),
        (2, 100000.0, 101979.0),
        (4, 75412.78142309016, 77471.14235193565),
        (2, 100000.0, 101979.0),
        (4, 100000.0, 100829.0),
        (2, 100000.0, 101979.0),
        (4, 72486.08477073051, 74690.78053219398),
        (4, 64177.321556470546, 66797.45547864703),
        (2, 100000.0, 101979.0),
        (4, 100000.0, 100829.0),
        (2, 100000.0, 101979.0),
        (2, 100000.0, 101979.0),
        (4, 86836.16895452137, 88323.3605067953),
        (4, 100000.0, 100829.0),
        (4, 79774.37985437189, 81614.66086165329),
    ];
    assert_eq!(data.paths.len(), ledger.len());
    for (id, (p, (end, principal, pv))) in data.paths.into_iter().zip(ledger).enumerate() {
        assert_eq!(p.path_id, id);
        assert_eq!(p.termination_step, (end == 2).then_some(2));
        assert_eq!(p.times.len(), end + 1);
        assert_eq!(p.dates, dates[..=end]);
        assert_eq!(p.payoffs.len(), end + 1);
        assert_eq!(p.payoffs[end], p.settlement.map(|v| v.amount()));
        assert!(p.payoffs[..end].iter().all(Option::is_none));
        assert!((pv - p.pv).abs() < 1e-8);
        let pending = (date!(2026 - 01 - 03), 0.999, 1000.);
        let first = (date!(2026 - 07 - 06), 0.99, 2000.);
        let final_date = date!(2027 - 01 - 06);
        let payments = if end == 2 {
            vec![pending, first, (date!(2026 - 07 - 06), 0.99, principal)]
        } else {
            vec![
                pending,
                first,
                (final_date, 0.95, 3000.),
                (final_date, 0.95, principal),
            ]
        };
        assert_eq!(p.cashflows.len(), payments.len());
        for (flow, (date, df, amount)) in p.cashflows.iter().zip(payments) {
            assert_eq!(flow.payment_date, Some(date));
            assert_eq!(flow.discount_factor, Some(df));
            assert!((flow.amount.amount() - amount).abs() < 1e-8);
        }
        let breaches = p
            .events
            .iter()
            .filter(|e| e.kind == "knock_in")
            .collect::<Vec<_>>();
        if end == 2 {
            assert!(breaches.is_empty());
            assert_eq!(p.events.last().unwrap().kind, "autocall");
        } else {
            assert_eq!(breaches.len(), 1);
            assert_eq!(breaches[0].step, 2);
        }
    }
    for p in price(Some(80.), request)
        .capture
        .unwrap()
        .paths
        .unwrap()
        .paths
    {
        assert_eq!(p.events[0].kind, "previous_knock_in");
        assert_eq!(p.events[0].value, Some(80.0));
        assert_eq!(p.events[0].step, 0);
        assert!(p.events.iter().all(|e| e.kind != "knock_in"));
    }
}

#[test]
fn capture_budget_checks_selected_rows_before_growing_buffers() {
    use crate::capture::PricingEvent;
    use crate::monte_carlo::traits::PayoffCapture;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut path = CapturedPath::new(0);
    let mut request = PathRequest::all();
    let budget = AtomicUsize::new(size_of::<PricingEvent>() + "fixing".len());
    request.events = false;
    PayoffCapture::new(&mut path, &request, &budget, None)
        .event("fixing", PricingEvent::default())
        .unwrap();
    assert_eq!(path.events.capacity(), 0);
    request.events = true;
    let mut writer = PayoffCapture::new(&mut path, &request, &budget, None);
    writer.event("fixing", PricingEvent::default()).unwrap();
    assert_eq!(budget.load(Ordering::Relaxed), 0);
    assert!(writer.event("fixing", PricingEvent::default()).is_err());
    assert_eq!(path.events.capacity(), 1);
    assert_eq!(path.events.len(), 1);
    let mut writer = PayoffCapture::new(&mut path, &request, &budget, None);
    let payment = finstack_quant_core::money::Money::zero(Currency::USD);
    assert!(super::record_settlement(&mut writer, 0, 0., None, payment, "coupon").is_err());
    assert_eq!(path.cashflows.capacity(), 0);
    request.cashflows = false;
    let mut writer = PayoffCapture::new(&mut path, &request, &budget, None);
    super::record_settlement(&mut writer, 0, 0., None, payment, "coupon").unwrap();
    assert_eq!(path.cashflows.capacity(), 0);
}
