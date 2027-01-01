//! Aggregation metrics tests for portfolio.

use crate::common::*;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::metrics::aggregate_metrics;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_portfolio::valuation::{
    PortfolioValuationOptions, RequestedMetrics, value_portfolio,
};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::{MetricAggregation, MetricId, ShockBasis};
use finstack_quant_valuations::pricer::InstrumentType;
use std::sync::Arc;

fn menu(metrics: Vec<MetricId>) -> PortfolioValuationOptions {
    PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(metrics),
    }
}

/// A failed batch leaves the admitting position's PV intact. Any surviving
/// DV01 contribution is a partial subtotal with the omitted holding identified.
#[test]
fn degraded_positions_are_reported_on_portfolio_metrics() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let healthy = Position::new(
        "HEALTHY",
        "E1",
        "CASH",
        crate::composite_valuation::deposit()
            .instrument
            .as_ref()
            .clone()
            .into_boxed()
            .unwrap()
            .into(),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let degraded = Position::new(
        "DEGRADED",
        "E1",
        "MIXED",
        Arc::new(incompatible_book_leg()),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(healthy)
        .position(degraded)
        .build()
        .unwrap();

    let market = crate::composite_valuation::market();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &finstack_quant_portfolio::valuation::PortfolioValuationOptions {
            strict_risk: false,
            metrics: finstack_quant_portfolio::valuation::RequestedMetrics::Only(vec![
                MetricId::Dv01,
            ]),
        },
    )
    .unwrap();
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();

    // The total is partial: only the healthy position contributed.
    assert_eq!(metrics.get_total("dv01"), None);
    assert!(
        metrics
            .require_total("dv01")
            .unwrap_err()
            .to_string()
            .contains("incomplete")
    );
    let subtotal = &metrics.subtotals["dv01"][0];
    assert!((subtotal.total + 197.843334652289).abs() < 1e-7);
    assert_eq!(subtotal.missing_positions[0].as_str(), "DEGRADED");
    // Non-finite skips do not cover this failure mode.
    // The partial total must be self-describing.
    assert_eq!(
        metrics
            .degraded_positions
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>(),
        vec!["DEGRADED".to_string()]
    );
    // S6 (audit F1-07): the table export carries the same signal, so a
    // DataFrame consumer can see that the dv01 total covers 1 of 2 positions.
    let table = finstack_quant_portfolio::dataframe::aggregated_metrics_to_table(&metrics).unwrap();
    let json = serde_json::to_value(&table).unwrap();
    let column = json["columns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|column| column["name"] == "positions_degraded")
        .unwrap_or_else(|| panic!("no positions_degraded column: {json}"));
    assert_eq!(column["data"]["values"], serde_json::json!([1]), "{column}");
}

/// S6 (audit F1-06): a requested metric that a position's instrument type has
/// no calculator for contributes nothing to the total. The portfolio metrics
/// result must say which positions a total leaves out, not only the
/// per-position valuation rows.
#[test]
fn inapplicable_positions_are_disclosed_per_metric() {
    use finstack_quant_portfolio::valuation::{PortfolioValuationOptions, RequestedMetrics};
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;

    let as_of = base_date();
    let deposit = Deposit::builder()
        .id("DEP".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(as_of + time::Duration::days(90))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(rust_decimal::Decimal::try_from(0.04).expect("rate")))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();
    let position = Position::new(
        "POS_DEP",
        "E1",
        "DEP",
        Arc::new(deposit),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(position)
        .build()
        .unwrap();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market_with_usd(),
        &FinstackConfig::default(),
        &PortfolioValuationOptions {
            metrics: RequestedMetrics::StandardPlus(vec![MetricId::Cs01]),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        valuation
            .get_position_value("POS_DEP")
            .unwrap()
            .inapplicable_metrics,
        vec![MetricId::Cs01]
    );
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();
    let json = serde_json::to_value(&metrics).unwrap();
    assert_eq!(
        json["inapplicable_positions"],
        serde_json::json!({"cs01": ["POS_DEP"]}),
        "{json}"
    );
}

/// `fx_delta` is a currency-denominated, position-linear sensitivity and must
/// aggregate like DV01. Metrics that are present per-position but excluded
/// from aggregation must be named on the result so the omission is visible.
#[test]
fn additive_currency_metrics_aggregate_and_omissions_are_reported() {
    let as_of = base_date();
    let position = Position::new(
        "POS_FX",
        "E1",
        "FX_INST",
        Arc::new(eur_forward("FX_INST", Currency::USD, 10_000, 1.00)),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(position)
        .build()
        .unwrap();

    let market = test_fx_market().unwrap();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &menu(vec![
            MetricId::Fx01,
            MetricId::custom("exotic_widget_score"),
        ]),
    )
    .unwrap();
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();

    // EUR 10,000 at 1.10: a 1% spot move is USD 110.
    assert!((metrics.require_total("fx01").unwrap() - 110.0).abs() < 1e-9);
    assert!(metrics.get_total("exotic_widget_score").is_none());
    assert_eq!(
        valuation.position_values["POS_FX"].inapplicable_metrics,
        [MetricId::custom("exotic_widget_score")]
    );
}

#[test]
fn summable_metrics_scale_with_quantity_and_short_sign() {
    let as_of = base_date();
    let instrument: Arc<dyn Instrument> = Arc::new(crate::test_optimization_fixes::note(
        "RISKY", 100.0, 0.05, "USD-5",
    ));

    let long = Position::new(
        "LONG",
        "E1",
        "RISKY",
        Arc::clone(&instrument),
        2.0,
        PositionUnit::Units,
    )
    .unwrap();
    let short = Position::new(
        "SHORT",
        "E1",
        "RISKY",
        instrument,
        -3.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(long)
        .position(short)
        .build()
        .unwrap();

    let market = crate::test_optimization_fixes::note_market();
    let config = FinstackConfig::default();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &config,
        &menu(vec![MetricId::Ytm, MetricId::Dv01]),
    )
    .unwrap();
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();

    let long_metrics = metrics.get_position_metrics("LONG").unwrap();
    let short_metrics = metrics.get_position_metrics("SHORT").unwrap();

    // Par single payment on 2 July. ACT/365F central one bp discount
    // moves on USD 100 per lot. Yield is quoted on 2 January settlement.
    assert!((long_metrics.metrics["ytm"] - 0.05).abs() < 1e-10);
    assert!((short_metrics.metrics["ytm"] - 0.05).abs() < 1e-10);
    assert!(
        (long_metrics.metrics["dv01"] + 0.01002739726447498).abs() < 1e-9,
        "{:?}",
        long_metrics.metrics
    );
    assert!((short_metrics.metrics["dv01"] - 0.015041095896712469).abs() < 1e-9);
    assert!((metrics.require_total("dv01").unwrap() - 0.00501369863223749).abs() < 1e-9);
    // Recovery sensitivity requires a calibrated credit curve. Its
    // production bond declaration must aggregate as signed money.
    let registry = finstack_quant_valuations::pricer::STANDARD.shared_metrics();
    assert_eq!(
        registry
            .declared_basis(&MetricId::Recovery01, InstrumentType::Bond)
            .unwrap()
            .aggregation,
        MetricAggregation::NativeMoney
    );
}

#[test]
fn recovery01_recalibrates_the_quoted_curve_and_aggregates_signed_lots() {
    use finstack_quant_calibration::api::{
        engine, prior_market::PriorMarketObject, schema::CalibrationEnvelope,
    };
    use finstack_quant_core::{
        dates::DayCount, market_data::term_structures::DiscountCurve, math::Compounding,
    };
    use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
    use time::macros::date;

    let day = date!(2025 - 01 - 02);
    let mut envelope: CalibrationEnvelope = serde_json::from_value(serde_json::json!({
        "schema": "finstack_quant.calibration/1",
        "plan": {
            "id": "issuer-recovery",
            "quote_sets": {"credit": ["issuer-1y"]},
            "steps": [{
                "id": "credit", "kind": "hazard", "quote_set": "credit",
                "curve_id": "ISSUER", "entity": "Issuer", "seniority": "senior",
                "base_date": "2025-01-02", "currency": "USD", "discount_curve_id": "USD-OIS",
                "recovery_rate": 0.4, "notional": 1.0, "method": "bootstrap"
            }]
        },
        "market_data": [{
            "type": "cds_par_spread", "kind": "cds_quote", "id": "issuer-1y",
            "entity": "Issuer", "convention": {"currency": "USD", "doc_clause": "isda_na"},
            "pillar": {"tenor": {"count": 1, "unit": "years"}},
            "spread_bp": 250, "recovery_rate": 0.4
        }]
    }))
    .unwrap();
    envelope.prior_market.push(PriorMarketObject::DiscountCurve(
        DiscountCurve::flat("USD-OIS", day, 0.0, DayCount::Act365F).unwrap(),
    ));
    let calibrated = engine::calibrate(&envelope).unwrap();
    let market = MarketContext::try_from(calibrated.result.final_market).unwrap();
    let mut bond = Bond::zero_coupon(
        "NOTE",
        Money::from((1_000_000_i64, Currency::USD)),
        day,
        date!(2025 - 07 - 02),
        Compounding::Continuous,
        "USD-OIS",
    )
    .unwrap();
    bond.credit_curve_id = Some("ISSUER".into());
    let bond = Arc::new(bond);
    let mut builder = Portfolio::builder("signed-credit")
        .as_of(day)
        .base_currency(Currency::USD)
        .entity(Entity::new("E"));
    for (id, lots) in [("LONG", 2.0), ("SHORT", -3.0)] {
        builder = builder.position(
            Position::new(
                id,
                "E",
                "NOTE",
                Arc::<Bond>::clone(&bond),
                lots,
                PositionUnit::Units,
            )
            .unwrap(),
        );
    }
    let portfolio = builder.build().unwrap();
    let valuation = value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &menu(vec![MetricId::Recovery01]),
    )
    .unwrap();
    let metrics = aggregate_metrics(&valuation).unwrap();

    // Independent ACT/360 CDS2015 par-spread solve, 20 Dec 2025 maturity,
    // 14-day accrual rebate, 24-point quadrature for accrued premium on default.
    // At zero rates the 181-day principal plus recovery is USD 987562.776235
    // at 41% and 987558.470480 at 39%. Allow sub-cent calibration error.
    for (id, expected) in [("LONG", 4.305754326516762), ("SHORT", -6.458631489775144)] {
        let actual = metrics.get_position_metrics(id).unwrap().metrics["recovery01"];
        assert!(
            (actual - expected).abs() < 1e-5,
            "{id} recovery01 {actual} vs {expected}"
        );
    }
    assert!((metrics.require_total("recovery01").unwrap() + 2.152877163258381).abs() < 1e-5);
}

fn single_book(
    instrument: impl Instrument + 'static,
    as_of: finstack_quant_core::dates::Date,
    quantity: f64,
) -> Portfolio {
    let position = Position::new(
        "POS_FIXED",
        "E1",
        instrument.id().to_string(),
        Arc::new(instrument),
        quantity,
        PositionUnit::Units,
    )
    .unwrap();
    Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(position)
        .build()
        .unwrap()
}

#[test]
fn quotes_and_ratios_stay_native_while_cash_scales_once() {
    let bond = {
    let __issue = time::macros::date!(2024 - 01 - 02);
    let __maturity = time::macros::date!(2024 - 07 - 02);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).unwrap();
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
            .id("EUR-COUPON".into())
            .notional(Money::from((1000_i64, Currency::EUR)))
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
            .discount_curve_id("EUR".into())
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
    let portfolio = single_book(bond, base_date(), -3.0);
    let market = market_with_eur_and_fx(1.25);
    let valuation = value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &menu(vec![
            MetricId::CleanPricePct,
            MetricId::DirtyPricePct,
            MetricId::Ytm,
            MetricId::CleanPrice,
            MetricId::DirtyPrice,
        ]),
    )
    .unwrap();
    let metrics = aggregate_metrics(&valuation).unwrap();
    let row = &metrics.by_position["POS_FIXED"].metrics;
    // Zero carry. The only payment is EUR 1,025, with no accrued at
    // settlement. Quotes remain per 100 face. Three lots short at 1.25.
    for (id, quote) in [
        (MetricId::CleanPricePct, 102.5),
        (MetricId::DirtyPricePct, 102.5),
        (MetricId::Ytm, 0.),
    ] {
        assert!((row[&id] - quote).abs() < 1e-9);
        assert_eq!(metrics.get_total(id.as_str()), None);
    }
    for id in [MetricId::CleanPrice, MetricId::DirtyPrice] {
        assert!((row[&id] + 3075.).abs() < 1e-8);
        assert!((metrics.require_total(id.as_str()).unwrap() + 3843.75).abs() < 1e-8);
    }
    let registry = finstack_quant_valuations::pricer::STANDARD.shared_metrics();
    for id in [
        MetricId::ExpectedLoss,
        MetricId::AbsChargeOff,
        MetricId::FuturesPrice,
        MetricId::custom("widget_level"),
    ] {
        assert!(registry.declared_basis(&id, InstrumentType::Bond).is_none());
    }
    assert_eq!(
        registry
            .declared_basis(&MetricId::EmbeddedOptionVega, InstrumentType::Bond)
            .unwrap()
            .aggregation,
        MetricAggregation::NativeMoney
    );
}

/// A listed future reports its quoted mark as `futures_price`. The mark is a
/// quote: a long lot and three short lots publish the same EUR level in a USD
/// book, and it never enters a portfolio total.
#[test]
fn quoted_futures_price_is_a_level_that_ignores_lots_and_fx() {
    use finstack_quant_valuations::instruments::equity::equity_future::EquityFuture;
    use finstack_quant_valuations::instruments::{ListedFutureTerms, Position as Side};
    use time::macros::date;

    // One EUR contract of ten index points, entered at 90.00 and marked by the
    // exchange at 95.25. The supplied mark is the reported futures price.
    let mut terms = ListedFutureTerms::new(
        1.0,
        10.0,
        Currency::EUR,
        90.0,
        date!(2024 - 06 - 21),
        date!(2024 - 06 - 24),
        Side::Long,
    )
    .unwrap();
    terms.quoted_price = Some(95.25);
    let future = EquityFuture::builder()
        .id("EUR-INDEX-JUN24".into())
        .underlying_ticker("EUR-INDEX".to_string())
        .underlying_currency(Currency::EUR)
        .terms(terms)
        .discount_curve_id("EUR".into())
        .spot_id("EUR-INDEX-SPOT".into())
        .attributes(Default::default())
        .build()
        .unwrap();
    let market = market_with_eur_and_fx(1.25);
    for lots in [1.0, -3.0] {
        let portfolio = single_book(future.clone(), base_date(), lots);
        let valuation = value_portfolio(
            &portfolio,
            &market,
            &FinstackConfig::default(),
            &menu(vec![MetricId::FuturesPrice]),
        )
        .unwrap();
        let metrics = aggregate_metrics(&valuation).unwrap();
        let row = &metrics.by_position["POS_FIXED"].metrics;
        assert_eq!(row[&MetricId::FuturesPrice], 95.25, "{lots} lots");
        // The future's registration declares no aggregation basis for its
        // mark, so this is the undeclared-output branch: reported as produced,
        // not sized by the holding and not summed.
        assert_eq!(
            metrics.by_position["POS_FIXED"]
                .metric_bases
                .get(&MetricId::FuturesPrice),
            None
        );
        assert_eq!(metrics.get_total(MetricId::FuturesPrice.as_str()), None);
    }
}

/// Embedded-option vega is cash in the bond's currency: it is sized by the
/// signed holding once and converted once into the book currency.
#[test]
fn embedded_option_vega_scales_with_lots_and_converts_once() {
    use finstack_quant_valuations::instruments::fixed_income::bond::{CallPut, CallPutSchedule};
    use time::macros::date;

    let mut bond = {
    let __issue = date!(2024 - 01 - 02);
    let __maturity = date!(2029 - 01 - 02);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).unwrap();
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
            .id("EUR-CALLABLE".into())
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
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
            .discount_curve_id("EUR".into())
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
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2026 - 01 - 02),
            end: date!(2026 - 01 - 02),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides = bond
        .instrument_pricing_overrides
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03);
    bond.instrument_pricing_overrides.model_config.tree_model = Some(
        finstack_quant_valuations::instruments::pricing_overrides::ShortRateTreeModel::HullWhite,
    );
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    let market = market_with_eur_and_fx(1.25);
    let vega = |lots: f64| {
        let portfolio = single_book(bond.clone(), base_date(), lots);
        let valuation = value_portfolio(
            &portfolio,
            &market,
            &FinstackConfig::default(),
            &menu(vec![MetricId::EmbeddedOptionVega]),
        )
        .unwrap();
        let metrics = aggregate_metrics(&valuation).unwrap();
        let position = &metrics.by_position["POS_FIXED"];
        assert_eq!(
            position.metric_bases[&MetricId::EmbeddedOptionVega].aggregation,
            MetricAggregation::NativeMoney
        );
        (
            position.metrics[&MetricId::EmbeddedOptionVega],
            metrics
                .require_total(MetricId::EmbeddedOptionVega.as_str())
                .unwrap(),
        )
    };
    // Independent 100-step Hull-White state prices with exact OU moments,
    // kappa 0.03, flat EUR discounts and USNY ModifiedFollowing 30/360
    // coupons. At the Jan 2, 2026 par call, integrating the corrected
    // positive part of the coupon strip gives EUR 150,000 and
    // 150,944.4326538604 at the 0% and 2% sigma endpoints. Each fixed
    // USD total includes the signed holding and EUR/USD = 1.25 once.
    // Euler transitions and the old 0.00999999 bump gave EUR -474.1238961150819.
    for (lots, expected_eur, expected_usd) in [
        (1.0, -472.216_326_930_371, -590.270_408_662_963_7),
        (-3.0, 1_416.648_980_791_113, 1_770.811_225_988_891_2),
    ] {
        let (row, total) = vega(lots);
        assert!(
            (row - expected_eur).abs() < 0.01,
            "{lots} lots EUR row {row} vs {expected_eur}"
        );
        assert!(
            (total - expected_usd).abs() < 0.01,
            "{lots} lots USD total {total} vs {expected_usd}"
        );
    }
}

/// Re-aggregation must use the historical spot, even with no PV from
/// which to infer it. A fresh valuation observes the revised quote.
#[test]
fn metrics_use_the_valuation_fx_rate() {
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_portfolio::metrics::aggregate_metrics;
    use finstack_quant_portfolio::valuation::value_portfolio;

    let instrument = finstack_quant_valuations::instruments::rates::deposit::Deposit::builder()
        .id("ZERO".into())
        .notional(Money::from((100000_i64, Currency::EUR)))
        .start_date(time::macros::date!(2025 - 01 - 01))
        .maturity(time::macros::date!(2026 - 01 - 01))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .discount_curve_id("EUR".into())
        .fixed_rate_opt(Some(rust_decimal::Decimal::ZERO))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();
    let position = Position::new(
        "P",
        "E",
        "ZERO",
        Arc::new(instrument),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let portfolio = Portfolio::builder("ZERO-PV")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("E"))
        .position(position)
        .build()
        .unwrap();
    let provider = Arc::new(SimpleFxProvider::new());
    let market = market_with_eur().insert_fx(FxMatrix::new(
        Arc::<SimpleFxProvider>::clone(&provider),
        None,
    ));
    let price = |rate| {
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, rate)])
            .unwrap();
        value_portfolio(
            &portfolio,
            &market,
            &FinstackConfig::default(),
            &menu(vec![MetricId::Dv01]),
        )
        .unwrap()
    };
    let original = price(1.25);
    assert_eq!(original.total_base_currency.amount(), 0.0);
    let revised = price(1.10);
    // Central ±1bp PV changes on the equal EUR draw and repayment
    // at 366 and 731 days. Both snapshots are read after the FX change.
    assert!(
        (aggregate_metrics(&original)
            .unwrap()
            .require_total("dv01")
            .unwrap()
            + 12.500000146347501)
            .abs()
            < 1e-8
    );
    assert!(
        (aggregate_metrics(&revised)
            .unwrap()
            .require_total("dv01")
            .unwrap()
            + 11.000000128785802)
            .abs()
            < 1e-8
    );
}
pub(super) fn spx_call()
-> finstack_quant_valuations::instruments::equity::equity_option::EquityOption {
    use finstack_quant_models::types::{ExerciseStyle, OptionType};
    use finstack_quant_valuations::instruments::{
        SettlementType, equity::equity_option::EquityOption,
    };
    EquityOption::builder()
        .id("OPTION".into())
        .underlying_ticker("SPX".to_string())
        .strike(100.)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(time::macros::date!(2025 - 07 - 02))
        .quantity(1.)
        .currency(Currency::USD)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .settlement(SettlementType::Cash)
        .discount_curve_id("USD-OIS".into())
        .spot_id("EQUITY-SPOT".into())
        .vol_surface_id("EQUITY-VOL".into())
        .div_yield_id_opt(Some("EQUITY-DIVYIELD".into()))
        .attributes(Default::default())
        .build()
        .unwrap()
}

#[test]
fn position_level_greeks_are_position_sized() {
    let as_of = time::macros::date!(2025 - 01 - 02);
    let option = spx_call();
    let portfolio = single_book(option, as_of, -100.);
    let market = crate::factor_model_engines::equity_vol_market(as_of).unwrap();
    let valuation = value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &menu(vec![MetricId::Delta, MetricId::Gamma, MetricId::Vega]),
    )
    .unwrap();
    let metrics = aggregate_metrics(&valuation).unwrap();
    let row = &metrics.by_position["POS_FIXED"].metrics;
    // Closed-form Black-Scholes with S=K=100, 3% carry curve, 1%
    // dividend yield, 20% vol, 181/365 and -100 lots. Vega per point.
    assert!((row["delta"] + 55.32510904310518).abs() < 1e-8, "{row:?}");
    assert!((row["gamma"] + 2.790784748252833).abs() < 1e-8);
    assert!((row["vega"] + 27.678467914178785).abs() < 1e-8);
    assert!(metrics.get_total("delta").is_none());
}

/// S2 (audit F1-01): `delta::<ticker>` on an equity is a share count (the
/// registry declares it `FactorQuantity`), not a currency amount. In a EUR-base
/// book a 1,000-share USD position has 1,000 shares of AAPL exposure whatever
/// the USD→EUR rate; multiplying by FX (0.92) reports 920 shares.
#[test]
fn factor_quantity_delta_is_not_fx_converted() {
    use finstack_quant_portfolio::valuation::{PortfolioValuationOptions, RequestedMetrics};
    use finstack_quant_valuations::instruments::equity::spot::Equity;

    let as_of = base_date();
    let equity =
        Equity::new("EQ-AAPL", "AAPL", Currency::USD, 1.0, "USD").with_spot_id("AAPL-SPOT");
    let position = Position::new(
        "POS_AAPL",
        "E1",
        "EQ-AAPL",
        Arc::new(equity),
        1_000.0,
        PositionUnit::Units,
    )
    .unwrap();
    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::EUR)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(position)
        .build()
        .unwrap();

    let quotes = Arc::new(finstack_quant_core::money::fx::SimpleFxProvider::new());
    quotes
        .set_quotes(&[(Currency::USD, Currency::EUR, 0.92)])
        .unwrap();
    let market = market_with_eur()
        .insert_price(
            "AAPL-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::price(
                Money::new(100.0, Currency::USD).unwrap(),
            ),
        )
        .insert_fx(finstack_quant_core::money::fx::FxMatrix::new(quotes, None));
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &PortfolioValuationOptions {
            metrics: RequestedMetrics::Only(vec![MetricId::Delta]),
            ..Default::default()
        },
    )
    .unwrap();
    // PV is FX-converted: 1,000 × 100 USD × 0.92 = 92,000 EUR.
    assert!((valuation.total_base_currency.amount() - 92_000.0).abs() < 1e-6);

    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();
    // Hand value: 1,000 shares × per-share delta 1 = 1,000 shares, no FX.
    assert_eq!(metrics.get_total("delta::AAPL-SPOT"), Some(1_000.0));
    assert_eq!(
        metrics
            .get_metric("delta::AAPL-SPOT")
            .unwrap()
            .by_entity
            .get("E1"),
        Some(&1_000.0)
    );
}

/// S2 (audit F1-02): a factor-qualified Greek whose producer declares no
/// aggregation basis has no portfolio total. The commodity spread option emits
/// `delta::leg1` for whichever commodity is its first leg; two such positions on
/// different commodities used to be summed into one meaningless 0.4 + 0.7 = 1.1.
#[test]
fn undeclared_factor_greek_is_not_summed() {
    use finstack_quant_core::dates::{DayCount, VolatilityClock};
    use finstack_quant_core::market_data::{
        surfaces::{VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis},
        term_structures::{DiscountCurve, PriceCurve, PriceCurveKind},
    };
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_valuations::instruments::commodity::commodity_spread_option::CommoditySpreadOption;
    let as_of = time::macros::date!(2025 - 01 - 01);
    let mut market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0., DayCount::Act365F).unwrap())
        .unwrap();
    for (curve, price, id, vol) in [
        ("RBOB-FORWARD", 100., "RBOB-VOL", 0.20),
        ("WTI-FORWARD", 95., "WTI-VOL", 0.30),
    ] {
        let forward = PriceCurve::builder(curve)
            .base_date(as_of)
            .kind(PriceCurveKind::Price)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .knots([(0., price), (1., price)])
            .build()
            .unwrap();
        let surface = VolSurface::builder(id)
            .expiry_clock(
                VolatilityClock::new(as_of, DayCount::Act365F, Default::default()).unwrap(),
            )
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[1.])
            .secondary_values(&[90., 110.])
            .row(&[vol; 2])
            .build()
            .unwrap();
        market = market.insert(forward).unwrap().insert_surface(surface);
    }
    let lot = |id: &str, quantity: f64| {
        let mut spread = CommoditySpreadOption::example().unwrap();
        spread.expiry = time::macros::date!(2026 - 01 - 01);
        Position::new(
            id,
            "E1",
            spread.id.to_string(),
            Arc::new(spread),
            quantity,
            PositionUnit::Units,
        )
        .unwrap()
    };
    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(lot("A", 1.))
        .position(lot("B", 2.))
        .build()
        .unwrap();
    let leg1 = MetricId::custom("delta::leg1");
    let valuation = value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &menu(vec![leg1.clone(), MetricId::Dv01]),
    )
    .unwrap();
    let metrics = aggregate_metrics(&valuation).unwrap();
    assert!(metrics.get_total("delta::leg1").is_none());
    assert!(
        metrics
            .unaggregated_metrics
            .contains(&"delta::leg1".to_string())
    );
    // Kirk ATM call, rho 0.85. Independent central repricing F1=99,101.
    // Anonymous legs have no declared basis. The row preserves the per-contract
    // sensitivity, and the book cannot sum them across contracts.
    assert!(
        (metrics.by_position["A"].metrics[&leg1] - 5310.152707596033).abs() < 1e-7,
        "{:?}",
        metrics.by_position
    );
    assert!((metrics.by_position["B"].metrics[&leg1] - 5310.152707596033).abs() < 1e-7);
}

#[test]
fn different_rate_steps_publish_the_same_per_bp_unit() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_portfolio::metrics::aggregate_metrics;
    use finstack_quant_portfolio::valuation::value_portfolio;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;

    let mut book = Portfolio::builder("NORMALIZED")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("E"));
    for (id, width) in [("NARROW", 1.0), ("WIDE", 5.0)] {
        let mut deposit = Deposit::builder()
            .id(id.into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(base_date())
            .maturity(base_date() + time::Duration::days(365))
            .day_count(DayCount::Act365F)
            .discount_curve_id("USD".into())
            .fixed_rate_opt(Some(rust_decimal::Decimal::ZERO))
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .unwrap();
        deposit.metric_pricing_overrides =
            deposit.metric_pricing_overrides.with_rate_bump_bp(width);
        book = book.position(
            Position::new(id, "E", id, Arc::new(deposit), 1.0, PositionUnit::Units).unwrap(),
        );
    }
    let valuation = value_portfolio(
        &book.build().unwrap(),
        &market_with_usd(),
        &FinstackConfig::default(),
        &Default::default(),
    )
    .unwrap();
    let metrics = aggregate_metrics(&valuation).unwrap();
    // For one year's principal at a zero rate the central response per
    // basis point is -1,000,000 sinh(width × 0.0001) / width.
    for (id, expected) in [
        ("NARROW", -100.00000016666667),
        ("WIDE", -100.00000416666672),
    ] {
        assert!((metrics.by_position[id].metrics["dv01"] - expected).abs() < 1e-7);
    }
    assert!((metrics.require_total("dv01").unwrap() + 200.0000043333334).abs() < 1e-7);
}

#[test]
fn opposite_callable_bonds_separate_workout_and_curve_risk() {
    use finstack_quant_core::dates::{DayCount, StubKind};
    use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::types::Rate;
    use finstack_quant_portfolio::metrics::aggregate_metrics;
    use finstack_quant_portfolio::valuation::{
        PortfolioValuationOptions, RequestedMetrics, value_portfolio,
    };
    use finstack_quant_valuations::instruments::fixed_income::bond::{
        Bond, CallPut, CallPutSchedule,
    };
    use time::macros::date;

    let as_of = date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.78), (10.0, 0.60)])
        .interp(InterpStyle::Linear)
        .day_count(DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = MarketContext::new().insert(curve).unwrap();
    let mut callable = {
    let __issue = as_of;
    let __maturity = date!(2030 - 01 - 01);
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
            .id("CALLABLE".into())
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
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2027 - 01 - 01),
            end: date!(2027 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    callable.instrument_pricing_overrides = callable
        .instrument_pricing_overrides
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03);
    let mut bullet = {
    let __issue = as_of;
    let __maturity = date!(2030 - 01 - 01);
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
            .id("DIRECT".into())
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
    bullet.id = "DIRECT".into();
    let book = |long: Bond, short: Bond| {
        Portfolio::builder("BONDS")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("FUND"))
            .position(
                Position::new(
                    "L",
                    "FUND",
                    "CALLABLE",
                    Arc::new(long),
                    1.0,
                    PositionUnit::Units,
                )
                .unwrap(),
            )
            .position(
                Position::new(
                    "S",
                    "FUND",
                    "DIRECT",
                    Arc::new(short),
                    -1.0,
                    PositionUnit::Units,
                )
                .unwrap(),
            )
            .build()
            .unwrap()
    };
    let cfg = FinstackConfig::default();
    // After retiring bond_risk_basis (VALUATIONS-BONDS-15), callable bonds always
    // report CallableOas and bullet bonds always report DirectRate, so pairing
    // them still keeps subtotals separated rather than netting incompatible bases.
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_model = Some(
        finstack_quant_valuations::instruments::pricing_overrides::ShortRateTreeModel::HullWhite,
    );
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(100);
    let mixed = book(callable.clone(), bullet);
    let valuation = value_portfolio(&mixed, &market, &cfg, &Default::default()).unwrap();
    let totals = aggregate_metrics(&valuation).unwrap();
    assert!(totals.get_total("dv01").is_none());
    assert!(
        totals
            .require_total("dv01")
            .unwrap_err()
            .to_string()
            .contains("ambiguous")
    );
    let groups = &totals.subtotals["dv01"];
    assert_eq!(groups.len(), 2);
    assert!(
        groups
            .iter()
            .any(|g| g.basis.shock == ShockBasis::CallableOas)
    );
    assert!(
        groups
            .iter()
            .any(|g| g.basis.shock == ShockBasis::DirectRate)
    );
    let callable_group = groups
        .iter()
        .find(|g| g.basis.shock == ShockBasis::CallableOas)
        .unwrap();
    assert!((callable_group.total + 345.223_093_769_745_9).abs() < 1e-5);

    // Opposite identical callable bonds share CallableOas and cancel cleanly to zero.
    let mut short_callable = callable.clone();
    short_callable.id = "DIRECT".into();
    let pair = book(callable, short_callable);
    let matching = value_portfolio(&pair, &market, &cfg, &Default::default()).unwrap();
    assert_eq!(matching.total_base_currency.amount(), 0.0);
    assert_eq!(
        aggregate_metrics(&matching).unwrap().get_total("dv01"),
        Some(0.0)
    );
    for bp in [1.0, -1.0] {
        let shocked = market
            .bump([MarketDataTarget::DiscountCurve("USD-OIS".into())
                .into_bump(BumpSpec::parallel_bp(bp))])
            .unwrap();
        let value = value_portfolio(
            &pair,
            &shocked,
            &cfg,
            &PortfolioValuationOptions {
                strict_risk: true,
                metrics: RequestedMetrics::Only(vec![]),
            },
        )
        .unwrap();
        assert_eq!(value.total_base_currency.amount(), 0.0);
    }
}

#[test]
fn direct_and_wrapped_eur_shares_are_quantities_in_usd_book() {
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_portfolio::metrics::aggregate_metrics;
    use finstack_quant_portfolio::valuation::{
        PortfolioValuationOptions, RequestedMetrics, value_portfolio,
    };
    use finstack_quant_valuations::instruments::composite::{
        CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod,
    };
    use finstack_quant_valuations::instruments::equity::spot::Equity;
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;

    let eur = Equity::new("EUR-LEG", "EUR-LEG", Currency::EUR, 1.0, "EUR")
        .with_quantity(1.0)
        .with_spot_id("EUR-LEG-SPOT");
    let usd = Equity::new("USD-LEG", "USD-LEG", Currency::USD, 1.0, "USD")
        .with_quantity(1.0)
        .with_spot_id("USD-LEG-SPOT");
    let wrapped = CompositeSpec::new(
        "WRAPPED",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new("USD-LEG", InstrumentJson::Equity(usd), 1.0),
            CompositeLegSpec::new("EUR-LEG", InstrumentJson::Equity(eur.clone()), 1.0),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(base_date())
    .unwrap()
    .instrument;
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
        .unwrap();
    let market = MarketContext::new()
        .insert_price(
            "EUR-LEG-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::price(
                Money::new(100.0, Currency::EUR).unwrap(),
            ),
        )
        .insert_price(
            "USD-LEG-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::price(
                Money::new(100.0, Currency::USD).unwrap(),
            ),
        )
        .insert_fx(FxMatrix::new(provider, None));
    for instrument in [Arc::new(eur) as Arc<dyn Instrument>, Arc::new(wrapped)] {
        for lots in [1.0, -2.0] {
            let position = Position::new(
                "P",
                "E",
                instrument.id(),
                Arc::clone(&instrument),
                lots,
                PositionUnit::Units,
            )
            .unwrap();
            let portfolio = Portfolio::builder("SHARES")
                .base_currency(Currency::USD)
                .as_of(base_date())
                .entity(Entity::new("E"))
                .position(position)
                .build()
                .unwrap();
            let valuation = value_portfolio(
                &portfolio,
                &market,
                &FinstackConfig::default(),
                &PortfolioValuationOptions {
                    strict_risk: true,
                    metrics: RequestedMetrics::Only(vec![MetricId::Delta]),
                },
            )
            .unwrap();
            let totals = aggregate_metrics(&valuation).unwrap();
            let key = "delta::EUR-LEG-SPOT";
            assert_eq!(totals.by_position["P"].metrics[key], lots);
            assert_eq!(totals.get_total(key), Some(lots));
            assert_eq!(totals.aggregated[key].currency, None);
            let report = finstack_quant_portfolio::primitive::primitive_exposures(
                &portfolio,
                &market,
                &FinstackConfig::default(),
                &[MetricId::Delta],
            )
            .unwrap();
            let leg = report
                .paths
                .iter()
                .find(|row| row.instrument_id.as_str() == "EUR-LEG")
                .unwrap();
            assert_eq!(leg.measures[key], lots);
        }
    }
}

/// `hazard01` bumps hazard intensities directly. It is a testing diagnostic,
/// so a position reports it scaled by its holding and the book publishes no
/// total, and an exposure report refuses it.
#[test]
fn direct_hazard_diagnostic_is_position_sized_and_never_totalled() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_portfolio::valuation::{PortfolioValuationOptions, RequestedMetrics};
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
        DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
    };

    let as_of = base_date();
    let usd = |amount: f64| Money::new(amount, Currency::USD).expect("valid money fixture");
    let facility: Arc<dyn Instrument> = Arc::new(
        RevolvingCredit::builder()
            .id("RCF".into())
            .commitment(usd(10_000_000.0))
            .drawn(usd(4_000_000.0))
            .issue_date(as_of)
            .maturity(as_of + time::Duration::days(5 * 365))
            .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD".into())
            .credit_curve_id_opt(Some("HZ".into()))
            .recovery_rate(0.4)
            .leq(0.5)
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("revolver"),
    );
    let market = market_with_usd()
        .insert(HazardCurve::flat("HZ", as_of, 0.02, 0.4, DayCount::Act365F).expect("hazard"))
        .expect("insert market curve");
    let position = |id: &str, quantity: f64| {
        Position::new(
            id,
            "E1",
            "RCF",
            Arc::clone(&facility),
            quantity,
            PositionUnit::Units,
        )
        .unwrap()
    };
    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(position("LONG", 1.0))
        .position(position("SHORT", -3.0))
        .build()
        .unwrap();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &PortfolioValuationOptions {
            metrics: RequestedMetrics::StandardPlus(vec![MetricId::Hazard01]),
            ..Default::default()
        },
    )
    .unwrap();
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation).unwrap();

    let row = |id: &str| {
        let position = metrics.get_position_metrics(id).unwrap();
        let (key, value) = position
            .metrics
            .iter()
            .find(|(key, _)| key.as_str().starts_with("hazard01"))
            .expect("hazard01 on the position");
        (key.clone(), *value)
    };
    let (key, long) = row("LONG");
    let (_, short) = row("SHORT");
    // Quarterly short-front ACT/360, modified following. Independent
    // QuantLib dates, survival-weighted USD 4m drawn principal and 5%
    // coupons, net -200k on default after LEQ funding. Central 2% ±1bp.
    assert!((long + 2147.85426437296).abs() < 1e-8, "{long}");
    assert!((short - 6443.562793118879).abs() < 1e-8, "{short}");
    assert!(
        metrics.get_total(key.as_str()).is_none(),
        "{key} must not be totalled"
    );
    assert!(metrics.get_total("hazard01").is_none());
}
