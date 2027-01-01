//! Spread duration tests for bonds.
//!
//! Bond spread duration is always the quote-reproducing Z-spread sensitivity,
//! even when canonical CS01 uses a hazard/par-CDS curve. These tests pin that
//! basis and the no-credit fallback.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::{
    Bond, BondSettlementConvention, CallPut, CallPutSchedule, CashflowSpec,
};
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

/// Build a 5Y fixed-rate bullet corporate bond quoted at 96.5.
fn bullet_5y(credit: bool) -> (Bond, MarketContext) {
    let as_of = date!(2025 - 01 - 06);
    let mut bond = {
    let __issue = as_of;
    let __maturity = date!(2030 - 01 - 06);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("SD-BULLET".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond builds");
    bond.cashflow_spec =
        CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Act365F).expect("finite coupon");
    bond.quote_compounding =
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN);
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(96.5);

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (7.0, 0.80)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve builds");
    let mut market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    if credit {
        bond.credit_curve_id = Some(CurveId::new("USD-CREDIT"));
        let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve(
            &market,
            as_of,
            "USD-CREDIT",
            "USD-CREDIT-ENTITY",
            "USD-OIS",
        )
        .expect("hazard calibration succeeds");
        market = market.insert(hazard).expect("insert market curve");
    }
    (bond, market)
}

struct SpreadMetrics {
    duration_mod: f64,
    spread_duration: f64,
    cs01: f64,
}

fn priced(credit: bool) -> SpreadMetrics {
    let (bond, market) = bullet_5y(credit);
    let as_of = date!(2025 - 01 - 06);
    let credit_risk_metric = MetricId::Cs01;
    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::DurationMod,
                MetricId::ZSpread,
                credit_risk_metric.clone(),
                MetricId::SpreadDuration,
            ],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("bond must emit spread_duration");
    let duration_mod = *result
        .get_measures()
        .get("duration_mod")
        .expect("duration_mod measure");
    let spread_duration = *result
        .get_measures()
        .get("spread_duration")
        .expect("spread_duration measure");
    let z_spread = *result
        .get_measures()
        .get("z_spread")
        .expect("z_spread measure");
    let cs01 = *result
        .get_measures()
        .get(credit_risk_metric.as_str())
        .expect("credit risk measure");
    // Independently solved annual spread from the T+1 dirty price of
    // USD 965,136.98630137, given the 7Y discount factor of 0.80.
    assert!((z_spread - 0.025_844_285_947_734_025).abs() < 1e-10);

    SpreadMetrics {
        duration_mod,
        spread_duration,
        cs01,
    }
}

// Offline ACT/365F bullet reference, USD 1m at 5%, settlement 2025-01-07.
// The leap-year coupon and weekend payment rolls are included. The spread
// duration in years and the USD price change use a one-sided 1bp shift.
const BULLET_SPREAD_DURATION: f64 = 4.287_644_061_369_574_5;
const BULLET_Z_CS01: f64 = -413.816_386_772_319_7;

/// A fixed-rate bullet with no credit curve takes the z-spread CS01 fallback,
/// so spread duration must reproduce modified duration (both measure the same
/// yield-basis sensitivity) — and must be **positive**, confirming the bond
/// CS01 path shares the structured-credit sign convention.
#[test]
fn fixed_rate_bullet_spread_duration_matches_modified_duration() {
    let metrics = priced(false);

    assert!(
        metrics.spread_duration > 0.0,
        "spread_duration must be positive for a long bond, got {}",
        metrics.spread_duration
    );
    assert!(
        (3.0..6.0).contains(&metrics.spread_duration),
        "a 5Y bullet's spread duration must be a sane number of years, got {}",
        metrics.spread_duration
    );

    assert!((metrics.spread_duration - BULLET_SPREAD_DURATION).abs() < 1e-10);
    assert!((metrics.cs01 - BULLET_Z_CS01).abs() < 1e-6);

    let rel = (metrics.spread_duration - metrics.duration_mod).abs() / metrics.duration_mod;
    assert!(
        rel < 0.01,
        "spread_duration ({}) must track duration_mod ({}) for a fixed-rate bullet; \
         relative difference {rel:.3e}",
        metrics.spread_duration,
        metrics.duration_mod
    );
}

/// A hazard curve changes canonical CS01 to the par-CDS bump basis, but must
/// not change spread duration away from the quote-reproducing Z-spread basis.
#[test]
fn credit_curve_bond_spread_duration_stays_on_z_spread_basis() {
    let metrics = priced(true);

    assert!(
        metrics.spread_duration > 0.0,
        "spread_duration must be positive for a long bond, got {}",
        metrics.spread_duration
    );
    assert!((metrics.spread_duration - BULLET_SPREAD_DURATION).abs() < 1e-10);
    // USD 0.10 exceeds 0.001 duration years on this dirty quote.
    assert!((metrics.cs01 - BULLET_Z_CS01).abs() > 0.10);
}

#[test]
fn callable_bond_spread_duration_uses_quote_reproducing_workout_path() {
    let as_of = date!(2025 - 01 - 06);
    let call_date = date!(2027 - 01 - 06);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let clean_quote = 105.0;
    let mut bond = {
    let __issue = date!(2023 - 01 - 06);
    let __maturity = date!(2032 - 01 - 06);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("SD-CALLABLE".into())
            .notional(notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond builds");
    bond.cashflow_spec =
        CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Act365F).expect("finite coupon");
    bond.quote_compounding =
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN);
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 3,
        settlement_calendar_id: Some("weekends_only".into()),
        ..Default::default()
    });
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: call_date,
            end: call_date,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_quote);

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (10.0, 0.65)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve builds");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::ZSpread,
                MetricId::SpreadDuration,
                MetricId::DirtyPrice,
            ],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("callable spread metrics");
    let z_spread = result.get_measures()["z_spread"];
    let spread_duration = result.get_measures()["spread_duration"];

    // Offline annual-rate solve for the 2025-01-09 settlement. The call
    // path pays USD 50,000 in 362 days and USD 1,050,000 in 727 days.
    // The 105 clean quote includes three days' ACT/365F accrued in dirty.
    let dirty = result.get_measures()[&MetricId::DirtyPrice];
    assert!(
        (dirty - 1_050_410.958_904_109_7).abs() < 0.10,
        "dirty = {dirty}"
    );
    assert!(
        (z_spread - (-0.020_029_686_790_364_32)).abs() < 1e-10,
        "z = {z_spread}"
    );
    // One-sided 1 bp duration in years, allowing for spread solver precision.
    assert!(
        (spread_duration - 1.899_437_245_276_907_5).abs() < 1e-10,
        "spread duration = {spread_duration}"
    );
}
