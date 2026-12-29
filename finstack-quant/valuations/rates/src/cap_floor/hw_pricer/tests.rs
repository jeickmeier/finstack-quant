use finstack_quant_valuations_test_support::date as date_support;
use finstack_quant_valuations_test_support::discount_forward_curves as discount_forward_curve_support;

use super::pricer::*;
use crate::cap_floor::RateOptionType;
use crate::cap_floor::pricing::projection::resolve_optioned_coupon;
use crate::cap_floor::{CapFloor, OvernightCouponConvention, OvernightSpreadCompounding};
use date_support::date;
use discount_forward_curve_support::{flat_discount_with_tenor, flat_forward_with_tenor};
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DateExt, DayCount, calendar_by_id_strict};
use finstack_quant_core::market_data::context::{
    CapFloorHullWhiteModel, CapFloorHullWhiteVolatility, MarketContext,
};
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::money::Money;
use finstack_quant_models::rates::hull_white::HullWhiteParams;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::ModelKey;
/// Pricing a cap via the HW pricer with explicit fitted parameters must
/// produce a finite PV.
#[test]
fn hw_cap_floor_produces_finite_pv() {
    let as_of = date(2023, 12, 1);
    let mut cap = CapFloor::example().expect("CapFloor example should build");
    cap.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    cap.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor(
            cap.discount_curve_id.as_str(),
            as_of,
            0.03,
            10.0,
        ))
        .expect("insert market curve")
        .insert(flat_forward_with_tenor(
            cap.forward_curve_id.as_str(),
            as_of,
            0.03,
            10.0,
        ))
        .expect("insert market curve");

    let pricer = CapFloorHullWhitePricer;
    let result = pricer
        .price_internal(&cap, &market, as_of)
        .expect("HW cap pricing should succeed");

    let pv = result.value.amount();
    assert!(pv.is_finite(), "HW cap PV must be finite, got {pv}");
    assert!(pv >= 0.0, "cap PV must be non-negative, got {pv}");
}

/// Builds a cap with flat discount/forward curves.
fn example_cap_market() -> (finstack_quant_core::dates::Date, CapFloor, MarketContext) {
    let as_of = date(2023, 12, 1);
    let cap = CapFloor::example().expect("CapFloor example should build");
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor(
            cap.discount_curve_id.as_str(),
            as_of,
            0.03,
            10.0,
        ))
        .expect("insert market curve")
        .insert(flat_forward_with_tenor(
            cap.forward_curve_id.as_str(),
            as_of,
            0.03,
            10.0,
        ))
        .expect("insert market curve");
    let mut market = market;
    market
        .insert_cap_floor_hw1f_mut(CapFloorHullWhiteModel {
            key: cap.hw1f_key(),
            base_date: as_of,
            kappa: 0.05,
            volatility: CapFloorHullWhiteVolatility::Scalar(0.01),
        })
        .expect("model");
    (as_of, cap, market)
}

/// The HW1F price is net of an unsettled premium, exactly as the Black76
/// pricer and `CapFloor::base_value` are.
#[test]
fn hw_cap_floor_price_is_net_of_future_premium() {
    let (as_of, mut cap, market) = example_cap_market();
    let gross = CapFloorHullWhitePricer
        .price_internal(&cap, &market, as_of)
        .expect("gross HW price")
        .value
        .amount();
    let payment_date = date(2024, 1, 2);
    cap.premium = Some((
        payment_date,
        Money::new(25_000.0, Currency::USD).expect("premium"),
    ));
    let net = CapFloorHullWhitePricer
        .price_internal(&cap, &market, as_of)
        .expect("net HW price")
        .value
        .amount();
    // QuantLib 1.43 bond-ratio options, 2026-12-16. USD values for
    // twenty quarterly coupons at 3% continuous (projection ACT/360,
    // discount ACT/365F), with a 25k premium 32 days after valuation.
    assert!(
        (gross - 252_187.083_681_279_9).abs() < 1e-8,
        "gross={gross}"
    );
    assert!((net - 227_252.750_711_440_08).abs() < 1e-8, "net={net}");
}

/// The pricer consumes the exact fitted model: changing the complete pair changes PV.
#[test]
fn hw_cap_floor_uses_calibrated_market_scalars() {
    let (as_of, cap, baseline_market) = example_cap_market();
    let baseline_pv = CapFloorHullWhitePricer
        .price_internal(&cap, &baseline_market, as_of)
        .expect("market-parameter pricing should succeed")
        .value
        .amount();

    let mut calibrated_market = baseline_market;
    calibrated_market
        .insert_cap_floor_hw1f_mut(CapFloorHullWhiteModel {
            key: cap.hw1f_key(),
            base_date: as_of,
            kappa: 0.10,
            volatility: CapFloorHullWhiteVolatility::Scalar(0.03),
        })
        .expect("model");

    let calibrated_pv = CapFloorHullWhitePricer
        .price_internal(&cap, &calibrated_market, as_of)
        .expect("calibrated pricing should succeed")
        .value
        .amount();

    assert!(calibrated_pv.is_finite());
    assert!(
        (calibrated_pv - baseline_pv).abs() > 1e-9,
        "updated fitted PV ({calibrated_pv}) must differ from baseline market PV ({baseline_pv})"
    );
}

/// Explicit `instrument_pricing_overrides.model_config` κ/σ win over calibrated market scalars.
#[test]
fn hw_cap_floor_overrides_win_over_market_scalars() {
    let (as_of, mut cap, market) = example_cap_market();
    let mut market = market;
    market
        .insert_cap_floor_hw1f_mut(CapFloorHullWhiteModel {
            key: cap.hw1f_key(),
            base_date: as_of,
            kappa: 0.10,
            volatility: CapFloorHullWhiteVolatility::Scalar(0.03),
        })
        .expect("model");

    let market_pv = CapFloorHullWhitePricer
        .price_internal(&cap, &market, as_of)
        .expect("market-scalar pricing should succeed")
        .value
        .amount();

    // HW1F-specific overrides via the dedicated short-rate-vol field (NOT
    // implied_volatility which is an option vol). PV must differ from the
    // market-scalar PV.
    cap.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    cap.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    let override_pv = CapFloorHullWhitePricer
        .price_internal(&cap, &market, as_of)
        .expect("override pricing should succeed")
        .value
        .amount();

    assert!(
        (override_pv - market_pv).abs() > 1e-9,
        "override PV ({override_pv}) must differ from market-scalar PV ({market_pv})"
    );
}

/// Regression: `model_config.hw1f_sigma` (the dedicated short-rate σ field) must
/// reach the HW tree and change the PV. A different short-rate σ must produce a
/// different PV — confirming the dedicated channel is wired through.
#[test]
fn hw1f_sigma_override_field_reaches_tree() {
    let (as_of, mut cap, market) = example_cap_market();

    let default_pv = CapFloorHullWhitePricer
        .price_internal(&cap, &market, as_of)
        .expect("default pricing should succeed")
        .value
        .amount();

    // Override with a significantly different short-rate σ (~3× default).
    cap.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    cap.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.030);
    let overridden_pv = CapFloorHullWhitePricer
        .price_internal(&cap, &market, as_of)
        .expect("hw1f_sigma override pricing should succeed")
        .value
        .amount();

    assert!(
        overridden_pv.is_finite(),
        "PV must be finite: {overridden_pv}"
    );
    assert!(
        (overridden_pv - default_pv).abs() > 1e-9,
        "hw1f_sigma override must change PV vs market parameters: override={overridden_pv}, market={default_pv}"
    );
}

/// Regression (W26): `market_quotes.implied_volatility` must NOT be silently
/// treated as the HW1F short-rate σ. When only `implied_volatility` is set
/// (without the dedicated `hw1f_sigma`/`hw1f_mean_reversion` fields), the
/// pricer must use the complete calibrated-scalar pair and
/// the PV must be unchanged.
#[test]
fn implied_volatility_is_not_used_as_hw1f_sigma() {
    let (as_of, cap_no_iv, market) = example_cap_market();
    let (_, mut cap_with_iv, _) = example_cap_market();

    let pv_no_iv = CapFloorHullWhitePricer
        .price_internal(&cap_no_iv, &market, as_of)
        .expect("no-iv pricing should succeed")
        .value
        .amount();

    // Typical lognormal cap vol (0.20) with NO hw1f_sigma set.
    // If the bug were present, this would feed 0.20 into the HW tree as σ.
    cap_with_iv
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.20);
    let pv_with_iv = CapFloorHullWhitePricer
        .price_internal(&cap_with_iv, &market, as_of)
        .expect("iv-only pricing should succeed")
        .value
        .amount();

    assert!(
        (pv_with_iv - pv_no_iv).abs() < 1e-9,
        "implied_volatility must NOT alter the HW tree pricing: \
         pv_with_iv={pv_with_iv}, pv_no_iv={pv_no_iv} (diff={})",
        (pv_with_iv - pv_no_iv).abs()
    );
}

#[test]
fn term_caplet_hw_pricer_uses_exact_zcb_option_formula() {
    let as_of = date(2024, 1, 2);
    let mut caplet = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "TERM-HW-EXACT".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2025, 1, 2),
        maturity: date(2025, 2, 3),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD-OIS".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-3M".into(),
        vol_surface_id: "USD-CAP-VOL".into(),
    })
    .expect("caplet");
    caplet
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    caplet.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.012);
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 5.0))
        .expect("insert market curve")
        .insert(flat_forward_with_tenor("USD-SOFR-3M", as_of, 0.04, 5.0))
        .expect("insert market curve");

    let actual = CapFloorHullWhitePricer
        .price_internal(&caplet, &market, as_of)
        .expect("HW price")
        .value
        .amount();
    // QuantLib 1.43 blackFormula, prepared offline on 2026-12-16.
    // Payment-measure HW bond ratio (Dec 30 fixing, Jan 2–Apr 2
    // projection, Feb 3 payment), scaled to the 32-day USD coupon.
    let expected = 406.189_312_268_106_45;
    assert!(
        (actual - expected).abs() < 1.0e-8,
        "term caplet should remain on exact HW bond-option formula: {actual} vs {expected}"
    );
}

#[test]
fn term_caplet_hw_spread_is_equivalent_to_strike_reduction() {
    let as_of = date(2024, 1, 2);
    let mut with_spread = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "TERM-HW-SPREAD".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2025, 1, 2),
        maturity: date(2025, 4, 2),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD-OIS".into(),
        index_id: None,
        forward_curve_id: "TEST-TERM-3M".into(),
        vol_surface_id: "USD-CAP-VOL".into(),
    })
    .expect("caplet");
    with_spread.spread_bp = rust_decimal::Decimal::from(100);
    with_spread
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    with_spread
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.012);
    let mut reduced_strike = with_spread.clone();
    reduced_strike.spread_bp = rust_decimal::Decimal::ZERO;
    reduced_strike.strike = rust_decimal::Decimal::try_from(0.03).expect("strike");
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 5.0))
        .expect("insert market curve")
        .insert(flat_forward_with_tenor("TEST-TERM-3M", as_of, 0.04, 5.0))
        .expect("insert market curve");

    let spread_pv = CapFloorHullWhitePricer
        .price_internal(&with_spread, &market, as_of)
        .expect("spread price")
        .value
        .amount();
    let reduced_strike_pv = CapFloorHullWhitePricer
        .price_internal(&reduced_strike, &market, as_of)
        .expect("reduced strike price")
        .value
        .amount();

    assert!(
        (spread_pv - reduced_strike_pv).abs() < 1.0e-8,
        "term spread should shift the exact HW strike: {spread_pv} vs {reduced_strike_pv}"
    );
}

#[test]
fn compounded_moment_match_uses_date_specific_loadings_and_ou_covariance() {
    let as_of = date(2024, 12, 2);
    let mut caplet = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "SOFR-HW-SENSITIVITY".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2025, 1, 2),
        maturity: date(2025, 4, 2),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD-OIS".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-OIS".into(),
        vol_surface_id: "USD-CAP-VOL".into(),
    })
    .expect("caplet");
    caplet.overnight_coupon = Some(OvernightCouponConvention {
        compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 },
        payment_lag_days: 2,
        fixing_calendar_id: Some("usny".into()),
        payment_calendar_id: Some("usny".into()),
        spread_compounding: OvernightSpreadCompounding::Exclude,
    });
    let discount = flat_discount_with_tenor("USD-OIS", as_of, 0.05, 5.0);
    let forward = flat_forward_with_tenor("USD-SOFR-OIS", as_of, 0.045, 5.0);
    let period = caplet.pricing_periods().expect("periods").remove(0);
    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve");
    let projection = resolve_optioned_coupon(&caplet, &period, &market, as_of).expect("projection");
    let kappa = 0.05;
    let sigma = 0.012;
    let model = HullWhiteParams::constant(kappa, sigma).expect("constant model");
    let loadings = hw1f_observation_loadings(as_of, &model, &projection).expect("loadings");
    let normal_vol =
        hw1f_compounded_rfr_normal_vol(as_of, &model, &projection).expect("moment match");
    // Independent affine overnight factors and integrated OU kernel,
    // 2026-12-16. The first three weights span a USNY weekend.
    // Compare annual normal volatility directly in decimal rate units.
    assert_eq!(loadings.len(), 62);
    for ((_, loading), expected) in loadings.iter().zip([
        0.01108212881465387,
        0.033241832664303216,
        0.01108212881465387,
    ]) {
        assert!((loading - expected).abs() < 1e-9);
    }
    assert!(
        (normal_vol - 0.008442686252680562).abs() < 1e-14,
        "vol={normal_vol}"
    );
}

#[test]
fn compounded_full_coupon_loading_and_ou_variance_have_independent_cross_checks() {
    let as_of = date(2024, 12, 2);
    let mut caplet = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "SOFR-HW-FULL-COUPON".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2025, 1, 2),
        maturity: date(2025, 2, 3),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD-OIS".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-OIS".into(),
        vol_surface_id: "USD-CAP-VOL".into(),
    })
    .expect("caplet");
    caplet.overnight_coupon = Some(OvernightCouponConvention {
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        payment_lag_days: 0,
        fixing_calendar_id: Some("usny".into()),
        payment_calendar_id: Some("usny".into()),
        spread_compounding: OvernightSpreadCompounding::Exclude,
    });
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.05, 5.0))
        .expect("insert market curve")
        .insert(flat_forward_with_tenor("USD-SOFR-OIS", as_of, 0.045, 5.0))
        .expect("insert market curve");
    let period = caplet.pricing_periods().expect("periods").remove(0);
    let projection = resolve_optioned_coupon(&caplet, &period, &market, as_of).expect("projection");
    let kappa = 0.05;
    let sigma = 0.012;
    let model = HullWhiteParams::constant(kappa, sigma).expect("constant model");
    let loadings = hw1f_observation_loadings(as_of, &model, &projection).expect("loadings");
    let normal_vol =
        hw1f_compounded_rfr_normal_vol(as_of, &model, &projection).expect("moment match");
    // All USNY observations including the three- and four-day spans.
    // Offline derivatives of the complete compounded coupon and direct
    // piecewise integration of the squared OU kernel (2026-12-16).
    let day = 0.030943332929137413;
    let weekend = 0.09281728380075105;
    let holiday = 0.12374790290430726;
    let expected = [
        day, weekend, day, day, day, day, weekend, day, day, day, day, holiday, day, day, day,
        weekend, day, day, day, day, weekend,
    ];
    assert_eq!(loadings.len(), expected.len());
    for ((_, loading), weight) in loadings.iter().zip(expected) {
        assert!((loading - weight).abs() < 1e-10);
    }
    assert!(
        (normal_vol - 0.009745871765216081).abs() < 1e-14,
        "vol={normal_vol}"
    );
}

#[test]
fn compounded_hw_pricer_uses_cutoff_coupon_and_payment_delay() {
    let as_of = date(2024, 12, 2);
    let mut delayed = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "SOFR-HW-COMPOUNDED".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2025, 1, 2),
        maturity: date(2025, 4, 2),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD-OIS".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-OIS".into(),
        vol_surface_id: "USD-CAP-VOL".into(),
    })
    .expect("caplet");
    delayed.overnight_coupon = Some(OvernightCouponConvention {
        compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 },
        payment_lag_days: 2,
        fixing_calendar_id: Some("usny".into()),
        payment_calendar_id: Some("usny".into()),
        spread_compounding: OvernightSpreadCompounding::Exclude,
    });
    delayed
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    delayed.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.012);
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.05, 5.0))
        .expect("insert market curve")
        .insert(flat_forward_with_tenor("USD-SOFR-OIS", as_of, 0.045, 5.0))
        .expect("insert market curve");
    let delayed_pv = CapFloorHullWhitePricer
        .price_internal(&delayed, &market, as_of)
        .expect("delayed HW price")
        .value
        .amount();
    let mut immediate = delayed;
    immediate
        .overnight_coupon
        .as_mut()
        .expect("overnight terms")
        .payment_lag_days = 0;
    let immediate_pv = CapFloorHullWhitePricer
        .price_internal(&immediate, &market, as_of)
        .expect("immediate HW price")
        .value
        .amount();

    assert!(delayed_pv.is_finite() && delayed_pv > 0.0);
    assert!(
        delayed_pv < immediate_pv,
        "positive-rate discounting should make the delayed contractual payment worth less: \
         delayed={delayed_pv}, immediate={immediate_pv}"
    );
}

#[test]
fn fixed_unpaid_hw_caplet_matches_standard_intrinsic_value() {
    let fixing_date = date(2024, 1, 2);
    let as_of = date(2024, 2, 15);
    let payment_date = date(2024, 4, 2);
    let mut caplet = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "FIXED-UNPAID-HW".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: fixing_date,
        maturity: payment_date,
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD-OIS".into(),
        index_id: None,
        forward_curve_id: "TEST-TERM-3M".into(),
        vol_surface_id: "UNUSED-VOL".into(),
    })
    .expect("caplet");
    caplet
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    caplet.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.012);
    let fixings = ScalarTimeSeries::new(
        "FIXING:TEST-TERM-3M",
        vec![(fixing_date, 0.07)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 5.0))
        .expect("insert market curve")
        .insert(flat_forward_with_tenor("TEST-TERM-3M", as_of, 0.12, 5.0))
        .expect("insert market curve")
        .insert_series(fixings);

    let standard = caplet
        .value(&market, as_of)
        .expect("standard fixed-unpaid price")
        .amount();
    let hw = CapFloorHullWhitePricer
        .price_internal(&caplet, &market, as_of)
        .expect("HW fixed-unpaid price")
        .value
        .amount();

    assert!(standard > 0.0);
    assert!(
        (hw - standard).abs() < 1.0e-8,
        "HW must discount the known intrinsic payoff through payment: {hw} vs {standard}"
    );
}

#[test]
fn fixed_compounded_caplet_survives_until_delayed_payment() {
    let accrual_start = date(2025, 1, 2);
    let accrual_end = date(2025, 4, 2);
    let as_of = date(2025, 4, 3);
    let mut caplet = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "FIXED-RFR-DELAYED".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: accrual_start,
        maturity: accrual_end,
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD-OIS".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-OIS".into(),
        vol_surface_id: "UNUSED-VOL".into(),
    })
    .expect("caplet");
    caplet.overnight_coupon = Some(OvernightCouponConvention {
        compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 },
        payment_lag_days: 2,
        fixing_calendar_id: Some("usny".into()),
        payment_calendar_id: Some("usny".into()),
        spread_compounding: OvernightSpreadCompounding::Exclude,
    });
    caplet
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    caplet.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.012);
    let calendar = calendar_by_id_strict("usny").expect("USNY calendar");
    let mut fixing_values = Vec::new();
    let mut observation_date = accrual_start;
    while observation_date < accrual_end {
        fixing_values.push((observation_date, 0.07));
        observation_date = observation_date
            .add_business_days(1, calendar)
            .expect("next observation")
            .min(accrual_end);
    }
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-OIS",
        fixing_values,
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 5.0))
        .expect("insert market curve")
        .insert(flat_forward_with_tenor("USD-SOFR-OIS", as_of, 0.12, 5.0))
        .expect("insert market curve")
        .insert_series(fixings);

    let standard = caplet
        .value(&market, as_of)
        .expect("standard delayed price")
        .amount();
    let hw = CapFloorHullWhitePricer
        .price_internal(&caplet, &market, as_of)
        .expect("HW delayed price")
        .value
        .amount();

    assert!(standard > 0.0);
    assert!(
        (hw - standard).abs() < 1.0e-8,
        "fixed compounded coupon must remain payable through 2025-04-04: {hw} vs {standard}"
    );
}

#[test]
fn compounded_sofr_hw_moment_match_agrees_with_seeded_mc() {
    let as_of = date(2024, 12, 2);
    let kappa = 0.05;
    let sigma = 0.012;
    let short_rate = 0.045;
    let mut caplet = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "SOFR-HW-MC-BENCHMARK".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04463071248553607,
        start_date: date(2025, 1, 2),
        maturity: date(2025, 4, 2),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD-OIS".into(),
        index_id: None,
        forward_curve_id: "USD-OIS".into(),
        vol_surface_id: "UNUSED-VOL".into(),
    })
    .expect("caplet");
    caplet.overnight_coupon = Some(OvernightCouponConvention {
        compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 },
        payment_lag_days: 2,
        fixing_calendar_id: Some("usny".into()),
        payment_calendar_id: Some("usny".into()),
        spread_compounding: OvernightSpreadCompounding::Exclude,
    });
    caplet
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(kappa);
    caplet.instrument_pricing_overrides.model_config.hw1f_sigma = Some(sigma);
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, short_rate, 5.0))
        .expect("insert market curve");
    let period = caplet.pricing_periods().expect("periods").remove(0);
    let projection = resolve_optioned_coupon(&caplet, &period, &market, as_of).expect("projection");
    assert!((projection.forward - 0.04463071248553607).abs() < 1e-12);

    assert_eq!(projection.fixing_date, date(2025, 3, 31));
    assert_eq!(projection.payment_date, date(2025, 4, 4));

    let analytical = CapFloorHullWhitePricer
        .price_internal(&caplet, &market, as_of)
        .expect("moment-match price")
        .value
        .amount();
    // Independent affine overnight-factor simulation evaluated offline
    // 2026-12-16. Exact HW joint transitions and pathwise bank discount,
    // 65,536 antithetic Philox pairs per row. USNY observations with one
    // cutoff day. The six 99% half-widths are below USD 3.61 and the
    // seed/grid spread is USD 2.15, within the USD 10 (0.1bp) budget.
    for (steps, seed, expected) in [
        (2, 0x5EED_50F5_u32, 471.76285300523136),
        (2, 0xC0FF_EE17, 470.79269786492785),
        (4, 0x5EED_50F5, 471.07896031801397),
        (4, 0xC0FF_EE17, 472.94150831939993),
        (8, 0x5EED_50F5, 472.80662115127916),
        (8, 0xC0FF_EE17, 472.04739595045237),
    ] {
        assert!(
            (analytical - expected).abs() < 10.0,
            "steps={steps}, seed={seed}, analytical={analytical}, MC={expected}"
        );
    }
    // The scheduled model admits a deterministic zero-volatility curve.
    // Offline DCF for a 10bp in-the-money coupon paid on April 4, USD.
    caplet.strike = rust_decimal::Decimal::try_from(0.04363071248553607).expect("strike");
    let config = &mut caplet.instrument_pricing_overrides.model_config;
    config.hw1f_sigma = None;
    config.hw1f_sigma_schedule = Some(
        finstack_quant_core::math::piecewise::PiecewiseConstantCurve::constant(0.)
            .expect("zero volatility"),
    );
    let deterministic = CapFloorHullWhitePricer
        .price_internal(&caplet, &market, as_of)
        .expect("deterministic price")
        .value
        .amount();
    assert!(
        (deterministic - 246.23750417572722).abs() < 1e-8,
        "deterministic={deterministic}"
    );
}

#[test]
fn constant_sigma_schedule_matches_scalar_hw_price() {
    let as_of = date(2024, 12, 2);
    let mut caplet = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "SOFR-HW-SCHEDULE".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2025, 1, 2),
        maturity: date(2025, 4, 2),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD-OIS".into(),
        index_id: None,
        forward_curve_id: "USD-OIS".into(),
        vol_surface_id: "UNUSED-VOL".into(),
    })
    .expect("caplet");
    caplet.overnight_coupon = Some(OvernightCouponConvention {
        compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 },
        payment_lag_days: 2,
        fixing_calendar_id: Some("usny".into()),
        payment_calendar_id: Some("usny".into()),
        spread_compounding: OvernightSpreadCompounding::Exclude,
    });
    caplet
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    caplet.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.012);
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.045, 5.0))
        .expect("insert market curve");
    let scalar = CapFloorHullWhitePricer
        .price_internal(&caplet, &market, as_of)
        .expect("scalar price")
        .value
        .amount();

    let mut scheduled = caplet;
    scheduled
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = None;
    scheduled
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma_schedule = Some(
        finstack_quant_core::math::piecewise::PiecewiseConstantCurve::constant(0.012)
            .expect("schedule"),
    );
    let schedule_price = CapFloorHullWhitePricer
        .price_internal(&scheduled, &market, as_of)
        .expect("schedule price")
        .value
        .amount();

    assert!((schedule_price - scalar).abs() < 1.0e-10);
}

#[test]
fn persisted_sigma_schedule_resolves_from_the_fitted_model() {
    let as_of = date(2024, 12, 2);
    let caplet = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "SOFR-HW-PERSISTED-SCHEDULE".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2025, 1, 2),
        maturity: date(2025, 4, 2),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD-OIS".into(),
        index_id: None,
        forward_curve_id: "USD-OIS".into(),
        vol_surface_id: "UNUSED-VOL".into(),
    })
    .expect("caplet");
    let mut market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.045, 5.0))
        .expect("insert market curve");
    let schedule = finstack_quant_core::math::piecewise::PiecewiseConstantCurve::new(
        vec![0.0, 1.0],
        vec![0.01, 0.02],
    )
    .expect("schedule");
    market
        .insert_cap_floor_hw1f_mut(CapFloorHullWhiteModel {
            key: caplet.hw1f_key(),
            base_date: as_of,
            kappa: 0.05,
            volatility: CapFloorHullWhiteVolatility::Piecewise(schedule),
        })
        .expect("piecewise model");

    let model = resolve_capfloor_hw1f_model_params(&caplet, &market, as_of).expect("model");

    assert_eq!(model.get_times()[0], 0.0);
    assert_eq!(model.get_values(), &[0.01, 0.02]);

    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;
    let options = PricingOptions::default().with_model(ModelKey::HullWhite1F);
    let result = caplet
        .price_with_metrics(&market, as_of, &[MetricId::HwSigmaVega], options.clone())
        .expect("the parallel sigma bump preserves the fitted schedule");
    assert!(result.get_measures()["hw_sigma_vega"].is_finite());

    let mut ambiguous = caplet;
    let config = &mut ambiguous.instrument_pricing_overrides.model_config;
    config.hw1f_mean_reversion = Some(0.05);
    config.hw1f_sigma = Some(0.01);
    let error = ambiguous
        .price_with_metrics(&market, as_of, &[MetricId::HwSigmaVega], options)
        .expect_err("a matching initial sigma cannot replace the rest of a fitted schedule");
    assert!(
        error
            .to_string()
            .contains("conflicts with the fitted volatility schedule"),
        "{error}"
    );
}
#[test]
fn selected_hw_greeks_route_to_the_model_without_a_black_surface() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
    use finstack_quant_valuations_core::pricer::PricingDispatch;
    use std::sync::Arc;
    let (as_of, cap, market) = example_cap_market();
    let result = cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta, MetricId::Gamma],
            PricingOptions::default().with_model(ModelKey::HullWhite1F),
        )
        .unwrap();
    // Independent 62-digit Decimal HW bond-ratio prices, 2026-12-16.
    // Offline central ±1bp projection shifts, USD per decimal rate
    // and per squared decimal rate. Allow the propagation of 1e-8 USD
    // precision in the three option marks through the rate stencil.
    assert!(
        (result.get_measures()["delta"] - 23_826_371.970_675_196).abs() < 1e-4,
        "delta={}",
        result.get_measures()["delta"]
    );
    assert!(
        (result.get_measures()["gamma"] - 1_817_724_846.597_502).abs() < 4.0,
        "gamma={}",
        result.get_measures()["gamma"]
    );
    // Routing contract. Compare the registry with a direct request
    // to the production Hull-White sensitivity calculator for this
    // instrument's forward curve. No Black surface is available.
    let mut context = MetricContext::new(
        Arc::new(cap.clone()),
        Arc::new(market),
        as_of,
        result.value,
        MetricContext::default_config(),
    );
    context.set_pricer_dispatch(PricingDispatch::registered(
        ModelKey::HullWhite1F,
        crate::RATES.shared_pricers(),
    ));
    for (id, second, tolerance) in [("delta", false, 1e-6), ("gamma", true, 1e-3)] {
        let direct =
            crate::rate_recalibration::hw1f_rate_greek(&context, &cap.forward_curve_id, second)
                .expect("selected model")
                .expect("Hull-White Greek");
        assert!(
            (result.get_measures()[id] - direct).abs() < tolerance,
            "{id}"
        );
    }
}

#[test]
fn overnight_hw_single_fixing_prices_and_unpublished_expiry() {
    let mut coupon = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "SOFR-HW-ONE-FIXING".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.0,
        start_date: date(2025, 2, 4),
        maturity: date(2025, 2, 5),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD-OIS".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-OIS".into(),
        vol_surface_id: "UNUSED".into(),
    })
    .expect("caplet");
    coupon.overnight_coupon = Some(OvernightCouponConvention {
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        payment_lag_days: 2,
        fixing_calendar_id: Some("usny".into()),
        payment_calendar_id: Some("usny".into()),
        spread_compounding: OvernightSpreadCompounding::Exclude,
    });
    coupon
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    coupon.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    let as_of = date(2025, 2, 3);
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.0, 5.0))
        .expect("discount")
        .insert(flat_forward_with_tenor("USD-SOFR-OIS", as_of, 0.0, 5.0))
        .expect("forward");

    // Offline Decimal at 65 and 92 digits. For one ATM observation and zero
    // carry, integrate the Gaussian positive part with payoff coefficient
    // N B(0,1/365) and OU density at 1/365. The knot splits the integral
    // of the squared diffusion kernel strictly inside that first day.
    for kind in [RateOptionType::Caplet, RateOptionType::Floorlet] {
        coupon.rate_option_type = kind;
        let scalar = CapFloorHullWhitePricer
            .price_internal(&coupon, &market, as_of)
            .expect("scalar")
            .value
            .amount();
        assert!((scalar - 0.5720200844419964).abs() < 1e-13);
        let mut limiting = coupon.clone();
        limiting
            .instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.0);
        let brownian = CapFloorHullWhitePricer
            .price_internal(&limiting, &market, as_of)
            .expect("zero reversion")
            .value
            .amount();
        assert!((brownian - 0.5720984473830214).abs() < 1e-13);
        limiting
            .instrument_pricing_overrides
            .model_config
            .hw1f_sigma = Some(0.0);
        assert_eq!(
            CapFloorHullWhitePricer
                .price_internal(&limiting, &market, as_of)
                .expect("deterministic")
                .value
                .amount(),
            0.0
        );
        for invalid in [Some(-0.01), Some(f64::NAN), None] {
            limiting
                .instrument_pricing_overrides
                .model_config
                .hw1f_sigma = invalid;
            assert!(
                CapFloorHullWhitePricer
                    .price_internal(&limiting, &market, as_of)
                    .is_err()
            );
        }

        let mut scheduled = coupon.clone();
        let config = &mut scheduled.instrument_pricing_overrides.model_config;
        config.hw1f_sigma = None;
        config.hw1f_sigma_schedule = Some(
            finstack_quant_core::math::piecewise::PiecewiseConstantCurve::new(
                vec![0.0, 0.001],
                vec![0.01, 0.02],
            )
            .expect("step volatility"),
        );
        let stepped = CapFloorHullWhitePricer
            .price_internal(&scheduled, &market, as_of)
            .expect("stepped")
            .value
            .amount();
        assert!((stepped - 0.974970478670959).abs() < 1e-13);
        let error = CapFloorHullWhitePricer
            .price_internal(&coupon, &market, date(2025, 2, 4))
            .expect_err("unpublished expiry cannot become a known intrinsic payoff");
        assert!(error.to_string().contains("live model horizon"), "{error}");
    }
}

#[test]
fn cap_hw_requires_one_eligible_parameter_source() {
    let (as_of, mut cap, mut market) = example_cap_market();
    market
        .insert_cap_floor_hw1f_mut(CapFloorHullWhiteModel {
            key: cap.hw1f_key(),
            base_date: date(2024, 1, 2),
            kappa: 0.05,
            volatility: CapFloorHullWhiteVolatility::Scalar(0.01),
        })
        .expect("fitted model");
    let error = CapFloorHullWhitePricer
        .price_internal(&cap, &market, as_of)
        .expect_err("a future calibration cannot price today's cap");
    assert!(error.to_string().contains("follows valuation"), "{error}");
    for kappa in [Some(-0.01), Some(f64::NAN), None] {
        let config = &mut cap.instrument_pricing_overrides.model_config;
        config.hw1f_mean_reversion = kappa;
        config.hw1f_sigma = Some(0.01);
        assert!(
            CapFloorHullWhitePricer
                .price_internal(&cap, &market, as_of)
                .is_err()
        );
    }
}
