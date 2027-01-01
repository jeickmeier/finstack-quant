//! Tests for graceful metric calculation error handling.
//!
//! Verifies strict metric calculation behavior.
//!
//! - In strict mode (default), unknown/missing metrics return errors.

use finstack_quant_core::Error;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId, MetricRegistry};
use std::sync::Arc;
use time::macros::date;

#[test]
fn test_missing_metric_errors_in_strict_mode() {
    // Create a simple bond
    let bond = {
        let __issue = date!(2024 - 01 - 01);
        let __maturity = date!(2025 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
                .id("TEST_BOND".into())
                .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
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
                .discount_curve_id("USD_OIS".into())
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

    // Create a market context (empty for this test)
    let market = MarketContext::new();

    let as_of = date!(2024 - 06 - 01);
    let base_value = Money::new(1000.0, Currency::USD).expect("valid money fixture");

    // Create context
    let instrument_arc: Arc<dyn Instrument> = Arc::new(bond);
    let mut context = MetricContext::new(
        instrument_arc,
        Arc::new(market),
        as_of,
        base_value,
        MetricContext::default_config(),
    );

    // Create empty registry
    let registry = MetricRegistry::new();

    // Try to compute a metric that doesn't exist (e.g., Ytm)
    let metrics = vec![MetricId::Ytm];
    let result = registry.compute(&metrics, &mut context);

    match result {
        Err(Error::UnknownMetric { metric_id, .. }) => {
            assert_eq!(metric_id, "ytm");
        }
        Err(other) => panic!("unexpected error: {}", other),
        Ok(_) => panic!("expected strict mode to error on missing metric"),
    }
}
