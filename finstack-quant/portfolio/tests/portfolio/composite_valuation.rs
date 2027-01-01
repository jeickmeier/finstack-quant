//! Portfolio admission must preserve compatible primitive risk across nesting.

use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind};
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::metrics::aggregate_metrics;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_portfolio::valuation::{
    PortfolioValuationOptions, RequestedMetrics, value_portfolio,
};
use finstack_quant_valuations::instruments::composite::{
    CompositeInstrument, CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod,
};
use finstack_quant_valuations::instruments::equity::spot::Equity;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::{MetricAggregation, MetricId};
use finstack_quant_valuations::results::{ValuationDetails, ValuationResult};
use rust_decimal_macros::dec;
use std::sync::Arc;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 01);

pub(super) fn market() -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.78), (10.0, 0.6)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .day_count(DayCount::Act365F)
        .build()
        .expect("discount curve");
    MarketContext::new().insert(curve).expect("market")
}

pub(super) fn deposit() -> CompositeLegSpec {
    let deposit = Deposit::builder()
        .id("CASH".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .start_date(AS_OF)
        .maturity(date!(2027 - 01 - 01))
        .day_count(DayCount::Act360)
        .discount_curve_id("USD-OIS".into())
        .fixed_rate_opt(Some(dec!(0.04)))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("deposit");
    CompositeLegSpec::new("CASH", InstrumentJson::Deposit(deposit), 1.0)
}

fn composite(id: &str, legs: Vec<CompositeLegSpec>) -> CompositeInstrument {
    CompositeSpec::new(
        id,
        Currency::USD,
        Money::from((1_000_000_i64, Currency::USD)),
        legs,
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(AS_OF)
    .expect("fixed quantities")
    .instrument
}

fn book(instrument: CompositeInstrument) -> Portfolio {
    let id = instrument.id().to_owned();
    Portfolio::builder("BOOK")
        .base_currency(Currency::USD)
        .as_of(AS_OF)
        .entity(Entity::new("FUND"))
        .position(
            Position::new(
                "P",
                "FUND",
                id,
                Arc::new(instrument),
                1.0,
                PositionUnit::Units,
            )
            .expect("position"),
        )
        .build()
        .expect("portfolio")
}

#[test]
fn nesting_does_not_hide_qualified_equity_delta() {
    let market = market().insert_price(
        "AAPL-SPOT",
        finstack_quant_core::market_data::scalars::MarketScalar::price(
            Money::new(150.0, Currency::USD).expect("spot"),
        ),
    );
    let equity = |id: &str| {
        CompositeLegSpec::new(
            id,
            InstrumentJson::Equity(
                Equity::new(id, "AAPL", Currency::USD, 1.0, "USD").with_spot_id("AAPL-SPOT"),
            ),
            1.0,
        )
    };
    let inner = composite("INNER", vec![equity("A"), equity("B")]);
    let flat = composite("FLAT", vec![equity("A"), equity("B"), deposit()]);
    let nested = composite(
        "NESTED",
        vec![
            CompositeLegSpec::new("INNER", InstrumentJson::Composite(Box::new(inner)), 1.0),
            deposit(),
        ],
    );
    let delta = MetricId::composite(&MetricId::Delta, &["AAPL-SPOT"]);
    for instrument in [flat, nested] {
        let direct = instrument
            .price_with_metrics(
                &market,
                AS_OF,
                &[MetricId::Delta],
                PricingOptions::default(),
            )
            .expect("direct delta");
        // Two shares plus the 730-day simple deposit discounted at DF(2) = 0.915.
        let pv = 989_516.666_666_666_9;
        assert!((direct.value.amount() - pv).abs() < 1e-8);
        assert_eq!(direct.get_measures().get(&delta), Some(&2.0));
        let saved = serde_json::to_vec(&direct).expect("save standalone composite");
        let decoded: ValuationResult =
            serde_json::from_slice(&saved).expect("restore standalone composite");
        let Some(ValuationDetails::Composite(details)) = &decoded.details else {
            panic!("missing composite details");
        };
        assert_eq!(
            details.metric_bases[&delta].aggregation,
            MetricAggregation::FactorQuantity
        );
        assert_eq!(decoded.get_measures()[&delta].to_bits(), 2.0_f64.to_bits());
        let portfolio = book(instrument);
        for strict_risk in [true, false] {
            let options = PortfolioValuationOptions {
                strict_risk,
                metrics: RequestedMetrics::Only(vec![MetricId::Delta]),
            };
            let valuation =
                value_portfolio(&portfolio, &market, &FinstackConfig::default(), &options)
                    .expect("portfolio delta");
            let row = valuation.get_position_value("P").expect("position result");
            let result = row.valuation_result.as_ref().expect("priced");
            assert_eq!(result.value, direct.value);
            assert_eq!(result.get_measures().get(&delta), Some(&2.0));
            assert!(row.inapplicable_metrics.is_empty() && row.risk_metrics_complete);
            let totals = aggregate_metrics(&valuation).expect("aggregate composite");
            assert_eq!(totals.get_total(delta.as_str()), Some(2.0));
            let saved = serde_json::to_vec(&valuation).expect("save portfolio");
            let restored = serde_json::from_slice(&saved).expect("restore portfolio");
            let restored_totals = aggregate_metrics(&restored).expect("aggregate restored book");
            assert_eq!(restored_totals.get_total(delta.as_str()), Some(2.0));
            assert_eq!(
                *restored.position_values["P"].metric_bases,
                details.metric_bases
            );
        }
    }
}

pub(super) fn deposit_and_bullet(quoted: bool) -> CompositeInstrument {
    deposit_and_bullet_with_issue(AS_OF, quoted)
}

pub(super) fn deposit_and_bullet_with_issue(issue: Date, quoted: bool) -> CompositeInstrument {
    let mut bond = {
    let __issue = issue;
    let __maturity = date!(2030 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).expect("coupon");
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
            .id("BULLET".into())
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
    .expect("fixed bullet");
    if quoted {
        use finstack_quant_valuations::instruments::fixed_income::bond::{
            CallPut, CallPutSchedule,
        };
        bond.instrument_pricing_overrides = bond
            .instrument_pricing_overrides
            .with_quoted_clean_price_pct(100.0)
            .with_hw1f_sigma(0.01)
            .with_hw1f_mean_reversion(0.03);
        bond.instrument_pricing_overrides.model_config.tree_model = Some(
            finstack_quant_valuations::instruments::pricing_overrides::ShortRateTreeModel::HullWhite,
        );
        bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2027 - 01 - 01),
                end: date!(2027 - 01 - 01),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: vec![],
        });
    }
    composite(
        "MIXED",
        vec![
            deposit(),
            CompositeLegSpec::new("BULLET", InstrumentJson::Bond(bond), -1.0),
        ],
    )
}

#[test]
fn direct_curve_risk_combines_a_deposit_and_fixed_bullet() {
    let market = market();
    let mixed = deposit_and_bullet(false);
    // Independent ACT/365F discount-factor shifts on a linear DF
    // curve. USNY modified following on 30/360 coupons. USD per bp.
    for (leg, reference) in mixed
        .spec
        .legs
        .iter()
        .zip([-197.843334652289, -448.623822355585])
    {
        let result = leg
            .instrument
            .as_ref()
            .clone()
            .into_boxed()
            .unwrap()
            .price_with_metrics(&market, AS_OF, &[MetricId::Dv01], PricingOptions::default())
            .unwrap();
        assert!(
            (result.get_measures()[&MetricId::Dv01] - reference).abs() < 1e-7,
            "{:?}",
            result.get_measures()
        );
    }
    let shifted = |bp| {
        let shocked = market
            .bump([MarketDataTarget::DiscountCurve("USD-OIS".into())
                .into_bump(BumpSpec::parallel_bp(bp))])
            .expect("discount shift");
        mixed.value(&shocked, AS_OF).expect("full PV").amount()
    };
    let dv01 = 250.780487703276;
    assert!((shifted(1.0) + 10562.983196625).abs() < 1e-7);
    assert!((shifted(-1.0) + 11064.544172031).abs() < 1e-7);
    let portfolio = book(mixed);
    for strict_risk in [true, false] {
        let options = PortfolioValuationOptions {
            strict_risk,
            metrics: RequestedMetrics::Only(vec![MetricId::Dv01]),
        };
        let valuation = value_portfolio(&portfolio, &market, &FinstackConfig::default(), &options)
            .expect("mixed portfolio");
        let row = valuation.get_position_value("P").expect("position result");
        assert!(row.risk_metrics_complete && row.inapplicable_metrics.is_empty());
        let result = row.valuation_result.as_ref().expect("priced");
        assert!((result.get_measures()[&MetricId::Dv01] - dv01).abs() < 1e-7);
        let total = aggregate_metrics(&valuation)
            .expect("aggregate mixed portfolio")
            .require_total("dv01")
            .expect("compatible basis");
        assert!((total - dv01).abs() < 1e-7);
    }
}

#[test]
fn incompatible_workout_and_direct_dv01_remain_a_risk_failure() {
    let market = market();
    let mixed = deposit_and_bullet(true);
    let base = mixed.value(&market, AS_OF).expect("mixed PV");
    let portfolio = book(mixed);
    let price = |strict_risk| {
        value_portfolio(
            &portfolio,
            &market,
            &FinstackConfig::default(),
            &PortfolioValuationOptions {
                strict_risk,
                metrics: RequestedMetrics::Only(vec![MetricId::Dv01]),
            },
        )
    };
    let failure = price(true).expect_err("incompatible bases");
    assert!(
        failure
            .to_string()
            .contains("incompatible aggregation bases"),
        "{failure}"
    );
    let partial = price(false).expect("admitted PV without risk");
    let row = partial.get_position_value("P").expect("position result");
    assert_eq!(row.value_native, base);
    assert!(!row.risk_metrics_complete);
    assert!(row.inapplicable_metrics.is_empty());
    assert!(
        row.risk_error
            .as_deref()
            .is_some_and(|message| message.contains("incompatible aggregation bases"))
    );
    let result = row.valuation_result.as_ref().expect("priced");
    assert!(result.details.is_some());
    assert!(!result.get_measures().contains_key(&MetricId::Dv01));
    let failure = result.metric_failure.as_ref().expect("failed DV01");
    assert_eq!(failure.metric_id, Some(MetricId::Dv01));
    assert!(failure.withheld_metrics.is_empty());
}
