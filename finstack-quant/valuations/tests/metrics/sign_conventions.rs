//! Tests verifying documented sign conventions for all greeks across instruments.
//!
//! Validates that metric signs match market conventions as documented in METRICS.md:
//! - Long Call Delta: Positive
//! - Long Put Delta: Negative
//! - Long Vega: Positive (both calls and puts)
//! - Long Gamma: Positive (both calls and puts, long position)
//! - Long Theta: Negative (time decay)
//! - Long Rho: Positive for calls, negative for puts (rate increase benefits calls, hurts puts)
//! - Bond DV01: Negative (price falls as rates rise)
//! - CS01 (credit spread sensitivity):
//!   - Protection buyer: Positive (spread widening benefits protection leg)
//!   - Protection seller: Negative

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::SettlementType;
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::metrics::{MetricContext, MetricId};
use finstack_quant_valuations::pricer::STANDARD;
use finstack_quant_valuations_test_support::volatility::act365f_clock;
use std::sync::Arc;
use time::macros::date;

fn calibrated_cds_market(as_of: Date) -> MarketContext {
    let disc_curve = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).unwrap();
    let source = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");
    let hazard = crate::metrics::credit_support::calibrated_hazard_curve(
        &source,
        as_of,
        "HAZARD",
        "SIGN-CONVENTION-ENTITY",
        "USD-OIS",
    )
    .expect("hazard calibration should succeed");
    source.insert(hazard).expect("insert market curve")
}

fn create_option_market(
    as_of: Date,
    spot: f64,
    vol: f64,
    rate: f64,
    div_yield: f64,
) -> MarketContext {
    let disc_curve = DiscountCurve::flat("USD-OIS", as_of, rate, DayCount::Act365F).unwrap();

    let vol_surface = VolSurface::builder("AAPL_VOL")
        .expiry_clock(act365f_clock(as_of))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 100.0, 120.0])
        .row(&[vol, vol, vol])
        .row(&[vol, vol, vol])
        .row(&[vol, vol, vol])
        .build()
        .unwrap();

    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            "AAPL",
            MarketScalar::price(Money::new(spot, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "AAPL_DIV",
            MarketScalar::unitless(div_yield).expect("valid scalar"),
        )
}

#[test]
fn test_call_delta_positive() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let option = EquityOption {
        id: "CALL_TEST".into(),
        underlying_ticker: "AAPL".to_string(),
        strike: 100.0,
        option_type: OptionType::Call,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 100.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL_VOL".into(),
        div_yield_id: Some("AAPL_DIV".into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    };

    let market = create_option_market(as_of, 100.0, 0.25, 0.05, 0.02);
    let registry = STANDARD.metrics();
    let pv = option.value(&market, as_of).unwrap();
    let mut context = MetricContext::new(
        Arc::new(option),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );

    let results = registry.compute(&[MetricId::Delta], &mut context).unwrap();
    let delta = *results.get(&MetricId::Delta).unwrap();

    assert!(
        delta > 0.0,
        "Long call delta should be positive, got {}",
        delta
    );
}

#[test]
fn test_put_delta_negative() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let option = EquityOption {
        id: "PUT_TEST".into(),
        underlying_ticker: "AAPL".to_string(),
        strike: 100.0,
        option_type: OptionType::Put,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 100.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL_VOL".into(),
        div_yield_id: Some("AAPL_DIV".into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    };

    let market = create_option_market(as_of, 100.0, 0.25, 0.05, 0.02);
    let registry = STANDARD.metrics();
    let pv = option.value(&market, as_of).unwrap();
    let mut context = MetricContext::new(
        Arc::new(option),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );

    let results = registry.compute(&[MetricId::Delta], &mut context).unwrap();
    let delta = *results.get(&MetricId::Delta).unwrap();

    assert!(
        delta < 0.0,
        "Long put delta should be negative, got {}",
        delta
    );
}

#[test]
fn test_theta_negative_for_long_positions() {
    // Theta (time decay) should be negative for long option positions
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    for option_type in [OptionType::Call, OptionType::Put] {
        let option = EquityOption {
            id: "THETA_TEST".into(),
            underlying_ticker: "AAPL".to_string(),
            strike: 100.0,
            option_type,
            exercise_style: ExerciseStyle::European,
            expiry,
            payment_date: None,
            quantity: 100.0,
            currency: Currency::USD,
            day_count: DayCount::Act365F,
            settlement: SettlementType::Cash,
            exercise: None,
            discount_curve_id: "USD-OIS".into(),
            spot_id: "AAPL".into(),
            vol_surface_id: "AAPL_VOL".into(),
            div_yield_id: Some("AAPL_DIV".into()),
            discrete_dividends: Vec::new(),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            exercise_dates: None,
            attributes: Default::default(),
        };

        let market = create_option_market(as_of, 100.0, 0.25, 0.05, 0.02);
        let registry = STANDARD.metrics();
        let pv = option.value(&market, as_of).unwrap();
        let mut context = MetricContext::new(
            Arc::new(option),
            Arc::new(market),
            as_of,
            pv,
            MetricContext::default_config(),
        );

        let results = registry.compute(&[MetricId::Theta], &mut context).unwrap();
        let theta = *results.get(&MetricId::Theta).unwrap();

        assert!(
            theta < 0.0,
            "Theta should be strictly negative for long {} option with 1Y expiry, got {}",
            if matches!(option_type, OptionType::Call) {
                "call"
            } else {
                "put"
            },
            theta
        );
    }
}

#[test]
fn test_bond_dv01_negative() {
    // Signed parallel DV01 reports the change per positive basis point.
    // When rates rise by 1bp, bond prices fall, so dv01 < 0 for a long position
    let as_of = date!(2025 - 01 - 01);
    let bond = {
    let __issue = as_of;
    let __maturity = date!(2030 - 01 - 01);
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
            .id("DV01_TEST".into())
            .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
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
    .unwrap();

    let disc_curve = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).unwrap();

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");
    let registry = STANDARD.metrics();
    let pv = bond.value(&market, as_of).unwrap();
    let mut context = MetricContext::new(
        Arc::new(bond),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );

    let results = registry.compute(&[MetricId::Dv01], &mut context).unwrap();
    let dv01 = *results.get(&MetricId::Dv01).unwrap();

    assert!(dv01 < 0.0, "Bond DV01 should be negative, got {}", dv01);
}

#[test]
fn test_vega_always_positive() {
    // Vega should be positive for long option positions (both calls and puts)
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    for option_type in [OptionType::Call, OptionType::Put] {
        let option = EquityOption {
            id: "VEGA_TEST".into(),
            underlying_ticker: "AAPL".to_string(),
            strike: 100.0,
            option_type,
            exercise_style: ExerciseStyle::European,
            expiry,
            payment_date: None,
            quantity: 100.0,
            currency: Currency::USD,
            day_count: DayCount::Act365F,
            settlement: SettlementType::Cash,
            exercise: None,
            discount_curve_id: "USD-OIS".into(),
            spot_id: "AAPL".into(),
            vol_surface_id: "AAPL_VOL".into(),
            div_yield_id: Some("AAPL_DIV".into()),
            discrete_dividends: Vec::new(),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            exercise_dates: None,
            attributes: Default::default(),
        };

        let market = create_option_market(as_of, 100.0, 0.25, 0.05, 0.02);
        let registry = STANDARD.metrics();
        let pv = option.value(&market, as_of).unwrap();
        let mut context = MetricContext::new(
            Arc::new(option),
            Arc::new(market),
            as_of,
            pv,
            MetricContext::default_config(),
        );

        let results = registry.compute(&[MetricId::Vega], &mut context).unwrap();
        let vega = *results.get(&MetricId::Vega).unwrap();

        assert!(
            vega > 0.0,
            "Vega should be positive for long {} option, got {}",
            if matches!(option_type, OptionType::Call) {
                "call"
            } else {
                "put"
            },
            vega
        );
    }
}

#[test]
fn test_gamma_always_positive() {
    // Gamma should be positive for long option positions (both calls and puts)
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    for option_type in [OptionType::Call, OptionType::Put] {
        let option = EquityOption {
            id: "GAMMA_TEST".into(),
            underlying_ticker: "AAPL".to_string(),
            strike: 100.0,
            option_type,
            exercise_style: ExerciseStyle::European,
            expiry,
            payment_date: None,
            quantity: 100.0,
            currency: Currency::USD,
            day_count: DayCount::Act365F,
            settlement: SettlementType::Cash,
            exercise: None,
            discount_curve_id: "USD-OIS".into(),
            spot_id: "AAPL".into(),
            vol_surface_id: "AAPL_VOL".into(),
            div_yield_id: Some("AAPL_DIV".into()),
            discrete_dividends: Vec::new(),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            exercise_dates: None,
            attributes: Default::default(),
        };

        let market = create_option_market(as_of, 100.0, 0.25, 0.05, 0.02);
        let registry = STANDARD.metrics();
        let pv = option.value(&market, as_of).unwrap();
        let mut context = MetricContext::new(
            Arc::new(option),
            Arc::new(market),
            as_of,
            pv,
            MetricContext::default_config(),
        );

        let results = registry.compute(&[MetricId::Gamma], &mut context).unwrap();
        let gamma = *results.get(&MetricId::Gamma).unwrap();

        assert!(
            gamma >= 0.0,
            "Gamma should be non-negative for long {} option, got {}",
            if matches!(option_type, OptionType::Call) {
                "call"
            } else {
                "put"
            },
            gamma
        );
    }
}

#[test]
fn test_call_rho_positive() {
    // Call rho should be positive (rate increase benefits calls)
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let option = EquityOption {
        id: "CALL_RHO_TEST".into(),
        underlying_ticker: "AAPL".to_string(),
        strike: 100.0,
        option_type: OptionType::Call,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 100.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL_VOL".into(),
        div_yield_id: Some("AAPL_DIV".into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    };

    let market = create_option_market(as_of, 100.0, 0.25, 0.05, 0.02);
    let registry = STANDARD.metrics();
    let pv = option.value(&market, as_of).unwrap();
    let mut context = MetricContext::new(
        Arc::new(option),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );

    let results = registry.compute(&[MetricId::Rho], &mut context).unwrap();
    let rho = *results.get(&MetricId::Rho).unwrap();

    assert!(rho > 0.0, "Call rho should be positive, got {}", rho);
}

#[test]
fn test_put_rho_negative() {
    // Put rho should be negative (rate increase hurts puts)
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let option = EquityOption {
        id: "PUT_RHO_TEST".into(),
        underlying_ticker: "AAPL".to_string(),
        strike: 100.0,
        option_type: OptionType::Put,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 100.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL_VOL".into(),
        div_yield_id: Some("AAPL_DIV".into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    };

    let market = create_option_market(as_of, 100.0, 0.25, 0.05, 0.02);
    let registry = STANDARD.metrics();
    let pv = option.value(&market, as_of).unwrap();
    let mut context = MetricContext::new(
        Arc::new(option),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );

    let results = registry.compute(&[MetricId::Rho], &mut context).unwrap();
    let rho = *results.get(&MetricId::Rho).unwrap();

    assert!(rho < 0.0, "Put rho should be negative, got {}", rho);
}

#[test]
fn test_cds_cs01_protection_buyer_positive() {
    // Protection buyer CS01 should be positive: when spreads widen, the protection
    // leg value increases more than premium payments owed, benefiting the buyer.
    // This is the market-standard directional sign convention.
    let as_of = date!(2025 - 01 - 01);

    let cds = crate::metrics::credit_support::cds_buy_protection(
        "CS01_BUY_TEST",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        200.0, // 200bp spread
        as_of,
        date!(2030 - 01 - 01),
        "USD-OIS",
        "HAZARD",
    )
    .expect("CDS construction should succeed");

    let market = calibrated_cds_market(as_of);

    let result = cds
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01],
            crate::metrics::credit_support::pricing_options(),
        )
        .unwrap();
    let cs01 = result.get_measures()[MetricId::Cs01.as_str()];

    // Protection buyer benefits from spread widening, so CS01 > 0
    assert!(
        cs01 > 0.0,
        "Protection buyer CS01 should be positive, got {}",
        cs01
    );
}

#[test]
fn test_cds_cs01_protection_seller_negative() {
    // Protection seller CS01 should be negative: when spreads widen, the seller's
    // liability increases more than premium income, hurting the seller.
    // This validates that CS01 sign correctly reflects position direction.
    let as_of = date!(2025 - 01 - 01);

    let cds = crate::metrics::credit_support::cds_sell_protection(
        "CS01_SELL_TEST",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        200.0, // 200bp spread
        as_of,
        date!(2030 - 01 - 01),
        "USD-OIS",
        "HAZARD",
    )
    .expect("CDS construction should succeed");

    let market = calibrated_cds_market(as_of);

    let result = cds
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01],
            crate::metrics::credit_support::pricing_options(),
        )
        .unwrap();
    let cs01 = result.get_measures()[MetricId::Cs01.as_str()];

    // Protection seller is hurt by spread widening, so CS01 < 0
    assert!(
        cs01 < 0.0,
        "Protection seller CS01 should be negative, got {}",
        cs01
    );
}

#[test]
fn test_cds_cs01_opposite_signs() {
    // Verify that buy and sell protection CS01 have opposite signs for the same market.
    // This is a fundamental property: they are opposite positions.
    let as_of = date!(2025 - 01 - 01);

    let cds_buy = crate::metrics::credit_support::cds_buy_protection(
        "CS01_BUY",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        200.0,
        as_of,
        date!(2030 - 01 - 01),
        "USD-OIS",
        "HAZARD",
    )
    .expect("CDS construction should succeed");

    let cds_sell = crate::metrics::credit_support::cds_sell_protection(
        "CS01_SELL",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        200.0,
        as_of,
        date!(2030 - 01 - 01),
        "USD-OIS",
        "HAZARD",
    )
    .expect("CDS construction should succeed");

    let market = calibrated_cds_market(as_of);

    // Compute CS01 for buy protection
    let results_buy = cds_buy
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01],
            crate::metrics::credit_support::pricing_options(),
        )
        .unwrap();
    let cs01_buy = results_buy.get_measures()[MetricId::Cs01.as_str()];

    // Compute CS01 for sell protection
    let results_sell = cds_sell
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01],
            crate::metrics::credit_support::pricing_options(),
        )
        .unwrap();
    let cs01_sell = results_sell.get_measures()[MetricId::Cs01.as_str()];

    // Buy and sell should have opposite signs
    assert!(
        cs01_buy > 0.0 && cs01_sell < 0.0,
        "Buy CS01 ({}) and sell CS01 ({}) should have opposite signs",
        cs01_buy,
        cs01_sell
    );

    // Their magnitudes should be approximately equal
    let diff_pct = ((cs01_buy.abs() - cs01_sell.abs()) / cs01_buy.abs()).abs();
    assert!(
        diff_pct < 0.01,
        "Buy and sell CS01 magnitudes should be approximately equal: buy={}, sell={}, diff={:.2}%",
        cs01_buy.abs(),
        cs01_sell.abs(),
        diff_pct * 100.0
    );
}

#[test]
fn put_call_parity_pair_matches_independent_prices() {
    // Put-Call Parity: C - P = S·exp(-q·T) - K·exp(-r·T)
    // This fundamental arbitrage relationship validates consistency of option pricing.
    // For ATM options, C - P ≈ (forward - strike) * DF when forward ≈ spot * exp((r-q)*T)

    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let spot = 100.0;
    let strike = 100.0; // ATM
    let rate = 0.05;
    let div_yield = 0.02;
    let vol = 0.25;

    // Create call option
    let call = EquityOption {
        id: "PARITY_CALL".into(),
        underlying_ticker: "AAPL".to_string(),
        strike,
        option_type: OptionType::Call,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 1.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL_VOL".into(),
        div_yield_id: Some("AAPL_DIV".into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    };

    // Create put option with same parameters
    let put = EquityOption {
        id: "PARITY_PUT".into(),
        underlying_ticker: "AAPL".to_string(),
        strike,
        option_type: OptionType::Put,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 1.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL_VOL".into(),
        div_yield_id: Some("AAPL_DIV".into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    };

    let market = create_option_market(as_of, spot, vol, rate, div_yield);

    // Price both options
    let call_pv = call.value(&market, as_of).unwrap();
    let put_pv = put.value(&market, as_of).unwrap();

    // Independent Black–Scholes prices, USD per share, 366 ACT/365F days
    // with 5% continuous discounting and 2% dividends. Each side must
    // agree to half a cent so the price difference stays within 0.5%.
    assert!((call_pv.amount() - 11.140_031_392_782_15).abs() < 0.005);
    assert!((put_pv.amount() - 8.235_447_669_066_254).abs() < 0.005);
}

#[test]
fn put_call_parity_pair_matches_independent_deltas() {
    // Derivative of put-call parity with respect to spot:
    // ∂/∂S (C - P) = ∂/∂S (S·exp(-q·T) - K·exp(-r·T))
    // Delta_C - Delta_P = exp(-q·T)
    // For small div yield: Delta_C - Delta_P ≈ 1 (normalized per share)

    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let spot = 100.0;
    let strike = 100.0;
    let rate = 0.05;
    let div_yield = 0.02;
    let vol = 0.25;

    let call = EquityOption {
        id: "DELTA_PARITY_CALL".into(),
        underlying_ticker: "AAPL".to_string(),
        strike,
        option_type: OptionType::Call,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 1.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL_VOL".into(),
        div_yield_id: Some("AAPL_DIV".into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    };

    let put = EquityOption {
        id: "DELTA_PARITY_PUT".into(),
        underlying_ticker: "AAPL".to_string(),
        strike,
        option_type: OptionType::Put,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 1.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL_VOL".into(),
        div_yield_id: Some("AAPL_DIV".into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    };

    let market = create_option_market(as_of, spot, vol, rate, div_yield);
    let registry = STANDARD.metrics();

    // Compute deltas
    let call_pv = call.value(&market, as_of).unwrap();
    let mut call_context = MetricContext::new(
        Arc::new(call),
        Arc::new(market.clone()),
        as_of,
        call_pv,
        MetricContext::default_config(),
    );
    let call_results = registry
        .compute(&[MetricId::Delta], &mut call_context)
        .unwrap();
    let call_delta = *call_results.get(&MetricId::Delta).unwrap();

    let put_pv = put.value(&market, as_of).unwrap();
    let mut put_context = MetricContext::new(
        Arc::new(put),
        Arc::new(market),
        as_of,
        put_pv,
        MetricContext::default_config(),
    );
    let put_results = registry
        .compute(&[MetricId::Delta], &mut put_context)
        .unwrap();
    let put_delta = *put_results.get(&MetricId::Delta).unwrap();

    // Independent Black–Scholes deltas for the same parity pair. An
    // absolute bound of 0.004 per leg keeps the gap within 1% of carry.
    assert!((call_delta - 0.585_050_120_519_372_6).abs() < 0.004);
    assert!((put_delta - (-0.395_094_844_742_503_84)).abs() < 0.004);
}
