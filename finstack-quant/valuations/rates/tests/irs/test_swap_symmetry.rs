//! Property-based tests for interest rate swap symmetry.
//!
//! Key Property: For any swap at inception with notional N and fixed rate F:
//! - DV01(Pay) = -DV01(Receive)
//! - PV(Pay) + PV(Receive) ≈ 0 (at par rate)

use crate::support::rates as test_utils;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence::WithSource;
use time::Month;

fn create_test_market(
    base_date: Date,
    discount: &[(f64, f64)],
    forward: &[(f64, f64)],
) -> MarketContext {
    let disc = DiscountCurve::from_zero_rates(
        "USD-OIS",
        base_date,
        discount,
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();
    let fwd = ForwardCurve::from_zero_rates(
        "USD-SOFR-3M",
        base_date,
        forward,
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 100,
        ..ProptestConfig::with_failure_persistence(WithSource("proptest-regressions"))
    })]

    #[test]
    fn prop_swap_dv01_symmetry(
        notional in 1_000_000.0..100_000_000.0,
        fixed_rate in 0.01..0.10,
        tenor_years in 1..=10,
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let start = base_date;
        let end = Date::from_calendar_date(2025 + tenor_years, Month::January, 15).unwrap();

        let swap_pay = test_utils::usd_irs_swap(
            "PAY-FIXED",
            Money::new(notional, Currency::USD).expect("valid money fixture"),
            fixed_rate,
            start,
            end,
            PayReceive::Pay,
        )
        .expect("Valid swap construction");

        let swap_rec = test_utils::usd_irs_swap(
            "RECEIVE-FIXED",
            Money::new(notional, Currency::USD).expect("valid money fixture"),
            fixed_rate,
            start,
            end,
            PayReceive::Receive,
        )
        .expect("Valid swap construction");

        // Create market with reasonable rates
        let market = create_test_market(base_date,&[(1.,0.03),(5.,0.038),(10.,0.05)], &[(1.,0.042),(5.,0.044),(10.,0.046)]);

        let result_pay = swap_pay.price_with_metrics(&market, base_date, &[MetricId::Dv01], finstack_quant_valuations_core::instruments::PricingOptions::default()).unwrap();
        let result_rec = swap_rec.price_with_metrics(&market, base_date, &[MetricId::Dv01], finstack_quant_valuations_core::instruments::PricingOptions::default()).unwrap();

        let dv01_pay = result_pay.get_measures()[MetricId::Dv01.as_str()];
        let dv01_rec = result_rec.get_measures()[MetricId::Dv01.as_str()];

        prop_assert!(dv01_pay.is_finite() && dv01_rec.is_finite());
        prop_assert_ne!(dv01_pay.is_sign_positive(), dv01_rec.is_sign_positive());
        prop_assert!((dv01_pay.abs() - dv01_rec.abs()).abs() < 1e-6);
    }

    #[test]
    fn prop_swap_pv_symmetry_at_par_rate(
        notional in 1_000_000.0..100_000_000.0,
        tenor_years in 1..=10,
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let start = base_date;
        let end = Date::from_calendar_date(2025 + tenor_years, Month::January, 15).unwrap();

        let market = create_test_market(base_date,&[(1.,0.04),(5.,0.044),(10.,0.05)], &[(1.,0.04725),(5.,0.0495),(10.,0.05175)]);

        // First, find the par rate for this maturity
        let temp_swap = test_utils::usd_irs_swap(
            "PAR-FINDER",
            Money::new(notional, Currency::USD).expect("valid money fixture"),
            0.04, // temporary rate
            start,
            end,
            PayReceive::Pay,
        )
        .expect("Valid swap construction");

        let par_result = temp_swap
            .price_with_metrics(&market, base_date, &[MetricId::ParRate], finstack_quant_valuations_core::instruments::PricingOptions::default())
            .unwrap();
        let par_rate = par_result.get_measures()[MetricId::ParRate.as_str()];

        prop_assert!(par_rate > 0.001 && par_rate < 0.20);

        // Create swaps at par rate
        let swap_pay = test_utils::usd_irs_swap(
            "PAY-AT-PAR",
            Money::new(notional, Currency::USD).expect("valid money fixture"),
            par_rate,
            start,
            end,
            PayReceive::Pay,
        )
        .expect("Valid swap construction");

        let swap_rec = test_utils::usd_irs_swap(
            "REC-AT-PAR",
            Money::new(notional, Currency::USD).expect("valid money fixture"),
            par_rate,
            start,
            end,
            PayReceive::Receive,
        )
        .expect("Valid swap construction");

        let pv_pay = swap_pay.value(&market, base_date).unwrap().amount();
        let pv_rec = swap_rec.value(&market, base_date).unwrap().amount();

        // Each side of a par trade has zero PV independently.
        prop_assert!(pv_pay.abs() < 1.0, "Pay PV = {pv_pay}");
        prop_assert!(pv_rec.abs() < 1.0, "Receive PV = {pv_rec}");
    }

    #[test]
    fn prop_swap_annuity_positive(
        notional in 1_000_000.0..100_000_000.0,
        fixed_rate in 0.01..0.10,
        tenor_years in 1..=10,
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let start = base_date;
        let end = Date::from_calendar_date(2025 + tenor_years, Month::January, 15).unwrap();

        let swap = test_utils::usd_irs_swap(
            "ANNUITY-TEST",
            Money::new(notional, Currency::USD).expect("valid money fixture"),
            fixed_rate,
            start,
            end,
            PayReceive::Pay,
        )
        .expect("Valid swap construction");

        let market = create_test_market(base_date,&[(1.,0.03),(5.,0.038),(10.,0.05)], &[(1.,0.042),(5.,0.044),(10.,0.046)]);

        let result = swap.price_with_metrics(&market, base_date, &[MetricId::Annuity], finstack_quant_valuations_core::instruments::PricingOptions::default()).unwrap();
        let annuity = result.get_measures()[MetricId::Annuity.as_str()];

        // Property: Annuity must always be positive
        prop_assert!(
            annuity > 0.0,
            "Annuity must be positive, got: {:.6}",
            annuity
        );

        // Property: Annuity should be less than tenor (due to discounting)
        prop_assert!(
            annuity < tenor_years as f64,
            "Annuity {:.6} should be less than tenor {} due to discounting",
            annuity, tenor_years
        );
    }
}
