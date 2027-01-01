//! Independent cashflow and deterministic-limit regressions.

use super::helpers::*;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_equity::equity_option::EquityOption;
use time::{Duration, macros::date};

#[test]
fn cash_dividend_theta_matches_smooth_calendar_repricing() {
    let as_of = date!(2025 - 01 - 06);
    let expiry = date!(2026 - 01 - 06);
    // Offline QuantLib 1.43 BlackCalculator for 100 shares and ACT/365F.
    // USD/day targets are analytic theta including escrow carry and a symmetric
    // one-day roll of the same dated dividends at unchanged spot and volatility.
    for (rate, is_call, dividends, chain_rule, expected) in [
        (
            -0.04,
            true,
            vec![],
            -0.0430980387332121,
            -0.0430971788887291,
        ),
        (
            -0.04,
            true,
            vec![(date!(2025 - 05 - 06), 15.0)],
            -0.433824932067118,
            -0.433825221902453,
        ),
        (
            -0.04,
            true,
            vec![(date!(2025 - 05 - 06), 15.0), (date!(2025 - 09 - 06), 20.0)],
            -0.451998941942351,
            -0.451999403454039,
        ),
        (-0.04, false, vec![], -0.898558949028327, -0.898558090896174),
        (
            -0.04,
            false,
            vec![(date!(2025 - 05 - 06), 15.0)],
            -1.4558454372366,
            -1.45584572911764,
        ),
        (
            -0.04,
            false,
            vec![(date!(2025 - 05 - 06), 15.0), (date!(2025 - 09 - 06), 20.0)],
            -1.6991126827665,
            -1.69911314677518,
        ),
        (0.0, true, vec![], -0.605513517811882, -0.605512911520009),
        (
            0.0,
            true,
            vec![(date!(2025 - 05 - 06), 15.0)],
            -0.954873358401336,
            -0.954873831021246,
        ),
        (
            0.0,
            true,
            vec![(date!(2025 - 05 - 06), 15.0), (date!(2025 - 09 - 06), 20.0)],
            -0.803478491746905,
            -0.803478783931496,
        ),
        (0.0, false, vec![], -0.605513517811882, -0.605512911520108),
        (
            0.0,
            false,
            vec![(date!(2025 - 05 - 06), 15.0)],
            -0.954873358401336,
            -0.954873831021189,
        ),
        (
            0.0,
            false,
            vec![(date!(2025 - 05 - 06), 15.0), (date!(2025 - 09 - 06), 20.0)],
            -0.803478491746905,
            -0.803478783931496,
        ),
        (0.08, true, vec![], -1.76456987671395, -1.76456967400077),
        (
            0.08,
            true,
            vec![(date!(2025 - 05 - 06), 15.0)],
            -2.15653695175299,
            -2.15653765144407,
        ),
        (
            0.08,
            true,
            vec![(date!(2025 - 05 - 06), 15.0), (date!(2025 - 09 - 06), 20.0)],
            -1.84810147598066,
            -1.84810107439148,
        ),
        (0.08, false, vec![], -0.247118348407154, -0.247118133544973),
        (
            0.08,
            false,
            vec![(date!(2025 - 05 - 06), 15.0)],
            -0.318852601982664,
            -0.318853286961158,
        ),
        (
            0.08,
            false,
            vec![(date!(2025 - 05 - 06), 15.0), (date!(2025 - 09 - 06), 20.0)],
            0.405202909282912,
            0.405203328912762,
        ),
    ] {
        let mut option = if is_call {
            create_call(as_of, expiry, 75.0)
        } else {
            create_put(as_of, expiry, 75.0)
        };
        if !dividends.is_empty() {
            option.div_yield_id = None;
        }
        option.discrete_dividends = dividends
            .into_iter()
            .enumerate()
            .map(|(i, (d, a))| {
                finstack_quant_core::market_data::dividends::DividendEvent::new(
                    format!("div-{i}"),
                    d,
                    d,
                    finstack_quant_core::money::Money::new(
                        a,
                        finstack_quant_core::currency::Currency::USD,
                    )
                    .expect("div money"),
                )
                .expect("div event")
            })
            .collect();
        let market = build_standard_market(as_of, 100.0, 0.25, rate, 0.0);
        let actual = crate::support::greeks::direct_equity_greek(
            &option,
            &market,
            as_of,
            finstack_quant_valuations_core::instruments::OptionGreekKind::Theta,
        )
        .unwrap();
        assert!((actual - chain_rule).abs() < 1e-9);
        assert!(
            (actual - expected).abs() < 2e-5,
            "rate={rate}, call={is_call}, theta={actual}, calendar roll={expected}"
        );
    }
}

#[test]
fn cash_dividend_theta_on_ex_date_uses_the_post_dividend_state() {
    let ex_date = date!(2025 - 05 - 06);
    let mut option = create_call(ex_date, date!(2026 - 01 - 06), 90.0);
    option.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            ex_date,
            ex_date,
            finstack_quant_core::money::Money::new(
                10.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];
    let mut no_dividends = option.clone();
    no_dividends.discrete_dividends.clear();
    let market = build_standard_market(ex_date, 90.0, 0.25, 0.05, 0.0);
    // The ex-date cash payment and spot jump are already reflected in the
    // observed spot. Smooth forward theta must not count the cashflow again.
    assert_eq!(
        crate::support::greeks::direct_equity_greek(
            &option,
            &market,
            ex_date,
            finstack_quant_valuations_core::instruments::OptionGreekKind::Theta
        )
        .unwrap(),
        crate::support::greeks::direct_equity_greek(
            &no_dividends,
            &market,
            ex_date,
            finstack_quant_valuations_core::instruments::OptionGreekKind::Theta
        )
        .unwrap()
    );
    let tomorrow = ex_date + Duration::days(1);
    let next_pv = option
        .value(
            &build_standard_market(tomorrow, 90.0, 0.25, 0.05, 0.0),
            tomorrow,
        )
        .unwrap()
        .amount();
    let pv = option.value(&market, ex_date).unwrap().amount();
    let theta = crate::support::greeks::direct_equity_greek(
        &option,
        &market,
        ex_date,
        finstack_quant_valuations_core::instruments::OptionGreekKind::Theta,
    )
    .unwrap();
    // QuantLib 1.43, ex-dividend spot 90. Use separate USD prices and
    // the offline one-day change for the smooth theta approximation.
    assert!((pv - 880.168527884953).abs() < 1e-8);
    assert!((next_pv - 878.093065607082).abs() < 1e-8);
    assert!((theta - (-2.07546227787066)).abs() < 0.005);
}

fn pde_price(option: &EquityOption, market: &MarketContext, as_of: Date) -> f64 {
    finstack_quant_valuations_equity::EQUITY
        .pricers()
        .price_with_metrics(
            option,
            ModelKey::PdeCrankNicolson1D,
            market,
            as_of,
            &[],
            PricingOptions::default(),
        )
        .unwrap()
        .value
        .amount()
}

#[test]
fn zero_volatility_pde_matches_discounted_payoffs_and_optimal_exercise() {
    let as_of = date!(2025 - 01 - 06);
    let expiry = as_of + Duration::days(365 * 5);
    // Offline deterministic USD values for 100 shares over five years.
    // European exercise is at expiry. American exercise maximizes discounted
    // intrinsic over the two endpoints and any interior stationary point.
    for (rate, dividend_yield, strike, is_call, expected_european, expected_american) in [
        (0.0, 0.0, 60.0, true, 4000.0, 4000.0),
        (0.0, 0.0, 60.0, false, 0.0, 0.0),
        (0.0, 0.0, 100.0, true, 0.0, 0.0),
        (0.0, 0.0, 100.0, false, -0.0, -0.0),
        (0.0, 0.0, 120.0, true, 0.0, 0.0),
        (0.0, 0.0, 120.0, false, 2000.0, 2000.0),
        (0.05, 0.0, 60.0, true, 5327.19530157157, 5327.19530157157),
        (0.05, 0.0, 60.0, false, 0.0, 0.0),
        (0.05, 0.0, 100.0, true, 2211.99216928595, 2211.99216928595),
        (0.05, 0.0, 100.0, false, 0.0, -0.0),
        (0.05, 0.0, 120.0, true, 654.390603143142, 654.390603143142),
        (0.05, 0.0, 120.0, false, 0.0, 2000.0),
        (-0.04, 0.0, 60.0, true, 2671.58345103898, 4000.0),
        (-0.04, 0.0, 60.0, false, 0.0, 0.0),
        (-0.04, 0.0, 100.0, true, 0.0, 0.0),
        (-0.04, 0.0, 100.0, false, 2214.0275816017, 2214.0275816017),
        (-0.04, 0.0, 120.0, true, 0.0, 0.0),
        (-0.04, 0.0, 120.0, false, 4656.83309792204, 4656.83309792204),
        (0.1, 0.05, 60.0, true, 4148.82387243825, 4166.66666666667),
        (0.1, 0.05, 60.0, false, 0.0, 0.0),
        (0.1, 0.05, 100.0, true, 1722.70123358771, 1722.70123358771),
        (0.1, 0.05, 100.0, false, 0.0, -0.0),
        (0.1, 0.05, 120.0, true, 509.639914162449, 509.639914162449),
        (0.1, 0.05, 120.0, false, 0.0, 2000.0),
        (-0.08, -0.03, 60.0, true, 2667.39424143521, 4000.0),
        (-0.08, -0.03, 60.0, false, 0.0, 0.0),
        (-0.08, -0.03, 100.0, true, 0.0, 0.0),
        (
            -0.08,
            -0.03,
            100.0,
            false,
            3299.90454912987,
            3299.90454912987,
        ),
        (-0.08, -0.03, 120.0, true, 0.0, 0.0),
        (
            -0.08,
            -0.03,
            120.0,
            false,
            6283.55394441241,
            6283.55394441241,
        ),
    ] {
        let mut option = if is_call {
            create_call(as_of, expiry, strike)
        } else {
            create_put(as_of, expiry, strike)
        };
        let market = build_standard_market(as_of, 100.0, 0.0, rate, dividend_yield);
        let european = pde_price(&option, &market, as_of);
        assert!((european - expected_european).abs() < 1e-9);
        option.exercise_style = ExerciseStyle::American;
        let american = pde_price(&option, &market, as_of);
        assert!(
            (american - expected_american).abs() < 1e-6,
            "rate={rate}, yield={dividend_yield}, strike={strike}, call={is_call}: {american} vs {expected_american}"
        );
        assert!(american + 1e-9 >= european);
    }
}

#[test]
fn zero_volatility_european_pde_preserves_cash_dividend_escrow() {
    let as_of = date!(2025 - 01 - 06);
    let expiry = as_of + Duration::days(365);
    let ex_date = as_of + Duration::days(182);
    let mut option = create_call(as_of, expiry, 80.0);
    option.div_yield_id = None;
    option.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            ex_date,
            ex_date,
            finstack_quant_core::money::Money::new(
                10.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];
    let market = build_standard_market(as_of, 100.0, 0.0, 0.05, 0.0);
    // USD 100 spot less the 182-day USD 10 cash dividend and one-year
    // strike, independently discounted at 5% on ACT/365F for 100 shares.
    let expected = 1414.78788762939;
    assert!((pde_price(&option, &market, as_of) - expected).abs() < 1e-9);
}

#[test]
fn positive_volatility_pde_approaches_the_deterministic_limit() {
    let as_of = date!(2025 - 01 - 06);
    let option = create_call(as_of, as_of + Duration::days(365), 100.0);
    let limit = 487.70575499286;
    let mut previous_error = f64::INFINITY;
    for vol in [0.04, 0.02, 0.01] {
        let market = build_standard_market(as_of, 100.0, vol, 0.05, 0.0);
        let error = (pde_price(&option, &market, as_of) - limit).abs();
        assert!(
            error < previous_error,
            "vol={vol}: error={error}, previous={previous_error}"
        );
        previous_error = error;
    }
    assert!(
        previous_error < 0.1,
        "limiting price error={previous_error}"
    );
}

#[test]
fn pending_cash_exercise_keeps_rate_risk_and_accretion() {
    use finstack_quant_valuations_core::instruments::SettlementType;
    use finstack_quant_valuations_equity::equity_option::EquityOptionExercise;
    let as_of = date!(2025 - 01 - 06);
    let pay = date!(2025 - 02 - 06);
    let mut option = create_call(as_of - Duration::days(365), as_of, 90.0);
    option.settlement = SettlementType::Cash;
    option.exercise = Some(EquityOptionExercise::new(as_of, 100.0, pay, true));
    let market = build_standard_market(as_of, 100.0, 0.25, 0.05, 0.0);
    let pv = option.value(&market, as_of).unwrap().amount();
    // USD 1,000 payable in 31 days, continuous 5% ACT/365F. References
    // include the exact rate derivative per bp and calendar-day accretion.
    assert!((pv - 995.762428608776).abs() < 1e-9);
    assert!(
        (crate::support::greeks::direct_equity_greek(
            &option,
            &market,
            as_of,
            finstack_quant_valuations_core::instruments::OptionGreekKind::Rho
        )
        .unwrap()
            + 0.00845716035256768)
            .abs()
            < 1e-10
    );
    assert!(
        (crate::support::greeks::direct_equity_greek(
            &option,
            &market,
            as_of,
            finstack_quant_valuations_core::instruments::OptionGreekKind::Theta
        )
        .unwrap()
            - 0.136405812138188)
            .abs()
            < 1e-10
    );
    assert_eq!(
        crate::support::greeks::direct_equity_greek(
            &option,
            &market,
            as_of,
            finstack_quant_valuations_core::instruments::OptionGreekKind::Delta
        )
        .unwrap(),
        0.0
    );
    assert!(
        crate::support::greeks::direct_equity_greek(
            &option,
            &market,
            pay + Duration::days(1),
            finstack_quant_valuations_core::instruments::OptionGreekKind::Rho
        )
        .is_err(),
        "past-due exercised option without discharge proof must error"
    );
    option.exercise =
        Some(EquityOptionExercise::new(as_of, 100.0, pay, true).with_discharged(true));
    assert_eq!(
        crate::support::greeks::direct_equity_greek(
            &option,
            &market,
            pay + Duration::days(1),
            finstack_quant_valuations_core::instruments::OptionGreekKind::Rho
        )
        .unwrap(),
        0.0
    );
}

#[test]
fn tree_theta_rolls_expiry_dividends_and_bermudan_dates() {
    let as_of = date!(2025 - 01 - 06);
    let expiry = date!(2026 - 01 - 06);
    let market = build_standard_market(as_of, 100.0, 0.25, 0.05, 0.0);
    for style in [ExerciseStyle::American, ExerciseStyle::Bermudan] {
        let mut option = create_call(as_of, expiry, 95.0);
        option.exercise_style = style;
        option.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                expiry,
                expiry,
                finstack_quant_core::money::Money::new(
                    5.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];
        if style == ExerciseStyle::Bermudan {
            option.exercise_dates = Some(vec![as_of + Duration::days(1), expiry]);
        }
        assert!(
            crate::support::greeks::direct_equity_greek(
                &option,
                &market,
                as_of,
                finstack_quant_valuations_core::instruments::OptionGreekKind::Theta
            )
            .unwrap()
            .is_finite()
        );
        assert!(
            crate::support::greeks::direct_equity_greek(
                &option,
                &market,
                as_of,
                finstack_quant_valuations_core::instruments::OptionGreekKind::Delta
            )
            .unwrap()
            .is_finite()
        );
    }
}

#[test]
fn bermudan_tree_includes_the_supplied_post_expiry_reserve() {
    // Equity decision 07, three-step ex-only call. The 360-day ACT/365F
    // volatility quote gives total standard deviation 0.20. Cash after
    // expiry remains in the reserve. The independent premium is USD
    // 3.5591634802 per share before position scaling.
    let as_of = date!(2025 - 01 - 07);
    let expiry = date!(2026 - 01 - 02);
    let ex = date!(2025 - 05 - 07);
    let mut option = create_call(as_of, expiry, 100.);
    option.exercise_style = ExerciseStyle::Bermudan;
    option.exercise_dates = Some(vec![ex, expiry]);
    option.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            ex,
            ex,
            finstack_quant_core::money::Money::new(
                8.,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-1",
            date!(2026 - 07 - 07),
            date!(2026 - 07 - 07),
            finstack_quant_core::money::Money::new(
                10.,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];
    option.instrument_pricing_overrides.model_config.tree_steps = Some(3);
    let market = build_standard_market(as_of, 100., 0.20138409955990955, 0., 0.);
    let pv = option.value(&market, as_of).expect("Bermudan value");
    assert!((pv.amount() - 355.91634802).abs() < 1e-8);
}
