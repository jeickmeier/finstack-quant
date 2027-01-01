//! Portfolio risk menus must distinguish coupon eligibility from pricing failures.

use finstack_quant_core::{
    config::FinstackConfig,
    currency::Currency,
    dates::{DayCount, StubKind},
    market_data::{
        context::MarketContext,
        term_structures::{DiscountCurve, ForwardCurve},
    },
    money::Money,
    types::Rate,
};
use finstack_quant_portfolio::{
    Portfolio,
    position::{Position, PositionUnit},
    types::Entity,
    valuation::{PortfolioValuationOptions, RequestedMetrics, value_portfolio},
};
use finstack_quant_valuations::{instruments::fixed_income::bond::Bond, metrics::MetricId};
use std::sync::Arc;
use time::macros::date;

#[test]
fn mixed_coupon_menu_retains_dv01_and_only_requests_margin_on_the_floater() {
    // Trade before the first reset. Preserve the published two-day fixing lag.
    let as_of = date!(2024 - 12 - 27);
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let fixed = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).unwrap();
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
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
            .id("FIXED".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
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
    let mut frn = Bond::example_floating().unwrap();
    frn.id = "FRN".into();
    frn.issue_date = issue;
    frn.maturity = maturity;
    // Set T+3 settlement so the Dec 27 trade settles on Jan 2 (>= issue_date Jan 1)
    // without relying on silent pre-issue settlement clamping (VALUATIONS-BONDS-02 §1).
    if let Some(conv) = frn.settlement_convention.as_mut() {
        conv.settlement_days = 3;
    }
    let mut book = Portfolio::builder("MIXED")
        .base_currency(Currency::USD)
        .entity(Entity::new("E"))
        .as_of(as_of);
    for bond in [fixed, frn] {
        let id = bond.id.to_string();
        book = book.position(
            Position::new(
                id.clone(),
                "E",
                id,
                Arc::new(bond),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
    }
    let book = book.build().unwrap();
    let missing_forward = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).unwrap())
        .unwrap();
    let market = missing_forward
        .clone()
        .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.045, DayCount::Act365F).unwrap())
        .unwrap();
    let cfg = FinstackConfig::default();
    let control =
        value_portfolio(&book, &market, &cfg, &PortfolioValuationOptions::default()).unwrap();
    for strict_risk in [true, false] {
        let options = PortfolioValuationOptions {
            strict_risk,
            metrics: RequestedMetrics::Only(vec![MetricId::Dv01, MetricId::DiscountMargin]),
        };
        let result = value_portfolio(&book, &market, &cfg, &options).unwrap();
        // QuantLib USNY fixed and weekends-only FRN payments. USNY resets,
        // SOFR calendar T+2 index value and three-month maturity. Central
        // ±1 bp ACT/365F discount and 3M forward repricing on USD 1m,
        // 5% fixed semiannual and SOFR plus 150 bp quarterly ACT/360.
        for (name, expected) in [("FIXED", -470.77147151279496), ("FRN", -24.186903662863187)] {
            let row = result.get_position_value(name).unwrap();
            let priced = row.valuation_result.as_ref().unwrap();
            let dv01 = priced.metric(MetricId::Dv01).unwrap();
            assert!((dv01 - expected).abs() < 1e-7, "{name} {dv01}");
            let standard = control
                .get_position_value(name)
                .unwrap()
                .valuation_result
                .as_ref()
                .unwrap()
                .metric(MetricId::Dv01)
                .unwrap();
            assert!((standard - expected).abs() < 1e-7);
            assert!(row.risk_metrics_complete && row.risk_error.is_none());
            if name == "FIXED" {
                assert_eq!(row.inapplicable_metrics, [MetricId::DiscountMargin]);
                assert_eq!(priced.metric(MetricId::DiscountMargin), None);
            } else {
                assert!(row.inapplicable_metrics.is_empty());
                // The model is also the unquoted settlement target, so the
                // additive spread to that discount curve is zero.
                let dm = priced.metric(MetricId::DiscountMargin).unwrap();
                assert!(dm.abs() < 1e-9, "{dm}");
            }
        }
        // Projection is required even for PV. Neither policy may hide that error.
        assert!(value_portfolio(&book, &missing_forward, &cfg, &options).is_err());
    }
}
