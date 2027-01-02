use super::engine::*;
use crate::Portfolio;
use crate::error::{Error, Result};
use crate::evaluation::observed::ObservedEquity;
use crate::position::{Position, PositionUnit};
use crate::types::Entity;
use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, PnlAttribution, PnlBucket, TaylorAttributionConfig,
    default_attribution_metrics,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::composite::{
    CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod,
};
use finstack_quant_valuations::instruments::{Instrument, equity::spot::Equity};
use indexmap::IndexMap;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use time::macros::date;

#[test]
fn composite_attribution_reconciles_to_frozen_primitive_pnl() -> Result<()> {
    let spec = CompositeSpec::new(
        "A-B",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new(
                "A",
                finstack_quant_valuations::instruments::json_loader::InstrumentJson::Equity(
                    finstack_quant_valuations::instruments::equity::spot::Equity::new(
                        "A",
                        "A",
                        Currency::USD,
                        1.0,
                        "USD",
                    )
                    .with_spot_id("A"),
                ),
                1.0,
            ),
            CompositeLegSpec::new(
                "B",
                finstack_quant_valuations::instruments::json_loader::InstrumentJson::Equity(
                    finstack_quant_valuations::instruments::equity::spot::Equity::new(
                        "B",
                        "B",
                        Currency::USD,
                        1.0,
                        "USD",
                    )
                    .with_spot_id("B"),
                ),
                -1.0,
            ),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    );
    let composite = spec.initialize_fixed(date!(2025 - 01 - 01))?.instrument;
    let position = Position::new(
        "P-COMPOSITE",
        "ENTITY",
        "A-B",
        Arc::new(composite),
        2.0,
        PositionUnit::Units,
    )?;
    let portfolio = Portfolio::builder("PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(date!(2025 - 01 - 01))
        .entity(Entity::new("ENTITY"))
        .position(position)
        .build()?;
    let market_t0 = MarketContext::new()
        .insert_price("A", MarketScalar::unitless(100.0).expect("valid scalar"))
        .insert_price("B", MarketScalar::unitless(90.0).expect("valid scalar"));
    let market_t1 = MarketContext::new()
        .insert_price("A", MarketScalar::unitless(110.0).expect("valid scalar"))
        .insert_price("B", MarketScalar::unitless(95.0).expect("valid scalar"));

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market_t0,
        &market_t1,
        date!(2025 - 01 - 01),
        date!(2025 - 01 - 02),
        &FinstackConfig::default(),
        AttributionMethod::Parallel,
    )?;
    assert_eq!(attribution.total_pnl.amount(), 10.0);
    assert!(attribution.reconciliation_check(1.0e-9).is_reconciled);
    let position = attribution
        .by_position
        .get("P-COMPOSITE")
        .ok_or_else(|| Error::invalid_input("missing composite attribution"))?;
    assert_eq!(position.total_pnl.amount(), 10.0);
    // Endpoint values are the scaled sum of the primitive paths:
    // 2 × (100 − 90) at T0 and 2 × (110 − 95) at T1.
    let pv_t0 = position
        .pv_t0
        .ok_or_else(|| Error::invalid_input("missing composite pv_t0"))?;
    let pv_t1 = position
        .pv_t1
        .ok_or_else(|| Error::invalid_input("missing composite pv_t1"))?;
    assert!((pv_t0.amount() - 20.0).abs() < 1.0e-9);
    assert!((pv_t1.amount() - 30.0).abs() < 1.0e-9);
    assert!(position.waterfall_steps.is_empty() && position.sensitivity_steps.is_empty());
    assert_eq!(position.total_pnl.amount(), 10.0);
    assert!(
        position
            .meta
            .notes
            .iter()
            .any(|note| note.contains("frozen primitive"))
    );
    Ok(())
}

/// A foreign-currency primitive is translated into the composite's
/// reporting currency with factors at T1 FX plus the opening-value FX move,
/// and the composite records the FX policy it applied.
#[test]
fn composite_attribution_translates_foreign_primitives() -> Result<()> {
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};

    let spec = CompositeSpec::new(
        "EUR-BASKET",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new(
                "E",
                finstack_quant_valuations::instruments::json_loader::InstrumentJson::Equity(
                    finstack_quant_valuations::instruments::equity::spot::Equity::new(
                        "E",
                        "E",
                        Currency::EUR,
                        1.0,
                        "EUR",
                    )
                    .with_spot_id("E"),
                ),
                1.0,
            ),
            // A flat-price USD leg: no P&L, no translation.
            CompositeLegSpec::new(
                "U",
                finstack_quant_valuations::instruments::json_loader::InstrumentJson::Equity(
                    finstack_quant_valuations::instruments::equity::spot::Equity::new(
                        "U",
                        "U",
                        Currency::USD,
                        1.0,
                        "USD",
                    )
                    .with_spot_id("U"),
                ),
                1.0,
            ),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    );
    let composite = spec.initialize_fixed(date!(2025 - 01 - 01))?.instrument;
    let portfolio = Portfolio::builder("PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(date!(2025 - 01 - 01))
        .entity(Entity::new("ENTITY"))
        .position(Position::new(
            "P-EUR",
            "ENTITY",
            "EUR-BASKET",
            Arc::new(composite),
            2.0,
            PositionUnit::Units,
        )?)
        .build()?;
    let market = |spot: f64, eur_usd: f64| -> Result<MarketContext> {
        let provider = Arc::new(SimpleFxProvider::new());
        provider.set_quotes(&[(Currency::EUR, Currency::USD, eur_usd)])?;
        Ok(MarketContext::new()
            .insert_price("E", MarketScalar::unitless(spot).expect("valid scalar"))
            .insert_price("U", MarketScalar::unitless(50.0).expect("valid scalar"))
            .insert_fx(FxMatrix::new(provider, None)))
    };

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market(100.0, 1.1)?,
        &market(110.0, 1.2)?,
        date!(2025 - 01 - 01),
        date!(2025 - 01 - 02),
        &FinstackConfig::default(),
        AttributionMethod::Parallel,
    )?;
    let position = attribution
        .by_position
        .get("P-EUR")
        .ok_or_else(|| Error::invalid_input("missing composite attribution"))?;
    // Per unit: 10 EUR × 1.2 + 100 EUR × (1.2 − 1.1) = 22 USD; two units held.
    assert_eq!(position.total_pnl.currency(), Currency::USD);
    assert!((position.total_pnl.amount() - 44.0).abs() < 1.0e-9);
    assert!((position.fx_translation_pnl.amount() - 20.0).abs() < 1.0e-9);
    let fx_policy = position
        .meta
        .fx_policy
        .as_ref()
        .ok_or_else(|| Error::invalid_input("composite FX policy not stamped"))?;
    assert_eq!(fx_policy.target_currency, Some(Currency::USD));
    Ok(())
}

/// Composite legs are attributed exactly like the same instruments on
/// their own. Over a multi-day window the metrics-based carry needs theta
/// priced over that window; the composite's former private dispatch
/// priced the default horizon and failed for coupon-paying legs.
#[test]
fn composite_metrics_based_carry_matches_the_standalone_legs() -> Result<()> {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;

    let as_of_t0 = date!(2025 - 01 - 01);
    let as_of_t1 = date!(2025 - 01 - 31);
    let bond = |id: &str, coupon: f64| -> Result<Bond> {
        Ok({
            let __issue = date!(2024 - 12 - 09);
            let __maturity = date!(2025 - 12 - 09);
            let __rate: finstack_quant_core::types::Rate =
                finstack_quant_core::types::Rate::from_decimal(coupon).expect("valid rate");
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
        }?)
    };
    let legs = [bond("LEG-A", 0.05)?, bond("LEG-B", 0.03)?];
    let market = |base, rate: f64| -> Result<MarketContext> {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(base)
            .knots([(0., 1.), (10., rate)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?;
        Ok(MarketContext::new()
            .insert(curve)
            .expect("insert market curve"))
    };
    // 4% and 4.1% flat continuous rates.
    let market_t0 = market(as_of_t0, 0.6703200460356393)?;
    let market_t1 = market(as_of_t1, 0.6636502501363194)?;
    let config = FinstackConfig::default();

    // 9 June and 9 December 2025 coupon dates. Accrete each
    // leg's discounted semiannual coupons and final principal for 30 ACT/365 days.
    for (leg, target) in legs.iter().zip([3332.146461341745, 3268.065054278117]) {
        let instrument: Arc<dyn Instrument> = Arc::new(leg.clone());
        let carry = finstack_quant_attribution::attribute_pnl(
            &AttributionMethod::MetricsBased,
            &AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &config,
            ),
        )?
        .carry
        .amount();
        assert!((carry - target).abs() < 1e-6, "{carry} vs {target}");
    }

    let spec = CompositeSpec::new(
        "TWO-BONDS",
        Currency::USD,
        Money::from((2_000_000_i64, Currency::USD)),
        legs.iter()
            .map(|leg| {
                CompositeLegSpec::new(leg.id.as_str(), InstrumentJson::Bond(leg.clone()), 1.0)
            })
            .collect(),
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    );
    let composite = spec.initialize_fixed(as_of_t0)?.instrument;
    let (reporting_currency, primitives) = composite
        .composite_primitives()
        .map_err(Error::Core)?
        .expect("composite exposes primitives");
    let composite_attribution = attribute_composite_primitives(
        (composite.id(), reporting_currency, primitives),
        (&market_t0, &market_t1),
        (as_of_t0, as_of_t1),
        &config,
        &AttributionMethod::MetricsBased,
        None,
    )?;

    assert!(
        (composite_attribution.carry.amount() - 6600.211515619862).abs() < 1e-6,
        "{}",
        composite_attribution.carry
    );
    Ok(())
}

fn spot_market() -> MarketContext {
    let discount = finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
        "USD",
        date!(2026 - 01 - 02),
        0.03,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("discount");
    MarketContext::new()
        .insert(discount)
        .expect("market")
        .insert_price(
            "ABC",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        )
}

fn sample_position_attr(
    position_id: &str,
    total: f64,
    carry: f64,
    rates: f64,
    residual: f64,
) -> PnlAttribution {
    let mut attr = PnlAttribution::new(
        Money::new(total, Currency::USD).expect("valid money fixture"),
        position_id,
        date!(2026 - 01 - 02),
        date!(2026 - 01 - 03),
        AttributionMethod::Parallel,
    );
    attr.carry = Money::new(carry, Currency::USD).expect("valid money fixture");
    attr.rates_curves_pnl = Money::new(rates, Currency::USD).expect("valid money fixture");
    attr.residual = Money::new(residual, Currency::USD).expect("valid money fixture");
    attr
}

#[test]
fn test_default_metrics_nonempty() {
    assert!(!default_attribution_metrics().is_empty());
}

#[test]
fn metrics_based_attribution_forwards_caller_config() {
    let pv_only_calls = Arc::new(AtomicUsize::new(0));
    let metric_calls = Arc::new(AtomicUsize::new(0));
    let base_value_calls = Arc::new(AtomicUsize::new(0));
    let configured_calls = Arc::new(AtomicUsize::new(0));
    let instrument = Arc::new(ObservedEquity {
        equity: Equity::new("CONFIG_REQUIRED", "ABC", Currency::USD, 1.0, "USD")
            .with_spot_id("ABC"),
        configured_calls: Arc::clone(&configured_calls),
        pv_only_calls: Arc::clone(&pv_only_calls),
        metric_calls: Arc::clone(&metric_calls),
        base_value_calls: Arc::clone(&base_value_calls),
    });
    let position = crate::position::Position::new(
        "P_CONFIG",
        "E_CONFIG",
        "CONFIG_REQUIRED",
        instrument,
        1.0,
        crate::position::PositionUnit::Units,
    )
    .expect("position");
    let mut config = FinstackConfig::default();
    config = config
        .with_output_scale(Currency::USD, 4)
        .expect("valid decimal scale");

    let portfolio = Portfolio::builder("CONFIG_PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(date!(2026 - 01 - 02))
        .entity(crate::types::Entity::new("E_CONFIG"))
        .position(position)
        .build()
        .expect("portfolio");

    attribute_portfolio_pnl(
        &portfolio,
        &spot_market(),
        &spot_market(),
        date!(2026 - 01 - 02),
        date!(2026 - 01 - 03),
        &config,
        AttributionMethod::MetricsBased,
    )
    .expect("metrics-based attribution must forward config");

    assert_eq!(
        metric_calls.load(Ordering::SeqCst),
        2,
        "prepared attribution must value each endpoint exactly once"
    );
    assert_eq!(configured_calls.load(Ordering::SeqCst), 2);
    assert_eq!(pv_only_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        base_value_calls.load(Ordering::SeqCst),
        0,
        "prepared metrics attribution must not reprice T0 through value()"
    );
}

#[test]
fn repricing_methods_attribute_the_spot_move_to_market_scalars() {
    let open = date!(2026 - 01 - 02);
    let close = date!(2026 - 01 - 03);
    let equity = Equity::new("ABC", "ABC", Currency::USD, 1.0, "USD").with_spot_id("ABC");
    let position = Position::new(
        "LOT",
        "FUND",
        "ABC",
        Arc::new(equity),
        2.,
        PositionUnit::Units,
    )
    .unwrap();
    let portfolio = Portfolio::builder("BOOK")
        .base_currency(Currency::USD)
        .as_of(open)
        .entity(Entity::new("FUND"))
        .position(position)
        .build()
        .unwrap();
    let usd = finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
        "USD",
        open,
        0.03,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .unwrap();
    let start = MarketContext::new().insert(usd).unwrap();
    let t0 = start.clone().insert_price(
        "ABC",
        MarketScalar::price(Money::from((100_i64, Currency::USD))),
    );
    let t1 = start.insert_price(
        "ABC",
        MarketScalar::price(Money::from((105_i64, Currency::USD))),
    );
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()),
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ] {
        let result = attribute_portfolio_pnl(
            &portfolio,
            &t0,
            &t1,
            open,
            close,
            &FinstackConfig::default(),
            method.clone(),
        )
        .unwrap();
        let leg = &result.by_position["LOT"];
        assert!(!leg.result_invalid, "{method}: {:?}", leg.meta.notes);
        // Two shares rise by five dollars. Tolerance covers Taylor differencing.
        assert_eq!(leg.total_pnl.amount(), 10.);
        assert_eq!(result.total_pnl.amount(), 10.);
        assert!(
            (result.market_scalars_pnl.amount() - 10.).abs() < 1e-6,
            "{method} {result:?}"
        );
        assert!((leg.market_scalars_pnl.amount() - 10.).abs() < 1e-6);
        for zero in [
            leg.carry,
            leg.rates_curves_pnl,
            leg.credit_curves_pnl,
            leg.inflation_curves_pnl,
            leg.correlations_pnl,
            leg.fx_pnl,
            leg.cross_factor_pnl,
            leg.vol_pnl,
            leg.model_params_pnl,
            leg.residual,
        ] {
            assert!(zero.amount().abs() < 1e-6, "{method}: {zero}");
        }
    }
}

#[test]
fn repricing_methods_prepare_endpoints_once() {
    let as_of_t0 = date!(2026 - 01 - 02);
    let as_of_t1 = date!(2026 - 01 - 03);
    let methods = [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()),
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ];

    for method in methods {
        let pv_only_calls = Arc::new(AtomicUsize::new(0));
        let metric_calls = Arc::new(AtomicUsize::new(0));
        let base_value_calls = Arc::new(AtomicUsize::new(0));
        let configured_calls = Arc::new(AtomicUsize::new(0));
        let instrument: Arc<dyn Instrument> = Arc::new(ObservedEquity {
            equity: Equity::new("CONFIG_REQUIRED", "ABC", Currency::USD, 1.0, "USD")
                .with_spot_id("ABC"),
            configured_calls: Arc::clone(&configured_calls),
            pv_only_calls: Arc::clone(&pv_only_calls),
            metric_calls,
            base_value_calls,
        });
        let position = crate::position::Position::new(
            "P_CONFIG",
            "E_CONFIG",
            "CONFIG_REQUIRED",
            Arc::clone(&instrument),
            1.0,
            crate::position::PositionUnit::Units,
        )
        .expect("position");
        let portfolio = Portfolio::builder("CONFIG_PORTFOLIO")
            .base_currency(Currency::USD)
            .as_of(as_of_t0)
            .entity(crate::types::Entity::new("E_CONFIG"))
            .position(position)
            .build()
            .expect("portfolio");
        let mut config = FinstackConfig::default();
        config = config
            .with_output_scale(Currency::USD, 4)
            .expect("valid decimal scale");
        let market_t0 = spot_market();
        let market_t1 = spot_market();

        let actual = attribute_portfolio_pnl(
            &portfolio,
            &market_t0,
            &market_t1,
            as_of_t0,
            as_of_t1,
            &config,
            method.clone(),
        )
        .expect("prepared portfolio attribution");
        assert_eq!(
            pv_only_calls.load(Ordering::SeqCst),
            2,
            "{method} must prepare each ordinary endpoint exactly once"
        );

        assert_eq!(configured_calls.load(Ordering::SeqCst), 2);
        assert_eq!(actual.by_position["P_CONFIG"].total_pnl.amount(), 0.);
    }
}

#[test]
fn method_owned_attribution_reports_position_errors_in_input_order() {
    let as_of_t0 = date!(2026 - 01 - 02);
    let as_of_t1 = date!(2026 - 01 - 03);
    let mut portfolio_builder = Portfolio::builder("ORDERED_ERRORS")
        .base_currency(Currency::USD)
        .as_of(as_of_t0)
        .entity(crate::types::Entity::new("E"));

    for (position_id, instrument_id) in [("P_FIRST", "I_FIRST"), ("P_SECOND", "I_SECOND")] {
        let instrument = Arc::new(
            Equity::new(instrument_id, "ABC", Currency::USD, 1.0, "USD").with_spot_id("ABC"),
        );
        let position = crate::position::Position::new(
            position_id,
            "E",
            instrument_id,
            instrument,
            1.0,
            crate::position::PositionUnit::Units,
        )
        .expect("position");
        portfolio_builder = portfolio_builder.position(position);
    }
    let portfolio = portfolio_builder.build().expect("portfolio");

    // Both equities have an opening spot and no closing spot.
    let error = attribute_portfolio_pnl(
        &portfolio,
        &spot_market(),
        &MarketContext::new(),
        as_of_t0,
        as_of_t1,
        &FinstackConfig::default(),
        AttributionMethod::Parallel,
    )
    .expect_err("both positions fail at T1");
    let message = error.to_string();
    assert!(
        message.contains("P_FIRST"),
        "logical first position must win: {message}"
    );
    assert!(
        !message.contains("P_SECOND"),
        "later position error must not win: {message}"
    );
}

#[test]
fn portfolio_attribution_rejects_missing_cross_factor_pnl() {
    let base_currency = Currency::EUR;
    let zero = Money::from((0_i64, base_currency));
    let attr = PortfolioAttribution {
        total_pnl: Money::from((100_i64, base_currency)),
        carry: zero,
        rates_curves_pnl: zero,
        credit_curves_pnl: zero,
        inflation_curves_pnl: zero,
        correlations_pnl: zero,
        fx_pnl: zero,
        fx_translation_pnl: zero,
        cross_factor_pnl: zero,
        vol_pnl: zero,
        model_params_pnl: zero,
        market_scalars_pnl: zero,
        residual: zero,
        by_position: IndexMap::new(),
        result_invalid: false,
        fx_policy: None,
        notes: Vec::new(),
    };
    let mut value = serde_json::to_value(&attr).expect("serialize attribution");
    value
        .as_object_mut()
        .expect("attribution serializes to object")
        .remove("cross_factor_pnl");

    let error = serde_json::from_value::<PortfolioAttribution>(value)
        .expect_err("cross_factor_pnl is required by the canonical contract");
    assert!(error.to_string().contains("cross_factor_pnl"));
}

#[test]
fn test_explain_formats_percentages_and_zero_total_safely() {
    let zero = Money::from((0_i64, Currency::USD));
    let explained = PortfolioAttribution {
        total_pnl: Money::from((200_i64, Currency::USD)),
        carry: Money::from((20_i64, Currency::USD)),
        rates_curves_pnl: Money::from((100_i64, Currency::USD)),
        credit_curves_pnl: Money::from((10_i64, Currency::USD)),
        inflation_curves_pnl: Money::from((5_i64, Currency::USD)),
        correlations_pnl: Money::from((15_i64, Currency::USD)),
        fx_pnl: Money::from((25_i64, Currency::USD)),
        fx_translation_pnl: Money::from((10_i64, Currency::USD)),
        cross_factor_pnl: zero,
        vol_pnl: Money::from((5_i64, Currency::USD)),
        model_params_pnl: Money::from((5_i64, Currency::USD)),
        market_scalars_pnl: Money::from((3_i64, Currency::USD)),
        residual: Money::from((2_i64, Currency::USD)),
        by_position: IndexMap::new(),
        result_invalid: false,
        fx_policy: None,
        notes: Vec::new(),
    };
    let rendered = explained.explain();
    assert!(rendered.contains("Portfolio P&L: USD 200.00"));
    assert!(rendered.contains("Carry: USD 20.00 (10.0%)"));
    assert!(rendered.contains("FX Translation: USD 10.00 (5.0%)"));
    assert!(rendered.contains("Residual: USD 2.00 (1.0%)"));

    let zero_total = PortfolioAttribution {
        total_pnl: zero,
        carry: Money::from((5_i64, Currency::USD)),
        rates_curves_pnl: zero,
        credit_curves_pnl: zero,
        inflation_curves_pnl: zero,
        correlations_pnl: zero,
        fx_pnl: zero,
        fx_translation_pnl: zero,
        cross_factor_pnl: zero,
        vol_pnl: zero,
        model_params_pnl: zero,
        market_scalars_pnl: zero,
        residual: Money::from((-5_i64, Currency::USD)),
        by_position: IndexMap::new(),
        result_invalid: false,
        fx_policy: None,
        notes: Vec::new(),
    };
    let zero_rendered = zero_total.explain();
    assert!(zero_rendered.contains("Carry: USD 5.00 (0.0%)"));
    assert!(zero_rendered.contains("Residual: USD -5.00 (0.0%)"));
}

/// PORTFOLIO-ATTRIBUTION-08 §6. Two and one mills out of three remain
/// two thirds and one third even when the dollar display rounds to cents.
#[test]
fn subcent_total_preserves_shares_in_the_table_and_explanation() {
    let usd = |amount: f64| Money::new(amount, Currency::USD).expect("finite amount");
    let zero = usd(0.0);
    let attribution = PortfolioAttribution {
        total_pnl: usd(0.003),
        carry: usd(0.002),
        rates_curves_pnl: usd(0.001),
        credit_curves_pnl: zero,
        inflation_curves_pnl: zero,
        correlations_pnl: zero,
        fx_pnl: zero,
        fx_translation_pnl: zero,
        cross_factor_pnl: zero,
        vol_pnl: zero,
        model_params_pnl: zero,
        market_scalars_pnl: zero,
        residual: zero,
        by_position: IndexMap::new(),
        result_invalid: false,
        fx_policy: None,
        notes: Vec::new(),
    };
    assert!(
        attribution.total_pnl.amount() > 0.0,
        "0.003 is kept, not rounded away"
    );
    let shares = attribution.pct_of_total_by_bucket();
    assert!(shares.iter().all(|bucket| bucket.pct_of_total.is_some()));
    assert_eq!(shares[0].field, PnlBucket::Carry);
    assert_eq!(shares[1].field, PnlBucket::RatesCurvesPnl);
    let explained = attribution.explain();
    assert!(explained.contains("Carry: USD 0.00 (66.7%)"), "{explained}");
    assert!(
        explained.contains("Rates Curves: USD 0.00 (33.3%)"),
        "{explained}"
    );
}

/// A new `Money` field on `PortfolioAttribution` must be listed as a
/// bucket or named here as the headline value, so it cannot vanish from
/// reports; the listed buckets are exactly what reconciliation adds up.
#[test]
fn pct_of_total_by_bucket_lists_every_money_field_but_the_total() {
    let usd = |amount: i64| Money::from((amount, Currency::USD));
    let mut attribution = PortfolioAttribution {
        total_pnl: usd(200),
        carry: usd(20),
        rates_curves_pnl: usd(-50),
        credit_curves_pnl: usd(10),
        inflation_curves_pnl: usd(5),
        correlations_pnl: usd(15),
        fx_pnl: usd(25),
        fx_translation_pnl: usd(160),
        cross_factor_pnl: usd(0),
        vol_pnl: usd(5),
        model_params_pnl: usd(5),
        market_scalars_pnl: usd(3),
        residual: usd(2),
        by_position: IndexMap::new(),
        result_invalid: false,
        fx_policy: None,
        notes: Vec::new(),
    };

    let wire = serde_json::to_value(&attribution).expect("serializes");
    let mut money_fields: Vec<&str> = wire
        .as_object()
        .expect("object")
        .iter()
        .filter(|(_, value)| serde_json::from_value::<Money>((*value).clone()).is_ok())
        .map(|(key, _)| key.as_str())
        .filter(|key| *key != "total_pnl")
        .collect();
    money_fields.sort_unstable();
    let buckets = attribution.pct_of_total_by_bucket();
    let mut listed: Vec<&str> = buckets.iter().map(|bucket| bucket.field.as_str()).collect();
    listed.sort_unstable();
    assert_eq!(listed, money_fields);

    let rates = &buckets[1];
    assert_eq!(rates.field, PnlBucket::RatesCurvesPnl);
    assert_eq!(rates.amount, usd(-50));
    assert_eq!(rates.pct_of_total, Some(-25.0));
    let translation = buckets
        .iter()
        .find(|bucket| bucket.field == PnlBucket::FxTranslationPnl)
        .expect("fx translation is a bucket");
    assert_eq!(translation.pct_of_total, Some(80.0));
    for (field, amount) in [
        (PnlBucket::Carry, 20),
        (PnlBucket::RatesCurvesPnl, -50),
        (PnlBucket::CreditCurvesPnl, 10),
        (PnlBucket::InflationCurvesPnl, 5),
        (PnlBucket::CorrelationsPnl, 15),
        (PnlBucket::FxPnl, 25),
        (PnlBucket::FxTranslationPnl, 160),
        (PnlBucket::VolPnl, 5),
        (PnlBucket::CrossFactorPnl, 0),
        (PnlBucket::ModelParamsPnl, 5),
        (PnlBucket::MarketScalarsPnl, 3),
        (PnlBucket::Residual, 2),
    ] {
        assert_eq!(
            buckets.iter().find(|v| v.field == field).unwrap().amount,
            usd(amount)
        );
    }
    assert!(attribution.reconciliation_check(1e-9).is_reconciled);

    attribution.total_pnl = usd(0);
    assert!(
        attribution
            .pct_of_total_by_bucket()
            .iter()
            .all(|bucket| bucket.pct_of_total.is_none())
    );
}

#[test]
fn test_reconciliation_check_passes_for_consistent_attribution() {
    let base_currency = Currency::USD;
    let portfolio_attr = PortfolioAttribution {
        total_pnl: Money::from((200_i64, base_currency)),
        carry: Money::from((20_i64, base_currency)),
        rates_curves_pnl: Money::from((100_i64, base_currency)),
        credit_curves_pnl: Money::from((10_i64, base_currency)),
        inflation_curves_pnl: Money::from((5_i64, base_currency)),
        correlations_pnl: Money::from((15_i64, base_currency)),
        fx_pnl: Money::from((25_i64, base_currency)),
        fx_translation_pnl: Money::from((10_i64, base_currency)),
        cross_factor_pnl: Money::from((0_i64, base_currency)),
        vol_pnl: Money::from((5_i64, base_currency)),
        model_params_pnl: Money::from((5_i64, base_currency)),
        market_scalars_pnl: Money::from((3_i64, base_currency)),
        residual: Money::from((2_i64, base_currency)),
        by_position: IndexMap::new(),
        result_invalid: false,
        fx_policy: None,
        notes: Vec::new(),
    };

    let report = portfolio_attr.reconciliation_check(0.01);
    assert!(
        report.is_reconciled,
        "expected reconciliation to pass, residual = {}",
        report.closure_error
    );
    assert!(
        report.closure_error.abs() < 1e-10,
        "residual should be ~0, got {}",
        report.closure_error
    );
}

#[test]
fn reconciliation_check_includes_cross_factor_pnl() {
    let base_currency = Currency::USD;
    let zero = Money::from((0_i64, base_currency));
    let portfolio_attr = PortfolioAttribution {
        total_pnl: Money::from((107_i64, base_currency)),
        carry: Money::from((20_i64, base_currency)),
        rates_curves_pnl: Money::from((80_i64, base_currency)),
        credit_curves_pnl: zero,
        inflation_curves_pnl: zero,
        correlations_pnl: zero,
        fx_pnl: zero,
        fx_translation_pnl: zero,
        vol_pnl: zero,
        cross_factor_pnl: Money::from((7_i64, base_currency)),
        model_params_pnl: zero,
        market_scalars_pnl: zero,
        residual: zero,
        by_position: IndexMap::new(),
        result_invalid: false,
        fx_policy: None,
        notes: Vec::new(),
    };

    let report = portfolio_attr.reconciliation_check(0.01);
    assert!(report.is_reconciled);
    assert!(report.closure_error.abs() < 1e-10);
}

#[test]
fn test_reconciliation_check_fails_when_totals_mismatch() {
    let base_currency = Currency::USD;
    let zero = Money::from((0_i64, base_currency));
    // total_pnl deliberately mismatches the sum of factor buckets
    let portfolio_attr = PortfolioAttribution {
        total_pnl: Money::from((1000_i64, base_currency)),
        carry: Money::from((100_i64, base_currency)),
        rates_curves_pnl: Money::from((500_i64, base_currency)),
        credit_curves_pnl: zero,
        inflation_curves_pnl: zero,
        correlations_pnl: zero,
        fx_pnl: zero,
        fx_translation_pnl: zero,
        cross_factor_pnl: zero,
        vol_pnl: zero,
        model_params_pnl: zero,
        market_scalars_pnl: zero,
        residual: zero,
        by_position: IndexMap::new(),
        result_invalid: false,
        fx_policy: None,
        notes: Vec::new(),
    };

    let report = portfolio_attr.reconciliation_check(0.01);
    assert!(
        !report.is_reconciled,
        "expected reconciliation to fail for mismatched totals"
    );
    assert!(
        (report.closure_error - 400.0).abs() < 1e-10,
        "residual should be 400.0, got {}",
        report.closure_error
    );
}

#[test]
fn embedded_fx_translation_is_preserved_once() {
    let mut position = sample_position_attr("COMPOSITE", 10.0, 0.0, 10.0, 0.0);
    position.fx_translation_pnl = Money::from((10_i64, Currency::USD));
    let mut aggregate = sample_position_attr("PORTFOLIO", 0.0, 0.0, 0.0, 0.0);
    aggregate.accumulate(position).expect("same-currency add");
    let result = PortfolioAttribution::from_aggregate(aggregate, IndexMap::new());
    assert_eq!(result.total_pnl.amount(), 10.0);
    assert_eq!(result.fx_translation_pnl.amount(), 10.0);
}

/// Audit (Portfolio): a single invalid constituent must flag the whole
/// aggregate invalid so downstream reporting can refuse to trust it.
#[test]
fn portfolio_aggregation_propagates_position_result_invalid() {
    let good = sample_position_attr("GOOD", 50.0, 5.0, 43.0, 2.0);
    let mut bad = sample_position_attr("BAD", 100.0, 10.0, 85.0, 5.0);
    bad.result_invalid = true;

    let mut aggregate = sample_position_attr("PORTFOLIO", 0.0, 0.0, 0.0, 0.0);
    aggregate.accumulate(good).expect("same-currency add");
    aggregate.accumulate(bad).expect("same-currency add");

    let portfolio = PortfolioAttribution::from_aggregate(aggregate, IndexMap::new());
    assert!(
        portfolio.result_invalid,
        "one invalid position must flag the whole portfolio invalid"
    );
}

/// Audit (Portfolio): `reconciliation_check` must never report a result as
/// reconciled when `result_invalid` is set, even if the corrupted buckets
/// happen to net to within tolerance.
#[test]
fn reconciliation_check_fails_when_result_invalid_even_if_numbers_net() {
    let base = Currency::USD;
    let zero = Money::from((0_i64, base));
    let attr = PortfolioAttribution {
        total_pnl: Money::from((100_i64, base)),
        carry: Money::from((100_i64, base)),
        rates_curves_pnl: zero,
        credit_curves_pnl: zero,
        inflation_curves_pnl: zero,
        correlations_pnl: zero,
        fx_pnl: zero,
        fx_translation_pnl: zero,
        cross_factor_pnl: zero,
        vol_pnl: zero,
        model_params_pnl: zero,
        market_scalars_pnl: zero,
        residual: zero,
        by_position: IndexMap::new(),
        result_invalid: true,
        fx_policy: None,
        notes: Vec::new(),
    };
    // The buckets net exactly to total_pnl, so a numeric-only check would
    // pass — the result_invalid gate must still force is_reconciled false.
    let report = attr.reconciliation_check(0.01);
    assert!(
        !report.is_reconciled,
        "must not report reconciled when result_invalid is set"
    );
}

#[test]
fn reconciliation_report_round_trips_a_nan_residual() {
    use finstack_quant_core::wire::NonFiniteFields;
    // Buckets that cannot be summed leave a NaN residual; the wire must carry
    // it back as NaN rather than `null`, which no `f64` reads.
    let report = ReconciliationReport {
        closure_error: f64::NAN,
        is_reconciled: false,
        tolerance: f64::NAN,
    };
    let json = serde_json::to_value(&report).expect("serialize");
    let sentinels: Vec<&str> = json
        .as_object()
        .expect("object")
        .iter()
        .filter(|(_, v)| v.is_string())
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(sentinels, ReconciliationReport::NON_FINITE_FIELDS);

    let report = ReconciliationReport {
        tolerance: 1e-6,
        ..report
    };
    let json = serde_json::to_string(&report).expect("serialize");
    let decoded: ReconciliationReport = serde_json::from_str(&json).expect("deserialize");
    assert!(decoded.closure_error.is_nan(), "{json}");
}

fn zero_portfolio_attribution(currency: Currency) -> PortfolioAttribution {
    let zero = Money::zero(currency);
    PortfolioAttribution {
        total_pnl: zero,
        carry: zero,
        rates_curves_pnl: zero,
        credit_curves_pnl: zero,
        inflation_curves_pnl: zero,
        correlations_pnl: zero,
        fx_pnl: zero,
        fx_translation_pnl: zero,
        cross_factor_pnl: zero,
        vol_pnl: zero,
        model_params_pnl: zero,
        market_scalars_pnl: zero,
        residual: zero,
        by_position: IndexMap::new(),
        result_invalid: false,
        fx_policy: None,
        notes: Vec::new(),
    }
}

fn exact_usd(text: &str) -> Money {
    Money::from_decimal(
        rust_decimal::Decimal::from_str_exact(text).expect("valid decimal"),
        Currency::USD,
    )
}

#[test]
fn reconciliation_check_uses_exact_money_without_f64_loss() {
    // Case 1: 1e16 USD + 0.01 USD loses the cent in f64 (ULP at 1e16 is 2.0),
    // but exact Decimal arithmetic keeps the exact -0.01 USD closure error.
    let mut large = zero_portfolio_attribution(Currency::USD);
    large.total_pnl = exact_usd("10000000000000000.00");
    large.carry = exact_usd("10000000000000000.00");
    large.rates_curves_pnl = exact_usd("0.01");

    let tight = large.reconciliation_check(0.005);
    assert_eq!(tight.closure_error, -0.01);
    assert!(!tight.is_reconciled);

    let at_boundary = large.reconciliation_check(0.01);
    assert_eq!(at_boundary.closure_error, -0.01);
    assert!(at_boundary.is_reconciled);

    // Case 2: high-precision buckets that sum exactly to total_pnl in Decimal
    // must reconcile with exact 0.0 closure error (no binary64 1-ULP drift).
    let mut exact = zero_portfolio_attribution(Currency::USD);
    exact.total_pnl = exact_usd("-1150.5516469855126335883511");
    exact.carry = exact_usd("328.8101066148422953180211");
    exact.rates_curves_pnl = exact_usd("-1479.3617536003549289063722");

    let zero_tol = exact.reconciliation_check(0.0);
    assert_eq!(zero_tol.closure_error, 0.0);
    assert!(zero_tol.is_reconciled);
}

#[test]
fn reconciliation_check_and_explained_pct_reject_currency_mismatch() {
    let mut attr = zero_portfolio_attribution(Currency::USD);
    attr.total_pnl = Money::from((100_i64, Currency::USD));
    attr.carry = Money::from((100_i64, Currency::EUR));

    let report = attr.reconciliation_check(0.01);
    assert!(report.closure_error.is_nan());
    assert!(!report.is_reconciled);
    assert!(attr.explained_pct_of_total().is_none());
}

#[test]
fn reconciliation_check_rejects_non_finite_and_negative_tolerances() {
    let mut reconciled = zero_portfolio_attribution(Currency::USD);
    reconciled.total_pnl = Money::from((100_i64, Currency::USD));
    reconciled.carry = Money::from((100_i64, Currency::USD));

    let mut mismatched = zero_portfolio_attribution(Currency::USD);
    mismatched.total_pnl = Money::from((1000_i64, Currency::USD));
    mismatched.carry = Money::from((100_i64, Currency::USD));

    for invalid_tol in [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        -0.01,
        -f64::MIN_POSITIVE,
    ] {
        assert!(
            !reconciled.reconciliation_check(invalid_tol).is_reconciled,
            "reconciled attribution must reject invalid tolerance {invalid_tol}"
        );
        assert!(
            !mismatched.reconciliation_check(invalid_tol).is_reconciled,
            "mismatched attribution must reject invalid tolerance {invalid_tol}"
        );
    }

    assert!(reconciled.reconciliation_check(0.0).is_reconciled);
    assert!(reconciled.reconciliation_check(1e-30).is_reconciled);

    let mut one_cent_off = zero_portfolio_attribution(Currency::USD);
    one_cent_off.total_pnl = exact_usd("100.01");
    one_cent_off.carry = exact_usd("100.00");
    assert!(!one_cent_off.reconciliation_check(0.0).is_reconciled);
    assert!(!one_cent_off.reconciliation_check(1e-30).is_reconciled);

    // Exact 0.03 mismatch must pass tolerance = 0.03 despite binary64(0.03) < 3/100.
    let mut three_cents_off = zero_portfolio_attribution(Currency::USD);
    three_cents_off.total_pnl = exact_usd("100.03");
    three_cents_off.carry = exact_usd("100.00");
    assert!(three_cents_off.reconciliation_check(0.03).is_reconciled);

    // Sub-ULP Decimal excess above 100.0 must be caught when tolerance = 100.0.
    let mut sub_ulp_over = zero_portfolio_attribution(Currency::USD);
    sub_ulp_over.total_pnl = exact_usd("100.0000000000000000001");
    assert!(!sub_ulp_over.reconciliation_check(100.0).is_reconciled);
}

#[test]
fn simulated_taylor_rejects_missing_rate_factors_on_direct_and_composite_holdings() -> Result<()> {
    use crate::scenarios::attribute_scenario_pnl;
    use finstack_quant_scenarios::{OperationSpec, ScenarioSpec};
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;

    // A spot quote suffices to price the share but cannot supply the
    // instrument's declared USD-OIS factor for Taylor attribution.
    let date = date!(2025 - 01 - 15);
    let share = Equity::new("SHARE", "ABC", Currency::USD, 1.0, "USD-OIS").with_spot_id("ABC");
    let other = Equity::new("OTHER", "ABC", Currency::USD, 1.0, "USD-OIS").with_spot_id("ABC");
    let composite = CompositeSpec::new(
        "FUND",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new("SHARE", InstrumentJson::Equity(share.clone()), 0.5),
            CompositeLegSpec::new("OTHER", InstrumentJson::Equity(other), 0.5),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(date)?
    .instrument;
    let opening = MarketContext::new().insert_price(
        "ABC",
        MarketScalar::price(Money::from((100_i64, Currency::USD))),
    );
    let closing = MarketContext::new().insert_price(
        "ABC",
        MarketScalar::price(Money::from((110_i64, Currency::USD))),
    );
    let scenario = ScenarioSpec {
        id: "share-price".into(),
        operations: vec![OperationSpec::EquityPricePct {
            ids: vec!["ABC".into()],
            pct: 10.0,
        }],
        ..Default::default()
    };
    let method = AttributionMethod::Taylor(TaylorAttributionConfig::default());
    let config = FinstackConfig::default();
    let instruments: [Arc<dyn Instrument>; 2] = [Arc::new(share), Arc::new(composite)];
    for instrument in instruments {
        let position = Position::new(
            "HOLDING",
            "ENTITY",
            instrument.id().to_owned(),
            instrument,
            1.0,
            PositionUnit::Units,
        )?;
        let book = Portfolio::builder("EQUITIES")
            .base_currency(Currency::USD)
            .as_of(date)
            .entity(Entity::new("ENTITY"))
            .position(position)
            .build()?;
        // Recorded attribution retains the diagnostic and the USD 10 move
        // of one share (or two half shares) from USD 100 to USD 110.
        let recorded = attribute_portfolio_pnl(
            &book,
            &opening,
            &closing,
            date,
            date,
            &config,
            method.clone(),
        )?;
        assert_eq!(recorded.total_pnl, Money::from((10_i64, Currency::USD)));
        assert!(recorded.result_invalid);
        let error = attribute_scenario_pnl(&book, &scenario, &opening, &config, &method)
            .expect_err("simulated attribution must reject the failed rate factor");
        let message = error.to_string();
        assert!(message.contains("strict validation"), "{message}");
        assert!(
            message.contains("Taylor rate factor 'USD-OIS' failed"),
            "{message}"
        );
    }
    Ok(())
}

#[test]
fn scenario_attributes_ordinary_and_composite_positions_on_the_elected_volatility_clock()
-> Result<()> {
    use crate::scenarios::attribute_scenario_pnl;
    use finstack_quant_core::dates::{DayCount, DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_scenarios::{
        OperationSpec, RollFixings, RollVolatility, ScenarioSpec, TimeRollMode, TimeRollPolicy,
    };
    use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;

    let start = date!(2025 - 01 - 01);
    let mut call = EquityOption::example()?;
    call.id = "CALL".into();
    call.strike = 100.0;
    call.expiry = date!(2027 - 01 - 01);
    call.div_yield_id = None;
    let mut other = call.clone();
    other.id = "OTHER".into();
    let basket = CompositeSpec::new(
        "BASKET",
        Currency::USD,
        Money::from((10_000_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new("CALL", InstrumentJson::EquityOption(call.clone()), 0.5),
            CompositeLegSpec::new("OTHER", InstrumentJson::EquityOption(other), 0.5),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(start)?
    .instrument;
    let book = Portfolio::builder("EQUITY")
        .base_currency(Currency::USD)
        .as_of(start)
        .entity(Entity::new("FUND"))
        .position(Position::new(
            "DIRECT",
            "FUND",
            "CALL",
            Arc::new(call),
            1.0,
            PositionUnit::Units,
        )?)
        .position(Position::new(
            "COMPOSITE",
            "FUND",
            "BASKET",
            Arc::new(basket),
            1.0,
            PositionUnit::Units,
        )?)
        .build()?;
    let surface = VolSurface::builder("EQUITY-VOL")
        .expiry_clock(VolatilityClock::new(
            start,
            DayCount::Act365F,
            DayCountContextState::default(),
        )?)
        .expiries(&[1.0, 2.0])
        .secondary_values(&[90.0, 100.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20, 0.20, 0.20])
        .row(&[0.25, 0.25, 0.25])
        .build()?;
    let opening = MarketContext::new()
        .insert(DiscountCurve::flat(
            "USD-OIS",
            start,
            0.0,
            DayCount::Act365F,
        )?)?
        .insert_surface(surface)
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        );
    let scenario = ScenarioSpec {
        id: "constant-tenor".into(),
        operations: vec![OperationSpec::time_roll_forward(
            "1Y",
            true,
            TimeRollMode::CalendarDays,
            TimeRollPolicy {
                fixings: RollFixings::Preserve,
                volatility: RollVolatility::ConstantTenor,
                carry: false,
                hazard_rolls: vec![],
            },
        )],
        ..Default::default()
    };
    let view = attribute_scenario_pnl(
        &book,
        &scenario,
        &opening,
        &FinstackConfig::default(),
        &AttributionMethod::Parallel,
    )?;
    // Independent Black-Scholes at S=K=100, zero rates and dividends.
    // Each position is one 100-share call. Offline libm erf pricing gives
    // USD 1403.162048013338 at 2y/25% and USD 796.5567455405795 at 1y/20%.
    // Holding the 25% quote would introduce USD -198.207751 of false vol P&L.
    // 1e-8 USD covers binary64 CDF and subtraction error.
    assert_eq!(view.market_attribution.by_position.len(), 2);
    for position in view.market_attribution.by_position.values() {
        assert!((position.carry.amount() + 606.6053024727586).abs() < 1e-8);
        assert!((position.total_pnl.amount() + 606.6053024727586).abs() < 1e-8);
        assert_eq!(position.vol_pnl, Money::zero(Currency::USD));
        assert_eq!(
            position
                .meta
                .opening_provenance
                .as_ref()
                .unwrap()
                .requested_as_of,
            start
        );
        assert_eq!(
            position
                .meta
                .closing_provenance
                .as_ref()
                .unwrap()
                .requested_as_of,
            date!(2026 - 01 - 01)
        );
    }
    Ok(())
}

#[test]
fn composite_attribution_forwards_simulated_closing_on_time_roll_scenario() -> Result<()> {
    use crate::scenarios::attribute_scenario_pnl;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_scenarios::{OperationSpec, ScenarioSpec, TimeRollMode};
    use finstack_quant_valuations::instruments::commodity::commodity_forward::CommodityForward;
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;

    let t0 = date!(2025 - 03 - 13);
    let delivery = date!(2025 - 03 - 14);
    let t1 = date!(2025 - 03 - 17);

    let mut forward_a = CommodityForward::example().expect("commodity forward example");
    forward_a.id = "WTI-1".into();
    forward_a.maturity = delivery;
    forward_a.spot_id = Some("CLS".into());
    forward_a.contract_price = 65.0;
    forward_a.settlement_days = Some(0);

    let mut forward_b = forward_a.clone();
    forward_b.id = "WTI-2".into();

    let spec = CompositeSpec::new(
        "COMP-WTI",
        Currency::USD,
        Money::from((100_000_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new("WTI-1", InstrumentJson::CommodityForward(forward_a), 1.0),
            CompositeLegSpec::new("WTI-2", InstrumentJson::CommodityForward(forward_b), 1.0),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    );
    let composite = spec.initialize_fixed(t0)?.instrument;
    let composite_id = composite.id().to_string();

    let position = Position::new(
        "POS-COMP",
        "FUND",
        composite_id,
        Arc::new(composite),
        1.0,
        PositionUnit::Units,
    )?;
    let portfolio = Portfolio::builder("WTI-BOOK")
        .as_of(t0)
        .base_currency(Currency::USD)
        .entity(Entity::new("FUND"))
        .position(position)
        .build()?;

    let market_for = |as_of| -> Result<MarketContext> {
        let curve = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F)?;
        Ok(MarketContext::new().insert(curve)?.insert_price(
            "CLS",
            MarketScalar::price(Money::from((70_i64, Currency::USD))),
        ))
    };
    let opening = market_for(t0)?;
    let closing = market_for(t1)?;
    let config = FinstackConfig::default();

    let scenario = ScenarioSpec {
        id: "roll_4d".into(),
        name: None,
        description: None,
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
        operations: vec![OperationSpec::TimeRollForward {
            period: "4D".into(),
            apply_shocks: true,
            roll_mode: TimeRollMode::CalendarDays,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        }],
    };

    // Closed-form analytical carry per 1,000 bbl contract:
    // 1,000 * (70 * exp(0.04/365) - 65) - (70,000 - 65,000 * exp(-0.04/365))
    // = 0.548755865 USD; times 2 units = 1.097511730 USD.
    let expected_carry = 1.097_511_730;
    let view = attribute_scenario_pnl(
        &portfolio,
        &scenario,
        &opening,
        &config,
        &AttributionMethod::Parallel,
    )?;
    assert!(
        (view.market_attribution.total_pnl.amount() - expected_carry).abs() < 1e-6,
        "total_pnl = {}",
        view.market_attribution.total_pnl
    );
    assert!(
        (view.market_attribution.carry.amount() - expected_carry).abs() < 1e-6,
        "carry = {}",
        view.market_attribution.carry
    );
    assert!(
        view.market_attribution
            .reconciliation_check(1e-9)
            .is_reconciled
    );

    // Realized attribution (`simulated_closing = false`) must still reject a
    // matured delivery without a recorded fixing series.
    let realized_err = attribute_portfolio_pnl(
        &portfolio,
        &opening,
        &closing,
        t0,
        t1,
        &config,
        AttributionMethod::Parallel,
    );
    assert!(
        realized_err.is_err(),
        "realized composite attribution must still require a recorded fixing"
    );
    Ok(())
}

#[test]
fn explain_matches_pct_of_total_by_bucket_order_and_formatting() {
    let mut attr = zero_portfolio_attribution(Currency::USD);
    attr.total_pnl = exact_usd("-1150.55");
    attr.carry = exact_usd("328.81");
    attr.rates_curves_pnl = exact_usd("-1479.36");

    let explained = attr.explain();
    let expected = [
        "Portfolio P&L: USD -1150.55",
        "  ├─ Carry: USD 328.81 (-28.6%)",
        "  ├─ Rates Curves: USD -1479.36 (128.6%)",
        "  ├─ Credit Curves: USD 0.00 (-0.0%)",
        "  ├─ Inflation: USD 0.00 (-0.0%)",
        "  ├─ Correlations: USD 0.00 (-0.0%)",
        "  ├─ FX: USD 0.00 (-0.0%)",
        "  ├─ FX Translation: USD 0.00 (-0.0%)",
        "  ├─ Cross Factor: USD 0.00 (-0.0%)",
        "  ├─ Vol: USD 0.00 (-0.0%)",
        "  ├─ Model Params: USD 0.00 (-0.0%)",
        "  ├─ Market Scalars: USD 0.00 (-0.0%)",
        "  └─ Residual: USD 0.00 (-0.0%)",
    ]
    .join("\n");
    assert_eq!(explained, expected);

    // Effectively zero total_pnl prints 0.0% for every bucket.
    let zero_attr = zero_portfolio_attribution(Currency::USD);
    let zero_explained = zero_attr.explain();
    let zero_lines: Vec<&str> = zero_explained.lines().collect();
    assert_eq!(zero_lines.len(), 13);
    assert_eq!(zero_lines[0], "Portfolio P&L: USD 0.00");
    assert!(
        zero_lines[1..12]
            .iter()
            .all(|line| line.starts_with("  ├─ ") && line.ends_with("(0.0%)"))
    );
    assert!(zero_lines[12].starts_with("  └─ Residual:") && zero_lines[12].ends_with("(0.0%)"));
}
