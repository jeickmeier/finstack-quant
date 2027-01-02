//! Attribution behavior when no credit factor model is supplied.
//!
//! All four attribution methods on a bond without a `credit_factor_model`
//! produce finite total P&L and omit credit-factor detail.

use finstack_quant_attribution::{
    AttributionEnvelope, AttributionMethod, AttributionSpec, PnlAttribution,
    TaylorAttributionConfig, attribute_pnl_envelope, default_waterfall_order,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::create_date;
use finstack_quant_core::market_data::context::{CurveState, MarketContextState};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use time::Month;

// Shared helpers

const CURVE_ID: &str = "USD-OIS";

fn flat_discount_curve(as_of: finstack_quant_core::dates::Date, rate: f64) -> DiscountCurve {
    let knots: Vec<(f64, f64)> = [0.0_f64, 1.0, 2.0, 5.0, 10.0, 20.0, 30.0]
        .iter()
        .map(|&t| {
            (
                t,
                finstack_quant_core::cashflow::flat_discount_factor(rate, t)
                    .expect("valid continuous zero quote"),
            )
        })
        .collect();
    DiscountCurve::builder(CURVE_ID)
        .base_date(as_of)
        .knots(knots)
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

fn sample_bond() -> Bond {
    {
    let __issue = create_date(2025, Month::January, 1).unwrap();
    let __maturity = create_date(2030, Month::January, 1).unwrap();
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
            .id("NO-MODEL-BOND-001".into())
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
            .discount_curve_id((CURVE_ID).into())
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

fn make_market_state(as_of: finstack_quant_core::dates::Date, rate: f64) -> MarketContextState {
    MarketContextState {
        fixing_cutoff: None,
        fixings_known_through: None,
        published_fixings: Default::default(),
        schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
        curves: vec![CurveState::Discount(flat_discount_curve(as_of, rate))],
        fx: None,
        surfaces: vec![],
        prices: std::collections::BTreeMap::new(),
        series: vec![],
        inflation_indices: vec![],
        dividends: vec![],
        credit_indices: vec![],
        fx_delta_vol_surfaces: vec![],
        hierarchy: None,
        overnight_projections: Default::default(),
        student_t_fits: Vec::new(),
        cap_floor_hw1f_models: Vec::new(),
        swaption_hw1f_models: Vec::new(),
        stochastic_vol_models: Vec::new(),
        vol_cubes: vec![],
    }
}

/// Build and execute an AttributionSpec for the given method with NO
/// credit_factor_model, returning the resulting PnlAttribution.
fn run_attribution(method: AttributionMethod) -> PnlAttribution {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(sample_bond()),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: make_market_state(as_of_t0, 0.04),
            market_t1: make_market_state(as_of_t1, 0.0401), // 1 bp shift
            options: finstack_quant_attribution::AttributionOptions::new(
                as_of_t0, as_of_t1, method,
            ),
        },
    };

    let result = attribute_pnl_envelope(&AttributionEnvelope::new(spec))
        .expect("attribution should succeed")
        .result
        .attribution;
    // US Settlement semiannual 5% cash ladder, linear ACT/365F discount
    // factors at 4.00% and 4.01%. Dollar calendar allowance.
    assert!(
        (result.total_pnl.amount() + 344.70806).abs() < 1.0,
        "{}",
        result.total_pnl
    );
    result
}

#[test]
fn metrics_based_no_credit_model_produces_finite_total_and_no_detail() {
    let attr = run_attribution(AttributionMethod::MetricsBased);
    assert!(
        attr.total_pnl.amount().is_finite(),
        "MetricsBased: total_pnl is not finite: {}",
        attr.total_pnl.amount()
    );
    assert!(
        attr.credit_factor_detail.is_none(),
        "MetricsBased: credit_factor_detail should be None without model"
    );
}

#[test]
fn taylor_no_credit_model_produces_finite_total_and_no_detail() {
    let attr = run_attribution(AttributionMethod::Taylor(TaylorAttributionConfig::default()));
    assert!(
        attr.total_pnl.amount().is_finite(),
        "Taylor: total_pnl is not finite: {}",
        attr.total_pnl.amount()
    );
    assert!(
        attr.credit_factor_detail.is_none(),
        "Taylor: credit_factor_detail should be None without model"
    );
}

#[test]
fn parallel_no_credit_model_produces_finite_total_and_no_detail() {
    let attr = run_attribution(AttributionMethod::Parallel);
    assert!(
        attr.total_pnl.amount().is_finite(),
        "Parallel: total_pnl is not finite: {}",
        attr.total_pnl.amount()
    );
    assert!(
        attr.credit_factor_detail.is_none(),
        "Parallel: credit_factor_detail should be None without model"
    );
}

#[test]
fn waterfall_no_credit_model_produces_finite_total_and_no_detail() {
    let attr = run_attribution(AttributionMethod::Waterfall(default_waterfall_order()));
    assert!(
        attr.total_pnl.amount().is_finite(),
        "Waterfall: total_pnl is not finite: {}",
        attr.total_pnl.amount()
    );
    assert!(
        attr.credit_factor_detail.is_none(),
        "Waterfall: credit_factor_detail should be None without model"
    );
}

/// Confirm all four method totals are finite and in the same sign-group
/// (all should show a small loss from the 1 bp rate rise on a bond).
#[test]
fn all_four_methods_no_credit_model_totals_all_finite() {
    let methods = [
        ("MetricsBased", AttributionMethod::MetricsBased),
        (
            "Taylor",
            AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        ),
        ("Parallel", AttributionMethod::Parallel),
        (
            "Waterfall",
            AttributionMethod::Waterfall(default_waterfall_order()),
        ),
    ];

    for (name, method) in methods {
        let attr = run_attribution(method);
        assert!(
            attr.total_pnl.amount().is_finite(),
            "{}: total_pnl is not finite",
            name
        );
        assert!(
            attr.credit_factor_detail.is_none(),
            "{}: credit_factor_detail should be None without model",
            name
        );
    }
}
