//! Coupon-paying convertible bond and its market.

use crate::discount::discount_curve;
use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_fixed_income::convertible::ConvertibleBond;
use finstack_quant_valuations_fixed_income::{
    AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment,
};
use time::macros::date;

pub(crate) const NOTIONAL: f64 = 1000.0;
pub(crate) const CONVERSION_RATIO: f64 = 10.0;
const COUPON_RATE: f64 = 0.05;
pub(crate) const SPOT_PRICE: f64 = 150.0;
pub(crate) const VOL_STANDARD: f64 = 0.25;
pub(crate) const DIV_YIELD: f64 = 0.02;

pub(crate) fn issue_date() -> Date {
    date!(2025 - 01 - 01)
}

pub(crate) fn base_date() -> Date {
    date!(2025 - 01 - 01)
}

/// Set the convertible lattice size (`model_config.tree_steps`).
pub(crate) fn with_tree_steps(mut bond: ConvertibleBond, steps: usize) -> ConvertibleBond {
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(steps);
    bond
}

pub(crate) fn create_market_context(spot: f64, vol: f64, div_yield: f64) -> MarketContext {
    MarketContext::new()
        .insert(discount_curve("USD-OIS", base_date(), InterpStyle::Linear))
        .expect("insert market curve")
        .insert_price("AAPL", MarketScalar::unitless(spot).expect("valid scalar"))
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(vol).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(div_yield).expect("valid scalar"),
        )
}

pub(crate) fn create_standard_convertible() -> ConvertibleBond {
    let conversion_spec = ConversionSpec {
        ratio: Some(CONVERSION_RATIO),
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let fixed_coupon = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal::Decimal::from_f64_retain(COUPON_RATE).expect("benchmark coupon rate"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),

                day_count: DayCount::Act365F,

                business_day_convention: BusinessDayConvention::Following,

                calendar_id: Some("weekends_only".into()),

                stub: StubKind::None,

                grid: finstack_quant_core::dates::GridMode::Natural,

                payment_lag_days: 0,

                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    ConvertibleBond {
        id: "CONVERTIBLE".to_string().into(),
        notional: Money::new(NOTIONAL, Currency::USD).expect("valid money fixture"),
        issue_date: issue_date(),
        maturity: finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        quote_compounding: finstack_quant_core::math::Compounding::SEMI_ANNUAL,
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: None,
        conversion: conversion_spec,
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL-VOL".into(),
        div_yield_id: Some("AAPL-DIVYIELD".into()),
        call_put: None,
        soft_call_trigger: None,
        resolved_settlement: None,
        cashflow_spec:
            finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                fixed_coupon,
            ),
        settlement_days: None,
        recovery_rate: None,
        instrument_pricing_overrides:
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}
