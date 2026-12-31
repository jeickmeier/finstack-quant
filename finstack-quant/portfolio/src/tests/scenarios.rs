use super::*;
use crate::position::{Position, PositionUnit};
use crate::test_utils::market_with_usd;
use crate::types::Entity;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_scenarios::OperationSpec;
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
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
        resolution_mode: Default::default(),
    };

    let mut config = FinstackConfig::default();
    config = config
        .with_output_scale(Currency::USD, 4)
        .expect("valid decimal scale");
    let result = apply_scenario(&portfolio, &scenario, &market, &config, None);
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
        resolution_mode: Default::default(),
    };

    let err = apply_scenario(
        &portfolio,
        &scenario,
        &market_with_usd(),
        &FinstackConfig::default(),
        None,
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
        resolution_mode: Default::default(),
        operations: vec![OperationSpec::TimeRollForward {
            period: "1D".into(),
            apply_shocks: true,
            roll_mode: TimeRollMode::CalendarDays,
        }],
    };
    let view_b = attribute_scenario_pnl(
        &portfolio_b,
        &roll_1d,
        &market_b,
        &config,
        &AttributionMethod::Parallel,
    )?;
    // Closed-form PV on 2025-01-08: 227.2035444257 * exp(-0.04*2/365) = 227.1537518455 USD.
    let expected_rolled_pv = 227.153_751_845_5;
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
    Ok(())
}
