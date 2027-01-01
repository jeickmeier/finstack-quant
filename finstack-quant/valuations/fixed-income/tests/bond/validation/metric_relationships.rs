//! Cross-metric validation tests.
//!
//! Tests fundamental relationships between bond metrics:
//! - Modified Duration = Macaulay Duration / (1 + YTM/m)
//! - DV01 ≈ Price × Modified Duration × 0.0001 (approximate relationship)
//! - Convexity and duration approximations
//!
//! ## Note on DV01 vs Duration
//!
//! The relationship `DV01 ≈ -Price × ModDur × 0.0001` is an **approximation** that
//! assumes both metrics use the same rate sensitivity. In practice:
//!
//! - **DV01**: Computed via parallel bump of the discount curve (continuous
//!   compounding on zero rates). Captures actual curve-based price change.
//!
//! - **Modified Duration**: Derived from YTM (periodic compounding, typically
//!   semi-annual). Represents yield-based sensitivity.
//!
//! For a par bond on a flat curve (coupon = yield), the difference is minimal
//! (typically 0.5-1.5%) because both methods are measuring the same underlying
//! rate sensitivity. The `BUMP_VS_ANALYTICAL` tolerance (1.5%) accounts for:
//! - Compounding convention differences (~0.6% for continuous vs semi-annual)
//! - Numerical precision in bump-and-reprice vs analytical formula

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::{Bond, CashflowSpec};
use time::macros::date;

fn create_flat_curve(rate: f64, base_date: Date, curve_id: &str) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        curve_id,
        base_date,
        &[1.0, 5.0, 10.0, 30.0].map(|t| (t, rate)),
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

#[test]
fn test_modified_macaulay_duration_relationship() {
    let as_of = date!(2025 - 01 - 01);
    let bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("DUR_REL".into())
                .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();

    let curve = create_flat_curve(0.06, as_of, "USD-OIS");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DurationMac, MetricId::DurationMod, MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let mac_dur = *result.get_measures().get("duration_mac").unwrap();
    let mod_dur = *result.get_measures().get("duration_mod").unwrap();
    let ytm = *result.get_measures().get("ytm").unwrap();

    // Ten USD 3 coupons and par, continuously discounted at 6%,
    // then solved on the semiannual Street clock from T+1 settlement.
    assert!((ytm - 0.06094).abs() < 0.0002);
    assert!((mac_dur - 4.38882).abs() < 0.01);
    assert!((mod_dur - 4.25906).abs() < 0.01);
}

#[test]
fn test_yield_dv01_duration_price_relationship() {
    // Test the direct relationship: Yield DV01 ≈ −Price × ModDur × 0.0001.
    //
    // This validates the new bond-specific yield-basis DV01 metric, which should
    // align tightly with modified duration because both are defined on the same
    // yield compounding basis.
    let as_of = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);

    // Use pricing override to ensure bond is at par (clean price = 100)
    let pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);

    let bond = Bond::builder()
        .id("DV01_REL".into())
        .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
        .cashflow_spec(
            CashflowSpec::fixed(0.08, Tenor::annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .issue_date(as_of)
        .maturity(maturity)
        .discount_curve_id("USD_DISC".into())
        .instrument_pricing_overrides(pricing_overrides)
        .call_put_opt(None)
        .attributes(Default::default())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .unwrap();

    let curve = create_flat_curve(0.08, as_of, "USD_DISC");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DurationMod, MetricId::YieldDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let mod_dur = *result.get_measures().get("duration_mod").unwrap();
    let yield_dv01 = *result.get_measures().get("yield_dv01").unwrap();
    let price = result.value.amount();

    assert!(
        yield_dv01 < 0.0,
        "Yield DV01 should be negative for fixed-rate bond"
    );

    // USD 100 par quote. Annual 8% coupons on ACT/365F with two
    // leap years give close to four years' exposure or four cents per bp.
    assert!((price - 100.0).abs() < 0.01);
    assert!((mod_dur - 3.99847).abs() < 0.01);
    assert!((yield_dv01 + 0.03998466).abs() < 0.00059);
}
