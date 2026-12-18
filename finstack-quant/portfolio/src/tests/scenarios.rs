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
    config
        .rounding
        .output_scale
        .set_scale(Currency::USD, 4)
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
            .map(|meta| meta.rounding.output_scale(Currency::USD)),
        Some(4),
        "scenario provenance must use the caller's active configuration"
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
fn mo16_replace_portfolio_instruments_rejects_length_mismatch() {
    let mut portfolio = single_position_portfolio();
    let err = replace_portfolio_instruments(&mut portfolio, Vec::new())
        .expect_err("MO-16: mismatched scenario result length must fail");
    assert!(
        matches!(err, Error::ScenarioError { .. }),
        "unexpected error: {err}"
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
