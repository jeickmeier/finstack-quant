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
use finstack_quant_valuations::{
    instruments::fixed_income::bond::{Bond, CashflowSpec},
    metrics::MetricId,
};
use std::sync::Arc;
use time::macros::date;

#[test]
fn mixed_coupon_menu_retains_dv01_and_only_requests_margin_on_the_floater() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let fixed = Bond::fixed(
        "FIXED",
        Money::from((1_000_000_i64, Currency::USD)),
        Rate::from_decimal(0.05).unwrap(),
        as_of,
        maturity,
        StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();
    let mut frn = Bond::example_floating().unwrap();
    frn.id = "FRN".into();
    frn.issue_date = as_of;
    frn.maturity = maturity;
    if let CashflowSpec::Floating(spec) = &mut frn.cashflow_spec {
        spec.rate_spec.reset_lag_days = 0;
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
        for name in ["FIXED", "FRN"] {
            let row = result.get_position_value(name).unwrap();
            let priced = row.valuation_result.as_ref().unwrap();
            let dv01 = priced.metric(MetricId::Dv01).unwrap();
            assert!(dv01.is_finite() && dv01.abs() > 0.01);
            assert_eq!(
                Some(dv01),
                control
                    .get_position_value(name)
                    .unwrap()
                    .valuation_result
                    .as_ref()
                    .unwrap()
                    .metric(MetricId::Dv01)
            );
            assert!(row.risk_metrics_complete && row.risk_error.is_none());
            if name == "FIXED" {
                assert_eq!(row.inapplicable_metrics, [MetricId::DiscountMargin]);
                assert_eq!(priced.metric(MetricId::DiscountMargin), None);
            } else {
                assert!(row.inapplicable_metrics.is_empty());
                assert!(priced.metric(MetricId::DiscountMargin).unwrap().is_finite());
            }
        }
        // Projection is required even for PV. Neither policy may hide that error.
        assert!(value_portfolio(&book, &missing_forward, &cfg, &options).is_err());
    }
}
