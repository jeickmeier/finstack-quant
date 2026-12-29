//! FRA pricing and NPV calculation tests.
//!
//! Validates the core NPV calculation, including:
//! - Market-standard settlement adjustment (1 + F*tau)
//! - At-market vs off-market FRAs
//! - Pay vs receive fixed sign conventions
//! - Edge cases (zero tau, extreme rates)

use super::common::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_test_support::assertions::{assert_finite, assert_positive};
use time::macros::date;

#[test]
fn fixed_fra_prices_without_forward_curve() {
    let mut fra = create_standard_fra();
    let fixing_date = fra.start_date - time::Duration::days(2);
    fra.fixing_date = Some(fixing_date);
    fra.observed_fixing = Some(0.055);
    let as_of = fixing_date + time::Duration::days(1);
    assert!(as_of < fra.start_date);

    let discount = build_flat_discount_curve(0.05, BASE_DATE, "USD_OIS");
    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    for before_release in [BASE_DATE, fixing_date] {
        let error = fra
            .npv_raw(&market, before_release)
            .expect_err("a future observation cannot replace a missing projection curve");
        assert!(
            error.to_string().contains(fra.forward_curve_id.as_str()),
            "{error}"
        );
    }
    let pv = fra
        .value(&market, as_of)
        .expect("fixed FRA requires only observed fixing and discount curve");
    assert!(pv.amount().is_finite());
    let result = fra
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::ForwardPv01,
                MetricId::Pv01,
                MetricId::Gamma,
                MetricId::Dv01,
                MetricId::BucketedDv01,
            ],
            PricingOptions::default(),
        )
        .unwrap();
    assert_eq!(result.get_measures()["forward_pv01"], 0.0);
    assert_eq!(result.get_measures()["pv01"], 0.0);
    assert_finite(
        result.get_measures()["gamma"],
        "fixed payment discount curvature",
    );
    assert_positive(
        result.get_measures()["dv01"],
        "discount risk on a negative payment",
    );
    approx_eq(
        result.get_measures()["bucketed_dv01"],
        result.get_measures()["dv01"],
        1e-10,
        "only discount risk remains",
    );
}

#[test]
fn same_day_publication_switches_both_price_and_par_rate_to_the_fixing() {
    let mut fra = create_standard_fra();
    let fixing = date!(2024 - 03 - 28);
    fra.fixing_date = Some(fixing);
    fra.observed_fixing = Some(0.055);
    let market = standard_market();
    let price = |curves: &MarketContext| {
        fra.price_with_metrics(
            curves,
            fixing,
            &[MetricId::ParRate],
            PricingOptions::default(),
        )
        .unwrap()
    };
    let pending = price(&market);
    approx_eq(
        pending.get_measures()["par_rate"],
        0.05,
        1e-14,
        "projected rate",
    );
    approx_eq(pending.value.amount(), 0.0, 1e-8, "at-market projection");

    let published = market
        .with_published_fixings(fixing, vec![fra.forward_curve_id.to_string()])
        .unwrap();
    let locked = price(&published);
    assert_eq!(locked.get_measures()["par_rate"], 0.055);
    assert_negative(
        locked.value.amount(),
        "receive fixed below the released fixing",
    );
    fra.observed_fixing = None;
    assert!(
        fra.npv_raw(&published, fixing).is_err(),
        "missing released fixing"
    );
}

#[test]
fn published_fixing_must_agree_with_the_exact_series_observation() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    let mut fra = create_standard_fra();
    let fixing = date!(2024 - 03 - 28);
    let as_of = date!(2024 - 03 - 29);
    fra.fixing_date = Some(fixing);
    let market = |date| {
        let series = ScalarTimeSeries::new(
            "FIXING:USD_LIBOR_3M",
            vec![(date, 0.055)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Flat,
        )
        .unwrap();
        standard_market().insert_series(series)
    };
    let exact = market(fixing);
    let earlier = market(date!(2024 - 03 - 27));
    let pv = fra.npv_raw(&exact, as_of).unwrap();
    assert!(fra.npv_raw(&earlier, as_of).is_err());
    fra.observed_fixing = Some(0.055);
    assert_eq!(fra.npv_raw(&exact, as_of).unwrap(), pv);
    fra.observed_fixing = Some(0.05);
    assert_eq!(fra.npv_raw(&earlier, as_of).unwrap(), 0.0);
    let err = fra.npv_raw(&exact, as_of).unwrap_err();
    assert!(err.to_string().contains("Conflicting FRA fixings"), "{err}");
}

#[test]
fn settled_fra_needs_no_market_and_has_no_par_rate() {
    let fra = create_standard_fra();
    let empty = MarketContext::new();
    assert_eq!(
        fra.last_payment_date(&empty, BASE_DATE).unwrap(),
        Some(fra.start_date)
    );
    assert_eq!(fra.expiry(), Some(fra.maturity));
    for as_of in [fra.start_date, fra.start_date + time::Duration::days(1)] {
        assert_eq!(fra.npv_raw(&empty, as_of).unwrap(), 0.0);
        let risk = fra
            .price_with_metrics(
                &empty,
                as_of,
                &[
                    MetricId::Dv01,
                    MetricId::Pv01,
                    MetricId::ForwardPv01,
                    MetricId::Gamma,
                ],
                PricingOptions::default(),
            )
            .unwrap();
        assert_eq!(risk.get_measures()["dv01"], 0.0);
        assert_eq!(risk.get_measures()["pv01"], 0.0);
        assert_eq!(risk.get_measures()["gamma"], 0.0);
        assert_eq!(risk.get_measures()["forward_pv01"], 0.0);
        let error = fra
            .price_with_metrics(
                &empty,
                as_of,
                &[MetricId::ParRate],
                PricingOptions::default(),
            )
            .expect_err("a settled FRA has no unique par rate");
        assert!(error.to_string().contains("settled"), "{error}");
    }
}

#[test]
fn observed_fixing_requires_positive_growth_without_an_arbitrary_floor() {
    let mut fra = TestFraBuilder::new()
        .dates(
            date!(2024 - 04 - 01),
            date!(2024 - 04 - 03),
            date!(2024 - 07 - 02),
        )
        .fixed_rate(-4.0)
        .build();
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.0, BASE_DATE, "USD_OIS"))
        .unwrap();
    let as_of = date!(2024 - 04 - 02);
    // The floating rate is just above the zero-growth boundary.
    fra.observed_fixing = Some(-3.999_999_999_999_090_5);
    assert_eq!(fra.npv_raw(&market, as_of).unwrap(), -fra.notional.amount());
    for invalid in [-4.0, -5.0] {
        fra.observed_fixing = Some(invalid);
        let error = fra.npv_raw(&market, as_of).unwrap_err();
        assert!(
            error.to_string().contains("settlement denominator"),
            "{error}"
        );
    }
}

#[test]
fn test_at_market_fra_near_zero_pv() {
    // FRA struck at market forward rate should have ~zero PV
    let market = standard_market();
    let fra = create_standard_fra(); // 5% fixed, 5% market
    let result = fra
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::ParRate],
            PricingOptions::default(),
        )
        .unwrap();
    approx_eq(
        result.get_measures()["par_rate"],
        0.05,
        1e-14,
        "contractual forward",
    );
    approx_eq(result.value.amount(), 0.0, 1e-8, "at-market FRA");
}

#[test]
fn test_receive_fixed_off_market_negative_pv() {
    // Receive 4% when market is 5% → negative PV (standard convention)
    let market = standard_market(); // 5% market

    let fra = TestFraBuilder::new()
        .fixed_rate(0.04) // 4% fixed
        .receive_fixed(true) // receive fixed rate
        .build();

    let pv = fra.value(&market, BASE_DATE).unwrap();

    assert_negative(
        pv.amount(),
        "Receive below-market rate should have negative PV",
    );
}

#[test]
fn test_pay_fixed_off_market_positive_pv() {
    // Pay 4% when market is 5% → positive PV (standard convention)
    let market = standard_market(); // 5% market

    let fra = TestFraBuilder::new()
        .fixed_rate(0.04) // 4% fixed
        .receive_fixed(false) // pay fixed rate
        .build();

    let pv = fra.value(&market, BASE_DATE).unwrap();

    assert_positive(pv.amount(), "Pay below-market rate should have positive PV");
}

#[test]
fn test_pay_fixed_off_market_negative_pv() {
    // Pay 6% when market is 5% → negative PV (standard convention)
    let market = standard_market(); // 5% market

    let fra = TestFraBuilder::new()
        .fixed_rate(0.06) // 6% fixed
        .receive_fixed(false) // pay fixed rate
        .build();

    let pv = fra.value(&market, BASE_DATE).unwrap();

    assert_negative(pv.amount(), "Pay above-market rate should have negative PV");
}

#[test]
fn test_pv_scales_with_notional() {
    let market = standard_market();

    let fra_1m = TestFraBuilder::new()
        .notional(1_000_000.0, Currency::USD)
        .fixed_rate(0.06) // off market
        .build();

    let fra_10m = TestFraBuilder::new()
        .notional(10_000_000.0, Currency::USD)
        .fixed_rate(0.06) // off market
        .build();

    let pv_1m = fra_1m.value(&market, BASE_DATE).unwrap().amount();
    let pv_10m = fra_10m.value(&market, BASE_DATE).unwrap().amount();

    // April 1 advance settlement at 5% for the 91-day ACT/360 coupon,
    // discounted to January 1 at 5% continuous.
    approx_eq(pv_1m, 2_464.877_213_704_873, 1e-6, "USD 1m FRA");
    approx_eq(pv_10m, 24_648.772_137_048_73, 1e-5, "USD 10m FRA");
}

#[test]
fn test_zero_tau_is_rejected() {
    let market = standard_market();
    let same_date = date!(2024 - 04 - 01);
    let fra = TestFraBuilder::new()
        .dates(same_date, same_date, same_date)
        .fixed_rate(0.06)
        .build();

    assert!(
        fra.value(&market, BASE_DATE).is_err(),
        "zero-length FRA must fail validation"
    );
}

#[test]
fn test_short_period_1m() {
    let market = standard_market();

    let start = date!(2024 - 02 - 01);
    let end = date!(2024 - 03 - 01);

    let fra = TestFraBuilder::new()
        .dates(start, start, end)
        .fixed_rate(0.06)
        .build();

    let pv = fra.value(&market, BASE_DATE).unwrap();

    assert_finite(pv.amount(), "1M FRA should have finite PV");
}

#[test]
fn test_long_period_12m() {
    let market = standard_market();

    let start = date!(2024 - 04 - 01);
    let end = date!(2025 - 04 - 01);

    let fra = TestFraBuilder::new()
        .dates(start, start, end)
        .fixed_rate(0.06)
        .build();

    let pv = fra.value(&market, BASE_DATE).unwrap();

    assert_finite(pv.amount(), "12M FRA should have finite PV");
}

#[test]
fn test_upward_sloping_curve() {
    let disc = build_flat_discount_curve(0.05, BASE_DATE, "USD_OIS");
    let fwd = build_upward_forward_curve(BASE_DATE, "USD_LIBOR_3M");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let fra = create_standard_fra();
    let pv = fra.value(&market, BASE_DATE).unwrap();

    assert_finite(pv.amount(), "Upward sloping curve should produce finite PV");
}

#[test]
fn test_inverted_curve() {
    let disc = build_flat_discount_curve(0.05, BASE_DATE, "USD_OIS");
    let fwd = build_inverted_forward_curve(BASE_DATE, "USD_LIBOR_3M");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let fra = create_standard_fra();
    let pv = fra.value(&market, BASE_DATE).unwrap();

    assert_finite(pv.amount(), "Inverted curve should produce finite PV");
}

#[test]
fn test_negative_rate_environment() {
    let disc = build_flat_discount_curve(-0.01, BASE_DATE, "USD_OIS");
    let fwd = build_flat_forward_curve(NEGATIVE_ONE_PERCENT, BASE_DATE, "USD_LIBOR_3M");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let fra = TestFraBuilder::new().fixed_rate(-0.01).build();
    let pv = fra.value(&market, BASE_DATE).unwrap();

    approx_eq(
        pv.amount(),
        0.0,
        1.0,
        "At-market FRA should have near-zero PV in negative rates",
    );
}

#[test]
fn test_high_rate_environment() {
    let disc = build_flat_discount_curve(0.15, BASE_DATE, "USD_OIS");
    let fwd = build_flat_forward_curve(FIFTEEN_PERCENT, BASE_DATE, "USD_LIBOR_3M");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let fra = TestFraBuilder::new().fixed_rate(0.15).build();
    let pv = fra.value(&market, BASE_DATE).unwrap();

    // Market standard: At-market FRA should have PV < $1 even at high rates
    approx_eq(
        pv.amount(),
        0.0,
        1.0,
        "At-market high rates should have near-zero PV",
    );
}

#[test]
fn test_different_curve_base_dates() {
    // Curves with different base dates should still work
    let curve_base = date!(2024 - 01 - 15);

    let disc = build_flat_discount_curve(0.05, curve_base, "USD_OIS");
    let fwd = build_flat_forward_curve(JAN_15_FIVE_PERCENT, curve_base, "USD_LIBOR_3M");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let fra = create_standard_fra();
    let pv = fra.value(&market, curve_base).unwrap();

    assert_finite(pv.amount(), "Different curve base dates should work");
}

#[test]
fn test_act_365_day_count() {
    let market = standard_market();

    let fra = TestFraBuilder::new()
        .day_count(DayCount::Act365F)
        .fixed_rate(0.06)
        .build();

    let pv = fra.value(&market, BASE_DATE).unwrap();

    assert_finite(pv.amount(), "ACT/365 day count should work");
}

#[test]
fn test_30_360_day_count() {
    let market = standard_market();

    let fra = TestFraBuilder::new()
        .day_count(DayCount::Thirty360)
        .fixed_rate(0.06)
        .build();

    let pv = fra.value(&market, BASE_DATE).unwrap();

    assert_finite(pv.amount(), "30/360 day count should work");
}

#[test]
fn test_currency_preserved_in_pv() {
    let market = standard_market();

    let usd = TestFraBuilder::new()
        .notional(1_000_000.0, Currency::USD)
        .build();
    let eur = TestFraBuilder::new()
        .notional(1_000_000.0, Currency::EUR)
        .build();

    let pv_usd = usd.value(&market, BASE_DATE).unwrap();
    let pv_eur = eur.value(&market, BASE_DATE).unwrap();

    assert_eq!(pv_usd.currency(), Currency::USD);
    assert_eq!(pv_eur.currency(), Currency::EUR);
}
