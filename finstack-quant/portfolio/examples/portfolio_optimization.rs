//! Portfolio optimization example using finstack-quant-portfolio.
//!
//! This example demonstrates how to:
//! - Build a simple USD bond portfolio with rating tags
//! - Construct an optimization problem that maximizes value‑weighted YTM
//! - Add a CCC exposure constraint
//! - Run the LP‑based optimizer and inspect the results
//!
//! Run with:
//! ```bash
//! cargo run -p finstack-quant-portfolio --example portfolio_optimization
//! ```

use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::metrics::aggregate_metrics;
use finstack_quant_portfolio::optimization::{
    Constraint, MetricExpr, MissingMetricPolicy, Objective, PerPositionMetric,
    PortfolioOptimizationProblem, WeightingScheme, optimize, rebalance,
};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::{AttributeValue, Entity};
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;
use time::Month;

fn build_market(as_of: Date) -> MarketContext {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let curve = DiscountCurve::builder("USD")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (1.0, 0.99), (3.0, 0.96), (5.0, 0.93)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("example discount curve should build");

    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

fn build_bond_portfolio(as_of: Date) -> finstack_quant_portfolio::Portfolio {
    let issue = as_of;
    let maturity =
        Date::from_calendar_date(as_of.year() + 5, Month::January, 1).expect("valid maturity date");

    // All bonds use the same discount curve "USD" so that YTM is well-defined.
    let mut bond_aaa = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.03).expect("valid rate fixture");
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
            .id("BOND_AAA".into())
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
            .discount_curve_id("USD".into())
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
    .expect("Bond::fixed should succeed with valid parameters");

    let mut bond_bbb = {
    let __issue = issue;
    let __maturity = maturity;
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
            .id("BOND_BBB".into())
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
            .discount_curve_id("USD".into())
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
    .expect("Bond::fixed should succeed with valid parameters");

    let mut bond_ccc = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.08).expect("valid rate fixture");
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
            .id("BOND_CCC".into())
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
            .discount_curve_id("USD".into())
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
    .expect("Bond::fixed should succeed with valid parameters");

    // Use explicit quoted clean prices so YTM is driven by market levels, not model PVs.
    bond_aaa.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);
    bond_bbb.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);
    bond_ccc.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);

    let pos_aaa = Position::new(
        "POS_AAA",
        "FUND_A",
        "BOND_AAA",
        Arc::new(bond_aaa),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("AAA position should build")
    .with_attribute("rating", "AAA");

    let pos_bbb = Position::new(
        "POS_BBB",
        "FUND_A",
        "BOND_BBB",
        Arc::new(bond_bbb),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("BBB position should build")
    .with_attribute("rating", "BBB");

    let pos_ccc = Position::new(
        "POS_CCC",
        "FUND_A",
        "BOND_CCC",
        Arc::new(bond_ccc),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("CCC position should build")
    .with_attribute("rating", "CCC");

    Portfolio::builder("BOND_FUND")
        .name("Credit Portfolio – Optimization Example")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("FUND_A").with_name("Example Fund"))
        .position(pos_aaa)
        .position(pos_bbb)
        .position(pos_ccc)
        .build()
        .expect("bond portfolio should build")
}

fn main() -> finstack_quant_portfolio::Result<()> {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid example date");
    let market = build_market(as_of);
    let config = FinstackConfig::default();

    let portfolio = build_bond_portfolio(as_of);

    // Validate portfolio structure before optimization.
    portfolio.validate()?;

    // Objective: maximize value‑weighted average yield (YTM).
    let objective = Objective::Maximize(MetricExpr::ValueWeightedAverage {
        metric: PerPositionMetric::Metric(MetricId::Ytm),
        filter: None,
    });

    let mut problem = PortfolioOptimizationProblem::new(portfolio, objective);
    problem.weighting = WeightingScheme::ValueWeight;
    problem.missing_metric_policy = MissingMetricPolicy::Zero;
    problem.label = Some("max_yield_with_ccc_limit".to_string());

    // Constraint: CCC exposure <= 20% of the portfolio.
    problem = problem.with_constraint(
        Constraint::exposure_limit("rating", "CCC", 0.20)
            .expect("valid constraint")
            .with_label("ccc_limit"),
    );

    let result = optimize(&problem, &market, &config)?;

    println!("=== Portfolio Optimization Example ===");
    println!("Label: {:?}", result.label);
    println!("Status: {:?}", result.status);
    println!("Objective: maximize value‑weighted YTM");
    println!("Objective value (YTM): {:.6}", result.objective_value);

    // Inspect optimal weights.
    println!("\nOptimal weights by position:");
    for (pos_id, weight) in &result.optimal_weights {
        println!("  {pos_id}: {weight:.4}");
    }

    // Compute CCC weight directly from result.
    let mut ccc_weight = 0.0_f64;
    let portfolio_ref = &problem.portfolio;
    for (pos_id, &w) in &result.optimal_weights {
        if let Some(position) = portfolio_ref.get_position(pos_id.as_str())
            && position.attributes.get("rating") == Some(&AttributeValue::from("CCC"))
        {
            ccc_weight += w;
        }
    }
    println!("\nCCC exposure (by weight): {:.2}%", ccc_weight * 100.0);

    // Show a simple trade list.
    println!("\nSuggested trades (delta weights):");
    for trade in result.to_trade_list().iter().take(10) {
        println!(
            "  {}: {:?}, Δw = {:+.4}",
            trade.position_id,
            trade.direction,
            trade.target_weight - trade.current_weight
        );
    }

    // Optionally, compute aggregated metrics at the optimal allocation by
    // revaluing the portfolio with implied quantities.
    let rebalanced = rebalance(
        problem.portfolio.clone(),
        &problem.trade_universe.candidates,
        &result,
    )?;
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &rebalanced,
        &market,
        &config,
        &Default::default(),
    )?;
    let metrics: finstack_quant_portfolio::metrics::PortfolioMetrics =
        aggregate_metrics(&valuation)?;

    println!("\nAggregated metrics at optimum (first few):");
    for (metric_id, metric) in metrics.aggregated.iter().take(5) {
        println!("  {metric_id}: total = {:.6}", metric.total);
    }

    Ok(())
}
