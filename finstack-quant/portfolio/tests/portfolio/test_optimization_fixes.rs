//! Test optimization fixes tests for portfolio.

use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, create_date};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::optimization::{
    CandidatePosition, Constraint, Inequality, MetricExpr, MissingMetricPolicy, Objective,
    PerPositionMetric, PortfolioOptimizationProblem, PositionFilter, TradeDirection, TradeUniverse,
    WeightingScheme, optimize, rebalance,
};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;
use time::Month;

// Ten-year discount quote for deposit portfolios
fn deposit_market() -> finstack_quant_core::market_data::context::MarketContext {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = create_date(2024, Month::January, 1).unwrap();
    // Build a flat 5% yield curve using knots
    // 5% continuously compounded rate roughly.
    // Discount factor at T=1 is exp(-0.05*1) = 0.9512
    let flat_curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (10.0, 0.6065)]) // exp(-0.05 * 10) = 0.6065
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Curve build failed");

    let mut market = MarketContext::new();
    market = market.insert(flat_curve).expect("insert market curve");
    market
}

fn test_deposit(
    id: &str,
    notional: f64,
    as_of: Date,
) -> Result<Deposit, Box<dyn std::error::Error>> {
    Ok(Deposit::builder()
        .id(id.into())
        .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(create_date(2024, Month::February, 1)?)
        .day_count(DayCount::Act365F)
        .discount_curve_id("USD-OIS".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()?)
}

pub(crate) fn build_multi_currency_market()
-> finstack_quant_core::market_data::context::MarketContext {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = create_date(2024, Month::January, 1).unwrap();
    let usd_curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (10.0, 0.6065)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("USD curve should build");
    let eur_curve = DiscountCurve::builder("EUR-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (10.0, 0.6065)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("EUR curve should build");

    MarketContext::new()
        .insert(usd_curve)
        .expect("insert market curve")
        .insert(eur_curve)
        .expect("insert market curve")
        .insert_fx(crate::common::fx_matrix(1.2))
}

use finstack_quant_valuations::instruments::{equity::spot::Equity, fixed_income::bond::Bond};

pub(super) fn share(id: &str, spot: f64) -> Equity {
    Equity::new(id, "AAPL", Currency::USD, 1.0, "USD").with_quoted_spot(spot)
}

pub(super) fn note(id: &str, face: f64, coupon: f64, curve: &str) -> Bond {
    {
    let __issue = time::macros::date!(2024 - 01 - 02);
    let __maturity = time::macros::date!(2024 - 07 - 02);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(coupon).unwrap();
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
            .id((id).into())
            .notional(Money::new(face, Currency::USD).unwrap())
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
            .discount_curve_id((curve).into())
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
    .unwrap()
}

/// Semiannual par issues settle January 2. Each curve has one day of zero carry.
/// At each adjusted payment date the independent discount factor is the
/// reciprocal of the compounded semiannual coupon, with ACT/365F knot times.
pub(super) fn note_market() -> MarketContext {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    let mut market = crate::common::test_fx_market().unwrap();
    for (id, dfs) in [
        (
            "USD-0",
            vec![
                (0.0, 1.0),
                (0.0027397260273972603, 1.0),
                (0.5013698630136987, 1.0),
            ],
        ),
        (
            "USD-1",
            vec![
                (0.0, 1.0),
                (0.0027397260273972603, 1.0),
                (0.5013698630136987, 0.9950248756218907),
            ],
        ),
        (
            "USD-3",
            vec![
                (0.0, 1.0),
                (0.0027397260273972603, 1.0),
                (0.5013698630136987, 0.9852216748768474),
                (1.0054794520547945, 0.9706617486471404),
                (1.5013698630136987, 0.9563169937410251),
                (2.0054794520547947, 0.9421842302867243),
                (2.5013698630136987, 0.9282603254056399),
                (3.010958904109589, 0.9145421925178718),
                (3.5013698630136987, 0.9010267906580018),
                (4.008219178082192, 0.8877111238009872),
                (4.506849315068493, 0.874592240198017),
                (5.008219178082192, 0.8616672317221843),
            ],
        ),
        (
            "USD-4",
            vec![
                (0.0, 1.0),
                (0.0027397260273972603, 1.0),
                (0.5013698630136987, 0.9803921568627451),
            ],
        ),
        (
            "USD-5",
            vec![
                (0.0, 1.0),
                (0.0027397260273972603, 1.0),
                (0.5013698630136987, 0.9756097560975611),
                (1.0054794520547945, 0.9518143961927426),
                (1.5013698630136987, 0.928599410919749),
                (2.0054794520547947, 0.9059506447997552),
                (2.5013698630136987, 0.8838542876095173),
                (3.010958904109589, 0.8622968659605047),
                (3.5013698630136987, 0.8412652350834193),
                (4.008219178082192, 0.8207465708130921),
                (4.506849315068493, 0.8007283617688704),
                (5.008219178082192, 0.7811984017257273),
            ],
        ),
        (
            "USD-7",
            vec![
                (0.0, 1.0),
                (0.0027397260273972603, 1.0),
                (0.5013698630136987, 0.9661835748792271),
            ],
        ),
        (
            "USD-8",
            vec![
                (0.0, 1.0),
                (0.0027397260273972603, 1.0),
                (0.5013698630136987, 0.9615384615384615),
                (1.0054794520547945, 0.9245562130177514),
                (1.5013698630136987, 0.8889963586709148),
                (2.0054794520547947, 0.8548041910297257),
                (2.5013698630136987, 0.8219271067593517),
                (3.010958904109589, 0.7903145257301458),
                (3.5013698630136987, 0.7599178132020632),
                (4.008219178082192, 0.7306902050019839),
                (4.506849315068493, 0.7025867355788306),
                (5.008219178082192, 0.6755641688257986),
            ],
        ),
        (
            "USD-10",
            vec![
                (0.0, 1.0),
                (0.0027397260273972603, 1.0),
                (0.5013698630136987, 0.9523809523809523),
            ],
        ),
    ] {
        market = market
            .insert(
                DiscountCurve::builder(id)
                    .base_date(crate::common::base_date())
                    .knots(dfs)
                    .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
                    .day_count(DayCount::Act365F)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .unwrap(),
            )
            .unwrap();
    }
    market
}

fn regression_position(id: &str, value: f64, quantity: f64, unit: PositionUnit) -> Position {
    Position::new(id, "ENT_A", id, Arc::new(share(id, value)), quantity, unit).unwrap()
}

fn regression_portfolio(positions: Vec<Position>) -> finstack_quant_portfolio::Portfolio {
    let mut builder = Portfolio::builder("REGRESSION")
        .base_currency(Currency::USD)
        .as_of(create_date(2024, Month::January, 1).unwrap())
        .entity(Entity::new("ENT_A"));
    for position in positions {
        builder = builder.position(position);
    }
    builder.build().unwrap()
}

#[test]
fn candidate_position_id_must_not_collide_with_existing_holdings() {
    let portfolio = regression_portfolio(vec![regression_position(
        "COLLISION",
        100.0,
        1.0,
        PositionUnit::Units,
    )]);
    let candidate = CandidatePosition::new(
        "COLLISION",
        "ENT_A",
        Arc::new(share("NEW_INSTRUMENT", 100.0)),
        PositionUnit::Units,
    );
    let problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    )
    .with_trade_universe(TradeUniverse::default().with_candidate(candidate));
    let error = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect_err("candidate ID collision must fail before solving");
    assert!(error.to_string().contains("COLLISION"));
    assert!(error.to_string().contains("already exists"));
}

#[test]
fn held_zero_and_tiny_pv_positions_retain_exact_quantities() {
    for (value, quantity, unit) in [
        (0.0, 5.0, PositionUnit::Units),
        (0.0, 50.0, PositionUnit::Percentage),
        (1e-15, 5.0, PositionUnit::Units),
    ] {
        let portfolio = regression_portfolio(vec![
            regression_position("HELD", value, quantity, unit),
            regression_position("TRADEABLE", 100.0, 1.0, PositionUnit::Units),
        ]);
        let problem = PortfolioOptimizationProblem::new(
            portfolio,
            Objective::Maximize(MetricExpr::WeightedSum {
                metric: PerPositionMetric::Constant(1.0),
                filter: None,
            }),
        )
        .with_trade_universe(TradeUniverse::filtered(PositionFilter::ByPositionIds(
            vec!["TRADEABLE".into()],
        )));
        let result = optimize(&problem, &note_market(), &FinstackConfig::default()).unwrap();
        assert!(result.status.is_feasible());
        assert_eq!(result.implied_quantities["HELD"], quantity);
        assert!(result.to_trade_list().is_empty());
        assert_eq!(
            rebalance(
                problem.portfolio.clone(),
                &problem.trade_universe.candidates,
                &result
            )
            .unwrap()
            .get_position("HELD")
            .unwrap()
            .quantity,
            quantity,
        );
    }
}

#[test]
fn trade_direction_follows_quantity_changes_for_shorts_and_negative_pv() {
    for (multiplier, expected_direction, expected_trade) in [
        (2.0, TradeDirection::Sell, -10.0),
        (0.5, TradeDirection::Buy, 5.0),
    ] {
        let portfolio = regression_portfolio(vec![regression_position(
            "SHORT",
            100.0,
            -10.0,
            PositionUnit::Units,
        )]);
        let mut problem = PortfolioOptimizationProblem::new(
            portfolio,
            Objective::Maximize(MetricExpr::WeightedSum {
                metric: PerPositionMetric::Constant(1.0),
                filter: None,
            }),
        );
        problem.weighting = WeightingScheme::UnitScaling;
        problem.constraints = vec![Constraint::Budget { rhs: multiplier }];
        let result = optimize(&problem, &note_market(), &FinstackConfig::default()).unwrap();
        let trades = result.to_trade_list();
        assert_eq!(trades.len(), 1);
        assert_eq!(trades[0].direction, expected_direction);
        assert_eq!(trades[0].delta_quantity, expected_trade);
    }

    let portfolio = regression_portfolio(vec![
        Position::new(
            "LIABILITY",
            "ENT_A",
            "LIABILITY",
            Arc::new(share("LIABILITY", 100.0).with_quantity(-1.0)),
            1.0,
            PositionUnit::Units,
        )
        .unwrap(),
        regression_position("ASSET", 200.0, 1.0, PositionUnit::Units),
    ]);
    // Close the negative-PV liability explicitly (a [0, 0] bound replaces its
    // default [-1, 0] box): quantity 1 → 0 is a Sell even though its weight
    // rises from −1/3 to 0.
    let problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    )
    .with_constraint(Constraint::WeightBounds {
        label: None,
        filter: PositionFilter::ByPositionIds(vec!["LIABILITY".into()]),
        min: 0.0,
        max: 0.0,
    });
    let result = optimize(&problem, &note_market(), &FinstackConfig::default()).unwrap();
    let trades = result.to_trade_list();
    let liability_trade = trades
        .iter()
        .find(|trade| trade.position_id == "LIABILITY")
        .unwrap();
    assert_eq!(liability_trade.direction, TradeDirection::Sell);
    assert_eq!(liability_trade.delta_quantity, -1.0);
}

#[test]
fn exclude_freezes_missing_attributes_and_custom_keys_in_objectives_and_bounds() {
    for metric in [
        PerPositionMetric::Attribute("score".into()),
        PerPositionMetric::CustomKey("ytm".into()),
    ] {
        for use_bound in [false, true] {
            let scored = Position::new(
                "SCORED",
                "ENT_A",
                "SCORED",
                Arc::new(note("SCORED", 100.0, 0.1, "USD-10")),
                1.0,
                PositionUnit::Units,
            )
            .unwrap()
            .with_attribute("score", 1.0);
            let portfolio = regression_portfolio(vec![
                scored,
                regression_position("MISSING", 100.0, 1.0, PositionUnit::Units),
            ]);
            let mut problem = PortfolioOptimizationProblem::new(
                portfolio,
                Objective::Maximize(MetricExpr::WeightedSum {
                    metric: if use_bound {
                        PerPositionMetric::Constant(1.0)
                    } else {
                        metric.clone()
                    },
                    filter: None,
                }),
            );
            problem.missing_metric_policy = MissingMetricPolicy::Exclude;
            if use_bound {
                problem.constraints.push(Constraint::MetricBound {
                    label: None,
                    metric: MetricExpr::WeightedSum {
                        metric: metric.clone(),
                        filter: None,
                    },
                    op: Inequality::Ge,
                    rhs: 0.01,
                });
            }
            let result = optimize(&problem, &note_market(), &FinstackConfig::default()).unwrap();
            assert!(result.status.is_feasible());
            assert_eq!(result.optimal_weights["MISSING"], 0.5);
            assert_eq!(result.implied_quantities["MISSING"], 1.0);
        }
    }
}

#[test]
fn exclude_missing_inputs_only_freeze_positions_matching_expression_filters() {
    let scored = Position::new(
        "SCORED",
        "ENT_A",
        "SCORED",
        Arc::new(note("SCORED", 100.0, 0.1, "USD-10")),
        1.0,
        PositionUnit::Units,
    )
    .unwrap()
    .with_attribute("score", 1.0);
    let portfolio = regression_portfolio(vec![
        scored,
        regression_position("MISSING", 100.0, 1.0, PositionUnit::Units),
        regression_position("OUTSIDE", 100.0, 1.0, PositionUnit::Units),
    ]);
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Attribute("score".into()),
            filter: Some(PositionFilter::ByPositionIds(vec![
                "SCORED".into(),
                "MISSING".into(),
            ])),
        }),
    );
    problem.missing_metric_policy = MissingMetricPolicy::Exclude;
    problem.constraints.push(Constraint::MetricBound {
        label: None,
        metric: MetricExpr::WeightedSum {
            metric: PerPositionMetric::CustomKey("ytm".into()),
            filter: Some(PositionFilter::ByPositionIds(vec!["SCORED".into()])),
        },
        op: Inequality::Ge,
        rhs: 0.0,
    });
    let result = optimize(&problem, &note_market(), &FinstackConfig::default()).unwrap();
    assert!(result.status.is_feasible());
    assert!((result.optimal_weights["MISSING"] - 0.3333333333333333).abs() < 1e-12);
    assert_eq!(result.implied_quantities["MISSING"], 1.0);
    assert_eq!(result.optimal_weights["OUTSIDE"], 0.0);
    assert!((result.optimal_weights["SCORED"] - 0.6666666666666666).abs() < 1e-12);
}

#[test]
fn test_notional_weighting() -> Result<(), Box<dyn std::error::Error>> {
    let as_of = create_date(2024, Month::January, 1)?;

    // Deposit 1: Long 1M USD
    let dep1 = Deposit::builder()
        .id("DEP_LONG".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(create_date(2024, Month::February, 1)?)
        .day_count(DayCount::Act365F)
        .discount_curve_id("USD-OIS".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()?;

    let dep2 = Deposit::builder()
        .id("DEP_SHORT".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(create_date(2024, Month::February, 1)?)
        .day_count(DayCount::Act365F)
        .discount_curve_id("USD-OIS".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()?;

    let p1 = Position::new(
        "POS_LONG",
        "ENT_A",
        "DEP_LONG",
        Arc::new(dep1),
        1.0,
        PositionUnit::Notional(Some(Currency::USD)),
    )?;

    let p2 = Position::new(
        "POS_SHORT",
        "ENT_A",
        "DEP_SHORT",
        Arc::new(dep2),
        -1.0,
        PositionUnit::Notional(Some(Currency::USD)),
    )?;

    let portfolio = Portfolio::builder("HEDGED_PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(p1)
        .position(p2)
        .build()?;

    // With NotionalWeight, Total Notional = 1M + |-1M| = 2M.
    // Weights should be 0.5 and -0.5.

    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    );
    problem.weighting = WeightingScheme::NotionalWeight;

    let market = deposit_market();
    let config = FinstackConfig::default();

    let result = optimize(&problem, &market, &config)?;

    println!("Status: {:?}", result.status);
    println!("Current Weights: {:?}", result.current_weights);

    let w_long = result.current_weights.get("POS_LONG").unwrap();
    let w_short = result.current_weights.get("POS_SHORT").unwrap();

    assert!(w_long.is_finite());
    assert!(w_short.is_finite());
    // Expect approx 0.5 and -0.5
    assert!((w_long - 0.5).abs() < 1e-4);
    assert!((w_short + 0.5).abs() < 1e-4);

    Ok(())
}

#[test]
fn test_candidate_batching() -> Result<(), Box<dyn std::error::Error>> {
    let as_of = create_date(2024, Month::January, 1)?;

    // One existing position carries the capital base the candidates are
    // sized against.
    let portfolio = Portfolio::builder("SEEDED_PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(regression_position("SEED", 100.0, 1.0, PositionUnit::Units))
        .build()?;

    // The objective is incidental — this test exercises candidate batch
    // valuation. PvBase is rejected in aggregated expressions when
    // candidates are in scope (their pv_base = 0 would be silently
    // ignored), so use a candidate-safe constant metric.
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    );

    // Add 10 candidate deposits
    for i in 0..10 {
        let dep = Deposit::builder()
            .id(format!("CAND_DEP_{}", i).into())
            .notional(Money::new(100_000.0, Currency::USD).expect("valid money fixture"))
            .start_date(as_of)
            .maturity(create_date(2024, Month::February, 1)?)
            .day_count(DayCount::Act365F)
            .discount_curve_id("USD-OIS".into())
            .fixed_rate_opt(Some(
                rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
            ))
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()?;

        let cand = CandidatePosition::new(
            format!("CAND_{}", i),
            "ENT_A",
            Arc::new(dep),
            PositionUnit::Units,
        )
        .with_max_weight(0.1);

        problem.trade_universe.candidates.push(cand);
    }

    let market = deposit_market();
    let config = FinstackConfig::default();

    let result = optimize(&problem, &market, &config)?;

    assert!(result.status.is_feasible());
    assert_eq!(result.optimal_weights.len(), 11);

    Ok(())
}

#[test]
fn test_missing_metric_exclude_freezes_position_at_current_weight() {
    let as_of = create_date(2024, Month::January, 1).unwrap();

    let missing_metric = Position::new(
        "POS_MISSING",
        "ENT_A",
        "MISSING",
        Arc::new(share("MISSING", 50.0)),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let rich_metric = Position::new(
        "POS_RICH",
        "ENT_A",
        "RICH",
        Arc::new(note("RICH", 50.0, 0.08, "USD-8")),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(missing_metric)
        .position(rich_metric)
        .build()
        .unwrap();

    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::ValueWeightedAverage {
            metric: PerPositionMetric::Metric(MetricId::Ytm),
            filter: None,
        }),
    );
    problem.missing_metric_policy = MissingMetricPolicy::Exclude;

    let market = note_market();
    let config = FinstackConfig::default();
    let result = optimize(&problem, &market, &config)
        .expect("Exclude policy should freeze missing-metric positions");

    assert_eq!(result.current_weights.get("POS_MISSING"), Some(&0.5));
    assert_eq!(result.optimal_weights.get("POS_MISSING"), Some(&0.5));
    assert_eq!(result.optimal_weights.get("POS_RICH"), Some(&0.5));
}
#[test]
fn test_short_candidates_can_take_negative_weights() {
    // A held seed position (PV 100, w = 1) carries the capital base; candidate
    // quantities are w · 100 / 100.
    let portfolio = Portfolio::builder("SEEDED_PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(create_date(2024, Month::January, 1).unwrap())
        .entity(Entity::new("ENT_A"))
        .position(regression_position("SEED", 100.0, 1.0, PositionUnit::Units))
        .build()
        .unwrap();

    let short_candidate = CandidatePosition::new(
        "SHORT_CANDIDATE",
        "ENT_A",
        Arc::new(share("SHORT_CANDIDATE", 100.0)),
        PositionUnit::Units,
    )
    .with_max_weight(0.4);
    let long_candidate = CandidatePosition::new(
        "LONG_CANDIDATE",
        "ENT_A",
        Arc::new(share("LONG_CANDIDATE", 100.0)),
        PositionUnit::Units,
    )
    .with_min_weight(0.6)
    .with_max_weight(0.6);

    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Minimize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    );
    // Σw = 1 (seed) + 0.6 (long) + w_short = 1.2 → w_short = −0.4.
    problem.constraints =
        vec![finstack_quant_portfolio::optimization::Constraint::Budget { rhs: 1.2 }];
    let mut universe = finstack_quant_portfolio::optimization::TradeUniverse::default()
        .allow_shorting_candidates()
        .with_candidate(short_candidate)
        .with_candidate(long_candidate);
    universe.held_filter = Some(PositionFilter::ByPositionIds(vec!["SEED".into()]));
    problem = problem.with_trade_universe(universe);

    let market = deposit_market();
    let config = FinstackConfig::default();
    let result = optimize(&problem, &market, &config).unwrap();

    let close = |value: Option<&f64>, expected: f64| {
        value.is_some_and(|value| (value - expected).abs() < 1e-12)
    };
    assert!(close(result.optimal_weights.get("SHORT_CANDIDATE"), -0.4));
    assert!(close(result.optimal_weights.get("LONG_CANDIDATE"), 0.6));
    assert!(close(
        result.implied_quantities.get("SHORT_CANDIDATE"),
        -0.4
    ));
    assert!(close(result.implied_quantities.get("LONG_CANDIDATE"), 0.6));

    let trades = result.to_trade_list();
    assert!(
        trades.iter().any(|trade| {
            trade.position_id == "SHORT_CANDIDATE"
                && trade.trade_type
                    == finstack_quant_portfolio::optimization::TradeType::NewPosition
        }),
        "MO-10: selected short candidates must be classified as new positions"
    );
    let rebalanced = rebalance(
        problem.portfolio.clone(),
        &problem.trade_universe.candidates,
        &result,
    )
    .expect("MO-7: selected candidates should materialize");
    assert!(
        close(
            rebalanced
                .get_position("SHORT_CANDIDATE")
                .map(|position| position.quantity)
                .as_ref(),
            -0.4
        ),
        "MO-7: rebalanced portfolio should include the short candidate"
    );
    assert!(
        close(
            rebalanced
                .get_position("LONG_CANDIDATE")
                .map(|position| position.quantity)
                .as_ref(),
            0.6
        ),
        "MO-7: rebalanced portfolio should include the long candidate"
    );
}

#[test]
fn m7_existing_short_accepts_negative_weight_bounds() -> Result<(), Box<dyn std::error::Error>> {
    let as_of = create_date(2024, Month::January, 1)?;
    let long_instrument = Arc::new(share("LONG_INST", 100.0));
    let short_instrument = Arc::new(share("SHORT_INST", 100.0));
    let long = Position::new(
        "POS_LONG",
        "ENT_A",
        "LONG_INST",
        long_instrument,
        1.0,
        PositionUnit::Units,
    )?;
    let short = Position::new(
        "POS_SHORT",
        "ENT_A",
        "SHORT_INST",
        short_instrument,
        -1.0,
        PositionUnit::Units,
    )?;
    let portfolio = Portfolio::builder("SHORT_BOOK")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(long)
        .position(short)
        .build()?;
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(0.0),
            filter: None,
        }),
    );
    problem.constraints = vec![
        finstack_quant_portfolio::optimization::Constraint::WeightBounds {
            filter: finstack_quant_portfolio::optimization::PositionFilter::ByPositionIds(vec![
                "POS_LONG".into(),
            ]),
            min: 0.75,
            max: 1.0,
            label: Some("M-7 fixed long bounds".to_string()),
        },
        finstack_quant_portfolio::optimization::Constraint::WeightBounds {
            filter: finstack_quant_portfolio::optimization::PositionFilter::ByPositionIds(vec![
                "POS_SHORT".into(),
            ]),
            min: -1.0,
            max: -0.25,
            label: Some("M-7 existing short bounds".to_string()),
        },
        finstack_quant_portfolio::optimization::Constraint::Budget { rhs: 0.5 },
    ];

    let result = optimize(&problem, &note_market(), &FinstackConfig::default())?;

    assert!(
        result.status.is_feasible(),
        "M-7: existing short negative bounds should remain feasible, got {:?}",
        result.status
    );
    let short_weight = result
        .optimal_weights
        .get("POS_SHORT")
        .expect("short position optimized");
    assert!(*short_weight <= -0.25 && *short_weight >= -1.0);
    Ok(())
}

#[test]
fn m8_candidate_entity_filters_apply_to_metric_constraints()
-> Result<(), Box<dyn std::error::Error>> {
    let as_of = create_date(2024, Month::January, 1)?;
    // One existing position carries the capital base (gross PV 100) that
    // ValueWeight sizes the candidates against.
    let portfolio = Portfolio::builder("SEEDED")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(regression_position("SEED", 100.0, 1.0, PositionUnit::Units))
        .build()?;
    let non_target = CandidatePosition::new(
        "NON_TARGET_CAND",
        "OTHER",
        Arc::new(share("NON_TARGET", 100.0)),
        PositionUnit::Units,
    );
    let target = CandidatePosition::new(
        "TARGET_CAND",
        "TARGET",
        Arc::new(share("TARGET", 100.0)),
        PositionUnit::Units,
    );
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(0.0),
            filter: None,
        }),
    )
    .with_trade_universe(
        finstack_quant_portfolio::optimization::TradeUniverse::default()
            .with_candidate(non_target)
            .with_candidate(target),
    );
    problem.constraints.push(
        finstack_quant_portfolio::optimization::Constraint::MetricBound {
            label: Some("M-8 target candidate exposure".to_string()),
            metric: MetricExpr::WeightedSum {
                metric: PerPositionMetric::Constant(1.0),
                filter: Some(
                    finstack_quant_portfolio::optimization::PositionFilter::ByEntityId(
                        "TARGET".into(),
                    ),
                ),
            },
            op: finstack_quant_portfolio::optimization::Inequality::Ge,
            rhs: 1.0,
        },
    );

    let result = optimize(&problem, &note_market(), &FinstackConfig::default())?;

    assert!(
        result.status.is_feasible(),
        "M-8: candidate entity filter should make the target constraint feasible, got {:?}",
        result.status
    );
    assert_eq!(result.optimal_weights.get("TARGET_CAND"), Some(&1.0));
    // w = 1 of gross 100 at PV 100 per unit: one unit.
    assert_eq!(result.implied_quantities.get("TARGET_CAND"), Some(&1.0));
    Ok(())
}

#[test]
fn m9_turnover_slack_uses_actual_turnover() -> Result<(), Box<dyn std::error::Error>> {
    let as_of = create_date(2024, Month::January, 1)?;

    let low = Position::new(
        "POS_LOW",
        "ENT_A",
        "LOW_INST",
        Arc::new(note("LOW_INST", 100.0, 0.0, "USD-0")),
        1.0,
        PositionUnit::Units,
    )?;
    let high = Position::new(
        "POS_HIGH",
        "ENT_A",
        "HIGH_INST",
        Arc::new(note("HIGH_INST", 100.0, 0.1, "USD-10")),
        1.0,
        PositionUnit::Units,
    )?;
    let portfolio = Portfolio::builder("TURNOVER_BOOK")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(low)
        .position(high)
        .build()?;
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Metric(MetricId::Ytm),
            filter: None,
        }),
    );
    problem.constraints = vec![
        finstack_quant_portfolio::optimization::Constraint::Budget { rhs: 1.0 },
        finstack_quant_portfolio::optimization::Constraint::MaxTurnover {
            label: Some("M-9 turnover".to_string()),
            max_turnover: 0.5,
        },
    ];

    let result = optimize(&problem, &note_market(), &FinstackConfig::default())?;

    assert!(
        result.status.is_feasible(),
        "M-9: turnover-constrained optimization should remain feasible, got {:?}",
        result.status
    );
    assert!(
        (result.turnover - 0.5).abs() < 1e-8,
        "M-9: expected solver to consume the turnover budget, got {}",
        result.turnover
    );
    let slack = result
        .constraint_slacks
        .get("M-9 turnover")
        .expect("turnover slack is reported");
    assert!(
        slack.abs() < 1e-8,
        "M-9: turnover slack should be based on actual solved turnover, got {slack}"
    );
    Ok(())
}

#[test]
fn m9_duplicate_turnover_constraints_are_rejected() -> Result<(), Box<dyn std::error::Error>> {
    let as_of = create_date(2024, Month::January, 1)?;
    let first = Position::new(
        "POS_A",
        "ENT_A",
        "A_INST",
        Arc::new(share("A_INST", 100.0)),
        1.0,
        PositionUnit::Units,
    )?;
    let second = Position::new(
        "POS_B",
        "ENT_A",
        "B_INST",
        Arc::new(share("B_INST", 100.0)),
        1.0,
        PositionUnit::Units,
    )?;
    let portfolio = Portfolio::builder("DUPLICATE_TURNOVER_BOOK")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(first)
        .position(second)
        .build()?;
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(0.0),
            filter: None,
        }),
    );
    problem.constraints = vec![
        finstack_quant_portfolio::optimization::Constraint::Budget { rhs: 1.0 },
        finstack_quant_portfolio::optimization::Constraint::MaxTurnover {
            label: Some("M-9 turnover A".to_string()),
            max_turnover: 0.4,
        },
        finstack_quant_portfolio::optimization::Constraint::MaxTurnover {
            label: Some("M-9 turnover B".to_string()),
            max_turnover: 0.2,
        },
    ];

    let err = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect_err("duplicate turnover constraints must fail fast");
    let msg = err.to_string();
    assert!(
        msg.contains("duplicate") && msg.contains("MaxTurnover") && !msg.contains("M-9"),
        "duplicate turnover error should explain the conflict without audit tag, got {msg}"
    );
    Ok(())
}

#[test]
fn mo6_filtered_value_weighted_average_metric_bound_uses_filtered_denominator()
-> Result<(), Box<dyn std::error::Error>> {
    let as_of = create_date(2024, Month::January, 1)?;
    let low = Position::new(
        "POS_LOW",
        "ENT_A",
        "LOW_INST",
        Arc::new(note("LOW_INST", 100.0, 0.0, "USD-0")),
        1.0,
        PositionUnit::Units,
    )?;
    let high = Position::new(
        "POS_HIGH",
        "ENT_A",
        "HIGH_INST",
        Arc::new(note("HIGH_INST", 100.0, 0.1, "USD-10")),
        1.0,
        PositionUnit::Units,
    )?;
    let portfolio = Portfolio::builder("FILTERED_AVG")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(low)
        .position(high)
        .build()?;
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Metric(MetricId::Ytm),
            filter: None,
        }),
    );
    problem.constraints = vec![
        finstack_quant_portfolio::optimization::Constraint::Budget { rhs: 1.0 },
        finstack_quant_portfolio::optimization::Constraint::MetricBound {
            label: Some("MO-6 high average cap".to_string()),
            metric: MetricExpr::ValueWeightedAverage {
                metric: PerPositionMetric::Metric(MetricId::Ytm),
                filter: Some(
                    finstack_quant_portfolio::optimization::PositionFilter::ByPositionIds(vec![
                        "POS_HIGH".into(),
                    ]),
                ),
            },
            op: finstack_quant_portfolio::optimization::Inequality::Le,
            rhs: 0.05,
        },
    ];

    let result = optimize(&problem, &note_market(), &FinstackConfig::default())?;

    assert!(
        result.status.is_feasible(),
        "MO-6: filtered average problem should remain feasible, got {:?}",
        result.status
    );
    assert!(
        result
            .optimal_weights
            .get("POS_HIGH")
            .copied()
            .expect("high metric weight must be present")
            .abs()
            < 1e-8,
        "MO-6: filtered average cap should force the high-metric bucket out"
    );
    let json = serde_json::to_string(&result)?;
    let restored: finstack_quant_portfolio::optimization::PortfolioOptimizationResult =
        serde_json::from_str(&json)?;
    assert_eq!(restored.optimal_weights, result.optimal_weights);
    assert_eq!(
        serde_json::to_value(restored.meta)?,
        serde_json::to_value(result.meta)?
    );
    Ok(())
}

#[test]
fn mo8_value_weight_existing_zero_pv_position_errors() -> Result<(), Box<dyn std::error::Error>> {
    let as_of = create_date(2024, Month::January, 1)?;
    let zero_pv = Position::new(
        "POS_ZERO",
        "ENT_A",
        "ZERO_INST",
        Arc::new(share("ZERO_INST", 0.0)),
        1.0,
        PositionUnit::Units,
    )?;
    let portfolio = Portfolio::builder("ZERO_PV")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(zero_pv)
        .build()?;
    let problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(0.0),
            filter: None,
        }),
    );

    let err = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect_err("zero-PV existing ValueWeight positions must fail fast");
    let msg = err.to_string();
    assert!(
        msg.contains("POS_ZERO")
            && msg.contains("zero base-currency PV per unit")
            && !msg.contains("MO-8"),
        "unexpected error: {msg}"
    );
    Ok(())
}

#[test]
fn notional_weight_rejects_missing_instrument_notional() -> Result<(), Box<dyn std::error::Error>> {
    let as_of = create_date(2024, Month::January, 1)?;
    let percentage = Position::new(
        "POS_PERCENT",
        "ENT_A",
        "PERCENT_INST",
        Arc::new(
            Equity::new("PERCENT_INST", "AAPL", Currency::USD, 1.0, "USD")
                .with_spot_id("AAPL-SPOT"),
        ),
        50.0,
        PositionUnit::Percentage,
    )?;
    let unit = Position::new(
        "POS_UNIT",
        "ENT_A",
        "UNIT_INST",
        Arc::new(share("UNIT_INST", 100.0)),
        1.0,
        PositionUnit::Units,
    )?;
    let portfolio = Portfolio::builder("NOTIONAL_SCALE")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(percentage)
        .position(unit)
        .build()?;
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(0.0),
            filter: None,
        }),
    );
    problem.weighting = WeightingScheme::NotionalWeight;

    // A market-priced share has a PV but no contractual notional.
    let market = note_market().insert_price(
        "AAPL-SPOT",
        finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.).unwrap(),
    );
    let err = optimize(&problem, &market, &FinstackConfig::default())
        .expect_err("NotionalWeight must fail when instrument.notional() is None");
    assert!(
        err.to_string().contains("NotionalWeight"),
        "unexpected error: {err}"
    );
    Ok(())
}

#[test]
fn test_notional_weighting_implied_quantities_use_notional_denominator() {
    let as_of = create_date(2024, Month::January, 1).unwrap();

    let pos1 = Position::new(
        "POS_1",
        "ENT_A",
        "DEP_1",
        Arc::new(test_deposit("DEP_1", 1_000_000.0, as_of).unwrap()),
        1.0,
        PositionUnit::Notional(Some(Currency::USD)),
    )
    .unwrap();
    let pos2 = Position::new(
        "POS_2",
        "ENT_A",
        "DEP_2",
        Arc::new(test_deposit("DEP_2", 1_000_000.0, as_of).unwrap()),
        3.0,
        PositionUnit::Notional(Some(Currency::USD)),
    )
    .unwrap();

    let portfolio = Portfolio::builder("NOTIONAL_PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(pos1)
        .position(pos2)
        .build()
        .unwrap();

    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    );
    problem.weighting = WeightingScheme::NotionalWeight;
    problem = problem
        .with_constraint(
            finstack_quant_portfolio::optimization::Constraint::WeightBounds {
                label: Some("pin_pos_1".to_string()),
                filter: finstack_quant_portfolio::optimization::PositionFilter::ByPositionIds(
                    vec!["POS_1".into()],
                ),
                min: 0.25,
                max: 0.25,
            },
        )
        .with_constraint(
            finstack_quant_portfolio::optimization::Constraint::WeightBounds {
                label: Some("pin_pos_2".to_string()),
                filter: finstack_quant_portfolio::optimization::PositionFilter::ByPositionIds(
                    vec!["POS_2".into()],
                ),
                min: 0.75,
                max: 0.75,
            },
        );

    let market = deposit_market();
    let config = FinstackConfig::default();
    let result = optimize(&problem, &market, &config).unwrap();

    assert_eq!(result.implied_quantities.get("POS_1"), Some(&1.0));
    assert_eq!(result.implied_quantities.get("POS_2"), Some(&3.0));
}

/// MO-19: an unfiltered `ValueWeightedAverage` objective is lowered to the
/// plain linear form `Σ wᵢ·mᵢ`, which equals the true average only when the
/// weights sum to 1. With `Budget { rhs: 2.0 }` the reported objective is
/// scaled by `Σw = 2`, so the reported "average" is twice the true one. The
/// optimizer must reject the combination instead of returning Optimal with a
/// misleading objective. (Negative budgets, which would also sign-flip the
/// optimization direction, are rejected earlier by `Constraint::validate`.)
#[test]
fn mo19_unfiltered_vwa_objective_with_non_unit_budget_is_rejected() {
    let as_of = create_date(2024, Month::January, 1).unwrap();

    let high = Position::new(
        "POS_HI",
        "ENT_A",
        "HI_INST",
        Arc::new(note("HI_INST", 100.0, 0.1, "USD-10")),
        -1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let low = Position::new(
        "POS_LO",
        "ENT_A",
        "LO_INST",
        Arc::new(note("LO_INST", 100.0, 0.01, "USD-1")),
        -1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("NET_SHORT_BOOK")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(high)
        .position(low)
        .build()
        .unwrap();

    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::ValueWeightedAverage {
            metric: PerPositionMetric::Metric(MetricId::Ytm),
            filter: None,
        }),
    );
    problem.constraints =
        vec![finstack_quant_portfolio::optimization::Constraint::Budget { rhs: 2.0 }];

    let err = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect_err("VWA objective with Σw = 2 budget must fail, not rescale");
    let msg = err.to_string();
    assert!(
        msg.contains("ValueWeightedAverage") && msg.contains("Budget") && !msg.contains("MO-19"),
        "error should name ValueWeightedAverage and Budget without audit tag: {msg}"
    );
}

/// Companion to MO-19: with an explicit `Budget { rhs: 1.0 }` (Σw = 1) the
/// unfiltered average objective is exactly `Σ wᵢ·mᵢ`, so the problem must
/// still solve and pick the high-yield name.
#[test]
fn mo19_unfiltered_vwa_objective_with_unit_budget_picks_high_yield() {
    let as_of = create_date(2024, Month::January, 1).unwrap();

    let high = Position::new(
        "POS_HI",
        "ENT_A",
        "HI_INST",
        Arc::new(note("HI_INST", 100.0, 0.1, "USD-10")),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let low = Position::new(
        "POS_LO",
        "ENT_A",
        "LO_INST",
        Arc::new(note("LO_INST", 100.0, 0.01, "USD-1")),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("LONG_BOOK")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(high)
        .position(low)
        .build()
        .unwrap();

    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::ValueWeightedAverage {
            metric: PerPositionMetric::Metric(MetricId::Ytm),
            filter: None,
        }),
    );
    problem.constraints =
        vec![finstack_quant_portfolio::optimization::Constraint::Budget { rhs: 1.0 }];

    let result = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect("MO-19: unit budget keeps the VWA objective well-posed");
    assert!(
        result.status.is_feasible(),
        "unit-budget VWA objective should solve, got {:?}",
        result.status
    );
    assert!(
        (result.optimal_weights["POS_HI"] - 1.0).abs() < 1e-8,
        "maximizing the average yield should allocate to the high-yield name: {:?}",
        result.optimal_weights
    );
}

/// An infeasible result must not report `turnover() == 0.0` — that is
/// indistinguishable from "already optimal, nothing to trade". It reports
/// NaN, consistent with `objective_value = NaN` on failed solves.
#[test]
fn infeasible_result_turnover_is_nan() {
    let as_of = create_date(2024, Month::January, 1).unwrap();
    let position = Position::new(
        "POS_A",
        "ENT_A",
        "A_INST",
        Arc::new(share("A_INST", 100.0)),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let portfolio = Portfolio::builder("INFEASIBLE_BOOK")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(position)
        .build()
        .unwrap();

    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    );
    // w >= 0.8 for the only position, but the budget demands Σw = 0.5.
    problem.constraints = vec![
        finstack_quant_portfolio::optimization::Constraint::WeightBounds {
            label: Some("pin high".to_string()),
            filter: finstack_quant_portfolio::optimization::PositionFilter::ByPositionIds(vec![
                "POS_A".into(),
            ]),
            min: 0.8,
            max: 1.0,
        },
        finstack_quant_portfolio::optimization::Constraint::Budget { rhs: 0.5 },
    ];

    let result = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect("infeasible problems return a status-carrying result, not Err");
    assert!(
        !result.status.is_feasible(),
        "conflicting bounds/budget should be infeasible, got {:?}",
        result.status
    );
    assert!(
        result.turnover.is_nan(),
        "turnover of an infeasible result must be NaN (no solution), got {}",
        result.turnover
    );
    assert!(result.to_trade_list().is_empty());
    assert!(result.binding_constraints().is_empty());
}

/// `MissingMetricPolicy::Exclude` positions keep their current weight and are
/// excluded from constraint evaluation — they must not sit in a
/// `ValueWeightedAverage` bound denominator with metric 0, where each frozen
/// weight contributes `−w·rhs` and can declare a feasible average infeasible.
#[test]
fn exclude_policy_removes_missing_metric_positions_from_vwa_bound_denominator() {
    let as_of = create_date(2024, Month::January, 1).unwrap();

    let scored = Position::new(
        "POS_SCORED",
        "ENT_A",
        "SCORED_INST",
        Arc::new(note("SCORED_INST", 50.0, 0.07, "USD-7")),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let unscored = Position::new(
        "POS_UNSCORED",
        "ENT_A",
        "UNSCORED_INST",
        Arc::new(share("UNSCORED_INST", 50.0)),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("SCORED_BOOK")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(scored)
        .position(unscored)
        .build()
        .unwrap();

    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Metric(MetricId::Ytm),
            filter: None,
        }),
    );
    problem.missing_metric_policy = MissingMetricPolicy::Exclude;
    problem.constraints.push(
        finstack_quant_portfolio::optimization::Constraint::MetricBound {
            label: Some("avg score floor".to_string()),
            metric: MetricExpr::ValueWeightedAverage {
                metric: PerPositionMetric::Metric(MetricId::Ytm),
                filter: None,
            },
            op: finstack_quant_portfolio::optimization::Inequality::Ge,
            rhs: 0.05,
        },
    );

    let result = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect("Exclude policy problem should solve");
    assert!(
        result.status.is_feasible(),
        "yield of the scored basket is 7% >= 5% and must be feasible, got {:?}",
        result.status
    );
    // The unscored position is frozen at its current weight, not distorted
    // into the average.
    assert_eq!(result.optimal_weights.get("POS_UNSCORED"), Some(&0.5));
    assert_eq!(result.optimal_weights.get("POS_SCORED"), Some(&0.5));
}

/// `ValueWeightedAverage` bound slacks are reported in metric units
/// (`rhs − achieved average`), not in the internal weight×metric units of the
/// `Σ_F wᵢ(mᵢ − rhs)` linearization — with a filtered weight sum of 0.5 the
/// raw row slack is half the metric-unit headroom.
#[test]
fn vwa_bound_slack_is_reported_in_metric_units() {
    let as_of = create_date(2024, Month::January, 1).unwrap();

    let scored = Position::new(
        "POS_SCORED",
        "ENT_A",
        "SCORED_INST",
        Arc::new(note("SCORED_INST", 100.0, 0.08, "USD-8")),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let other = Position::new(
        "POS_OTHER",
        "ENT_A",
        "OTHER_INST",
        Arc::new(share("OTHER_INST", 100.0)),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("SLACK_BOOK")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(scored)
        .position(other)
        .build()
        .unwrap();

    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    );
    problem.constraints = vec![
        finstack_quant_portfolio::optimization::Constraint::WeightBounds {
            label: Some("pin scored".to_string()),
            filter: finstack_quant_portfolio::optimization::PositionFilter::ByPositionIds(vec![
                "POS_SCORED".into(),
            ]),
            min: 0.5,
            max: 0.5,
        },
        finstack_quant_portfolio::optimization::Constraint::MetricBound {
            label: Some("vwa_slack".to_string()),
            metric: MetricExpr::ValueWeightedAverage {
                metric: PerPositionMetric::Metric(MetricId::Ytm),
                filter: Some(
                    finstack_quant_portfolio::optimization::PositionFilter::ByPositionIds(vec![
                        "POS_SCORED".into(),
                    ]),
                ),
            },
            op: finstack_quant_portfolio::optimization::Inequality::Le,
            rhs: 0.10,
        },
    ];

    let result = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect("VWA slack problem should solve");
    assert!(result.status.is_feasible(), "got {:?}", result.status);

    // Achieved filtered average = 8.0, bound rhs = 10.0 → headroom is 2.0
    // metric units regardless of the filtered weight sum (0.5 here).
    let slack = result
        .constraint_slacks
        .get("vwa_slack")
        .copied()
        .expect("VWA bound slack is reported");
    assert!(
        (slack - 0.02).abs() < 1e-8,
        "slack must be in metric units (rhs − achieved average = 2.0), got {slack}"
    );
}

/// Duplicate `Budget` constraints are ambiguous (two Σw = rhs equalities) and
/// must be rejected up-front, mirroring the M-9 duplicate-turnover rejection.
#[test]
fn mo21_duplicate_budget_constraints_are_rejected() {
    let as_of = create_date(2024, Month::January, 1).unwrap();
    let position = Position::new(
        "POS_A",
        "ENT_A",
        "A_INST",
        Arc::new(share("A_INST", 100.0)),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let portfolio = Portfolio::builder("DUPLICATE_BUDGET_BOOK")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(position)
        .build()
        .unwrap();

    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    );
    problem.constraints = vec![
        finstack_quant_portfolio::optimization::Constraint::Budget { rhs: 0.6 },
        finstack_quant_portfolio::optimization::Constraint::Budget { rhs: 0.4 },
    ];

    let err = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect_err("duplicate Budget constraints must fail fast");
    let msg = err.to_string();
    assert!(
        msg.contains("duplicate") && msg.contains("Budget") && !msg.contains("MO-21"),
        "error should name duplicate Budget without audit tag: {msg}"
    );
}

#[test]
fn mo9_unit_scaling_without_budget_does_not_synthesize_sum_multiplier_budget() {
    let as_of = create_date(2024, Month::January, 1).unwrap();
    let position = Position::new(
        "POS_1",
        "ENT_A",
        "INST_1",
        Arc::new(share("INST_1", 100.0)),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("UNIT_SCALING_PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(position)
        .build()
        .unwrap();

    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    );
    problem.weighting = WeightingScheme::UnitScaling;

    let err = optimize(&problem, &deposit_market(), &FinstackConfig::default())
        .expect_err("UnitScaling must not get a synthetic budget");
    let msg = err.to_string();
    assert!(
        msg.contains("UnitScaling") && msg.contains("explicit budget") && !msg.contains("MO-9"),
        "unexpected error: {msg}"
    );
}

#[test]
fn notional_weight_uses_instrument_deal_notional() -> Result<(), Box<dyn std::error::Error>> {
    let as_of = create_date(2024, Month::January, 1)?;
    let small = Position::new(
        "POS_1M",
        "ENT_A",
        "DEP_1M",
        Arc::new(test_deposit("DEP_1M", 1_000_000.0, as_of)?),
        1.0,
        PositionUnit::Notional(Some(Currency::USD)),
    )?;
    let large = Position::new(
        "POS_2M",
        "ENT_A",
        "DEP_2M",
        Arc::new(test_deposit("DEP_2M", 2_000_000.0, as_of)?),
        1.0,
        PositionUnit::Notional(Some(Currency::USD)),
    )?;
    let portfolio = Portfolio::builder("DEAL_NOTIONAL")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(small)
        .position(large)
        .build()?;
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(0.0),
            filter: None,
        }),
    );
    problem.weighting = WeightingScheme::NotionalWeight;
    problem = problem
        .with_constraint(
            finstack_quant_portfolio::optimization::Constraint::WeightBounds {
                label: Some("pin_1m".to_string()),
                filter: finstack_quant_portfolio::optimization::PositionFilter::ByPositionIds(
                    vec!["POS_1M".into()],
                ),
                min: 0.3333333333333333,
                max: 0.3333333333333333,
            },
        )
        .with_constraint(
            finstack_quant_portfolio::optimization::Constraint::WeightBounds {
                label: Some("pin_2m".to_string()),
                filter: finstack_quant_portfolio::optimization::PositionFilter::ByPositionIds(
                    vec!["POS_2M".into()],
                ),
                min: 0.6666666666666666,
                max: 0.6666666666666666,
            },
        );

    let result = optimize(&problem, &deposit_market(), &FinstackConfig::default())?;
    assert!(
        (result.current_weights["POS_1M"] - (0.3333333333333333)).abs() < 1e-9,
        "1M deal should be one-third of 3M gross, got {}",
        result.current_weights["POS_1M"]
    );
    assert!(
        (result.current_weights["POS_2M"] - (0.6666666666666666)).abs() < 1e-9,
        "2M deal should be two-thirds of 3M gross, got {}",
        result.current_weights["POS_2M"]
    );
    assert!(
        (result.implied_quantities["POS_1M"] - 1.0).abs() < 1e-9,
        "implied lots must stay 1, not dollar notional, got {}",
        result.implied_quantities["POS_1M"]
    );
    assert!(
        (result.implied_quantities["POS_2M"] - 1.0).abs() < 1e-9,
        "implied lots must stay 1, not dollar notional, got {}",
        result.implied_quantities["POS_2M"]
    );
    Ok(())
}

#[test]
fn value_weight_percentage_reconstructs_via_scale_factor() -> Result<(), Box<dyn std::error::Error>>
{
    let as_of = create_date(2024, Month::January, 1)?;
    let percentage = Position::new(
        "POS_PERCENT",
        "ENT_A",
        "PERCENT_INST",
        Arc::new(share("PERCENT_INST", 100.0)),
        50.0,
        PositionUnit::Percentage,
    )?;
    let unit = Position::new(
        "POS_UNIT",
        "ENT_A",
        "UNIT_INST",
        Arc::new(share("UNIT_INST", 50.0)),
        1.0,
        PositionUnit::Units,
    )?;
    let portfolio = Portfolio::builder("PCT_SCALE")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(percentage)
        .position(unit)
        .build()?;
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    );
    problem = problem
        .with_constraint(
            finstack_quant_portfolio::optimization::Constraint::WeightBounds {
                label: Some("pin_pct".to_string()),
                filter: finstack_quant_portfolio::optimization::PositionFilter::ByPositionIds(
                    vec!["POS_PERCENT".into()],
                ),
                min: 0.25,
                max: 0.25,
            },
        )
        .with_constraint(
            finstack_quant_portfolio::optimization::Constraint::WeightBounds {
                label: Some("pin_unit".to_string()),
                filter: finstack_quant_portfolio::optimization::PositionFilter::ByPositionIds(
                    vec!["POS_UNIT".into()],
                ),
                min: 0.75,
                max: 0.75,
            },
        );

    let result = optimize(&problem, &note_market(), &FinstackConfig::default())?;
    assert!(
        (result.implied_quantities["POS_PERCENT"] - 25.0).abs() < 1e-9,
        "Percentage 50 at half the current PV share must reconstruct 25 points, not scale 0.25; got {}",
        result.implied_quantities["POS_PERCENT"]
    );
    assert!(
        (result.implied_quantities["POS_UNIT"] - 1.5).abs() < 1e-9,
        "Units position should reconstruct 1.5, got {}",
        result.implied_quantities["POS_UNIT"]
    );
    Ok(())
}

/// `MissingMetricPolicy::Exclude` freezes the missing name and drops it from
/// a `WeightedSum` coefficient vector the same way VWA already does.
#[test]
fn exclude_policy_skips_missing_metric_in_weighted_sum() {
    let as_of = create_date(2024, Month::January, 1).unwrap();

    let high = Position::new(
        "POS_HI",
        "ENT_A",
        "HI_INST",
        Arc::new(note("HI_INST", 100.0, 0.1, "USD-10")),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let low = Position::new(
        "POS_LO",
        "ENT_A",
        "LO_INST",
        Arc::new(note("LO_INST", 100.0, 0.01, "USD-1")),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let missing = Position::new(
        "POS_MISSING",
        "ENT_A",
        "MISSING_INST",
        Arc::new(share("MISSING_INST", 100.0)),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("EXCLUDE_WS")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(high)
        .position(low)
        .position(missing)
        .build()
        .unwrap();

    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Metric(MetricId::Ytm),
            filter: None,
        }),
    );
    problem.missing_metric_policy = MissingMetricPolicy::Exclude;

    let result = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect("Exclude WeightedSum should solve");
    assert!(result.status.is_feasible(), "got {:?}", result.status);
    assert!(
        (result.optimal_weights["POS_MISSING"] - (0.3333333333333333)).abs() < 1e-9,
        "missing Ytm must stay frozen at current weight, got {}",
        result.optimal_weights["POS_MISSING"]
    );
    assert!(
        result.optimal_weights["POS_HI"] > result.optimal_weights["POS_LO"],
        "free weight should move toward the high-Ytm name"
    );
}

#[test]
fn unit_scaling_zero_turnover_preserves_long_and_short_quantities() {
    use finstack_quant_portfolio::optimization::{Constraint, PositionFilter};
    let as_of = create_date(2024, Month::January, 1).unwrap();
    let mut builder = Portfolio::builder("UNIT_BASELINE")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"));
    for (id, quantity) in [("LONG", 10.0), ("SHORT", -10.0)] {
        builder = builder.position(
            Position::new(
                id,
                "ENT_A",
                id,
                Arc::new(share(id, 100.0)),
                quantity,
                PositionUnit::Units,
            )
            .unwrap(),
        );
    }
    let mut problem = PortfolioOptimizationProblem::new(
        builder.build().unwrap(),
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(0.0),
            filter: None,
        }),
    );
    problem.weighting = WeightingScheme::UnitScaling;
    problem.constraints = vec![
        Constraint::Budget { rhs: 2.0 },
        Constraint::MaxTurnover {
            label: None,
            max_turnover: 0.0,
        },
    ];
    let market = deposit_market();
    for held in [None, Some(PositionFilter::All)] {
        problem.trade_universe.held_filter = held;
        let result = optimize(&problem, &market, &FinstackConfig::default()).unwrap();
        assert_eq!(result.current_weights["LONG"], 1.0);
        assert_eq!(result.current_weights["SHORT"], 1.0);
        assert!((result.implied_quantities["LONG"] - 10.0).abs() < 1e-9);
        assert!((result.implied_quantities["SHORT"] + 10.0).abs() < 1e-9);
    }
    problem.trade_universe.held_filter = None;
    // The multiplier sum alone has many optima. Pin one side through
    // a caller constraint so that each signed quantity is specified.
    problem.constraints = vec![
        Constraint::Budget { rhs: 4.0 },
        Constraint::WeightBounds {
            label: None,
            filter: PositionFilter::ByPositionIds(vec!["SHORT".into()]),
            min: 1.0,
            max: 1.0,
        },
    ];
    let expanded = optimize(&problem, &market, &FinstackConfig::default()).unwrap();
    assert!((expanded.implied_quantities["LONG"] - 30.).abs() < 1e-9);
    assert!((expanded.implied_quantities["SHORT"] + 10.).abs() < 1e-9);
    assert!(expanded.constraint_slacks["budget"].abs() < 1e-9);
}

#[test]
fn notional_weights_convert_native_currencies_before_normalizing() {
    use finstack_quant_portfolio::optimization::Constraint;
    let as_of = create_date(2024, Month::January, 1).unwrap();
    let usd = test_deposit("USD", 1_000_000.0, as_of).unwrap();
    let mut eur = test_deposit("EUR", 1_000_000.0, as_of).unwrap();
    eur.notional = Money::from((1_000_000_i64, Currency::EUR));
    eur.discount_curve_id = "EUR-OIS".into();
    let portfolio = Portfolio::builder("FX_NOTIONAL")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new(
                "USD",
                "ENT_A",
                "USD",
                Arc::new(usd),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .position(
            Position::new(
                "EUR",
                "ENT_A",
                "EUR",
                Arc::new(eur),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .build()
        .unwrap();
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(0.0),
            filter: None,
        }),
    );
    problem.weighting = WeightingScheme::NotionalWeight;
    problem.constraints.push(Constraint::MaxTurnover {
        label: None,
        max_turnover: 0.0,
    });
    let result = optimize(
        &problem,
        &build_multi_currency_market(),
        &FinstackConfig::default(),
    )
    .unwrap();
    // Equal foreign face amounts give the USD and EUR gross shares 5:6.
    assert!((result.current_weights["USD"] - 0.45454545454545453).abs() < 1e-9);
    assert!((result.current_weights["EUR"] - 0.5454545454545454).abs() < 1e-9);
    assert!((result.implied_quantities["EUR"] - 1.0).abs() < 1e-9);

    // The shared host path must honor this explicit budget exactly once.
    let mut spec = finstack_quant_portfolio::optimization::PortfolioOptimizationSpec::new(
        problem.portfolio.to_spec(),
        problem.objective.clone(),
    );
    spec.weighting = problem.weighting;
    spec.constraints = problem.constraints.clone();
    let from_spec = finstack_quant_portfolio::optimization::optimize_portfolio(
        &spec,
        &build_multi_currency_market(),
        &FinstackConfig::default(),
    )
    .unwrap();
    assert_eq!(from_spec.implied_quantities, result.implied_quantities);
}

#[test]
fn rebalance_from_spec_matches_the_live_result_and_rejects_foreign_results() {
    use finstack_quant_portfolio::optimization::{
        Constraint, PortfolioOptimizationResult, PortfolioOptimizationSpec, optimize_portfolio,
        rebalance_from_spec,
    };
    let as_of = create_date(2024, Month::January, 1).unwrap();
    let usd = test_deposit("A", 1_000_000.0, as_of).unwrap();
    let other = test_deposit("B", 500_000.0, as_of).unwrap();
    let portfolio = Portfolio::builder("REBALANCE")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new("A", "ENT_A", "A", Arc::new(usd), 1.0, PositionUnit::Units).unwrap(),
        )
        .position(
            Position::new("B", "ENT_A", "B", Arc::new(other), 1.0, PositionUnit::Units).unwrap(),
        )
        .build()
        .unwrap();
    let mut spec = PortfolioOptimizationSpec::new(
        portfolio.to_spec(),
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    );
    spec.weighting = WeightingScheme::NotionalWeight;
    spec.constraints = vec![Constraint::Budget { rhs: 1.0 }];
    let market = build_multi_currency_market();
    let live = optimize_portfolio(&spec, &market, &FinstackConfig::default()).unwrap();
    let wire: PortfolioOptimizationResult =
        serde_json::from_str(&serde_json::to_string(&live).unwrap()).unwrap();

    let expected = rebalance(portfolio, &[], &live).unwrap();
    let rebuilt = rebalance_from_spec(&spec, &wire).unwrap();
    for id in ["A", "B"] {
        assert_eq!(
            rebuilt.get_position(id).map(|p| p.quantity),
            expected.get_position(id).map(|p| p.quantity),
            "position {id}"
        );
    }

    let mut foreign = wire.clone();
    foreign.implied_quantities.insert("ZZZ".into(), 1.0);
    let err = rebalance_from_spec(&spec, &foreign).expect_err("foreign key");
    assert!(err.to_string().contains("ZZZ"), "{err}");

    let mut infeasible = wire;
    infeasible.status = finstack_quant_portfolio::optimization::OptimizationStatus::Infeasible;
    assert!(rebalance_from_spec(&spec, &infeasible).is_err());
}

/// OPT-01 / MO-9: the spec entry point passes the spec's constraints through
/// unchanged, so a `unit_scaling` spec without an explicit budget reaches the
/// MO-9 guard instead of silently getting a `Σw = 1` row.
#[test]
fn unit_scaling_spec_without_budget_is_rejected() {
    use finstack_quant_portfolio::optimization::{PortfolioOptimizationSpec, optimize_portfolio};
    let as_of = create_date(2024, Month::January, 1).unwrap();
    let deposit = test_deposit("A", 1_000_000.0, as_of).unwrap();
    let portfolio = Portfolio::builder("UNIT_SCALING")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new(
                "A",
                "ENT_A",
                "A",
                Arc::new(deposit),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .build()
        .unwrap();
    let mut spec = PortfolioOptimizationSpec::new(
        portfolio.to_spec(),
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    );
    spec.weighting = WeightingScheme::UnitScaling;
    let market = build_multi_currency_market();

    let err = optimize_portfolio(&spec, &market, &FinstackConfig::default())
        .expect_err("a unit_scaling spec without a budget must fail");
    let msg = err.to_string();
    assert!(
        msg.contains("UnitScaling") && msg.contains("explicit budget") && !msg.contains("MO-9"),
        "unexpected error: {msg}"
    );

    spec.constraints = vec![Constraint::Budget { rhs: 1.0 }];
    let result = optimize_portfolio(&spec, &market, &FinstackConfig::default())
        .expect("an explicit budget makes the unit_scaling spec solvable");
    assert!(result.is_feasible(), "got {:?}", result.status);
}

/// OPT-05 / HZ-3: constraints deserialized from JSON skip the Rust
/// shorthand constructors, so `optimize` validates every constraint before
/// solving instead of reporting `Infeasible` or solving a malformed problem.
#[test]
fn invalid_json_constraints_are_rejected_before_solving() {
    use finstack_quant_portfolio::optimization::{PortfolioOptimizationSpec, optimize_portfolio};
    let as_of = create_date(2024, Month::January, 1).unwrap();
    let deposit = test_deposit("A", 1_000_000.0, as_of).unwrap();
    let portfolio = Portfolio::builder("INVALID_CONSTRAINTS")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new(
                "A",
                "ENT_A",
                "A",
                Arc::new(deposit),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .build()
        .unwrap();
    let market = build_multi_currency_market();

    for (json, needle) in [
        (
            r#"{"max_turnover":{"label":null,"max_turnover":-0.1}}"#,
            "max_turnover",
        ),
        (r#"{"budget":{"rhs":-1.0}}"#, "budget rhs"),
        (
            r#"{"weight_bounds":{"label":null,"filter":"all","min":0.2,"max":0.1}}"#,
            "weight bounds",
        ),
    ] {
        let constraint: Constraint = serde_json::from_str(json).expect("well-formed JSON");
        let mut spec = PortfolioOptimizationSpec::new(
            portfolio.to_spec(),
            Objective::Maximize(MetricExpr::WeightedSum {
                metric: PerPositionMetric::Constant(1.0),
                filter: None,
            }),
        );
        spec.constraints = vec![constraint];
        let err = optimize_portfolio(&spec, &market, &FinstackConfig::default())
            .expect_err("invalid constraint must be rejected");
        assert!(err.to_string().contains(needle), "{json}: {err}");
    }
}

#[test]
fn obsolete_native_pv_metric_is_rejected_at_the_wire_boundary() {
    assert!(serde_json::from_str::<PerPositionMetric>("\"pv_native\"").is_err());
}

#[test]
fn value_weight_sizes_zero_quantity_tradeables_across_units_percentage_and_fx()
-> Result<(), Box<dyn std::error::Error>> {
    use finstack_quant_portfolio::optimization::OptimizationStatus;
    let as_of = create_date(2024, Month::January, 1)?;
    let market = build_multi_currency_market();

    // 1. Same-currency Units zero-quantity tradeable: base PV = 100 USD, zero-qty share = 50 USD -> qty = 2.0.
    let base_pos = Position::new(
        "POS_BASE",
        "ENT_A",
        "BASE",
        Arc::new(share("BASE", 100.0)),
        1.0,
        PositionUnit::Units,
    )?
    .with_attribute("pref", 1.0);
    let zero_units = Position::new(
        "POS_ZERO_UNITS",
        "ENT_A",
        "Z_UNITS",
        Arc::new(share("Z_UNITS", 50.0)),
        0.0,
        PositionUnit::Units,
    )?
    .with_attribute("pref", 2.0);
    let pf_units = Portfolio::builder("ZERO_QTY_UNITS")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(base_pos.clone())
        .position(zero_units)
        .build()?;
    let prob_units = PortfolioOptimizationProblem::new(
        pf_units,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Attribute("pref".to_string()),
            filter: None,
        }),
    );
    let res_units = optimize(&prob_units, &market, &FinstackConfig::default())?;
    assert_eq!(res_units.status, OptimizationStatus::Optimal);
    assert!((res_units.optimal_weights["POS_ZERO_UNITS"] - 1.0).abs() < 1e-6);
    assert!(
        (res_units.implied_quantities["POS_ZERO_UNITS"] - 2.0).abs() < 1e-6,
        "expected 100 / 50 = 2.0, got {}",
        res_units.implied_quantities["POS_ZERO_UNITS"]
    );

    // 2. Percentage zero-quantity tradeable: unscaled 100% ownership PV = 200 USD,
    //    gross = 100 USD, w* = 1.0 -> scale = 0.5 -> quantity = 50.0 percentage points.
    let zero_pct = Position::new(
        "POS_ZERO_PCT",
        "ENT_A",
        "Z_PCT",
        Arc::new(share("Z_PCT", 200.0)),
        0.0,
        PositionUnit::Percentage,
    )?
    .with_attribute("pref", 2.0);
    let pf_pct = Portfolio::builder("ZERO_QTY_PCT")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(base_pos)
        .position(zero_pct)
        .build()?;
    let prob_pct = PortfolioOptimizationProblem::new(
        pf_pct,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Attribute("pref".to_string()),
            filter: None,
        }),
    );
    let res_pct = optimize(&prob_pct, &market, &FinstackConfig::default())?;
    assert_eq!(res_pct.status, OptimizationStatus::Optimal);
    assert!(
        (res_pct.implied_quantities["POS_ZERO_PCT"] - 50.0).abs() < 1e-6,
        "expected 50.0 percentage points, got {}",
        res_pct.implied_quantities["POS_ZERO_PCT"]
    );

    // 3. Cross-currency EUR zero-quantity tradeable: EUR 100 @ EUR/USD 1.20 -> 120 USD per unit;
    //    base PV = 120 USD, w* = 1.0 -> exact implied quantity = 1.0.
    let eur_base = Position::new(
        "POS_USD_120",
        "ENT_A",
        "USD120",
        Arc::new(share("USD120", 120.0)),
        1.0,
        PositionUnit::Units,
    )?
    .with_attribute("pref", 1.0);
    let eur_zero = Position::new(
        "POS_EUR_ZERO",
        "ENT_A",
        "EUR100",
        Arc::new(
            Equity::new("EUR100", "EUR100", Currency::EUR, 1.0, "EUR").with_quoted_spot(100.0),
        ),
        0.0,
        PositionUnit::Units,
    )?
    .with_attribute("pref", 2.0);
    let pf_eur = Portfolio::builder("ZERO_QTY_EUR")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(eur_base)
        .position(eur_zero)
        .build()?;
    let prob_eur = PortfolioOptimizationProblem::new(
        pf_eur,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Attribute("pref".to_string()),
            filter: None,
        }),
    );
    let res_eur = optimize(&prob_eur, &market, &FinstackConfig::default())?;
    assert_eq!(res_eur.status, OptimizationStatus::Optimal);
    assert!(
        (res_eur.implied_quantities["POS_EUR_ZERO"] - 1.0).abs() < 1e-6,
        "expected 120 / (100 * 1.20) = 1.0, got {}",
        res_eur.implied_quantities["POS_EUR_ZERO"]
    );

    // 4. Tradeable zero-quantity position whose instrument itself has zero PV MUST fail closed.
    let true_zero = Position::new(
        "POS_TRUE_ZERO",
        "ENT_A",
        "ZERO_INST",
        Arc::new(share("ZERO_INST", 0.0)),
        0.0,
        PositionUnit::Units,
    )?
    .with_attribute("pref", 2.0);
    let pf_true_zero = Portfolio::builder("TRUE_ZERO_QTY")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new(
                "POS_ANCHOR",
                "ENT_A",
                "ANCHOR",
                Arc::new(share("ANCHOR", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("pref", 1.0),
        )
        .position(true_zero)
        .build()?;
    let prob_true_zero = PortfolioOptimizationProblem::new(
        pf_true_zero,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Attribute("pref".to_string()),
            filter: None,
        }),
    );
    let err = optimize(&prob_true_zero, &market, &FinstackConfig::default())
        .expect_err("tradeable zero-PV zero-quantity position must fail closed");
    assert!(err.to_string().contains("POS_TRUE_ZERO"), "{err}");
    Ok(())
}

#[test]
fn value_weight_rejects_short_only_zero_pv_candidate_and_accepts_disabled_candidate()
-> Result<(), Box<dyn std::error::Error>> {
    use finstack_quant_portfolio::optimization::{
        CandidatePosition, OptimizationStatus, TradeUniverse,
    };

    let as_of = create_date(2024, Month::January, 1)?;
    let market = deposit_market();
    let portfolio = Portfolio::builder("SHORT_ZERO_CAND")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(Position::new(
            "POS_BASE",
            "ENT_A",
            "BASE",
            Arc::new(share("BASE", 100.0)),
            1.0,
            PositionUnit::Units,
        )?)
        .build()?;

    let short_only = CandidatePosition::new(
        "CAND_SHORT_ZERO",
        "ENT_A",
        Arc::new(share("ZERO_S", 0.0)),
        PositionUnit::Units,
    )
    .with_min_weight(-0.5)
    .with_max_weight(0.0);
    let problem_reject = PortfolioOptimizationProblem::new(
        portfolio.clone(),
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    )
    .with_trade_universe(TradeUniverse::default().with_candidate(short_only));
    let err = optimize(&problem_reject, &market, &FinstackConfig::default())
        .expect_err("short-only zero-PV candidate must be rejected");
    assert!(err.to_string().contains("CAND_SHORT_ZERO"), "{err}");

    let disabled = CandidatePosition::new(
        "CAND_DISABLED_ZERO",
        "ENT_A",
        Arc::new(share("ZERO_D", 0.0)),
        PositionUnit::Units,
    )
    .with_min_weight(0.0)
    .with_max_weight(0.0);
    let problem_ok = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    )
    .with_trade_universe(TradeUniverse::default().with_candidate(disabled));
    let res = optimize(&problem_ok, &market, &FinstackConfig::default())?;
    assert_eq!(res.status, OptimizationStatus::Optimal);
    assert_eq!(res.optimal_weights["CAND_DISABLED_ZERO"], 0.0);
    Ok(())
}

#[test]
fn optimize_rejects_non_finite_constants_attributes_and_attribute_tests()
-> Result<(), Box<dyn std::error::Error>> {
    use finstack_quant_portfolio::optimization::{CandidatePosition, TradeUniverse};
    use finstack_quant_portfolio::types::{AttributeTest, ComparisonOp};

    let as_of = create_date(2024, Month::January, 1)?;
    let market = deposit_market();
    let base_pf = Portfolio::builder("FINITE_GUARD")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new(
                "POS_A",
                "ENT_A",
                "A",
                Arc::new(share("A", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 1.0),
        )
        .build()?;

    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        // Non-finite Constant in objective (even when filter matches 0 items).
        let prob_const = PortfolioOptimizationProblem::new(
            base_pf.clone(),
            Objective::Maximize(MetricExpr::WeightedSum {
                metric: PerPositionMetric::Constant(bad),
                filter: Some(PositionFilter::ByPositionIds(vec!["NONE".into()])),
            }),
        );
        assert!(
            optimize(&prob_const, &market, &FinstackConfig::default()).is_err(),
            "Constant({bad}) in objective must fail"
        );

        // Non-finite AttributeTest threshold in tradeable_filter and AttributeIndicator.
        let prob_filter = PortfolioOptimizationProblem::new(
            base_pf.clone(),
            Objective::Maximize(MetricExpr::WeightedSum {
                metric: PerPositionMetric::Constant(1.0),
                filter: None,
            }),
        )
        .with_trade_universe(TradeUniverse::filtered(PositionFilter::ByAttribute(
            AttributeTest::new("score", ComparisonOp::Ge, bad),
        )));
        assert!(
            optimize(&prob_filter, &market, &FinstackConfig::default()).is_err(),
            "AttributeTest({bad}) in tradeable_filter must fail"
        );

        let prob_ind = PortfolioOptimizationProblem::new(
            base_pf.clone(),
            Objective::Maximize(MetricExpr::WeightedSum {
                metric: PerPositionMetric::AttributeIndicator(AttributeTest::new(
                    "score",
                    ComparisonOp::Eq,
                    bad,
                )),
                filter: None,
            }),
        );
        assert!(
            optimize(&prob_ind, &market, &FinstackConfig::default()).is_err(),
            "AttributeIndicator({bad}) must fail"
        );

        // Non-finite numeric attribute on existing position.
        let bad_pf = Portfolio::builder("FINITE_GUARD_BAD_ATTR")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("ENT_A"))
            .position(
                Position::new(
                    "POS_A",
                    "ENT_A",
                    "A",
                    Arc::new(share("A", 100.0)),
                    1.0,
                    PositionUnit::Units,
                )?
                .with_attribute("score", bad),
            )
            .build()?;
        let prob_pos_attr = PortfolioOptimizationProblem::new(
            bad_pf,
            Objective::Maximize(MetricExpr::WeightedSum {
                metric: PerPositionMetric::Attribute("score".to_string()),
                filter: None,
            }),
        );
        assert!(
            optimize(&prob_pos_attr, &market, &FinstackConfig::default()).is_err(),
            "Position numeric attribute ({bad}) must fail"
        );

        // Non-finite numeric attribute on candidate.
        let bad_cand = CandidatePosition::new(
            "CAND_BAD",
            "ENT_A",
            Arc::new(share("B", 100.0)),
            PositionUnit::Units,
        )
        .with_attribute("score", bad);
        let prob_cand_attr = PortfolioOptimizationProblem::new(
            base_pf.clone(),
            Objective::Maximize(MetricExpr::WeightedSum {
                metric: PerPositionMetric::Constant(1.0),
                filter: None,
            }),
        )
        .with_trade_universe(TradeUniverse::default().with_candidate(bad_cand));
        assert!(
            optimize(&prob_cand_attr, &market, &FinstackConfig::default()).is_err(),
            "Candidate numeric attribute ({bad}) must fail"
        );
    }
    Ok(())
}

#[test]
fn optimize_accepts_institutional_scale_tight_weighted_sum_and_vwa_constraints()
-> Result<(), Box<dyn std::error::Error>> {
    use finstack_quant_portfolio::optimization::OptimizationStatus;

    let as_of = create_date(2024, Month::January, 1)?;
    let market = deposit_market();
    let config = FinstackConfig::default();

    // Exact analytical vertices for A = 1.13*S (pref=3), B = 3.71*S (pref=1), C = 7.29*S (pref=2)
    // subject to w_A + w_B + w_C = 1 and Σ w_i * m_i >= ratio*S (or == ratio*S):
    //   ratio = 1.48 -> w_C = (1.48 - 1.13)/(7.29 - 1.13) = 5/88, w_A = 83/88, w_B = 0
    //   ratio = 2.57 -> w_C = (2.57 - 1.13)/(7.29 - 1.13) = 18/77, w_A = 59/77, w_B = 0
    let cases = [
        (
            1.48_f64,
            0.943_181_818_181_818_2_f64,
            0.056_818_181_818_181_816_f64,
            MetricExpr::WeightedSum {
                metric: PerPositionMetric::PvBase,
                filter: None,
            },
            Inequality::Eq,
        ),
        (
            1.48_f64,
            0.943_181_818_181_818_2_f64,
            0.056_818_181_818_181_816_f64,
            MetricExpr::WeightedSum {
                metric: PerPositionMetric::PvBase,
                filter: None,
            },
            Inequality::Ge,
        ),
        (
            2.57_f64,
            0.766_233_766_233_766_3_f64,
            0.233_766_233_766_233_76_f64,
            MetricExpr::WeightedSum {
                metric: PerPositionMetric::PvBase,
                filter: None,
            },
            Inequality::Eq,
        ),
        (
            2.57_f64,
            0.766_233_766_233_766_3_f64,
            0.233_766_233_766_233_76_f64,
            MetricExpr::WeightedSum {
                metric: PerPositionMetric::PvBase,
                filter: None,
            },
            Inequality::Ge,
        ),
        (
            2.57_f64,
            0.766_233_766_233_766_3_f64,
            0.233_766_233_766_233_76_f64,
            MetricExpr::ValueWeightedAverage {
                metric: PerPositionMetric::Attribute("m".to_string()),
                filter: None,
            },
            Inequality::Eq,
        ),
        (
            2.57_f64,
            0.766_233_766_233_766_3_f64,
            0.233_766_233_766_233_76_f64,
            MetricExpr::ValueWeightedAverage {
                metric: PerPositionMetric::Attribute("m".to_string()),
                filter: None,
            },
            Inequality::Ge,
        ),
    ];

    for scale in [1e10_f64, 1e11_f64, 1e12_f64, 1e14_f64] {
        let mk_pos =
            |id: &str, mult: f64, pref: f64| -> Result<Position, Box<dyn std::error::Error>> {
                Ok(Position::new(
                    id,
                    "ENT_A",
                    id,
                    Arc::new(share(id, mult * scale)),
                    1.0,
                    PositionUnit::Units,
                )?
                .with_attribute("m", mult * scale)
                .with_attribute("pref", pref))
            };
        let portfolio = Portfolio::builder("INSTITUTIONAL_SCALE")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("ENT_A"))
            .position(mk_pos("A", 1.13, 3.0)?)
            .position(mk_pos("B", 3.71, 1.0)?)
            .position(mk_pos("C", 7.29, 2.0)?)
            .build()?;

        for (ratio, expected_w_a, expected_w_c, metric, op) in &cases {
            let mut problem = PortfolioOptimizationProblem::new(
                portfolio.clone(),
                Objective::Maximize(MetricExpr::WeightedSum {
                    metric: PerPositionMetric::Attribute("pref".to_string()),
                    filter: None,
                }),
            );
            problem.constraints = vec![
                Constraint::Budget { rhs: 1.0 },
                Constraint::MetricBound {
                    label: Some("tight".to_string()),
                    metric: metric.clone(),
                    op: *op,
                    rhs: ratio * scale,
                },
            ];

            let result = optimize(&problem, &market, &config)?;
            assert_eq!(
                result.status,
                OptimizationStatus::Optimal,
                "scale={scale:.0e}, ratio={ratio}, op={op:?}: {:?}",
                result.status
            );
            assert!(
                (result.optimal_weights["A"] - expected_w_a).abs() < 1e-9,
                "scale={scale:.0e}, ratio={ratio}: expected w_A={expected_w_a}, got {}",
                result.optimal_weights["A"]
            );
            assert!(
                result.optimal_weights["B"].abs() < 1e-9,
                "scale={scale:.0e}, ratio={ratio}: expected w_B=0, got {}",
                result.optimal_weights["B"]
            );
            assert!(
                (result.optimal_weights["C"] - expected_w_c).abs() < 1e-9,
                "scale={scale:.0e}, ratio={ratio}: expected w_C={expected_w_c}, got {}",
                result.optimal_weights["C"]
            );
            assert_eq!(
                result.constraint_slacks["tight"].to_bits(),
                0.0_f64.to_bits(),
                "scale={scale:.0e}, ratio={ratio}, op={op:?}: tight slack must clamp to +0.0, got {}",
                result.constraint_slacks["tight"]
            );
            assert!(
                result
                    .binding_constraints
                    .iter()
                    .any(|name| name == "tight"),
                "scale={scale:.0e}, ratio={ratio}, op={op:?}: 'tight' must be binding: {:?}",
                result.binding_constraints
            );
            assert_eq!(
                result.constraint_slacks["budget"].to_bits(),
                0.0_f64.to_bits(),
                "scale={scale:.0e}, ratio={ratio}: budget slack must clamp to +0.0"
            );
            assert!(
                result
                    .binding_constraints
                    .iter()
                    .any(|name| name == "budget"),
                "scale={scale:.0e}, ratio={ratio}: 'budget' must be binding"
            );
            for (name, &slack) in &result.constraint_slacks {
                assert!(
                    slack.is_nan() || (slack >= 0.0 && !slack.is_sign_negative()),
                    "scale={scale:.0e}, ratio={ratio}: Optimal result leaked negative slack {slack:e} on '{name}'"
                );
            }
        }
    }

    // Institutional UnitScaling: Budget { rhs: 1e14 }, MaxTurnover { max_turnover: 1e14 },
    // and declared WeightBounds [1e14, 2e14] must produce zero negative slacks and classify
    // all binding constraints (including budget, turnover, and declared weight bounds).
    let unit_portfolio = Portfolio::builder("INSTITUTIONAL_UNIT_SCALING")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new(
                "A",
                "ENT_A",
                "A",
                Arc::new(share("A", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("pref", 2.0)
            .with_attribute("k", 1.13),
        )
        .position(
            Position::new(
                "B",
                "ENT_A",
                "B",
                Arc::new(share("B", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("pref", 1.0)
            .with_attribute("k", 7.29),
        )
        .build()?;

    let mut unit_box_prob = PortfolioOptimizationProblem::new(
        unit_portfolio.clone(),
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Attribute("pref".to_string()),
            filter: None,
        }),
    );
    unit_box_prob.weighting = WeightingScheme::UnitScaling;
    unit_box_prob.constraints = vec![
        Constraint::Budget { rhs: 1e14 },
        Constraint::MaxTurnover {
            label: Some("turn".to_string()),
            max_turnover: 1e14,
        },
        Constraint::WeightBounds {
            label: Some("wb_a".to_string()),
            filter: PositionFilter::ByPositionIds(vec!["A".into()]),
            min: 1e14,
            max: 2e14,
        },
        Constraint::WeightBounds {
            label: Some("wb_b".to_string()),
            filter: PositionFilter::ByPositionIds(vec!["B".into()]),
            min: 0.0,
            max: 1e14,
        },
    ];
    let unit_box_res = optimize(&unit_box_prob, &market, &config)?;
    assert_eq!(unit_box_res.status, OptimizationStatus::Optimal);
    assert!(
        unit_box_res
            .binding_constraints
            .iter()
            .any(|name| name == "budget"),
        "binding: {:?}",
        unit_box_res.binding_constraints
    );
    assert!(
        unit_box_res
            .binding_constraints
            .iter()
            .any(|name| name == "wb_a[A].min"),
        "binding: {:?}",
        unit_box_res.binding_constraints
    );
    assert!(
        unit_box_res
            .binding_constraints
            .iter()
            .any(|name| name == "turn"),
        "binding: {:?}",
        unit_box_res.binding_constraints
    );
    for (name, &slack) in &unit_box_res.constraint_slacks {
        assert!(
            slack.is_nan() || (slack >= 0.0 && !slack.is_sign_negative()),
            "UnitScaling box/turnover Optimal result leaked negative slack {slack:e} on '{name}'"
        );
    }

    // Non-dyadic UnitScaling at 1e14 where ULP rounding occurs on budget and linear equality.
    let mut unit_nondyadic_prob = PortfolioOptimizationProblem::new(
        unit_portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Attribute("pref".to_string()),
            filter: None,
        }),
    );
    unit_nondyadic_prob.weighting = WeightingScheme::UnitScaling;
    unit_nondyadic_prob.constraints = vec![
        Constraint::Budget { rhs: 1e14 },
        Constraint::MaxTurnover {
            label: Some("turn".to_string()),
            max_turnover: 1e14,
        },
        Constraint::WeightBounds {
            label: Some("wb".to_string()),
            filter: PositionFilter::All,
            min: 0.0,
            max: 2e14,
        },
        Constraint::MetricBound {
            label: Some("k_eq".to_string()),
            metric: MetricExpr::WeightedSum {
                metric: PerPositionMetric::Attribute("k".to_string()),
                filter: None,
            },
            op: Inequality::Eq,
            rhs: 2.57e14,
        },
    ];
    let unit_nondyadic_res = optimize(&unit_nondyadic_prob, &market, &config)?;
    assert_eq!(unit_nondyadic_res.status, OptimizationStatus::Optimal);
    for required_binding in ["budget", "k_eq"] {
        assert_eq!(
            unit_nondyadic_res.constraint_slacks[required_binding].to_bits(),
            0.0_f64.to_bits()
        );
        assert!(
            unit_nondyadic_res
                .binding_constraints
                .iter()
                .any(|name| name == required_binding),
            "'{required_binding}' must be in binding_constraints: {:?}",
            unit_nondyadic_res.binding_constraints
        );
    }
    for (name, &slack) in &unit_nondyadic_res.constraint_slacks {
        assert!(
            slack.is_nan() || (slack >= 0.0 && !slack.is_sign_negative()),
            "non-dyadic UnitScaling leaked negative slack {slack:e} on '{name}'"
        );
    }
    Ok(())
}

#[test]
fn optimize_rejects_infeasible_long_short_vwa_bounds_with_tiny_positive_denominator()
-> Result<(), Box<dyn std::error::Error>> {
    let as_of = create_date(2024, Month::January, 1)?;
    let market = deposit_market();
    let config = FinstackConfig::default();

    // 1. Long-short 3-asset portfolio: A and B share identical metric `m_val`, and
    //    w_A + w_B >= eps > 0, so VWA(m over {A, B}) == m_val identically on every
    //    box-feasible point. Every case below is strictly infeasible.
    let cases = [
        ("unlevered_0.6_le", 10.0, 0.6, 1.1e-9, Inequality::Le, 3.0),
        ("m50_le", 50.0, 1.0, 1.5e-9, Inequality::Le, 3.0),
        ("ge", 10.0, 1.0, 1.5e-9, Inequality::Ge, 17.0),
        ("eq", 10.0, 1.0, 1.5e-9, Inequality::Eq, 3.0),
        ("levered_5.0_le", 10.0, 5.0, 5.0e-9, Inequality::Le, 3.0),
    ];
    for (label, m_val, bound, eps, op, rhs) in cases {
        let portfolio = Portfolio::builder(label)
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("ENT_A"))
            .position(
                Position::new(
                    "A",
                    "ENT_A",
                    "A",
                    Arc::new(share("A", 100.0)),
                    1.0,
                    PositionUnit::Units,
                )?
                .with_attribute("m", m_val)
                .with_attribute("pref", 10.0),
            )
            .position(
                Position::new(
                    "B",
                    "ENT_A",
                    "B",
                    Arc::new(share("B", 100.0)),
                    1.0,
                    PositionUnit::Units,
                )?
                .with_attribute("m", m_val)
                .with_attribute("pref", 0.0),
            )
            .position(
                Position::new(
                    "C",
                    "ENT_A",
                    "C",
                    Arc::new(share("C", 100.0)),
                    1.0,
                    PositionUnit::Units,
                )?
                .with_attribute("m", 0.0)
                .with_attribute("pref", 0.0),
            )
            .build()?;

        let mut problem = PortfolioOptimizationProblem::new(
            portfolio,
            Objective::Maximize(MetricExpr::WeightedSum {
                metric: PerPositionMetric::Attribute("pref".to_string()),
                filter: None,
            }),
        );
        problem.constraints = vec![
            Constraint::Budget { rhs: 1.0 },
            Constraint::WeightBounds {
                label: Some("a_pin".to_string()),
                filter: PositionFilter::ByPositionIds(vec!["A".into()]),
                min: bound,
                max: bound,
            },
            Constraint::WeightBounds {
                label: Some("b_range".to_string()),
                filter: PositionFilter::ByPositionIds(vec!["B".into()]),
                min: -bound + eps,
                max: bound,
            },
            Constraint::WeightBounds {
                label: Some("c_range".to_string()),
                filter: PositionFilter::ByPositionIds(vec!["C".into()]),
                min: 0.0,
                max: 2.0,
            },
            Constraint::MetricBound {
                label: Some("vwa_bound".to_string()),
                metric: MetricExpr::ValueWeightedAverage {
                    metric: PerPositionMetric::Attribute("m".to_string()),
                    filter: Some(PositionFilter::ByPositionIds(vec!["A".into(), "B".into()])),
                },
                op,
                rhs,
            },
        ];

        let result = optimize(&problem, &market, &config)?;
        assert!(
            !result.status.is_feasible(),
            "{label}: strictly infeasible VWA must never return Optimal (got {:?}, slacks={:?})",
            result.status,
            result.constraint_slacks
        );
    }

    // 2. Single-asset tiny positive denominator (eps in [2e-9, 2e-8]): A has m = 7.0,
    //    w_A pinned to eps, VWA(m over {A}) <= 3.0 has true average 7.0 (slack = -4.0)
    //    and is strictly infeasible.
    let single_pf = Portfolio::builder("SINGLE_TINY_DENOM")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new(
                "A",
                "ENT_A",
                "A",
                Arc::new(share("A", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("m", 7.0)
            .with_attribute("pref", 10.0),
        )
        .position(
            Position::new(
                "B",
                "ENT_A",
                "B",
                Arc::new(share("B", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("m", 0.0)
            .with_attribute("pref", 0.0),
        )
        .build()?;
    for eps in [2e-9_f64, 2e-8_f64] {
        let mut single_prob = PortfolioOptimizationProblem::new(
            single_pf.clone(),
            Objective::Maximize(MetricExpr::WeightedSum {
                metric: PerPositionMetric::Attribute("pref".to_string()),
                filter: None,
            }),
        );
        single_prob.constraints = vec![
            Constraint::Budget { rhs: 1.0 },
            Constraint::WeightBounds {
                label: Some("a_pin".to_string()),
                filter: PositionFilter::ByPositionIds(vec!["A".into()]),
                min: eps,
                max: eps,
            },
            Constraint::MetricBound {
                label: Some("vwa_cap".to_string()),
                metric: MetricExpr::ValueWeightedAverage {
                    metric: PerPositionMetric::Attribute("m".to_string()),
                    filter: Some(PositionFilter::ByPositionIds(vec!["A".into()])),
                },
                op: Inequality::Le,
                rhs: 3.0,
            },
        ];
        let single_res = optimize(&single_prob, &market, &config)?;
        assert!(
            !single_res.status.is_feasible(),
            "single-asset eps={eps:.1e} infeasible VWA must never return Optimal (got {:?})",
            single_res.status
        );
    }

    // 3. Trojan tiny-weight giant-metric outlier + long-short basket:
    //    A (m = 1e15, pinned w_A = 1e-25), B (m = 10, pinned w_B = 0.6),
    //    C (m = 10, pinned w_C = -0.6 + 1.1e-9), D absorbs remainder.
    //    True VWA over {A, B, C} ≈ 10.09 > 3.0 (slack ≈ -7.09), strictly infeasible.
    let trojan_pf = Portfolio::builder("TROJAN_VWA")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new(
                "A",
                "ENT_A",
                "A",
                Arc::new(share("A", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("m", 1e15)
            .with_attribute("pref", 1.0),
        )
        .position(
            Position::new(
                "B",
                "ENT_A",
                "B",
                Arc::new(share("B", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("m", 10.0)
            .with_attribute("pref", 10.0),
        )
        .position(
            Position::new(
                "C",
                "ENT_A",
                "C",
                Arc::new(share("C", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("m", 10.0)
            .with_attribute("pref", 0.0),
        )
        .position(
            Position::new(
                "D",
                "ENT_A",
                "D",
                Arc::new(share("D", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("m", 0.0)
            .with_attribute("pref", 0.0),
        )
        .build()?;
    let mut trojan_prob = PortfolioOptimizationProblem::new(
        trojan_pf,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Attribute("pref".to_string()),
            filter: None,
        }),
    );
    trojan_prob.constraints = vec![
        Constraint::Budget { rhs: 1.0 },
        Constraint::WeightBounds {
            label: Some("a_pin".to_string()),
            filter: PositionFilter::ByPositionIds(vec!["A".into()]),
            min: 1e-25,
            max: 1e-25,
        },
        Constraint::WeightBounds {
            label: Some("b_pin".to_string()),
            filter: PositionFilter::ByPositionIds(vec!["B".into()]),
            min: 0.6,
            max: 0.6,
        },
        Constraint::WeightBounds {
            label: Some("c_pin".to_string()),
            filter: PositionFilter::ByPositionIds(vec!["C".into()]),
            min: -0.6 + 1.1e-9,
            max: -0.6 + 1.1e-9,
        },
        Constraint::WeightBounds {
            label: Some("d_range".to_string()),
            filter: PositionFilter::ByPositionIds(vec!["D".into()]),
            min: 0.0,
            max: 2.0,
        },
        Constraint::MetricBound {
            label: Some("vwa_trojan".to_string()),
            metric: MetricExpr::ValueWeightedAverage {
                metric: PerPositionMetric::Attribute("m".to_string()),
                filter: Some(PositionFilter::ByPositionIds(vec![
                    "A".into(),
                    "B".into(),
                    "C".into(),
                ])),
            },
            op: Inequality::Le,
            rhs: 3.0,
        },
    ];
    let trojan_res = optimize(&trojan_prob, &market, &config)?;
    assert!(
        !trojan_res.status.is_feasible(),
        "Trojan giant-metric VWA must never return Optimal (got {:?}, slacks={:?})",
        trojan_res.status,
        trojan_res.constraint_slacks
    );
    Ok(())
}

#[test]
fn vwa_objective_under_exclude_rejects_negative_reporting_weight_and_solves_positive_case()
-> Result<(), Box<dyn std::error::Error>> {
    use finstack_quant_portfolio::Error;
    use finstack_quant_portfolio::optimization::OptimizationStatus;

    let as_of = create_date(2024, Month::January, 1)?;
    let market = deposit_market();
    let config = FinstackConfig::default();

    // 1. UnitScaling + Exclude + Budget { rhs: 1.0 } with 2 missing-metric positions:
    //    C_MISS and D_MISS are frozen at w = 1.0 each (excluded_weight = 2.0),
    //    forcing reporting weight w_A + w_B = 1.0 - 2.0 = -1.0 < 0, which would
    //    invert Maximize and Minimize of the VWA objective. Both MUST fail closed.
    let unit_portfolio = Portfolio::builder("UNIT_EXCLUDE_NEG_DENOM")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new(
                "A",
                "ENT_A",
                "A",
                Arc::new(share("A", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 10.0),
        )
        .position(
            Position::new(
                "B",
                "ENT_A",
                "B",
                Arc::new(share("B", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 2.0),
        )
        .position(Position::new(
            "C_MISS",
            "ENT_A",
            "C_MISS",
            Arc::new(share("C_MISS", 100.0)),
            1.0,
            PositionUnit::Units,
        )?)
        .position(Position::new(
            "D_MISS",
            "ENT_A",
            "D_MISS",
            Arc::new(share("D_MISS", 100.0)),
            1.0,
            PositionUnit::Units,
        )?)
        .build()?;

    let vwa_score = MetricExpr::ValueWeightedAverage {
        metric: PerPositionMetric::Attribute("score".to_string()),
        filter: None,
    };
    for objective in [
        Objective::Maximize(vwa_score.clone()),
        Objective::Minimize(vwa_score.clone()),
    ] {
        let mut problem = PortfolioOptimizationProblem::new(unit_portfolio.clone(), objective);
        problem.weighting = WeightingScheme::UnitScaling;
        problem.missing_metric_policy = MissingMetricPolicy::Exclude;
        problem.constraints = vec![
            Constraint::Budget { rhs: 1.0 },
            Constraint::WeightBounds {
                label: Some("ab_bounds".to_string()),
                filter: PositionFilter::ByPositionIds(vec!["A".into(), "B".into()]),
                min: -2.0,
                max: 2.0,
            },
        ];

        let err = optimize(&problem, &market, &config)
            .expect_err("negative reporting weight under Exclude must fail closed");
        let msg = err.to_string();
        assert!(
            matches!(err, Error::InvalidInput(_))
                && msg.contains("ValueWeightedAverage")
                && msg.contains("Exclude")
                && msg.contains("negative reporting weight"),
            "unexpected error message: {msg}"
        );
    }

    // 2. Positive reporting weight under ValueWeight + Exclude:
    //    A (PV=100, score=10), B (PV=100, score=2), C_MISS (PV=200, frozen at w=0.5).
    //    Reporting weight sum is w_A + w_B = 1.0 - 0.5 = 0.5 > 0.
    //    Maximize(VWA) -> w_A=0.5, w_B=0.0, obj=10.0; Minimize(VWA) -> w_A=0.0, w_B=0.5, obj=2.0.
    let vw_portfolio = Portfolio::builder("VW_EXCLUDE_POS_DENOM")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new(
                "A",
                "ENT_A",
                "A",
                Arc::new(share("A", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 10.0),
        )
        .position(
            Position::new(
                "B",
                "ENT_A",
                "B",
                Arc::new(share("B", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 2.0),
        )
        .position(Position::new(
            "C_MISS",
            "ENT_A",
            "C_MISS",
            Arc::new(share("C_MISS", 200.0)),
            1.0,
            PositionUnit::Units,
        )?)
        .build()?;

    let mut max_prob = PortfolioOptimizationProblem::new(
        vw_portfolio.clone(),
        Objective::Maximize(vwa_score.clone()),
    );
    max_prob.missing_metric_policy = MissingMetricPolicy::Exclude;
    let max_res = optimize(&max_prob, &market, &config)?;
    assert_eq!(max_res.status, OptimizationStatus::Optimal);
    assert!((max_res.optimal_weights["A"] - 0.5).abs() < 1e-9);
    assert!(max_res.optimal_weights["B"].abs() < 1e-9);
    assert!((max_res.optimal_weights["C_MISS"] - 0.5).abs() < 1e-9);
    assert!((max_res.objective_value - 10.0).abs() < 1e-9);

    let mut min_prob =
        PortfolioOptimizationProblem::new(vw_portfolio, Objective::Minimize(vwa_score));
    min_prob.missing_metric_policy = MissingMetricPolicy::Exclude;
    let min_res = optimize(&min_prob, &market, &config)?;
    assert_eq!(min_res.status, OptimizationStatus::Optimal);
    assert!(min_res.optimal_weights["A"].abs() < 1e-9);
    assert!((min_res.optimal_weights["B"] - 0.5).abs() < 1e-9);
    assert!((min_res.optimal_weights["C_MISS"] - 0.5).abs() < 1e-9);
    assert!((min_res.objective_value - 2.0).abs() < 1e-9);
    Ok(())
}

#[test]
fn vwa_objective_under_exclude_handles_zero_reporting_budget_and_objective_overflow()
-> Result<(), Box<dyn std::error::Error>> {
    use finstack_quant_portfolio::Error;
    use finstack_quant_portfolio::optimization::OptimizationStatus;

    let as_of = create_date(2024, Month::January, 1)?;
    let market = deposit_market();
    let config = FinstackConfig::default();

    let vwa_score = MetricExpr::ValueWeightedAverage {
        metric: PerPositionMetric::Attribute("score".to_string()),
        filter: None,
    };

    // --- Case A: zero reporting_budget with tradeable reporting positions -> Err(InvalidInput) ---
    // A1. UnitScaling 3-var non-dyadic counterexample (S = 1e7..1e10), Max & Min.
    let unit_zero_pf = Portfolio::builder("UNIT_ZERO_REPORTING_BUDGET")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new(
                "A",
                "ENT_A",
                "A",
                Arc::new(share("A", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 10.0)
            .with_attribute("k1", 7.29)
            .with_attribute("k2", 1.31),
        )
        .position(
            Position::new(
                "B",
                "ENT_A",
                "B",
                Arc::new(share("B", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 5.0)
            .with_attribute("k1", 3.71)
            .with_attribute("k2", 5.17),
        )
        .position(
            Position::new(
                "D",
                "ENT_A",
                "D",
                Arc::new(share("D", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 2.0)
            .with_attribute("k1", 1.13)
            .with_attribute("k2", 2.03),
        )
        .position(
            Position::new(
                "C_MISS",
                "ENT_A",
                "C_MISS",
                Arc::new(share("C_MISS", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("k1", 0.0)
            .with_attribute("k2", 0.0),
        )
        .build()?;

    for scale in [1e7_f64, 1e8_f64, 1e9_f64, 1e10_f64] {
        for objective in [
            Objective::Maximize(vwa_score.clone()),
            Objective::Minimize(vwa_score.clone()),
        ] {
            let mut prob = PortfolioOptimizationProblem::new(unit_zero_pf.clone(), objective);
            prob.weighting = WeightingScheme::UnitScaling;
            prob.missing_metric_policy = MissingMetricPolicy::Exclude;
            prob.constraints = vec![
                Constraint::Budget { rhs: 1.0 },
                Constraint::WeightBounds {
                    label: Some("abd_bounds".to_string()),
                    filter: PositionFilter::ByPositionIds(vec!["A".into(), "B".into(), "D".into()]),
                    min: -10.0 * scale,
                    max: 10.0 * scale,
                },
                Constraint::MetricBound {
                    label: Some("k1_cap".to_string()),
                    metric: MetricExpr::WeightedSum {
                        metric: PerPositionMetric::Attribute("k1".to_string()),
                        filter: None,
                    },
                    op: Inequality::Le,
                    rhs: 1.48 * scale,
                },
                Constraint::MetricBound {
                    label: Some("k2_eq".to_string()),
                    metric: MetricExpr::WeightedSum {
                        metric: PerPositionMetric::Attribute("k2".to_string()),
                        filter: None,
                    },
                    op: Inequality::Eq,
                    rhs: 2.57 * scale,
                },
            ];
            let err = optimize(&prob, &market, &config)
                .expect_err("zero reporting_budget over tradeables must fail closed");
            let msg = err.to_string();
            assert!(
                matches!(err, Error::InvalidInput(_))
                    && msg.contains("ValueWeightedAverage")
                    && msg.contains("Exclude")
                    && msg.contains("zero reporting weight"),
                "scale={scale:.0e}: unexpected error: {msg}"
            );
        }
    }

    // A2. ValueWeight 100%-excluded + zero-quantity tradeable reporting positions -> Err(InvalidInput).
    let vw_zero_qty_pf = Portfolio::builder("VW_ZERO_QTY_TRADEABLE")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(Position::new(
            "C_MISS",
            "ENT_A",
            "C_MISS",
            Arc::new(share("C_MISS", 100.0)),
            1.0,
            PositionUnit::Units,
        )?)
        .position(
            Position::new(
                "A",
                "ENT_A",
                "A",
                Arc::new(share("A", 100.0)),
                0.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 10.0),
        )
        .position(
            Position::new(
                "B",
                "ENT_A",
                "B",
                Arc::new(share("B", 100.0)),
                0.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 2.0),
        )
        .build()?;
    let mut vw_zero_qty_prob =
        PortfolioOptimizationProblem::new(vw_zero_qty_pf, Objective::Maximize(vwa_score.clone()));
    vw_zero_qty_prob.missing_metric_policy = MissingMetricPolicy::Exclude;
    vw_zero_qty_prob.constraints = vec![Constraint::WeightBounds {
        label: Some("ab".to_string()),
        filter: PositionFilter::ByPositionIds(vec!["A".into(), "B".into()]),
        min: -1.0,
        max: 1.0,
    }];
    let err = optimize(&vw_zero_qty_prob, &market, &config)
        .expect_err("100%-excluded + zero-qty tradeable reporting must fail closed");
    let msg = err.to_string();
    assert!(
        matches!(err, Error::InvalidInput(_))
            && msg.contains("ValueWeightedAverage")
            && msg.contains("Exclude")
            && msg.contains("zero reporting weight"),
        "unexpected error: {msg}"
    );

    // A3. ValueWeight 100%-excluded + reporting candidate -> Err(InvalidInput).
    let vw_only_excluded = Portfolio::builder("VW_ONLY_EXCLUDED")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(Position::new(
            "C_MISS",
            "ENT_A",
            "C_MISS",
            Arc::new(share("C_MISS", 100.0)),
            1.0,
            PositionUnit::Units,
        )?)
        .build()?;
    let cand = CandidatePosition::new(
        "CAND_A",
        "ENT_A",
        Arc::new(share("CAND_A", 100.0)),
        PositionUnit::Units,
    )
    .with_attribute("score", 10.0)
    .with_min_weight(-1.0)
    .with_max_weight(1.0);
    let mut vw_cand_prob = PortfolioOptimizationProblem::new(
        vw_only_excluded.clone(),
        Objective::Maximize(vwa_score.clone()),
    )
    .with_trade_universe(
        TradeUniverse::default()
            .with_candidate(cand)
            .allow_shorting_candidates(),
    );
    vw_cand_prob.missing_metric_policy = MissingMetricPolicy::Exclude;
    let err = optimize(&vw_cand_prob, &market, &config)
        .expect_err("100%-excluded + reporting candidate must fail closed");
    let msg = err.to_string();
    assert!(
        matches!(err, Error::InvalidInput(_))
            && msg.contains("ValueWeightedAverage")
            && msg.contains("Exclude")
            && msg.contains("zero reporting weight"),
        "unexpected error: {msg}"
    );

    // --- Case B: zero reporting_budget with NO tradeable reporting -> Optimal with NaN objective ---
    // B1. All-missing ValueWeight.
    let all_missing_pf = Portfolio::builder("VW_ALL_MISSING")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(Position::new(
            "M1",
            "ENT_A",
            "M1",
            Arc::new(share("M1", 100.0)),
            1.0,
            PositionUnit::Units,
        )?)
        .position(Position::new(
            "M2",
            "ENT_A",
            "M2",
            Arc::new(share("M2", 100.0)),
            1.0,
            PositionUnit::Units,
        )?)
        .build()?;
    let mut all_missing_prob =
        PortfolioOptimizationProblem::new(all_missing_pf, Objective::Maximize(vwa_score.clone()));
    all_missing_prob.missing_metric_policy = MissingMetricPolicy::Exclude;
    let all_missing_res = optimize(&all_missing_prob, &market, &config)?;
    assert_eq!(all_missing_res.status, OptimizationStatus::Optimal);
    assert!(all_missing_res.objective_value.is_nan());
    assert!((all_missing_res.optimal_weights["M1"] - 0.5).abs() < 1e-12);
    assert!((all_missing_res.optimal_weights["M2"] - 0.5).abs() < 1e-12);

    // B2. Single-position all-missing UnitScaling + Budget { rhs: 1.0 }.
    let mut single_unit_prob =
        PortfolioOptimizationProblem::new(vw_only_excluded, Objective::Maximize(vwa_score.clone()));
    single_unit_prob.weighting = WeightingScheme::UnitScaling;
    single_unit_prob.missing_metric_policy = MissingMetricPolicy::Exclude;
    single_unit_prob.constraints = vec![Constraint::Budget { rhs: 1.0 }];
    let single_unit_res = optimize(&single_unit_prob, &market, &config)?;
    assert_eq!(single_unit_res.status, OptimizationStatus::Optimal);
    assert!(single_unit_res.objective_value.is_nan());
    assert!((single_unit_res.optimal_weights["C_MISS"] - 1.0).abs() < 1e-12);

    // B3. Held zero-qty reporting position alongside 100%-excluded ValueWeight position.
    let held_zero_pf = Portfolio::builder("VW_HELD_ZERO_REPORTING")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(Position::new(
            "C_MISS",
            "ENT_A",
            "C_MISS",
            Arc::new(share("C_MISS", 100.0)),
            1.0,
            PositionUnit::Units,
        )?)
        .position(
            Position::new(
                "A",
                "ENT_A",
                "A",
                Arc::new(share("A", 100.0)),
                0.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 10.0),
        )
        .build()?;
    let mut held_zero_prob =
        PortfolioOptimizationProblem::new(held_zero_pf, Objective::Maximize(vwa_score.clone()))
            .with_trade_universe(TradeUniverse {
                held_filter: Some(PositionFilter::ByPositionIds(vec!["A".into()])),
                ..TradeUniverse::default()
            });
    held_zero_prob.missing_metric_policy = MissingMetricPolicy::Exclude;
    let held_zero_res = optimize(&held_zero_prob, &market, &config)?;
    assert_eq!(held_zero_res.status, OptimizationStatus::Optimal);
    assert!(held_zero_res.objective_value.is_nan());
    assert!((held_zero_res.optimal_weights["C_MISS"] - 1.0).abs() < 1e-12);
    assert!(held_zero_res.optimal_weights["A"].abs() < 1e-12);

    // --- Non-finite objective overflow must produce OptimizationStatus::Error, never Optimal(+inf) ---
    let overflow_ws_pf = Portfolio::builder("OBJ_OVERFLOW_WS")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new(
                "A",
                "ENT_A",
                "A",
                Arc::new(share("A", 100.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 1e308),
        )
        .build()?;
    let mut overflow_ws_prob = PortfolioOptimizationProblem::new(
        overflow_ws_pf,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Attribute("score".to_string()),
            filter: None,
        }),
    );
    overflow_ws_prob.weighting = WeightingScheme::UnitScaling;
    overflow_ws_prob.constraints = vec![
        Constraint::Budget { rhs: 2.0 },
        Constraint::WeightBounds {
            label: Some("pin".to_string()),
            filter: PositionFilter::All,
            min: 2.0,
            max: 2.0,
        },
    ];
    let overflow_ws_res = optimize(&overflow_ws_prob, &market, &config)?;
    assert!(
        matches!(overflow_ws_res.status, OptimizationStatus::Error { .. }),
        "WeightedSum objective overflow (1e308 * 2) must return OptimizationStatus::Error, got {:?}",
        overflow_ws_res.status
    );
    assert!(overflow_ws_res.objective_value.is_nan());

    // VWA quotient overflow: reporting_budget = 1e-8, w_A = 1.0 (score = 1e307),
    // w_B = -1.0 + 1e-8 (score = 0.0), w_C_MISS = 1.0 - 1e-8 (frozen).
    let overflow_vwa_pf = Portfolio::builder("OBJ_OVERFLOW_VWA")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENT_A"))
        .position(
            Position::new(
                "A",
                "ENT_A",
                "A",
                Arc::new(share("A", 1.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 1e307),
        )
        .position(
            Position::new(
                "B",
                "ENT_A",
                "B",
                Arc::new(share("B", 1.0)),
                1.0,
                PositionUnit::Units,
            )?
            .with_attribute("score", 0.0),
        )
        .position(Position::new(
            "C_MISS",
            "ENT_A",
            "C_MISS",
            Arc::new(share("C_MISS", 2e8 - 2.0)),
            1.0,
            PositionUnit::Units,
        )?)
        .build()?;
    let mut overflow_vwa_prob =
        PortfolioOptimizationProblem::new(overflow_vwa_pf, Objective::Maximize(vwa_score));
    overflow_vwa_prob.missing_metric_policy = MissingMetricPolicy::Exclude;
    overflow_vwa_prob.constraints = vec![
        Constraint::Budget { rhs: 1.0 },
        Constraint::WeightBounds {
            label: Some("a_pin".to_string()),
            filter: PositionFilter::ByPositionIds(vec!["A".into()]),
            min: 1.0,
            max: 1.0,
        },
        Constraint::WeightBounds {
            label: Some("b_pin".to_string()),
            filter: PositionFilter::ByPositionIds(vec!["B".into()]),
            min: -1.0 + 1e-8,
            max: -1.0 + 1e-8,
        },
    ];
    let overflow_vwa_res = optimize(&overflow_vwa_prob, &market, &config)?;
    assert!(
        matches!(overflow_vwa_res.status, OptimizationStatus::Error { .. }),
        "VWA objective quotient overflow (1e307 / 1e-8) must return OptimizationStatus::Error, got {:?}",
        overflow_vwa_res.status
    );
    assert!(overflow_vwa_res.objective_value.is_nan());
    Ok(())
}
