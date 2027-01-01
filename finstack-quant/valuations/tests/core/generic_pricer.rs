//! The generic instrument pricer over built-in instruments.

use finstack_quant_valuations::instruments::pricing::GenericInstrumentPricer;
use finstack_quant_valuations::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError,
};

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use time::macros::date;

#[test]
fn test_generic_pricer_keys() {
    // Test the new discounting() convenience method
    let bond_pricer = GenericInstrumentPricer::<
        finstack_quant_valuations::instruments::fixed_income::bond::Bond,
    >::discounting(InstrumentType::Bond);
    assert_eq!(
        bond_pricer.key(),
        PricerKey::new(InstrumentType::Bond, ModelKey::Discounting)
    );

    let deposit_pricer = GenericInstrumentPricer::<
        finstack_quant_valuations::instruments::rates::deposit::Deposit,
    >::discounting(InstrumentType::Deposit);
    assert_eq!(
        deposit_pricer.key(),
        PricerKey::new(InstrumentType::Deposit, ModelKey::Discounting)
    );
}

#[test]
fn test_generic_instrument_pricer_with_model_key() {
    // Test that GenericInstrumentPricer works with any model key
    let pricer = GenericInstrumentPricer::<
        finstack_quant_valuations::instruments::fixed_income::bond::Bond,
    >::new(InstrumentType::Bond, ModelKey::HazardRate);
    assert_eq!(
        pricer.key(),
        PricerKey::new(InstrumentType::Bond, ModelKey::HazardRate)
    );
}

#[test]
fn generic_pricer_attaches_instrument_and_model_context_to_failures() {
    let bond = {
    let __issue = date!(2025 - 01 - 01);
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
            .id("GENERIC-CTX".into())
            .notional(Money::from((100_i64, Currency::USD)))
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
    .expect("bond");
    let pricer = GenericInstrumentPricer::<
        finstack_quant_valuations::instruments::fixed_income::bond::Bond,
    >::discounting(InstrumentType::Bond);

    let err = pricer
        .price_dyn(&bond, &MarketContext::new(), date!(2025 - 01 - 01))
        .expect_err("missing discount curve must fail");

    match err {
        PricingError::MissingMarketData {
            missing_id,
            context,
        } => {
            assert_eq!(missing_id, "USD-OIS");
            assert_eq!(context.instrument_id.as_deref(), Some("GENERIC-CTX"));
            assert_eq!(context.instrument_type, Some(InstrumentType::Bond));
            assert_eq!(context.model, Some(ModelKey::Discounting));
        }
        other => panic!("expected missing market data, got {other:?}"),
    }
    // The kind survives the lossy conversion into the core error: a host
    // binding maps `NotFound` to `KeyError`, not `RuntimeError`.
    let core: finstack_quant_core::Error = pricer
        .price_dyn(&bond, &MarketContext::new(), date!(2025 - 01 - 01))
        .expect_err("missing discount curve must fail")
        .into();
    assert_eq!(core.kind(), finstack_quant_core::ErrorKind::NotFound);
}

#[test]
fn generic_pricer_raw_path_attaches_context_to_failures() {
    let bond = {
    let __issue = date!(2025 - 01 - 01);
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
            .id("GENERIC-RAW-CTX".into())
            .notional(Money::from((100_i64, Currency::USD)))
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
    .expect("bond");
    let pricer = GenericInstrumentPricer::<
        finstack_quant_valuations::instruments::fixed_income::bond::Bond,
    >::discounting(InstrumentType::Bond);

    let err = pricer
        .price_raw_dyn(&bond, &MarketContext::new(), date!(2025 - 01 - 01))
        .expect_err("missing discount curve must fail");

    match err {
        PricingError::MissingMarketData { context, .. } => {
            assert_eq!(context.instrument_id.as_deref(), Some("GENERIC-RAW-CTX"));
            assert_eq!(context.instrument_type, Some(InstrumentType::Bond));
            assert_eq!(context.model, Some(ModelKey::Discounting));
        }
        other => panic!("expected missing market data, got {other:?}"),
    }
}
