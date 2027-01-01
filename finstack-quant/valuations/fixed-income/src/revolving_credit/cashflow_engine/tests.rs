use super::super::types::{DrawRepaySpec, RevolvingCredit};
use super::*;
use crate::revolving_credit::RevolvingCreditFees;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::money::Money;
use time::Month;
use time::macros::date;

#[test]
fn term_projection_converts_curve_basis_and_preserves_fixings_and_path_shocks() {
    use crate::loan_terms::MarginStep;
    use crate::revolving_credit::{StochasticUtilizationSpec, UtilizationProcess};
    use finstack_quant_cashflows::builder::FloatingRateSpec;
    use finstack_quant_core::dates::BusinessDayConvention;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use rust_decimal::Decimal;

    let start = date!(2025 - 01 - 02);
    let step = date!(2025 - 02 - 14);
    let end = date!(2025 - 04 - 02);
    let spec: FloatingRateSpec = serde_json::from_value(serde_json::json!({
        "index_id":"TERM",
        "forward_curve_id":"TERM", "spread_bp":"0",
        "gearing": "1", "gearing_includes_spread": true, "compounding": "simple", "reset_lag_days":0
    }))
    .expect("term specification");
    let facility = RevolvingCredit::builder()
        .id("RC-TERM-BASIS".into())
        .commitment(Money::from((1_000_000_i64, Currency::USD)))
        .drawn(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(start)
        .maturity(end)
        .rate(RateSpec::Floating(spec))
        .margin_steps(vec![MarginStep {
            date: step,
            delta_bp: Decimal::from(100),
        }])
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .build()
        .expect("facility");
    let market = MarketContext::new()
        .insert(ForwardCurve::flat("TERM", start, 0.04, DayCount::Act365F).expect("forward curve"))
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(start)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, 0.960_789_439_152_323_2)])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve");
    let fixings = ScalarTimeSeries::new(
        "FIXING:TERM",
        vec![(start, 0.07)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("observed index");
    // 90 Act/360 days on $1m including a 100 bp step for the final
    // 47 days. The projected index comes from the 4% Act/365F curve.
    // Only the unfixed coupon responds to a 70 bp path shock; under
    // Hull-White 1F (kappa=0.1, sigma=0.01) the shocked conditional
    // discount-bond ratio produces 12,940.657998601664 USD.
    for (as_of, fixing_series, contractual_index, expected, det_shocked, hw_shocked) in [
        (
            start,
            None,
            0.039_647_254_096_275_11,
            11_217.369_079_624_334,
            12_967.369_079_624_334,
            12_940.657_998_601_664,
        ),
        (
            date!(2025 - 01 - 03),
            Some(&fixings),
            0.07,
            18_805.555_555_555_56,
            18_805.555_555_555_56,
            18_805.555_555_555_56,
        ),
    ] {
        let schedule = CashflowEngine::new(&facility, Some(&market), as_of, fixing_series)
            .expect("deterministic engine")
            .generate_deterministic()
            .expect("deterministic coupons")
            .schedule;
        let coupon = schedule
            .get_flows()
            .iter()
            .find(|flow| flow.get_kind() == CFKind::Floating)
            .expect("floating coupon");
        assert!((coupon.get_amount().amount() - expected).abs() < 1e-7);
        assert!(
            schedule
                .get_meta()
                .projected_fixings
                .iter()
                .all(|fixing| { (fixing.value() - contractual_index).abs() < 1e-14 })
        );

        for stochastic_rates in [false, true] {
            let mut path_facility = facility.clone();
            path_facility.draw_repay_spec =
                DrawRepaySpec::Stochastic(Box::new(StochasticUtilizationSpec {
                    utilization_process: UtilizationProcess::MeanReverting {
                        theta: 1.0,
                        kappa: 0.1,
                        sigma: 0.0,
                        spread_sensitivity: 0.0,
                    },
                    mc_config: stochastic_rates.then_some(crate::revolving_credit::McConfig {
                        credit_spread_process:
                            crate::revolving_credit::CreditSpreadProcessSpec::Constant(0.0),
                        interest_rate_process: Some(
                            crate::revolving_credit::InterestRateProcessSpec::HullWhite1F {
                                hw1f_mean_reversion: 0.1,
                                hw1f_sigma: 0.01,
                            },
                        ),
                        correlation_matrix: None,
                        util_credit_corr: None,
                    }),
                }));
            let engine = CashflowEngine::new(&path_facility, Some(&market), as_of, fixing_series)
                .expect("path engine");
            let dates = vec![start, step, end];
            let shocked = if stochastic_rates {
                hw_shocked
            } else {
                det_shocked
            };
            for (short_rate, path_coupon) in [(0.04, expected), (0.047, shocked)] {
                let path = ThreeFactorPathData {
                    utilization_path: vec![1.0; dates.len()],
                    short_rate_path: vec![short_rate; dates.len()],
                    credit_spread_path: vec![0.0; dates.len()],
                    time_points: vec![0.0, 0.117_808_219_178_082_2, 0.246_575_342_465_753_4],
                    payment_dates: dates.clone(),
                    bank_discounts: stochastic_rates.then(|| vec![(as_of, 1.0)]),
                };
                let schedule = engine.generate_stochastic_path(path).expect("path coupon");
                assert_eq!(
                    schedule
                        .schedule
                        .get_opening()
                        .expect("tracked principal")
                        .balance,
                    facility.drawn
                );
                assert_eq!(
                    schedule
                        .schedule
                        .outstanding_by_date()
                        .expect("drawn stock")
                        .last()
                        .expect("terminal repayment")
                        .1,
                    Money::zero(facility.drawn.currency())
                );
                let coupon = schedule
                    .schedule
                    .get_flows()
                    .iter()
                    .find(|flow| flow.get_kind() == CFKind::Floating)
                    .expect("floating path coupon");
                assert!(
                    (coupon.get_amount().amount() - path_coupon).abs() < 1e-5,
                    "as_of={as_of}, stochastic_rates={stochastic_rates}, short_rate={short_rate}: {} vs {path_coupon}",
                    coupon.get_amount().amount()
                );
            }
        }
    }
}

#[test]
fn act365l_slices_preserve_actual_coupon_denominators_in_both_engines() {
    use crate::loan_terms::MarginStep;
    use finstack_quant_cashflows::builder::FloatingRateSpec;
    use finstack_quant_core::dates::{BusinessDayConvention, StubKind};
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use rust_decimal::Decimal;

    // Monthly index factors prepared offline at 5% simple Act/365L.
    // The four enclosing coupons use denominators 366, 366, 365 and
    // 365 respectively. Expected USD allow roundoff in factor ratios.
    for (start, end, step, frequency, stub, accrual, expected, date_factors) in [
        (
            date!(2023 - 03 - 01),
            date!(2024 - 03 - 01),
            date!(2023 - 06 - 01),
            Tenor::annual(),
            StubKind::ShortFront,
            1.0,
            57_486.338_797_814_205,
            &[
                (date!(2023 - 03 - 01), 1.0),
                (date!(2023 - 04 - 01), 0.995782886682084),
                (date!(2023 - 05 - 01), 0.9917184667364429),
                (date!(2023 - 06 - 01), 0.9875362775827455),
                (date!(2023 - 07 - 01), 0.9835055172660813),
                (date!(2023 - 08 - 01), 0.9793579630509747),
                (date!(2023 - 09 - 01), 0.9752278995419854),
                (date!(2023 - 10 - 01), 0.9712473775030386),
                (date!(2023 - 11 - 01), 0.9671515172523796),
                (date!(2023 - 12 - 01), 0.9632039600391046),
                (date!(2024 - 01 - 01), 0.9591420197913543),
                (date!(2024 - 02 - 01), 0.9550972092059193),
                (date!(2024 - 03 - 01), 0.9513282856697958),
            ][..],
        ),
        (
            date!(2023 - 12 - 01),
            date!(2024 - 03 - 01),
            date!(2023 - 12 - 15),
            Tenor::quarterly(),
            StubKind::ShortFront,
            0.248_633_879_781_420_76,
            14_535.519_125_683_06,
            &[
                (date!(2023 - 12 - 01), 1.0),
                (date!(2024 - 01 - 01), 0.995782886682084),
                (date!(2024 - 02 - 01), 0.9915835574089042),
                (date!(2024 - 03 - 01), 0.9876706545425471),
            ][..],
        ),
        (
            date!(2024 - 03 - 01),
            date!(2025 - 01 - 01),
            date!(2024 - 06 - 01),
            Tenor::annual(),
            StubKind::ShortFront,
            0.838_356_164_383_561_6,
            47_780.821_917_808_22,
            &[
                (date!(2024 - 03 - 01), 1.0),
                (date!(2024 - 04 - 01), 0.9957713818033009),
                (date!(2024 - 05 - 01), 0.9916959191219779),
                (date!(2024 - 06 - 01), 0.9875024157127864),
                (date!(2024 - 07 - 01), 0.9834607960031844),
                (date!(2024 - 08 - 01), 0.9793021157854651),
                (date!(2024 - 09 - 01), 0.9751610210385888),
                (date!(2024 - 10 - 01), 0.9711699118119643),
                (date!(2024 - 11 - 01), 0.9670632050507897),
                (date!(2024 - 12 - 01), 0.9631052383179761),
                (date!(2025 - 01 - 01), 0.9590326339818885),
            ][..],
        ),
        (
            date!(2023 - 12 - 01),
            date!(2025 - 01 - 01),
            date!(2024 - 01 - 15),
            Tenor::annual(),
            StubKind::LongFront,
            1.087_671_232_876_712_4,
            64_027.397_260_273_96,
            &[
                (date!(2023 - 12 - 01), 1.0),
                (date!(2024 - 01 - 01), 0.9957713818033009),
                (date!(2024 - 02 - 01), 0.9915606448184553),
                (date!(2024 - 03 - 01), 0.9876371547516337),
                (date!(2024 - 04 - 01), 0.9834608143073149),
                (date!(2024 - 05 - 01), 0.9794357359404364),
                (date!(2024 - 06 - 01), 0.9752940761649413),
                (date!(2024 - 07 - 01), 0.9713024223743618),
                (date!(2024 - 08 - 01), 0.9671951552766117),
                (date!(2024 - 09 - 01), 0.9631052562432498),
                (date!(2024 - 10 - 01), 0.9591634884823634),
                (date!(2024 - 11 - 01), 0.9551075523013576),
                (date!(2024 - 12 - 01), 0.95119851729876),
                (date!(2025 - 01 - 01), 0.9471762619398373),
            ][..],
        ),
    ] {
        for floating in [false, true] {
            let rate = if floating {
                RateSpec::Floating(
                    serde_json::from_value::<FloatingRateSpec>(serde_json::json!({
                        "index_id":"TERM",
                        "forward_curve_id":"TERM", "spread_bp":"0",
                        "gearing": "1", "gearing_includes_spread": true, "compounding": "simple", "reset_lag_days":0
                    }))
                    .expect("term rate specification"),
                )
            } else {
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                }
            };
            let facility = RevolvingCredit::builder()
                .id("RC-ACT365L-SLICES".into())
                .commitment(Money::from((1_000_000_i64, Currency::USD)))
                .drawn(Money::from((1_000_000_i64, Currency::USD)))
                .issue_date(start)
                .maturity(end)
                .rate(rate)
                .margin_steps(vec![MarginStep {
                    date: step,
                    delta_bp: Decimal::from(100),
                }])
                .day_count(DayCount::Act365L)
                .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
                .frequency(frequency)
                .reset_frequency_opt(floating.then_some(Tenor::monthly()))
                .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
                .stub(stub)
                .business_day_convention(BusinessDayConvention::Unadjusted)
                .fees(RevolvingCreditFees::default())
                .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
                .discount_curve_id("USD-OIS".into())
                .recovery_rate(0.0)
                .build()
                .expect("facility");
            let term_fwd = ForwardCurve::from_dates(
                "TERM",
                start,
                date_factors,
                DayCount::Act365F,
                finstack_quant_core::math::interp::InterpStyle::LogLinear,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                None,
            )
            .expect("flat term curve");
            let observations =
                crate::revolving_credit::schedule_projection::build_observation_dates(&facility)
                    .expect("observation dates");
            let n = observations.len();
            let time_points = observations
                .iter()
                .map(|day| finstack_quant_models::rates::clock::model_time(start, *day))
                .collect();
            let market = MarketContext::new()
                .insert(term_fwd)
                .expect("insert market curve");
            let engine =
                CashflowEngine::new(&facility, Some(&market), start, None).expect("engine");
            let deterministic = engine
                .generate_deterministic()
                .expect("deterministic schedule");
            let stochastic = engine
                .generate_stochastic_path(ThreeFactorPathData {
                    utilization_path: vec![1.0; n],
                    short_rate_path: vec![0.05; n],
                    credit_spread_path: vec![0.0; n],
                    time_points,
                    payment_dates: observations,
                    bank_discounts: None,
                })
                .expect("constant path schedule");
            for schedule in [&deterministic.schedule, &stochastic.schedule] {
                let coupons: Vec<_> = schedule
                    .get_flows()
                    .iter()
                    .filter(|flow| matches!(flow.get_kind(), CFKind::Fixed | CFKind::Floating))
                    .collect();
                assert_eq!(coupons.len(), 1);
                assert!((coupons[0].get_accrual_factor() - accrual).abs() < 1e-14);
                assert!(
                    (coupons[0].get_amount().amount() - expected).abs() < 1e-7,
                    "floating={floating}, {start} -> {end}: expected {expected}, got {}",
                    coupons[0].get_amount().amount()
                );
            }
        }
    }
}

#[test]
fn terminal_principal_uses_adjusted_payment_date_without_extra_accrual() {
    let start = Date::from_calendar_date(2026, Month::January, 3).expect("date");
    let maturity = Date::from_calendar_date(2027, Month::January, 3).expect("date");
    let adjusted = Date::from_calendar_date(2027, Month::January, 4).expect("date");
    let facility = RevolvingCredit::builder()
        .id("RC-BDC-BOUNDARY".into())
        .commitment(Money::from((1_000_000_i64, Currency::USD)))
        .drawn(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(start)
        .maturity(maturity)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .day_count(DayCount::Act365F)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
        .frequency(Tenor::annual())
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("facility");

    let path = CashflowEngine::new(&facility, None, start, None)
        .expect("engine")
        .generate_deterministic()
        .expect("cashflows");
    let flows = path.schedule.get_flows();
    let terminal = flows
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Notional && flow.get_amount().amount() > 0.0)
        .expect("terminal principal");
    let interest = flows
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Fixed)
        .expect("interest");

    assert_eq!(terminal.get_date(), adjusted);
    assert_eq!(terminal.get_balance_date(), Some(maturity));
    assert_eq!(interest.get_date(), adjusted);
    assert!((interest.get_accrual_factor() - 1.0).abs() < 1e-12);
    assert!((interest.get_amount().amount() - 50_000.0).abs() < 1e-8);
}

#[test]
fn three_factor_path_data_round_trips_and_refuses_unknown_fields() {
    let path = ThreeFactorPathData {
        utilization_path: vec![0.4, 0.6],
        short_rate_path: vec![0.04, 0.045],
        credit_spread_path: vec![0.015, 0.018],
        time_points: vec![0.0, 0.5],
        payment_dates: vec![
            Date::from_calendar_date(2025, Month::January, 1).expect("date"),
            Date::from_calendar_date(2025, Month::July, 2).expect("date"),
        ],
        bank_discounts: Some(vec![
            (
                Date::from_calendar_date(2025, Month::January, 1).expect("date"),
                1.0,
            ),
            (
                Date::from_calendar_date(2025, Month::July, 2).expect("date"),
                0.98,
            ),
        ]),
    };
    let json = serde_json::to_string(&path).expect("serialize");
    let parsed: ThreeFactorPathData = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(parsed.utilization_path, path.utilization_path);
    assert_eq!(parsed.short_rate_path, path.short_rate_path);
    assert_eq!(parsed.credit_spread_path, path.credit_spread_path);
    assert_eq!(parsed.time_points, path.time_points);
    assert_eq!(parsed.payment_dates, path.payment_dates);
    assert_eq!(parsed.bank_discounts, path.bank_discounts);

    let extra = json.replacen('{', "{\"extra\":1,", 1);
    let err = serde_json::from_str::<ThreeFactorPathData>(&extra)
        .expect_err("unknown field must be rejected");
    assert!(err.to_string().contains("unknown field"), "{err}");
}
