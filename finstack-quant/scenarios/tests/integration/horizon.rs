//! Horizon returns, calendar rolls, attribution and endpoint valuation through the public API.

use finstack_quant_attribution::{AttributionFactor, AttributionMethod, PnlAttribution};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::TableColumnData;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CurveId;
use finstack_quant_scenarios::{
    ApplicationReport, CurveKind, ExecutionContext, HorizonResult, OperationSpec, Result,
    ScenarioEngine, ScenarioSpec, TimeRollMode, compute_horizon_return,
};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use std::sync::Arc;
use time::macros::date;

/// Build a simple 2-year fixed-rate bond for testing.
fn test_bond(base_date: Date) -> Result<Arc<dyn Instrument>> {
    let bond = Bond::builder()
        .id("TEST-BOND".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(base_date)
        .maturity(base_date + time::Duration::days(730))
        .cashflow_spec(
            CashflowSpec::fixed(
                0.05,
                finstack_quant_core::dates::Tenor::annual(),
                DayCount::Thirty360,
            )
            .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id_opt(None)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()?;
    Ok(Arc::new(bond))
}

/// Build a market with a flat discount curve.
fn test_market(base_date: Date) -> Result<MarketContext> {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (2.0, 0.95), (5.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()?;
    Ok(MarketContext::new()
        .insert(curve)
        .expect("insert market curve"))
}

#[test]
fn no_op_scenario_returns_zero_pnl() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "no_op".into(),
        name: None,
        description: None,
        operations: vec![],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let result = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)?;

    assert!(
        result.attribution.total_pnl.amount().abs() < 1e-10,
        "no-op scenario should produce zero P&L, got {}",
        result.attribution.total_pnl.amount()
    );
    assert!(result.horizon_days.is_none());
    assert!(result.annualized_return().is_none());
    assert!((result.total_return()).abs() < 1e-10);
    Ok(())
}

#[test]
fn time_roll_only_has_horizon_days_and_carry() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "roll_1m".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::BusinessDays,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let result = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)?;

    assert!(matches!(result.horizon_days, Some(days) if days > 0));
    assert!(result.annualized_return().is_some());

    // Carry should be non-zero since the bond accrues over the holding period.
    let carry = result.attribution.carry.amount();
    assert!(
        carry.abs() > 1e-6,
        "time-roll only: carry should be non-zero, got {carry}"
    );

    // Factor decomposition should be coherent
    let a = &result.attribution;
    let sum_of_factors = a.carry.amount()
        + a.rates_curves_pnl.amount()
        + a.credit_curves_pnl.amount()
        + a.inflation_curves_pnl.amount()
        + a.correlations_pnl.amount()
        + a.fx_pnl.amount()
        + a.vol_pnl.amount()
        + a.cross_factor_pnl.amount()
        + a.model_params_pnl.amount()
        + a.market_scalars_pnl.amount()
        + a.residual.amount();
    assert!(
        (a.total_pnl.amount() - sum_of_factors).abs() < 1e-8,
        "factors + residual ({sum_of_factors}) should equal total ({})",
        a.total_pnl.amount()
    );
    Ok(())
}

#[test]
fn combined_time_roll_and_shock() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "roll_and_shock".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: true,
                roll_mode: TimeRollMode::BusinessDays,
            },
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                bp: 50.0,
            },
        ],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let result = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)?;

    // Horizon present
    assert!(result.horizon_days.is_some());

    // Both carry and rates should be non-zero
    assert!(
        result.attribution.carry.amount().abs() > 1e-6,
        "combined: carry should be non-zero"
    );
    assert!(
        result.attribution.rates_curves_pnl.amount().abs() > 1e-6,
        "combined: rates P&L should be non-zero"
    );

    // Factor decomposition should be coherent: sum of factors + residual = total
    let a = &result.attribution;
    let sum_of_factors = a.carry.amount()
        + a.rates_curves_pnl.amount()
        + a.credit_curves_pnl.amount()
        + a.inflation_curves_pnl.amount()
        + a.correlations_pnl.amount()
        + a.fx_pnl.amount()
        + a.vol_pnl.amount()
        + a.cross_factor_pnl.amount()
        + a.model_params_pnl.amount()
        + a.market_scalars_pnl.amount()
        + a.residual.amount();
    assert!(
        (a.total_pnl.amount() - sum_of_factors).abs() < 1e-8,
        "factors + residual ({sum_of_factors}) should equal total ({})",
        a.total_pnl.amount()
    );
    Ok(())
}

#[test]
fn shock_only_has_no_horizon_and_zero_carry() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "rate_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            bp: 50.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let result = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)?;

    assert!(result.horizon_days.is_none());
    assert!(result.annualized_return().is_none());

    assert!(
        result.attribution.carry.amount().abs() < 1e-10,
        "shock-only: carry should be zero, got {}",
        result.attribution.carry.amount()
    );

    assert!(
        result.attribution.rates_curves_pnl.amount().abs() > 1e-6,
        "shock-only: rates P&L should be non-zero"
    );

    let expected_pct = result.attribution.total_pnl.amount() / result.initial_value.amount();
    assert!(
        (result.total_return() - expected_pct).abs() < 1e-12,
        "total_return() should match manual calculation"
    );
    Ok(())
}

#[test]
fn instrument_scoped_shocks_are_rejected_in_horizon_analysis() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "instrument_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![finstack_quant_valuations::pricer::InstrumentType::Bond],
            pct: -10.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let err = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)
        .expect_err("instrument-scoped horizon shocks should fail loudly");

    assert!(
        err.to_string().contains("instrument_price_pct_by_type")
            && err.to_string().contains("not supported by HorizonAnalysis"),
        "unexpected error: {err}"
    );
    Ok(())
}

fn empty_report() -> ApplicationReport {
    ApplicationReport {
        operations_applied: 0,
        user_operations: 0,
        expanded_operations: 0,
        changes: Default::default(),
        applied_shocks: Vec::new(),
        warnings: vec![],
        meta: None,
        time_roll: None,
    }
}

fn synthetic_result(
    initial_currency: Currency,
    initial_amount: f64,
    pnl_currency: Currency,
    pnl_amount: f64,
    days: i64,
) -> HorizonResult {
    let attribution = PnlAttribution::new(
        Money::new(pnl_amount, pnl_currency).expect("valid money fixture"),
        "TEST",
        date!(2025 - 01 - 15),
        date!(2025 - 01 - 15) + time::Duration::days(days),
        AttributionMethod::Parallel,
    );
    HorizonResult {
        attribution,
        initial_value: Money::new(initial_amount, initial_currency).expect("valid money fixture"),
        terminal_value: Money::new(initial_amount + pnl_amount, initial_currency)
            .expect("valid money fixture"),
        horizon_days: Some(days),
        scenario_report: empty_report(),
    }
}

/// Currency mismatch between initial value and total P&L must surface as
/// NaN rather than a silently wrong ratio.
#[test]
fn total_return_currency_mismatch_returns_nan() {
    let result = synthetic_result(Currency::USD, 100.0, Currency::EUR, 10.0, 30);

    assert!(result.total_return().is_nan());
    assert!(result.annualized_return().is_none());
    assert!(
        result
            .factor_contribution(&AttributionFactor::Carry)
            .is_nan()
    );
    let table = result.to_table().expect("horizon table");
    assert!(matches!(
        table.column("total_return").map(|column| &column.data),
        Some(TableColumnData::Float64(values))
            if matches!(values.as_slice(), [value] if value.is_nan())
    ));
    assert_eq!(
        table.column("annualized_return").map(|column| &column.data),
        Some(&TableColumnData::NullableFloat64(vec![None])),
    );
}

/// A negative initial value (payer swap, short protection, any liability
/// mark) must not produce a sign-inverted return. Dividing a gain by a
/// negative denominator previously reported a profitable horizon as a
/// loss, and could drive `annualized_return` to a spurious `-100%`.
#[test]
fn negative_initial_value_returns_nan_rather_than_inverted_sign() {
    // +$5 of P&L against a -$100 mark.
    let gain_on_liability = synthetic_result(Currency::USD, -100.0, Currency::USD, 5.0, 30);

    assert!(
        gain_on_liability.total_return().is_nan(),
        "return on a negative mark is undefined, must not report -5%"
    );
    assert!(
        gain_on_liability.annualized_return().is_none(),
        "non-finite total return must not annualize"
    );
    assert!(
        gain_on_liability
            .factor_contribution(&AttributionFactor::Carry)
            .is_nan()
    );
}

#[test]
fn zero_initial_value_has_undefined_return_even_with_pnl() {
    for pnl in [0.0, 5.0, -5.0] {
        let result = synthetic_result(Currency::USD, 0.0, Currency::USD, pnl, 30);
        assert!(result.total_return().is_nan());
        assert!(
            result
                .factor_contribution(&AttributionFactor::Carry)
                .is_nan()
        );
        assert!(result.annualized_return().is_none());
    }
}

#[test]
fn summary_reports_the_accessor_values_with_nan_as_none() {
    let result = synthetic_result(Currency::USD, 100.0, Currency::USD, 5.0, 30);
    let summary = result.summary();
    assert_eq!(summary.total_return, Some(result.total_return()));
    assert_eq!(summary.annualized_return, result.annualized_return());
    assert_eq!(summary.currency, Currency::USD);
    assert_eq!(summary.factor_contributions.len(), 9);
    assert_eq!(
        summary.factor_contributions[&AttributionFactor::Carry],
        Some(result.factor_contribution(&AttributionFactor::Carry))
    );

    let mismatch = synthetic_result(Currency::USD, 100.0, Currency::EUR, 10.0, 30).summary();
    assert_eq!(mismatch.total_return, None);
    assert_eq!(mismatch.annualized_return, None);

    let report = serde_json::to_value(result.report()).expect("serialize report");
    let plain = serde_json::to_value(&result).expect("serialize result");
    for (key, value) in plain.as_object().expect("object") {
        assert_eq!(&report[key], value, "flattened field {key}");
    }
    assert_eq!(report["summary"]["total_return"], serde_json::json!(0.05));
    assert!(report["summary"]["factor_contributions"]["carry"].is_number());
}

/// An unknown calendar identifier must fail loudly at compute time rather
/// than silently degrading to an unadjusted roll.
#[test]
fn unknown_calendar_id_is_rejected() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "roll_1m".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::BusinessDays,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let err = compute_horizon_return(
        &instrument,
        &market,
        as_of,
        &scenario,
        None,
        None,
        Some("not_a_real_calendar"),
    )
    .expect_err("unknown calendar id should fail loudly");
    assert!(
        err.to_string().contains("not_a_real_calendar"),
        "error should name the bad calendar: {err}"
    );
    Ok(())
}

/// A named holiday calendar must actually reach the time-roll adapter: a
/// roll targeting a market holiday has to land past it.
#[test]
fn named_calendar_adjusts_horizon_past_a_holiday() -> Result<()> {
    // Thu 2025-06-19 (Juneteenth) is an NYSE holiday, and is the
    // unadjusted 1M target from Mon 2025-05-19.
    let as_of = date!(2025 - 05 - 19);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "roll_1m".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::BusinessDays,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    // Weekends-only fallback: 2025-06-19 is a Thursday, so no adjustment.
    let base = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)?;
    assert_eq!(base.horizon_days, Some(31));

    // NYSE: Juneteenth is a holiday, so ModifiedFollowing carries to Fri 06-20.
    let adjusted = compute_horizon_return(
        &instrument,
        &market,
        as_of,
        &scenario,
        None,
        None,
        Some("nyse"),
    )?;
    assert_eq!(
        adjusted.horizon_days,
        Some(32),
        "NYSE calendar should push the horizon past Juneteenth"
    );
    Ok(())
}

/// Exactly a total loss annualizes to `-100%`; losses beyond initial
/// capital have no compounded annualized return.
#[test]
fn annualized_return_total_loss_returns_minus_one() {
    let total_loss = synthetic_result(Currency::USD, 100.0, Currency::USD, -100.0, 30);
    assert_eq!(total_loss.total_return(), -1.0);
    assert_eq!(total_loss.annualized_return(), Some(-1.0));

    // A loss beyond initial capital has a negative accumulation factor
    // and cannot be annualized as a compounded capital return.
    let blown_up = synthetic_result(Currency::USD, 100.0, Currency::USD, -120.0, 30);
    assert!(blown_up.annualized_return().is_none());
}

#[test]
fn json_view_contains_canonical_returns_and_null_undefined_values() -> serde_json::Result<()> {
    let result = synthetic_result(Currency::USD, 100.0, Currency::USD, 10.0, 365);
    let json = serde_json::to_value(result.report())?;
    assert_eq!(
        json["initial_value"],
        serde_json::to_value(result.initial_value)?
    );
    assert_eq!(json["summary"]["total_return"], 0.1);
    assert!(
        (json["summary"]["annualized_return"]
            .as_f64()
            .expect("annual return")
            - 0.1)
            .abs()
            < 1e-12
    );
    let factors = json["summary"]["factor_contributions"]
        .as_object()
        .expect("factor map");
    assert_eq!(factors.len(), 9);
    assert_eq!(factors["carry"], 0.0);
    assert_eq!(factors["model_parameters"], 0.0);

    for result in [
        synthetic_result(Currency::USD, 0.0, Currency::USD, 10.0, 365),
        synthetic_result(Currency::USD, -100.0, Currency::USD, 10.0, 365),
        synthetic_result(Currency::USD, 100.0, Currency::EUR, 10.0, 365),
    ] {
        let json = serde_json::to_value(result.report())?;
        assert!(json["summary"]["total_return"].is_null());
        assert!(json["summary"]["annualized_return"].is_null());
        assert!(json["summary"]["factor_contributions"]["carry"].is_null());
    }
    let leveraged_loss = synthetic_result(Currency::USD, 100.0, Currency::USD, -220.0, 365);
    let json = serde_json::to_value(leveraged_loss.report())?;
    assert_eq!(json["summary"]["total_return"], -2.2);
    assert!(json["summary"]["annualized_return"].is_null());
    Ok(())
}

#[test]
fn floating_horizon_materializes_crossed_fixing_for_all_methods() -> Result<()> {
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let origin = date!(2025 - 01 - 02);
    let horizon = date!(2025 - 01 - 06);
    for (issue_date, after_release) in [
        (origin, false),
        (date!(2025 - 01 - 03), false),
        (origin, true),
        (horizon, false),
        (horizon, true),
    ] {
        let mut bond = Bond::floating(
            finstack_quant_valuations::instruments::fixed_income::bond::FloatingBondParams {
                id: "HORIZON-FRN".into(),
                notional: Money::from((1_000_000_i64, Currency::USD)),
                forward_curve_id: "USD-SOFR-3M".into(),
                spread_bp: 150.into(),
                issue_date,
                maturity: date!(2026 - 01 - 03),
                frequency: Tenor::quarterly(),
                quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
                day_count: DayCount::Act360,
                discount_curve_id: "USD-OIS".into(),
            },
        )?;
        if let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec {
            spec.rate_spec.reset_lag_days = 0;
        }
        let instrument: Arc<dyn Instrument> = Arc::new(bond);
        let mut market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(origin)
                    .knots([(0.0, 1.0), (1.0, 0.95), (2.0, 0.9)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()?,
            )
            .expect("insert market curve")
            .insert(ForwardCurve::flat(
                "USD-SOFR-3M",
                origin,
                0.03,
                DayCount::Act360,
            )?)
            .expect("insert market curve");
        if after_release {
            use finstack_quant_core::market_data::scalars::{
                ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
            };
            market = market.with_published_fixings(origin, vec!["USD-SOFR-3M".into()])?;
            market.insert_fixing(
                "USD-SOFR-3M",
                ScalarTimeSeries::new(
                    "FIXING:USD-SOFR-3M",
                    vec![(origin, 0.075)],
                    None,
                    SeriesInterpolation::Step,
                    SeriesExtrapolation::Error,
                )?,
            )?;
        }
        let expected_opening = instrument.value(&market, origin)?;
        let scenario = ScenarioSpec {
            id: "crossed-reset".into(),
            operations: vec![OperationSpec::TimeRollForward {
                period: "4D".into(),
                apply_shocks: false,
                roll_mode: TimeRollMode::CalendarDays,
            }],
            ..Default::default()
        };
        let mut expected_market = market.clone();
        let mut inventory = vec![instrument.clone_box()];
        let mut ctx = ExecutionContext {
            market: &mut expected_market,
            as_of: origin,
            model: None,
            instruments: Some(&mut inventory),
            calendar: None,
        };
        ScenarioEngine::default().apply(&scenario, &mut ctx)?;
        let expected_value = instrument.value(&expected_market, horizon)?;
        let closing_fixing = expected_market
            .get_series("FIXING:USD-SOFR-3M")
            .ok()
            .and_then(|s| s.get_value_exact(issue_date).ok());
        assert_eq!(
            closing_fixing.is_some(),
            issue_date < horizon || after_release
        );
        if after_release && issue_date == origin {
            assert_eq!(closing_fixing, Some(0.075));
        } else if let Some(projected) = closing_fixing {
            assert!((0.029..0.031).contains(&projected));
        }

        for method in [
            AttributionMethod::Parallel,
            AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()),
            AttributionMethod::MetricsBased,
            AttributionMethod::Taylor(Default::default()),
        ] {
            let result = compute_horizon_return(
                &instrument,
                &market,
                origin,
                &scenario,
                Some(method.clone()),
                None,
                None,
            )?;
            assert_eq!(result.horizon_days, Some(4), "{method}");
            assert_eq!(result.initial_value, expected_opening, "{method}");
            assert_eq!(result.terminal_value, expected_value, "{method}");
            assert!(result.total_return().is_finite(), "{method}");
            assert!(
                result
                    .attribution
                    .meta
                    .notes
                    .iter()
                    .all(|note| !note.contains("theta factor failed")),
                "{method}: {:?}",
                result.attribution.meta.notes
            );
            assert!(
                result.scenario_report.warnings.is_empty(),
                "{method}: {:?}",
                result.scenario_report.warnings
            );
        }
        assert_eq!(
            market.get_series("FIXING:USD-SOFR-3M").is_ok(),
            after_release
        );
    }
    Ok(())
}

#[derive(Clone)]
struct CountingEndpoints {
    attributes: Attributes,
    origin: Date,
    initial_prices: Arc<std::sync::atomic::AtomicUsize>,
    all_prices: Arc<std::sync::atomic::AtomicUsize>,
}

impl finstack_quant_cashflows::CashflowScheduleSource for CountingEndpoints {
    fn raw_cashflow_schedule(
        &self,
        _: &MarketContext,
        _: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            Vec::new(),
            finstack_quant_cashflows::builder::Notional::par(100.0, Currency::USD)?,
            DayCount::Act365F,
            Default::default(),
        )
    }
}

impl Instrument for CountingEndpoints {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn id(&self) -> &str {
        "COUNT-ENDPOINTS"
    }
    fn key(&self) -> finstack_quant_valuations::pricer::InstrumentType {
        finstack_quant_valuations::pricer::InstrumentType::Bond
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn attributes(&self) -> &Attributes {
        &self.attributes
    }
    fn attributes_mut(&mut self) -> &mut Attributes {
        &mut self.attributes
    }
    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }
    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        use std::sync::atomic::Ordering;
        market.get_discount("USD-OIS")?;
        if as_of == self.origin {
            self.initial_prices.fetch_add(1, Ordering::Relaxed);
        }
        self.all_prices.fetch_add(1, Ordering::Relaxed);
        Money::new(100.0, Currency::USD)
    }
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        Ok(Default::default())
    }
}

#[test]
fn horizon_prices_each_endpoint_once() -> Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let origin = date!(2025 - 01 - 15);
    let initial_prices = Arc::new(AtomicUsize::new(0));
    let all_prices = Arc::new(AtomicUsize::new(0));
    let instrument: Arc<dyn Instrument> = Arc::new(CountingEndpoints {
        attributes: Attributes::new(),
        origin,
        initial_prices: Arc::clone(&initial_prices),
        all_prices: Arc::clone(&all_prices),
    });
    let scenario = ScenarioSpec {
        id: "count-endpoints".into(),
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::CalendarDays,
        }],
        ..Default::default()
    };
    let result = compute_horizon_return(
        &instrument,
        &test_market(origin)?,
        origin,
        &scenario,
        None,
        None,
        None,
    )?;
    assert_eq!(result.initial_value, result.terminal_value);
    // Each endpoint is priced once and the horizon adds no pricing of its
    // own. The opening endpoint is the only T0 call. At T1 there are three:
    // the closing endpoint, carry (the opening curves conditioned to T1)
    // and the rates-family restore (the mock declares nothing, so every
    // family counts, and only rates has data). Carry and the closing endpoint both price on T1-based
    // curves, so they cannot be told apart by curve date; the total pins
    // that no extra endpoint valuation happens.
    assert_eq!(initial_prices.load(Ordering::Relaxed), 1);
    assert_eq!(all_prices.load(Ordering::Relaxed), 4);
    Ok(())
}

#[test]
fn annualized_return_preserves_tiny_moves_and_near_wipeout_in_decimal() {
    // Tiny positive PnL preserves precision rather than collapsing 1 + tr to 1.0.
    let mut tiny = synthetic_result(Currency::USD, 100.0, Currency::USD, 0.0, 365);
    tiny.attribution.total_pnl =
        Money::from_decimal_str("0.0000000000000001", Currency::USD).expect("decimal pnl");
    let tiny_ann = tiny.annualized_return().expect("finite tiny return");
    assert!(
        (tiny_ann - 1e-18).abs() <= 1e-30,
        "expected ~1e-18 annualized return, got {tiny_ann}"
    );

    // Near-wipeout distinguishable in exact Decimal must not falsely report -100%
    // over 1 year (where binary64 rounds 1e-18 - 1 to -1.0 -> None), and over
    // 20 years produces the finite positive-ending annualized return ~10^-0.9 - 1.
    let mut near_wipe = synthetic_result(Currency::USD, 1.0, Currency::USD, 0.0, 365);
    near_wipe.initial_value =
        Money::from_decimal_str("10000000000000000", Currency::USD).expect("decimal iv");
    near_wipe.attribution.total_pnl =
        Money::from_decimal_str("-9999999999999999.99", Currency::USD).expect("decimal pnl");
    assert_eq!(near_wipe.annualized_return(), None);

    near_wipe.horizon_days = Some(7300);
    let expected = 1e-18_f64.powf(0.05) - 1.0;
    let near_ann = near_wipe
        .annualized_return()
        .expect("20-year annualized near-wipeout is representable");
    assert!(
        (near_ann - expected).abs() <= 1e-12,
        "expected {expected}, got {near_ann}"
    );
}
