//! Production audit rows and the independently discounted USD coupon ladder.
//! 30/360 semiannual USD 25,000 coupons and USD 1m principal. QuantLib 1.43
//! US Settlement, Modified Following. Discount on ACT/365F continuous 4%
//! and 4.25% curves. The window contains the July 1 coupon. USD 0.01
//! is the comparison budget for cash amounts and finite-difference noise.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, ExecutionPolicy, PnlAttribution,
    TaylorAttributionConfig, attribute_pnl, default_waterfall_order,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, create_date};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use std::sync::Arc;
use time::Month;

/// Relative-plus-absolute closeness for amounts rebuilt from exported rows.
fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-7 * (1.0 + expected.abs())
}

pub(super) fn assert_waterfall_structure(attribution: &PnlAttribution) {
    let AttributionMethod::Waterfall(order) = &attribution.meta.method else {
        panic!("waterfall")
    };
    let steps = &attribution.waterfall_steps;
    assert_eq!(steps.len(), order.len());
    assert_eq!(Some(steps[0].pv_before), attribution.pv_t0);
    for (i, step) in steps.iter().enumerate() {
        assert_eq!(step.step_index, i);
        assert_eq!(step.factor, order[i]);
        if let Some(next) = steps.get(i + 1) {
            assert_eq!(step.pv_after, next.pv_before);
        }
    }
    assert_eq!(Some(steps.last().unwrap().pv_after), attribution.pv_t1);
    attribution.validate_currencies().unwrap();
}

pub(super) fn assert_sensitivity_structure(attribution: &PnlAttribution) {
    assert!(!attribution.sensitivity_steps.is_empty());
    for step in &attribution.sensitivity_steps {
        assert!(!step.factor.is_empty());
        if !step.buckets.is_empty() {
            assert!(step.sensitivity.is_none() && step.repriced_pv.is_none());
            assert!(step.move_unit.is_some());
        } else if step.sensitivity.is_some() {
            assert!(step.market_move.is_some() && step.move_unit.is_some());
            assert!(step.repriced_pv.is_none());
        } else if step.market_move.is_some() {
            assert!(step.gamma_pnl.is_some() && step.move_unit.is_some());
            assert_eq!(step.explained_pnl.amount(), 0.0);
        } else {
            assert!(step.repriced_pv.is_some());
        }
    }
    attribution.validate_currencies().unwrap();
}

fn assert_usd(value: Money, reference: f64) {
    assert_eq!(value.currency(), Currency::USD);
    assert!(
        (value.amount() - reference).abs() < 0.01,
        "expected {reference}, got {value}"
    );
}

fn assert_coupon_case(a: &PnlAttribution) {
    assert_usd(a.pv_t0.unwrap(), 1_063_288.375608);
    assert_usd(a.pv_t1.unwrap(), 1_028_395.287363);
    assert_usd(a.mark_to_market_pnl.unwrap(), -34_893.088245);
    assert_usd(a.total_pnl, -9_893.088245);
    assert_usd(a.carry, 693.898376);
    assert_usd(a.credit_curves_pnl, 0.0);
    assert_usd(a.fx_pnl, 0.0);
    assert_usd(a.vol_pnl, 0.0);
}

fn flat_curve(base_date: Date, rate: f64) -> DiscountCurve {
    let tenors = [
        0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5, 5.0, 5.5, 6.0, 6.5, 7.0, 7.5, 8.0, 8.5,
        9.0, 9.5, 10.0,
    ];
    DiscountCurve::from_zero_rates(
        "USD-OIS",
        base_date,
        &tenors.map(|t| (t, rate)),
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("flat discount curve")
}

/// A 5% semi-annual bond attributed across its 2025-07-01 coupon date, with
/// rates rising 25bp, so both the market move and the period cash matter.
fn attribute_bond_over_coupon(method: AttributionMethod) -> PnlAttribution {
    let as_of_t0 = create_date(2025, Month::June, 27).expect("t0");
    let as_of_t1 = create_date(2025, Month::July, 3).expect("t1");
    let bond = {
    let __issue = create_date(2025, Month::January, 1).expect("issue");
    let __maturity = create_date(2030, Month::January, 1).expect("maturity");
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("coupon");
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
            .id("US-BOND-AUDIT".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("notional"))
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
    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let market_t0 = MarketContext::new()
        .insert(flat_curve(as_of_t0, 0.0400))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(flat_curve(as_of_t1, 0.0425))
        .expect("insert market curve");
    let config = FinstackConfig::default();
    attribute_pnl(
        &method,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &config,
            )
        },
    )
    .expect("attribution")
}

fn json_roundtrip(attribution: &PnlAttribution) -> PnlAttribution {
    let json = serde_json::to_string(attribution).expect("serialize");
    serde_json::from_str(&json).expect("deserialize")
}

#[test]
fn waterfall_steps_chain_from_pv_t0_and_rebuild_every_bucket() {
    let mut attribution =
        attribute_bond_over_coupon(AttributionMethod::Waterfall(default_waterfall_order()));
    assert_coupon_case(&attribution);
    assert_usd(attribution.waterfall_steps[0].step_pnl, -24_306.101624);
    assert_usd(attribution.waterfall_steps[0].pv_after, 1_038_982.273984);
    assert_usd(attribution.waterfall_steps[1].step_pnl, -10_586.986621);
    assert_usd(attribution.rates_curves_pnl, -10_586.986621);
    assert_usd(attribution.residual, 0.0);
    for step in &attribution.waterfall_steps[2..] {
        assert_usd(step.step_pnl, 0.0);
        assert_usd(step.pv_after, 1_028_395.287363);
    }
    assert_eq!(attribution.waterfall_steps.len(), 9);
    assert!(attribution.sensitivity_steps.is_empty());
    assert!(
        attribution.waterfall_steps[1].step_pnl.amount() < 0.0,
        "the rates step must lose money when rates rise"
    );
    assert_waterfall_structure(&attribution);

    // The rows survive the wire unchanged.
    let restored = json_roundtrip(&attribution);
    assert_eq!(restored.waterfall_steps, attribution.waterfall_steps);
    assert_eq!(restored.pv_t0, attribution.pv_t0);
    assert_eq!(restored.pv_t1, attribution.pv_t1);

    // Position scaling (here a short of 2.5 units) keeps the rows reconciled.
    attribution.scale(-2.5).expect("scale");
    assert_usd(attribution.waterfall_steps[0].step_pnl, 60_765.254061);
    assert_usd(attribution.waterfall_steps[1].step_pnl, 26_467.466552);
    assert_usd(attribution.total_pnl, 24_732.720612);
    assert_waterfall_structure(&attribution);
    attribution
        .validate_currencies()
        .expect("step amounts share the attribution currency");
}

#[test]
fn taylor_sensitivity_steps_rebuild_every_bucket() {
    let mut attribution =
        attribute_bond_over_coupon(AttributionMethod::Taylor(TaylorAttributionConfig {
            include_gamma: true,
            ..TaylorAttributionConfig::default()
        }));
    assert!(attribution.waterfall_steps.is_empty());

    let rates = attribution
        .sensitivity_steps
        .iter()
        .find(|step| step.factor == "Rates:USD-OIS")
        .expect("rates row");
    assert_eq!(rates.buckets.len(), 11, "one bucket per key-rate tenor");
    assert_eq!(
        rates.move_unit,
        Some(finstack_quant_attribution::MoveUnit::BasisPoint)
    );
    assert!(
        rates
            .buckets
            .iter()
            .all(|bucket| close(bucket.market_move, 25.0)),
        "a flat +25bp zero-rate move must be observed at every tenor"
    );
    assert!(rates.explained_pnl.amount() < 0.0);
    assert!(
        rates.gamma_pnl.expect("gamma requested").amount() > 0.0,
        "a long bond has positive rate convexity"
    );
    let theta = attribution
        .sensitivity_steps
        .iter()
        .find(|step| step.factor == "Theta")
        .expect("theta row");
    assert_coupon_case(&attribution);
    assert_usd(theta.repriced_pv.unwrap(), 1_038_982.273984);
    assert_usd(rates.explained_pnl, -10_644.557098);
    assert_usd(rates.gamma_pnl.unwrap(), 57.782808);
    assert_usd(attribution.rates_curves_pnl, -10_586.774_29);
    assert_usd(attribution.residual, -0.212331);
    assert_sensitivity_structure(&attribution);

    let restored = json_roundtrip(&attribution);
    assert_eq!(restored.sensitivity_steps, attribution.sensitivity_steps);

    attribution.scale(-2.5).expect("scale");
    assert_usd(attribution.total_pnl, 24_732.720612);
    assert_usd(attribution.rates_curves_pnl, 26_466.935725);
    assert_usd(attribution.residual, 0.530827);
    assert_sensitivity_structure(&attribution);
    attribution
        .validate_currencies()
        .expect("row amounts share the attribution currency");
}

#[test]
fn parallel_attribution_exports_endpoints_without_steps() {
    let attribution = attribute_bond_over_coupon(AttributionMethod::Parallel);
    assert_coupon_case(&attribution);
    assert_usd(attribution.rates_curves_pnl, -10_586.986621);
    assert!(attribution.waterfall_steps.is_empty());
    assert!(attribution.sensitivity_steps.is_empty());
}

#[test]
fn payload_without_audit_fields_still_deserializes() {
    let attribution =
        attribute_bond_over_coupon(AttributionMethod::Waterfall(default_waterfall_order()));
    let mut value = serde_json::to_value(&attribution).expect("serialize");
    let object = value.as_object_mut().expect("object");
    for field in ["pv_t0", "pv_t1", "waterfall_steps"] {
        assert!(
            object.remove(field).is_some(),
            "{field} must be on the wire"
        );
    }
    assert!(
        !object.contains_key("sensitivity_steps"),
        "an empty row list is omitted from the wire"
    );
    let legacy: PnlAttribution = serde_json::from_value(value).expect("legacy payload");
    assert!(legacy.pv_t0.is_none() && legacy.pv_t1.is_none());
    assert!(legacy.waterfall_steps.is_empty() && legacy.sensitivity_steps.is_empty());
    assert_eq!(legacy.total_pnl, attribution.total_pnl);
}
