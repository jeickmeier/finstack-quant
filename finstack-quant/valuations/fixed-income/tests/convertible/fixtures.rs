//! Common test fixtures and helpers for convertible bond testing.
//!
//! Provides standardized market contexts, bond configurations, and utility
//! functions to support comprehensive unit testing across all convertible
//! bond features.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use time::Month;

use finstack_quant_cashflows::builder::{
    CouponType, FixedCouponSpec, FloatingCouponSpec, FloatingRateSpec,
};
use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};
use finstack_quant_valuations_fixed_income::convertible::ConvertibleBond;
use finstack_quant_valuations_fixed_income::{
    AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment,
};

/// Standard test dates
pub mod dates {
    use super::*;

    pub fn issue() -> Date {
        Date::from_calendar_date(2025, Month::January, 1).unwrap()
    }

    pub fn maturity_1y() -> Date {
        Date::from_calendar_date(2026, Month::January, 1).unwrap()
    }

    pub fn maturity_5y() -> Date {
        Date::from_calendar_date(2030, Month::January, 1).unwrap()
    }

    pub fn base_date() -> Date {
        Date::from_calendar_date(2025, Month::January, 1).unwrap()
    }

    pub fn mid_date() -> Date {
        Date::from_calendar_date(2027, Month::July, 1).unwrap()
    }
}

/// Standard market parameters
pub mod market_params {
    /// Standard spot price for equity
    pub const SPOT_PRICE: f64 = 150.0;

    /// Low spot price (out of the money)
    pub const SPOT_LOW: f64 = 50.0;

    /// High spot price (deep in the money)
    pub const SPOT_HIGH: f64 = 250.0;

    /// Standard volatility
    pub const VOL_STANDARD: f64 = 0.25;

    /// Low volatility
    pub const VOL_LOW: f64 = 0.05;

    /// High volatility
    pub const VOL_HIGH: f64 = 0.50;

    /// Standard dividend yield
    pub const DIV_YIELD: f64 = 0.02;

    /// Risk-free rate (implied by discount curve)
    pub const RISK_FREE_RATE: f64 = 0.03;
}

/// Standard bond parameters
pub mod bond_params {
    /// Standard notional
    pub const NOTIONAL: f64 = 1000.0;

    /// Standard conversion ratio (shares per bond)
    pub const CONVERSION_RATIO: f64 = 10.0;

    /// Standard conversion price ($/share)
    pub const CONVERSION_PRICE: f64 = 100.0;

    /// Standard coupon rate
    pub const COUPON_RATE: f64 = 0.05;
}

/// Create standard market context with configurable parameters
pub fn create_market_context() -> MarketContext {
    create_market_context_with_params(
        market_params::SPOT_PRICE,
        market_params::VOL_STANDARD,
        market_params::DIV_YIELD,
    )
}

/// Market for the quarterly SOFR convertible, including its pre-issue fixing.
pub fn create_floating_market_context() -> MarketContext {
    let rate = market_params::RISK_FREE_RATE;
    create_market_context()
        .insert(
            ForwardCurve::flat("USD-SOFR-3M", dates::base_date(), rate, DayCount::Act360).unwrap(),
        )
        .unwrap()
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(time::macros::date!(2024 - 12 - 30), rate)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
}

/// Create market context with custom spot, volatility, and dividend yield
pub fn create_market_context_with_params(spot: f64, vol: f64, div_yield: f64) -> MarketContext {
    let base_date = dates::base_date();

    // Create flat discount curve at ~3% (df = e^(-0.03*t))
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (1.0, 0.9741), (10.0, 0.741)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    MarketContext::new()
        .insert(discount_curve)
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

/// Create market context with specific risk-free rate
pub fn create_market_context_with_rate(rate: f64) -> MarketContext {
    let base_date = dates::base_date();

    let df_10y = (-rate * 10.0).exp();
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (1.0, (-rate).exp()), (10.0, df_10y)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert_price(
            "AAPL",
            MarketScalar::unitless(market_params::SPOT_PRICE).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(market_params::VOL_STANDARD).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(market_params::DIV_YIELD).expect("valid scalar"),
        )
}

/// Create standard convertible bond with voluntary conversion
pub fn create_standard_convertible() -> ConvertibleBond {
    create_convertible_with_policy(ConversionPolicy::Voluntary)
}

/// Create convertible bond with specific conversion policy
pub fn create_convertible_with_policy(policy: ConversionPolicy) -> ConvertibleBond {
    let issue = dates::issue();
    let maturity = dates::maturity_5y();

    let conversion_spec = ConversionSpec {
        ratio: Some(bond_params::CONVERSION_RATIO),
        price: None,
        policy,
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let fixed_coupon = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal::Decimal::from_f64_retain(bond_params::COUPON_RATE).unwrap_or_default(),
        schedule: finstack_quant_cashflows::builder::ScheduleParams {
            frequency: Tenor::semi_annual(),

            day_count: DayCount::Act365F,

            business_day_convention: BusinessDayConvention::Following,

            calendar_id: "weekends_only".into(),

            stub: StubKind::None,

            end_of_month: false,

            payment_lag_days: 0,

            adjust_accrual_dates: false,
            roll_rule: finstack_quant_cashflows::builder::RollRule::None,
        },
    };

    ConvertibleBond {
        id: "TEST_CONVERTIBLE".to_string().into(),
        notional: Money::new(bond_params::NOTIONAL, Currency::USD).expect("valid money fixture"),
        issue_date: issue,
        maturity,
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: None,
        settlement_days: None,
        recovery_rate: None,
        conversion: conversion_spec,
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL-VOL".into(),
        div_yield_id: Some("AAPL-DIVYIELD".into()),
        call_put: None,
        soft_call_trigger: None,
        resolved_settlement: None,
        cashflow_spec: finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
            fixed_coupon,
        ),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

/// Create convertible bond with conversion price instead of ratio
pub fn create_convertible_with_conversion_price() -> ConvertibleBond {
    let issue = dates::issue();
    let maturity = dates::maturity_5y();

    let conversion_spec = ConversionSpec {
        ratio: None,
        price: Some(bond_params::CONVERSION_PRICE),
        policy: ConversionPolicy::Voluntary,
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let fixed_coupon = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal::Decimal::from_f64_retain(bond_params::COUPON_RATE).unwrap_or_default(),
        schedule: finstack_quant_cashflows::builder::ScheduleParams {
            frequency: Tenor::semi_annual(),

            day_count: DayCount::Act365F,

            business_day_convention: BusinessDayConvention::Following,

            calendar_id: "weekends_only".into(),

            stub: StubKind::None,

            end_of_month: false,

            payment_lag_days: 0,

            adjust_accrual_dates: false,
            roll_rule: finstack_quant_cashflows::builder::RollRule::None,
        },
    };

    ConvertibleBond {
        id: "TEST_CONVERTIBLE_PRICE".to_string().into(),
        notional: Money::new(bond_params::NOTIONAL, Currency::USD).expect("valid money fixture"),
        issue_date: issue,
        maturity,
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: None,
        settlement_days: None,
        recovery_rate: None,
        conversion: conversion_spec,
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL-VOL".into(),
        div_yield_id: Some("AAPL-DIVYIELD".into()),
        call_put: None,
        soft_call_trigger: None,
        resolved_settlement: None,
        cashflow_spec: finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
            fixed_coupon,
        ),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

/// Create convertible bond with floating coupon
pub fn create_floating_convertible() -> ConvertibleBond {
    let issue = dates::issue();
    let maturity = dates::maturity_1y();

    let conversion_spec = ConversionSpec {
        ratio: Some(bond_params::CONVERSION_RATIO),
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let floating = FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            gearing: rust_decimal::Decimal::try_from(1.0).expect("valid"),
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: Default::default(),
            reset_frequency: Tenor::quarterly(),
            index_tenor: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: finstack_quant_cashflows::builder::ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: finstack_quant_cashflows::builder::RollRule::None,
        },
    };

    ConvertibleBond {
        id: "TEST_FLOATING_CONVERTIBLE".to_string().into(),
        notional: Money::new(bond_params::NOTIONAL, Currency::USD).expect("valid money fixture"),
        issue_date: issue,
        maturity,
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: None,
        settlement_days: None,
        recovery_rate: None,
        conversion: conversion_spec,
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL-VOL".into(),
        div_yield_id: Some("AAPL-DIVYIELD".into()),
        call_put: None,
        soft_call_trigger: None,
        resolved_settlement: None,
        cashflow_spec: finstack_quant_valuations_fixed_income::bond::CashflowSpec::Floating(
            floating,
        ),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

/// Create convertible bond with call schedule
pub fn create_callable_convertible(call_date: Date, call_price_pct: f64) -> ConvertibleBond {
    let mut bond = create_standard_convertible();

    let mut call_put = CallPutSchedule::default();
    call_put.calls.push(CallPut {
        start: call_date,
        end: call_date,
        price_pct_of_par: call_price_pct,
        make_whole: None,
    });
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);

    bond.call_put = Some(call_put);
    bond
}

/// Create convertible bond with put schedule
pub fn create_puttable_convertible(put_date: Date, put_price_pct: f64) -> ConvertibleBond {
    let mut bond = create_standard_convertible();

    let mut call_put = CallPutSchedule::default();
    call_put.puts.push(CallPut {
        start: put_date,
        end: put_date,
        price_pct_of_par: put_price_pct,
        make_whole: None,
    });
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);

    bond.call_put = Some(call_put);
    bond
}

/// Create convertible bond with both call and put schedules
pub fn create_callable_puttable_convertible(
    call_date: Date,
    call_price_pct: f64,
    put_date: Date,
    put_price_pct: f64,
) -> ConvertibleBond {
    let mut bond = create_standard_convertible();

    let mut call_put = CallPutSchedule::default();
    call_put.calls.push(CallPut {
        start: call_date,
        end: call_date,
        price_pct_of_par: call_price_pct,
        make_whole: None,
    });
    call_put.puts.push(CallPut {
        start: put_date,
        end: put_date,
        price_pct_of_par: put_price_pct,
        make_whole: None,
    });
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);

    bond.call_put = Some(call_put);
    bond
}

/// Create zero-coupon convertible bond
pub fn create_zero_coupon_convertible() -> ConvertibleBond {
    let issue = dates::issue();
    let maturity = dates::maturity_5y();

    let conversion_spec = ConversionSpec {
        ratio: Some(bond_params::CONVERSION_RATIO),
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    ConvertibleBond {
        id: "TEST_ZERO_COUPON".to_string().into(),
        notional: Money::new(bond_params::NOTIONAL, Currency::USD).expect("valid money fixture"),
        issue_date: issue,
        maturity,
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: None,
        settlement_days: None,
        recovery_rate: None,
        conversion: conversion_spec,
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL-VOL".into(),
        div_yield_id: Some("AAPL-DIVYIELD".into()),
        call_put: None,
        soft_call_trigger: None,
        resolved_settlement: None,
        cashflow_spec: finstack_quant_valuations_fixed_income::bond::CashflowSpec::default(), // zero coupon
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

/// Calculate theoretical bond floor (PV of debt cashflows without conversion)
pub fn calculate_bond_floor(coupon_rate: f64, maturity_years: f64, risk_free_rate: f64) -> f64 {
    let periods = (maturity_years * 2.0) as usize; // semi-annual
    let coupon = coupon_rate / 2.0; // semi-annual coupon
    let discount_rate = risk_free_rate / 2.0; // semi-annual discount

    let mut pv = 0.0;
    for i in 1..=periods {
        pv += coupon / (1.0 + discount_rate).powi(i as i32);
    }
    pv += 1.0 / (1.0 + discount_rate).powi(periods as i32); // principal

    pv
}

/// Calculate theoretical conversion value
pub fn theoretical_conversion_value(spot: f64, conversion_ratio: f64) -> f64 {
    spot * conversion_ratio
}

/// Calculate theoretical parity
pub fn theoretical_parity(spot: f64, conversion_ratio: f64, notional: f64) -> f64 {
    theoretical_conversion_value(spot, conversion_ratio) / notional
}

/// Create market context with an issuer hazard curve.
///
/// The flat zero-recovery hazard curve `USD-CREDIT` has hazard rate
/// `credit_spread_bp / 10_000`, so the zero-recovery risky discount rate of
/// the cash component sits `credit_spread_bp` above the risk-free rate. It
/// exercises the TZ credit/equity decomposition path, which is skipped when
/// `credit_curve_id` is `None`.
#[allow(dead_code)] // Used by umbrella's calibration-pinned `test_credit_curve.rs` via #[path].
pub fn create_market_context_with_credit(credit_spread_bp: f64) -> MarketContext {
    let base_date = dates::base_date();
    let rf_rate = market_params::RISK_FREE_RATE;

    let rf_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        // The mid pillar lies on the linear-DF segment, so the curve is
        // unchanged; three pillars let the market roll one day for theta.
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (5.0, 0.5 * (1.0 + (-rf_rate * 10.0).exp())),
            (10.0, (-rf_rate * 10.0).exp()),
        ])
        .interp(InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let credit_curve = HazardCurve::flat(
        "USD-CREDIT",
        base_date,
        credit_spread_bp / 10_000.0,
        0.0,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .unwrap();

    MarketContext::new()
        .insert(rf_curve)
        .expect("insert market curve")
        .insert(credit_curve)
        .expect("insert market curve")
        .insert_price(
            "AAPL",
            MarketScalar::unitless(market_params::SPOT_PRICE).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(market_params::VOL_STANDARD).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(market_params::DIV_YIELD).expect("valid scalar"),
        )
}

/// Create convertible bond with a separate credit curve.
pub fn create_convertible_with_credit() -> ConvertibleBond {
    let mut bond = create_standard_convertible();
    bond.credit_curve_id = Some("USD-CREDIT".into());
    bond.recovery_rate = Some(0.0);
    bond
}

/// Tolerance for floating point comparisons
pub const TOLERANCE: f64 = 1e-9;

/// Relative tolerance for price comparisons (1%)
pub const PRICE_TOLERANCE_PCT: f64 = 0.01;

/// Clone `bond` with `instrument_pricing_overrides.model_config.tree_steps`
/// set to `steps` (the convertible lattice size).
pub fn with_tree_steps(bond: &ConvertibleBond, steps: usize) -> ConvertibleBond {
    let mut bond = bond.clone();
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(steps);
    bond
}
