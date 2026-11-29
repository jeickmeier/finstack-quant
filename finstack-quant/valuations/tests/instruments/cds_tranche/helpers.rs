//! Shared test fixtures and utilities for CDS tranche tests.

use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, HazardCurve,
};
use finstack_quant_core::money::Money;
pub use finstack_quant_test_utils::assert::{approx_eq, relative_eq};
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTrancheParams;
use std::sync::Arc;
use time::Month;

/// Standard base date for test scenarios
pub fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

/// Standard 5-year maturity date
pub fn maturity_5y() -> Date {
    Date::from_calendar_date(2030, Month::January, 1).unwrap()
}

fn with_imm_dates(mut tranche: CdsTranche) -> CdsTranche {
    tranche.date_regime =
        finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime::Standard;
    tranche.stub = finstack_quant_core::dates::StubKind::ShortBack;
    tranche
}

/// Create a standard discount curve for testing (USD-OIS)
pub fn standard_discount_curve() -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base_date())
        .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

/// Create a standard index hazard curve (CDX.NA.IG style)
pub fn standard_hazard_curve() -> HazardCurve {
    HazardCurve::builder("CDX.NA.IG.42")
        .base_date(base_date())
        .recovery_rate(0.40)
        .knots(vec![(1.0, 0.01), (3.0, 0.015), (5.0, 0.02), (10.0, 0.025)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap()
}

/// Create a standard base correlation curve.
///
/// The slope must be gentle enough to stay arbitrage-free at the tranchelet
/// level: a steeply rising base correlation (e.g. 0.25 → 0.45 over the
/// 3% → 7% strikes) pushes the equity-tranche EL *down* enough that the
/// tranchelet decomposition `EL(0,D) − EL(0,A)` goes negative at short
/// horizons (low PD) — genuine base-correlation arbitrage, which the tranche
/// pricer now rejects with an explicit error when arbitrage validation is
/// enabled (the default). The shape below was verified to keep
/// `EL(0,D) ≥ EL(0,A)` across all payment-date PDs for this index.
pub fn standard_correlation_curve() -> BaseCorrelationCurve {
    BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots(vec![
            (3.0, 0.25),  // 0-3% equity
            (7.0, 0.30),  // 0-7% junior mezzanine
            (10.0, 0.34), // 0-10% senior mezzanine
            (15.0, 0.40), // 0-15% senior
            (30.0, 0.50), // 0-30% super senior
        ])
        .build()
        .unwrap()
}

/// Create standard credit index data (homogeneous pool)
pub fn standard_credit_index() -> CreditIndexData {
    CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
        .index_credit_curve(Arc::new(standard_hazard_curve()))
        .base_correlation_curve(Arc::new(standard_correlation_curve()))
        .build()
        .unwrap()
}

/// Create a complete market context with standard curves
pub fn standard_market_context() -> MarketContext {
    MarketContext::new()
        .try_insert(standard_discount_curve())
        .expect("insert market curve")
        .try_insert(standard_hazard_curve())
        .expect("insert market curve")
        .try_insert(standard_correlation_curve())
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", standard_credit_index())
        .expect("standard credit index dependencies should exist")
}

/// Create a market whose index hazard curve carries a lossless replay recipe.
pub fn replayable_market_context() -> MarketContext {
    let discount = standard_discount_curve();
    let correlation = standard_correlation_curve();
    let source = MarketContext::new()
        .try_insert(discount)
        .expect("insert market curve")
        .try_insert(correlation.clone())
        .expect("insert market curve");
    let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve(
        &source,
        base_date(),
        "CDX.NA.IG.42",
        "CDX.NA.IG.42",
        "USD-OIS",
    )
    .expect("index hazard calibration should succeed");
    let index = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
        .index_credit_curve(Arc::new(hazard.clone()))
        .base_correlation_curve(Arc::new(correlation))
        .build()
        .expect("replayable credit index");
    source
        .try_insert(hazard)
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", index)
        .expect("replayable credit index dependencies should exist")
}

/// Create a market context with heterogeneous issuer curves
pub fn market_context_with_issuers(n: usize) -> MarketContext {
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date())
        .knots([(0.0, 1.0), (1.0, 0.97), (5.0, 0.84), (10.0, 0.68)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let index_curve = Arc::new(
        HazardCurve::builder("CDX.NA.IG.42")
            .base_date(base_date())
            .recovery_rate(0.40)
            .knots(vec![
                (1.0, 0.012),
                (3.0, 0.017),
                (5.0, 0.022),
                (10.0, 0.028),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .unwrap(),
    );

    let base_corr_curve = standard_correlation_curve();
    let mut market = MarketContext::new()
        .try_insert(discount_curve)
        .expect("insert market curve")
        .try_insert(Arc::clone(&index_curve))
        .expect("insert market curve")
        .try_insert(base_corr_curve.clone())
        .expect("insert market curve");

    let mut issuer_curves = finstack_quant_core::FxHashMap::default();
    for i in 0..n {
        let id = format!("ISSUER-{:03}", i + 1);
        let bump = (i as f64) * 0.001;
        let hz = HazardCurve::builder(id.as_str())
            .base_date(base_date())
            .recovery_rate(0.40)
            .knots(vec![
                (1.0, (0.012 + bump).min(0.2)),
                (3.0, (0.017 + bump).min(0.2)),
                (5.0, (0.022 + bump).min(0.2)),
                (10.0, (0.028 + bump).min(0.2)),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .unwrap();
        market = market.try_insert(hz.clone()).expect("insert market curve");
        issuer_curves.insert(id, Arc::new(hz));
    }

    let index = CreditIndexData::builder()
        .num_constituents(n as u16)
        .recovery_rate(0.40)
        .index_credit_curve(Arc::clone(&index_curve))
        .base_correlation_curve(Arc::new(base_corr_curve))
        .issuer_curves(issuer_curves)
        .build()
        .unwrap();

    market
        .insert_credit_index("CDX.NA.IG.42", index)
        .expect("heterogeneous credit index dependencies should exist")
}

/// Create standard mezzanine tranche (3-7%)
pub fn mezzanine_tranche() -> CdsTranche {
    let tranche_params = CdsTrancheParams::mezzanine_tranche(
        "CDX.NA.IG.42",
        42,
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        maturity_5y(),
        500.0, // 5% running coupon
    )
    .expect("valid tranche parameters");
    let schedule_params = ScheduleParams::quarterly_act360();
    with_imm_dates(
        CdsTranche::new(
            "CDX_IG42_3_7_5Y",
            &tranche_params,
            &schedule_params,
            finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime::Bespoke,
            finstack_quant_core::types::CurveId::from("USD-OIS"),
            finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
            PayReceive::Receive,
        )
        .expect("Valid tranche parameters"),
    )
}

/// Create equity tranche (0-3%)
pub fn equity_tranche() -> CdsTranche {
    let tranche_params = CdsTrancheParams::equity_tranche(
        "CDX.NA.IG.42",
        42,
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        maturity_5y(),
        1000.0, // 10% running coupon (typical for equity)
    )
    .expect("valid tranche parameters");
    let schedule_params = ScheduleParams::quarterly_act360();
    with_imm_dates(
        CdsTranche::new(
            "CDX_IG42_0_3_5Y",
            &tranche_params,
            &schedule_params,
            finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime::Bespoke,
            finstack_quant_core::types::CurveId::from("USD-OIS"),
            finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
            PayReceive::Receive,
        )
        .expect("Valid tranche parameters"),
    )
}

/// Create senior tranche (7-10%)
pub fn senior_tranche() -> CdsTranche {
    let tranche_params = CdsTrancheParams::new(
        "CDX.NA.IG.42",
        42,
        7.0,
        10.0,
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        maturity_5y(),
        100.0, // 1% running coupon (typical for senior)
    )
    .expect("valid tranche parameters");
    let schedule_params = ScheduleParams::quarterly_act360();
    with_imm_dates(
        CdsTranche::new(
            "CDX_IG42_7_10_5Y",
            &tranche_params,
            &schedule_params,
            finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime::Bespoke,
            finstack_quant_core::types::CurveId::from("USD-OIS"),
            finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
            PayReceive::Receive,
        )
        .expect("Valid tranche parameters"),
    )
}

/// Create custom tranche with specified parameters
pub fn custom_tranche(
    attach_pct: f64,
    detach_pct: f64,
    coupon_bp: f64,
    side: PayReceive,
) -> CdsTranche {
    let tranche_params = CdsTrancheParams::new(
        "CDX.NA.IG.42",
        42,
        attach_pct,
        detach_pct,
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        maturity_5y(),
        coupon_bp,
    )
    .expect("valid tranche parameters");
    let schedule_params = ScheduleParams::quarterly_act360();
    with_imm_dates(
        CdsTranche::new(
            "CDX_IG42_CUSTOM",
            &tranche_params,
            &schedule_params,
            finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime::Bespoke,
            finstack_quant_core::types::CurveId::from("USD-OIS"),
            finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
            side,
        )
        .expect("Valid tranche parameters"),
    )
}

/// Assertion helper: check value is finite and non-negative
pub fn assert_finite_non_negative(value: f64, context: &str) {
    assert!(
        value.is_finite(),
        "{}: value should be finite, got {}",
        context,
        value
    );
    assert!(
        value >= 0.0,
        "{}: value should be non-negative, got {}",
        context,
        value
    );
}
