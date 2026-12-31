//! Aggregation grouping and df tests for portfolio.

use crate::common::*;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use std::sync::Arc;
use time::Duration;

#[test]
fn dataframe_exports_have_expected_columns() {
    let as_of = base_date();
    let end_date = as_of + Duration::days(30);

    let dep = Deposit::builder()
        .id("D".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(end_date)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let p = Position::new("P", "E", "D", Arc::new(dep), 1.0, PositionUnit::Units).unwrap();

    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(p)
        .build()
        .unwrap();

    let market = market_with_usd();
    let config = FinstackConfig::default();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &config,
        &Default::default(),
    )
    .unwrap();
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();

    let table_pos = finstack_quant_portfolio::dataframe::positions_to_table(&valuation).unwrap();
    let table_m = finstack_quant_portfolio::dataframe::metrics_to_table(&metrics).unwrap();
    let table_ma =
        finstack_quant_portfolio::dataframe::aggregated_metrics_to_table(&metrics).unwrap();

    let pos_cols: Vec<&str> = table_pos
        .get_columns()
        .iter()
        .map(|column| column.name.as_str())
        .collect();
    assert!(pos_cols.contains(&"position_id") && pos_cols.contains(&"value_base"));
    assert!(pos_cols.contains(&"fx_rate") && pos_cols.contains(&"risk_error"));
    let m_cols: Vec<&str> = table_m
        .get_columns()
        .iter()
        .map(|column| column.name.as_str())
        .collect();
    assert!(
        m_cols.contains(&"metric_id")
            && m_cols.contains(&"position_id")
            && m_cols.contains(&"value")
            && m_cols.contains(&"unit")
            && m_cols.contains(&"aggregation")
            && m_cols.contains(&"shock")
    );
    let ma_cols: Vec<&str> = table_ma
        .get_columns()
        .iter()
        .map(|column| column.name.as_str())
        .collect();
    for name in [
        "metric_id",
        "total",
        "currency",
        "aggregation",
        "shock",
        "theta_period_days",
        "complete",
        "missing_positions",
    ] {
        assert!(ma_cols.contains(&name), "missing {name}");
    }
    let json = serde_json::to_value(&table_ma).unwrap();
    let values = |name: &str| {
        json["columns"]
            .as_array()
            .unwrap()
            .iter()
            .find(|col| col["name"] == name)
            .unwrap()["data"]["values"]
            .clone()
    };
    assert_eq!(values("complete"), serde_json::json!([true]));
    assert_eq!(values("currency"), serde_json::json!(["USD"]));
    assert_eq!(values("missing_positions"), serde_json::json!(["[]"]));
    assert_eq!(values("aggregation"), serde_json::json!(["native_money"]));
    assert_eq!(values("shock"), serde_json::json!(["direct_rate"]));
}
