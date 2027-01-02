use super::*;
use crate::position::{Position, PositionUnit};
use crate::test_utils::market_with_usd;
use crate::types::Entity;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_scenarios::OperationSpec;
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use std::sync::Arc;
use time::macros::date;

/// Single-position USD portfolio used by the scenario-P&L tests.
fn single_position_portfolio() -> Portfolio {
    let as_of = date!(2024 - 01 - 01);

    let deposit = Deposit::builder()
        .id("DEP_1M".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .start_date(as_of)
        .maturity(date!(2024 - 02 - 01))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("test should succeed");

    let position = Position::new(
        "POS_001",
        "ENTITY_A",
        "DEP_1M",
        Arc::new(deposit),
        1.0,
        PositionUnit::Units,
    )
    .expect("test should succeed");

    Portfolio::builder("TEST")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("test should succeed")
}

#[test]
fn test_apply_scenario_basic() {
    let portfolio = single_position_portfolio();
    let market = market_with_usd();

    let scenario = ScenarioSpec {
        id: "test_scenario".to_string(),
        name: Some("Test Scenario".to_string()),
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD".into(),
            discount_curve_id: None,
            bp: 50.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let mut config = FinstackConfig::default();
    config = config
        .with_output_scale(Currency::USD, 4)
        .expect("valid decimal scale");
    let result = apply_scenario(&portfolio, &scenario, &market, &config, false);
    assert!(result.is_ok());

    let applied = result.expect("test should succeed");
    assert_eq!(applied.report.operations_applied, 1);
    // One year discounted at a continuously compounded 50 bp.
    assert!(
        (applied.market.get_discount("USD").unwrap().df(1.).unwrap() - 0.9950124791926823).abs()
            < 1e-14
    );
    assert!(matches!(applied.portfolio, Cow::Borrowed(_)));
    assert_eq!(
        applied
            .report
            .meta
            .as_ref()
            .map(|meta| meta.get_rounding_applied()),
        Some(None),
        "scenario requests do not establish applied rounding"
    );
}

#[test]
fn scenario_json_batch_admits_only_after_base_and_earlier_stresses() {
    let portfolio = single_position_portfolio();
    let config = FinstackConfig::default();
    let empty = MarketContext::new();
    let invalid = r#"[{"id":"","operations":[]}]"#;
    let run = |json: &str, market: &MarketContext| {
        scenario_pnl_from_json(&portfolio, json, market, &config)
    };
    assert!(run("[]", &empty).expect("no valuation").is_empty());
    let base = run(invalid, &empty).expect_err("base needs USD discount");
    assert!(base.to_string().contains("USD"), "{base}");
    let market = market_with_usd();
    let invalid_id = run(invalid, &market).expect_err("cannot apply a blank scenario");
    assert!(
        invalid_id
            .to_string()
            .contains("Scenario ID cannot be empty")
    );
    let ordered = r#"[{"id":"first","operations":[{"kind":"curve_parallel_bp","curve_kind":"discount","curve_id":"MISSING","bp":50}]},{"id":"","operations":[]}]"#;
    let first = run(ordered, &market).expect_err("first application must fail first");
    assert!(first.to_string().contains("MISSING"), "{first}");
    run(r#"[{"id":"one","id":"two","operations":[]}]"#, &market).expect_err("duplicate ID field");
}

#[test]
fn scenario_batch_rejects_another_runs_report() {
    let scenario = ScenarioSpec::from_json(
        r#"{"id":"rates_up","operations":[{"kind":"curve_parallel_bp","curve_kind":"discount","curve_id":"USD","bp":50.0}]}"#,
    ).expect("rates stress");
    let batch = scenario_pnl(
        &single_position_portfolio(),
        &[scenario],
        &market_with_usd(),
        &FinstackConfig::default(),
    )
    .expect("produce batch");
    assert_eq!(batch[0].report.scenario_id, "rates_up");
    let mut doc = serde_json::to_value(&batch[0]).expect("batch wire");
    doc["scenario_id"] = serde_json::json!("rates_down");
    let err = serde_json::from_value::<ScenarioPnlBatchItem>(doc).expect_err("mixed identities");
    assert!(err.to_string().contains("scenario_id disagrees"));
}

#[test]
fn missing_curve_scenario_error_keeps_not_found_kind() {
    let portfolio = Portfolio::builder("TEST")
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .build()
        .expect("test should succeed");
    let scenario = ScenarioSpec {
        id: "missing_curve".to_string(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "NO-SUCH-CURVE".into(),
            discount_curve_id: None,
            bp: 50.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let err = apply_scenario(
        &portfolio,
        &scenario,
        &market_with_usd(),
        &FinstackConfig::default(),
        false,
    )
    .err()
    .expect("a shock on a missing curve must fail");
    assert!(matches!(err, Error::ScenarioError { .. }), "{err}");
    assert_eq!(err.kind(), ErrorKind::NotFound, "{err}");
    assert_eq!(
        finstack_quant_core::Error::from(err).kind(),
        ErrorKind::NotFound
    );
}

#[test]
fn replace_portfolio_instruments_rejects_length_mismatch() {
    let mut portfolio = single_position_portfolio();
    let err = replace_portfolio_instruments(&mut portfolio, Vec::new())
        .expect_err("mismatched scenario result length must fail");
    assert!(
        matches!(err, Error::ScenarioError { .. }),
        "unexpected error: {err}"
    );
    assert_eq!(err.kind(), ErrorKind::Validation, "{err}");
    let message = err.to_string();
    assert!(
        !message.contains("MO-16"),
        "error message must not leak audit tag: {message}"
    );
    assert!(
        message.contains("returned 0 instruments for 1 portfolio positions"),
        "unexpected message: {message}"
    );
}

/// Build a one-position valuation whose only position value is `amount`.
fn valuation_with(position_id: &str, amount: f64) -> crate::valuation::PortfolioValuation {
    let value = Money::new(amount, Currency::USD).expect("valid money fixture");
    let position_value = crate::valuation::PositionValue {
        position_id: PositionId::from(position_id),
        entity_id: crate::types::EntityId::from("ENTITY_A"),
        value_native: value,
        value_base: value,
        fx_rate: None,
        fx_triangulated: None,
        metric_scale: 1.0,
        risk_metrics_complete: true,
        risk_error: None,
        inapplicable_metrics: Vec::new(),
        metric_bases: Default::default(),
        valuation_result: None,
    };
    let mut position_values = IndexMap::new();
    position_values.insert(PositionId::from(position_id), position_value);

    crate::valuation::PortfolioValuation {
        as_of: date!(2024 - 01 - 01),
        position_values,
        total_base_currency: value,
        by_entity: IndexMap::new(),
        degraded_positions: Vec::new(),
        fx_collapse_policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        provenance: None,
    }
}

#[test]
fn diff_valuations_zero_fills_positions_added_by_the_scenario() {
    let base = valuation_with("POS_OLD", 100.0);
    let stressed = valuation_with("POS_NEW", 30.0);

    let pnl = diff_valuations(&base, &stressed).expect("test should succeed");

    // Added leg contributes its full stressed value; removed leg contributes
    // the negated base value. Stressed-side positions are ordered first.
    let deltas: Vec<(String, f64)> = pnl
        .by_position
        .iter()
        .map(|(id, money)| (id.to_string(), money.amount()))
        .collect();
    assert_eq!(
        deltas,
        vec![
            ("POS_NEW".to_string(), 30.0),
            ("POS_OLD".to_string(), -100.0)
        ]
    );

    // Reconciliation still holds across a composition change.
    assert_eq!(pnl.total.amount(), -70.0);
}

#[test]
fn fx_changes_disable_selective_scenario_reuse() {
    let portfolio = single_position_portfolio();
    let changes = ScenarioChangeManifest {
        market_targets: vec![ScenarioMarketTarget::Fx {
            base: Currency::EUR,
            quote: Currency::USD,
        }],
        ..Default::default()
    };

    assert!(
        selective_invalidation(
            &portfolio,
            &changes,
            &MarketContext::new(),
            &MarketContext::new()
        )
        .is_none(),
        "an FX quote can feed triangulated native-PV crosses, so the full book must reprice"
    );
}

#[test]
fn diff_valuations_rejects_currency_mismatch() {
    let base = valuation_with("POS_001", 100.0);
    let mut stressed = valuation_with("POS_001", 120.0);
    let eur = Money::from((120_i64, Currency::EUR));
    if let Some(pv) = stressed.position_values.get_mut("POS_001") {
        pv.value_base = eur;
    }

    let err = diff_valuations(&base, &stressed)
        .expect_err("cross-currency position deltas must not be silently coerced");
    assert!(matches!(err, Error::Core(_)), "unexpected error: {err}");
}

#[test]
fn attribute_scenario_pnl_restates_dated_record_at_opening_and_rolled_dates() -> Result<()> {
    use finstack_quant_attribution::AttributionMethod;
    use finstack_quant_core::dates::{Date, DayCount, VolatilityClock};
    use finstack_quant_core::market_data::scalars::{
        MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_scenarios::TimeRollMode;
    use finstack_quant_valuations::instruments::equity::variance_swap::VarianceSwap;
    use finstack_quant_valuations::instruments::pricing::variance_observations::{
        VariancePayment, VariancePublication,
    };

    let build_variance_swap =
        |publication: VariancePublication, payment: VariancePayment| -> VarianceSwap {
            let mut swap = VarianceSwap::example().expect("variance swap example");
            swap.start_date = date!(2025 - 01 - 06);
            swap.maturity = date!(2025 - 01 - 08);
            swap.settlement_date = date!(2025 - 01 - 10);
            swap.strike_variance = 0.01;
            swap.trading_days_per_year = 126.0;
            swap.div_yield_id = None;
            swap.close_series_id = Some("SPX-CLOSE".into());
            swap.publication = publication;
            swap.payment = payment;
            swap
        };

    let build_market = |as_of: Date, spot: f64| -> Result<MarketContext> {
        let curve = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F)?;
        let strikes: Vec<f64> = (4..=60)
            .map(|step| 111.0 * 0.05 * f64::from(step))
            .collect();
        let row = vec![0.10; strikes.len()];
        let vol = VolSurface::builder("SPX-VOL")
            .expiry_clock(VolatilityClock::new(
                as_of,
                DayCount::Act365F,
                Default::default(),
            )?)
            .expiries(&[0.001, 1.0, 8.0])
            .secondary_values(&strikes)
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&row)
            .row(&row)
            .row(&row)
            .build()?;
        let closes = ScalarTimeSeries::new(
            "SPX-CLOSE",
            vec![
                (date!(2025 - 01 - 06), 110.0),
                (date!(2025 - 01 - 07), 111.0),
                (date!(2025 - 01 - 08), 112.0),
            ],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )?
        .with_authority(VariancePublication::released(date!(2025 - 01 - 08)).authority())?;
        Ok(MarketContext::new()
            .insert(curve)?
            .insert_price("SPX", MarketScalar::price(Money::new(spot, Currency::USD)?))
            .insert_surface(vol)
            .insert_series(closes))
    };

    let config = FinstackConfig::default();

    // Closed-form realized payoff on 2025-01-10:
    // 1,000,000 * ((126 / 2) * (ln(111/110)^2 + ln(112/111)^2) - 0.01) = 227.2035444257 USD.
    // Subcase A: opening restatement on a same-date +100bp rate shock at 2025-01-08
    // when the stored contract carries a later publication (2025-01-13) and
    // discharged payment (2025-01-10).
    let swap_a = build_variance_swap(
        VariancePublication::released(date!(2025 - 01 - 13)),
        VariancePayment::Discharged {
            date: date!(2025 - 01 - 10),
        },
    );
    let swap_a_id = swap_a.id.to_string();
    let portfolio_a = Portfolio::builder("VAR-A")
        .base_currency(Currency::USD)
        .as_of(date!(2025 - 01 - 08))
        .entity(Entity::new("FUND"))
        .position(Position::new(
            "POS-VAR-A",
            "FUND",
            swap_a_id,
            Arc::new(swap_a),
            1.0,
            PositionUnit::Units,
        )?)
        .build()?;
    let market_a = build_market(date!(2025 - 01 - 08), 112.0)?;
    let shock_rates = ScenarioSpec {
        id: "rates_up_100bp".into(),
        name: None,
        description: None,
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            bp: 100.0,
        }],
    };
    let view_a = attribute_scenario_pnl(
        &portfolio_a,
        &shock_rates,
        &market_a,
        &config,
        &AttributionMethod::Parallel,
    )?;
    // Closed-form PV move: 227.2035444257 * (exp(-0.05*2/365) - exp(-0.04*2/365)) = -0.0124464399 USD.
    let expected_rate_move = -0.012_446_439_9;
    assert!(
        (view_a.market_attribution.rates_curves_pnl.amount() - expected_rate_move).abs() < 1e-6,
        "rates_curves_pnl = {}",
        view_a.market_attribution.rates_curves_pnl
    );
    assert!(
        (view_a.market_attribution.total_pnl.amount() - expected_rate_move).abs() < 1e-6,
        "total_pnl = {}",
        view_a.market_attribution.total_pnl
    );
    assert!(
        view_a
            .market_attribution
            .reconciliation_check(1e-9)
            .is_reconciled
    );

    // The same fixed USD payoff at 5% discounts to 227.141305405694.
    // All portfolio scenario entry points must ignore the later discharge.
    let pv_only = crate::valuation::PortfolioValuationOptions {
        strict_risk: true,
        metrics: crate::valuation::RequestedMetrics::Only(Vec::new()),
    };
    let direct = apply_scenario_and_revalue(
        &portfolio_a,
        &shock_rates,
        &market_a,
        &config,
        Some(&pv_only),
    )?;
    assert!((direct.valuation.total_base_currency.amount() - 227.141305405694).abs() < 1e-6);
    let scenarios = std::slice::from_ref(&shock_rates);
    let encoded = serde_json::to_string(scenarios).expect("serialize rates scenario");
    for batch in [
        scenario_pnl(&portfolio_a, scenarios, &market_a, &config)?,
        scenario_pnl_from_json(&portfolio_a, &encoded, &market_a, &config)?,
    ] {
        assert!((batch[0].pnl.base_value.amount() - 227.1537518455).abs() < 1e-6);
        assert!((batch[0].pnl.total.amount() - expected_rate_move).abs() < 1e-6);
        assert!((batch[0].pnl.by_position["POS-VAR-A"].amount() - expected_rate_move).abs() < 1e-6);
    }

    // Subcase B: closing restatement on a 1D time roll (2025-01-07 -> 2025-01-08)
    // landing on the final observation date when stored publication is 2025-01-07.
    let swap_b = build_variance_swap(
        VariancePublication::released(date!(2025 - 01 - 07)),
        VariancePayment::Unpaid,
    );
    let swap_b_id = swap_b.id.to_string();
    let portfolio_b = Portfolio::builder("VAR-B")
        .base_currency(Currency::USD)
        .as_of(date!(2025 - 01 - 07))
        .entity(Entity::new("FUND"))
        .position(Position::new(
            "POS-VAR-B",
            "FUND",
            swap_b_id,
            Arc::new(swap_b),
            1.0,
            PositionUnit::Units,
        )?)
        .build()?;
    let market_b = build_market(date!(2025 - 01 - 07), 111.0)?;
    let roll_1d = ScenarioSpec {
        id: "roll_1d".into(),
        name: None,
        description: None,
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
        operations: vec![OperationSpec::TimeRollForward {
            period: "1D".into(),
            apply_shocks: true,
            roll_mode: TimeRollMode::CalendarDays,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::ConstantTenor,
                carry: false,
                hazard_rolls: vec![],
            },
        }],
    };
    let view_b = attribute_scenario_pnl(
        &portfolio_b,
        &roll_1d,
        &market_b,
        &config,
        &AttributionMethod::Parallel,
    )?;
    // The simulated January 8 observation stays at the opening 111.
    // The second return is zero. Discounting the USD −4840.330054933227
    // payment for two ACT/365F days at 4% gives the projected mark.
    let expected_rolled_pv = -4_839.269_276_928_502;
    assert!(
        (view_b.revaluation.valuation.total_base_currency.amount() - expected_rolled_pv).abs()
            < 1e-6,
        "rolled PV = {}",
        view_b.revaluation.valuation.total_base_currency
    );
    assert!(
        view_b
            .market_attribution
            .reconciliation_check(1e-9)
            .is_reconciled
    );
    let simulated = view_b.market_attribution.by_position["POS-VAR-B"]
        .pv_t1
        .expect("projected January 8 mark");
    assert!((simulated.amount() - expected_rolled_pv).abs() < 1e-6);

    // On the actual January 8 market the published close is 112.
    // Retain the original historical PV and reconciliation controls.
    // 227.2035444257 * exp(-0.04*2/365) = 227.1537518455 USD.
    let historical = crate::attribution::attribute_portfolio_pnl(
        &portfolio_b,
        &market_b,
        &market_a,
        date!(2025 - 01 - 07),
        date!(2025 - 01 - 08),
        &config,
        AttributionMethod::Parallel,
    )?;
    let recorded = historical.by_position["POS-VAR-B"]
        .pv_t1
        .expect("recorded January 8 mark");
    assert!((recorded.amount() - 227.153_751_845_5).abs() < 1e-6);
    assert!(historical.reconciliation_check(1e-9).is_reconciled);
    Ok(())
}

#[test]
fn elected_carry_sizes_both_marks_and_the_draw_once_per_holding() -> Result<()> {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_scenarios::{
        CarryStatus, RollFixings, RollVolatility, TimeRollMode, TimeRollPolicy,
    };

    let as_of = date!(2024 - 01 - 02);
    let mut deposit = Deposit::example()?;
    deposit.start_date = date!(2024 - 01 - 04);
    deposit.maturity = date!(2024 - 04 - 04);
    let instrument: Arc<dyn Instrument> = Arc::new(deposit);
    let long = Position::new(
        "LONG",
        "ENTITY",
        "DEP-USD-6M",
        Arc::clone(&instrument),
        2.,
        PositionUnit::Units,
    )?;
    let short = Position::new(
        "SHORT",
        "ENTITY",
        "DEP-USD-6M",
        instrument,
        -50.,
        PositionUnit::Percentage,
    )?;
    let portfolio = Portfolio::builder("DEPOSITS")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY"))
        .position(long)
        .position(short)
        .build()?;
    let market = MarketContext::new().insert(
        DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0., 1.), (1., 0.96)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()?,
    )?;
    let scenario = ScenarioSpec {
        id: "WEEK".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1W".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::CalendarDays,
            policy: TimeRollPolicy {
                fixings: RollFixings::Project,
                volatility: RollVolatility::ConstantTenor,
                carry: true,
                hazard_rolls: vec![],
            },
        }],
        priority: 0,
        template_lineage: vec![],
        resolution_mode: Default::default(),
    };
    let result = apply_scenario_and_revalue(
        &portfolio,
        &scenario,
        &market,
        &FinstackConfig::default(),
        None,
    )?;
    let report = result.report.time_roll.expect("roll");
    let rows = report.coverage.rows;
    assert_eq!(report.coverage.status, CarryStatus::Complete);
    assert_eq!(report.coverage.successful, 2);
    assert_eq!(rows[0].position.as_ref().unwrap().position_id, "LONG");
    assert_eq!(rows[1].position.as_ref().unwrap().position_id, "SHORT");
    // 4.5% ACT/360 on USD 100k for 91 days pays 101137.50. Independently
    // computed with Decimal D(n)=0.96^(n/365). Embedded marks:
    // 101137.50 D(93) - 100000 D(2), then 101137.50 D(86).
    // 1e-8 USD covers float discounting and cancellation of six-figure marks.
    assert!((rows[0].opening.unwrap().amount() - 226.72831116778593).abs() < 1e-8);
    assert!((rows[1].closing.unwrap().amount() + 50084.6945603049).abs() < 1e-8);
    assert_eq!(
        rows[0].cash[&Currency::USD],
        Money::from((-200000_i64, Currency::USD))
    );
    assert_eq!(
        rows[1].cash[&Currency::USD],
        Money::from((50000_i64, Currency::USD))
    );
    assert!((rows[0].carry[&Currency::USD].amount() - 112.04993005183884).abs() < 1e-8);
    assert!((rows[1].carry[&Currency::USD].amount() + 28.01248251295971).abs() < 1e-8);
    assert!((report.total_carry[&Currency::USD].amount() - 84.03744753887913).abs() < 1e-8);
    // Same independent discount law with 86 days remaining, signed units 2 and -0.5.
    assert_eq!(result.valuation.as_of, date!(2024 - 01 - 09));
    let long = result.valuation.get_position_value("LONG").expect("long");
    let short = result.valuation.get_position_value("SHORT").expect("short");
    assert!((long.value_native.amount() - 200338.77824121964).abs() < 1e-8);
    assert!((short.value_native.amount() + 50084.6945603049).abs() < 1e-8);
    assert!((result.valuation.total_base_currency.amount() - 150254.08368091471).abs() < 1e-8);
    Ok(())
}

#[test]
fn shared_scenario_position_sizing_keeps_the_first_integer_past_binary64_precision() -> Result<()> {
    // PORTFOLIO-EXECUTION-001. USD 2^53+1 times one unit is exactly
    // 9007199254740993, losing USD 1 if converted to binary64.
    let position = single_position_portfolio();
    let pv = Money::from_decimal_str("9007199254740993", Currency::USD)?;
    assert_eq!(position.positions()[0].scale_value(pv)?, pv);
    Ok(())
}

#[test]
fn scenario_batch_preserves_a_true_nav_rounding_difference() -> Result<()> {
    use finstack_quant_valuations::instruments::equity::spot::Equity;

    let cash = Equity::new("LARGE", "LARGE", Currency::USD, 1.0, "USD").with_quoted_spot(1e28);
    let share = Equity::new("SMALL", "SMALL", Currency::USD, 1.0, "USD").with_spot_id("SMALL");
    let mut market = MarketContext::new();
    market.insert_equity_quote("SMALL", 0.001, Currency::USD)?;
    let book = Portfolio::builder("ROUNDING")
        .base_currency(Currency::USD)
        .as_of(date!(2025 - 01 - 02))
        .entity(Entity::new("FUND"))
        .position(Position::new(
            "2",
            "FUND",
            "LARGE",
            Arc::new(cash),
            1.0,
            PositionUnit::Units,
        )?)
        .position(Position::new(
            "10",
            "FUND",
            "SMALL",
            Arc::new(share),
            1.0,
            PositionUnit::Units,
        )?)
        .build()?;
    let scenario = ScenarioSpec::from_json(
        r#"{"id":"double","operations":[{"kind":"equity_price_pct","ids":["SMALL"],"pct":100.0}]}"#,
    )
    .expect("double the small holding");
    let batch = scenario_pnl(&book, &[scenario], &market, &FinstackConfig::default())?;
    let item = &batch[0];
    // PORTFOLIO-EXECUTION-014 §5: a change from USD .001 to .002
    // beside 10^28 USD cannot affect either checked Money NAV. The
    // smaller holding and the arithmetic difference remain reportable.
    let large = Money::from_decimal_str("10000000000000000000000000000", Currency::USD)?;
    let milli = Money::from_decimal_str("0.001", Currency::USD)?;
    let difference = Money::from_decimal_str("-0.001", Currency::USD)?;
    assert_eq!(item.pnl.base_value, large);
    assert_eq!(item.reconciliation.stressed_value, large);
    assert_eq!(item.pnl.total, Money::zero(Currency::USD));
    assert_eq!(item.pnl.by_position["10"], milli);
    assert_eq!(item.pnl.by_position["2"], Money::zero(Currency::USD));
    assert_eq!(item.reconciliation.holding_subtotal, milli);
    assert_eq!(item.reconciliation.difference, difference);

    let doc = serde_json::to_value(item).expect("serialize checked batch");
    let restored: ScenarioPnlBatchItem =
        serde_json::from_value(doc.clone()).expect("valid difference");
    assert_eq!(restored.reconciliation.difference, difference);
    assert_eq!(
        restored
            .pnl
            .by_position
            .keys()
            .map(PositionId::as_str)
            .collect::<Vec<_>>(),
        ["2", "10"]
    );
    let mut bad = doc;
    bad["reconciliation"]["difference"]["amount"] = serde_json::json!("0");
    serde_json::from_value::<ScenarioPnlBatchItem>(bad).expect_err("difference is required");
    Ok(())
}

#[test]
fn scenario_batch_validates_signed_endpoints_before_historical_projection() -> Result<()> {
    use finstack_quant_factor::risk::PositionRiskSource;
    use finstack_quant_valuations::instruments::equity::spot::Equity;

    let stock = Arc::new(Equity::new("XYZ", "XYZ", Currency::USD, 1.0, "USD").with_spot_id("XYZ"));
    let mut market = MarketContext::new();
    market.insert_equity_quote("XYZ", 100.0, Currency::USD)?;
    let book = Portfolio::builder("PAIRED")
        .base_currency(Currency::USD)
        .as_of(date!(2025 - 01 - 02))
        .entity(Entity::new("FUND"))
        .position(Position::new(
            "10",
            "FUND",
            "XYZ",
            Arc::<Equity>::clone(&stock),
            1.0,
            PositionUnit::Units,
        )?)
        .position(Position::new(
            "2",
            "FUND",
            "XYZ",
            stock,
            -100.0,
            PositionUnit::Percentage,
        )?)
        .build()?;
    let scenario = ScenarioSpec::from_json(
        r#"{"id":"up","operations":[{"kind":"equity_price_pct","ids":["XYZ"],"pct":25.0}]}"#,
    )
    .expect("quarter gain");
    let batch = scenario_pnl(&book, &[scenario], &market, &FinstackConfig::default())?;
    let item = &batch[0];
    // A share moves from USD 100 to 125. Equal long and short positions
    // have zero net exposure. Dollar P&L exists, a NAV return does not.
    assert_eq!(
        item.pnl.by_position["10"],
        Money::from((25_i64, Currency::USD))
    );
    assert_eq!(
        item.pnl.by_position["2"],
        Money::from((-25_i64, Currency::USD))
    );
    assert_eq!(item.pnl.base_value, Money::zero(Currency::USD));
    assert_eq!(item.pnl.total, Money::zero(Currency::USD));
    assert!(item.pnl.total_return().is_err());
    let doc = serde_json::to_value(item).expect("serialize signed holdings");
    let restored: ScenarioPnlBatchItem =
        serde_json::from_value(doc.clone()).expect("balanced book");
    assert_eq!(
        restored
            .pnl
            .by_position
            .keys()
            .map(PositionId::as_str)
            .collect::<Vec<_>>(),
        ["10", "2"]
    );
    let ids = [PositionId::new("2"), PositionId::new("10")];
    let PositionRiskSource::Historical { pnls, .. } = historical_risk_source(&[restored], &ids)?
    else {
        panic!("expected historical P&L");
    };
    assert_eq!(pnls, [vec![-25.0], vec![25.0]]);
    assert!(historical_risk_source(&batch, &[PositionId::new("2"), PositionId::new("2")]).is_err());

    for (path, replacement) in [
        ("/pnl/total/currency", "EUR"),
        ("/pnl/base_value/currency", "EUR"),
        ("/pnl/by_position/10/currency", "EUR"),
        ("/pnl/total/amount", "1"),
        ("/pnl/base_value/amount", "1"),
        ("/pnl/by_position/2/amount", "25"),
        ("/reconciliation/stressed_value/amount", "1"),
        ("/reconciliation/holding_subtotal/amount", "1"),
        ("/reconciliation/holdings/1/scale", "1"),
        ("/reconciliation/holdings/1/position_id", "10"),
        (
            "/reconciliation/holdings/0/opening/unit_value/amount",
            "101",
        ),
        (
            "/reconciliation/holdings/0/stressed/value_native/amount",
            "126",
        ),
        (
            "/reconciliation/holdings/0/stressed/value_base/amount",
            "126",
        ),
        ("/reconciliation/stressed_date", "2025-01-03"),
    ] {
        let mut bad = doc.clone();
        *bad.pointer_mut(path).expect("live field") = serde_json::json!(replacement);
        assert!(
            serde_json::from_value::<ScenarioPnlBatchItem>(bad).is_err(),
            "{path}"
        );
    }
    // The same net headline cannot establish a shared opening book.
    // Revalue the actual two holdings at another opening spot.
    let mut other_market = MarketContext::new();
    other_market.insert_equity_quote("XYZ", 120.0, Currency::USD)?;
    let other_scenario = ScenarioSpec::from_json(
        r#"{"id":"down","operations":[{"kind":"equity_price_pct","ids":["XYZ"],"pct":-25.0}]}"#,
    )
    .expect("quarter loss");
    let other = scenario_pnl(
        &book,
        &[other_scenario],
        &other_market,
        &FinstackConfig::default(),
    )?;
    assert_eq!(
        other[0].pnl.by_position["10"],
        Money::from((-30_i64, Currency::USD))
    );
    assert_eq!(
        other[0].pnl.by_position["2"],
        Money::from((30_i64, Currency::USD))
    );
    assert!(historical_risk_source(&[item.clone(), other[0].clone()], &ids).is_err());

    // Opposite edits still sum to the headline. The endpoint marks rule
    // them out even when the request uses only one of the two positions.
    let mut tampered = item.clone();
    tampered.pnl.by_position["10"] = Money::from((24_i64, Currency::USD));
    tampered.pnl.by_position["2"] = Money::from((-24_i64, Currency::USD));
    assert!(historical_risk_source(&[tampered], &ids[..1]).is_err());
    Ok(())
}
