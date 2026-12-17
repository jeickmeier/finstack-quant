//! Integration scenarios tests for portfolio.

use crate::common::*;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::scenarios::{
    ScenarioPnl, ScenarioPnlBatchItem, apply_scenario_and_revalue, scenario_pnl,
};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_scenarios::{CurveKind, OperationSpec, ScenarioSpec};
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use finstack_quant_valuations::instruments::{Instrument, MarketDependencies, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::InstrumentType;
use finstack_quant_valuations::results::ValuationResult;
use std::any::Any;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use time::Duration;
use time::macros::date;

/// The one result of `scenario_pnl` for a single scenario.
fn one_scenario_pnl(
    portfolio: &finstack_quant_portfolio::Portfolio,
    scenario: &finstack_quant_scenarios::ScenarioSpec,
    market: &MarketContext,
    config: &FinstackConfig,
) -> finstack_quant_portfolio::Result<ScenarioPnlBatchItem> {
    Ok(scenario_pnl(portfolio, std::slice::from_ref(scenario), market, config)?.remove(0))
}

#[test]
fn apply_scenario_and_revalue_succeeds() {
    let as_of = base_date();
    let end_date = as_of + Duration::days(30);

    let dep = Deposit::builder()
        .id("D".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(end_date)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .build()
        .unwrap();

    let pos = Position::new("P", "E", "D", Arc::new(dep), 1.0, PositionUnit::Units).unwrap();
    let portfolio = Portfolio::builder("PF")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(pos)
        .build()
        .unwrap();

    let market = market_with_usd();
    let config = FinstackConfig::default();

    // Get base valuation first
    let base_valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &config,
        &Default::default(),
    )
    .unwrap();

    let scenario = ScenarioSpec {
        id: "s".to_string(),
        name: Some("s".to_string()),
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD".into(),
            discount_curve_id: None,
            bp: 10.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let finstack_quant_portfolio::scenarios::ScenarioRevalueView {
        valuation: shocked_valuation,
        report,
    } = apply_scenario_and_revalue(&portfolio, &scenario, &market, &config, None).unwrap();
    assert!(report.operations_applied > 0);

    // Verify the shocked valuation differs from base
    // +10bp shift should change deposit value slightly
    let base_total = base_valuation.total_base_currency.amount();
    let shocked_total = shocked_valuation.total_base_currency.amount();

    // Hand value. The deposit repays 1M · (1 + 4.5% · 30/360) = 1,003,750 in
    // 30 days; t = 30/365 on the curve's act/365F clock. The curve is flat at
    // DF = 1, and +10bp multiplies DF(t) by exp(−0.001 t), so the P&L is
    // 1,003,750 · (exp(−0.001 · 30/365) − 1) ≈ −82.495 USD: a loss, since a
    // long deposit loses value when rates rise.
    let t = 30.0 / 365.0;
    let expected = 1_003_750.0 * ((-0.001_f64 * t).exp() - 1.0);
    let pnl = shocked_total - base_total;
    assert!(
        (pnl - expected).abs() < 1e-6,
        "+10bp P&L {pnl} vs hand {expected} (base={base_total}, shocked={shocked_total})"
    );
}

/// End-to-end scenario P&L across a two-entity book: the drill-down must foot
/// to the headline, and the headline must agree with an independently computed
/// stressed-minus-base total.
#[test]
fn scenario_pnl_reconciles_end_to_end() {
    let as_of = base_date();

    let build_deposit = |id: &str, notional: f64, days: i64| {
        Deposit::builder()
            .id(id.into())
            .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
            .start_date(as_of)
            .maturity(as_of + Duration::days(days))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .fixed_rate_opt(Some(
                rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
            ))
            .build()
            .unwrap()
    };

    let pos_a = Position::new(
        "P_A",
        "E_A",
        "D_A",
        Arc::new(build_deposit("D_A", 1_000_000.0, 30)),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let pos_b = Position::new(
        "P_B",
        "E_B",
        "D_B",
        Arc::new(build_deposit("D_B", 2_500_000.0, 180)),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("PF")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E_A"))
        .entity(Entity::new("E_B"))
        .position(pos_a)
        .position(pos_b)
        .build()
        .unwrap();

    let market = market_with_usd();
    let config = FinstackConfig::default();

    let scenario = ScenarioSpec {
        id: "pnl".to_string(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD".into(),
            discount_curve_id: None,
            bp: 100.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let ScenarioPnlBatchItem { pnl, report, .. } =
        one_scenario_pnl(&portfolio, &scenario, &market, &config).unwrap();

    assert!(report.operations_applied > 0);
    assert_eq!(pnl.by_position.len(), 2);
    assert_eq!(pnl.total.currency(), Currency::USD);

    // The drill-down foots to the headline.
    let drilldown: f64 = pnl.by_position.values().map(|m| m.amount()).sum();
    assert!(
        (drilldown - pnl.total.amount()).abs() < 1e-6,
        "drill-down {drilldown} must foot to total {}",
        pnl.total.amount()
    );

    // The headline agrees with an independently computed stressed-minus-base.
    let base = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &config,
        &Default::default(),
    )
    .unwrap();
    let finstack_quant_portfolio::scenarios::ScenarioRevalueView {
        valuation: stressed,
        report: _,
    } = apply_scenario_and_revalue(&portfolio, &scenario, &market, &config, None).unwrap();
    let expected = stressed.total_base_currency.amount() - base.total_base_currency.amount();
    assert!(
        (pnl.total.amount() - expected).abs() < 1e-6,
        "total {} must equal stressed-minus-base {expected}",
        pnl.total.amount()
    );

    // A 100bp shock on a real book must move something.
    assert!(pnl.total.amount().abs() > 0.01);
}

/// A scenario with no operations must produce exactly zero P&L in every
/// position and in the total — the deterministic-baseline check.
#[test]
fn scenario_pnl_no_op_scenario_is_flat() {
    let as_of = base_date();

    let dep = Deposit::builder()
        .id("D".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(as_of + Duration::days(90))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .build()
        .unwrap();

    let pos = Position::new("P", "E", "D", Arc::new(dep), 1.0, PositionUnit::Units).unwrap();
    let portfolio = Portfolio::builder("PF")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(pos)
        .build()
        .unwrap();

    let scenario = ScenarioSpec {
        id: "noop".to_string(),
        name: None,
        description: None,
        operations: vec![],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let ScenarioPnlBatchItem {
        pnl,
        report: _report,
        ..
    } = one_scenario_pnl(
        &portfolio,
        &scenario,
        &market_with_usd(),
        &FinstackConfig::default(),
    )
    .unwrap();

    assert_eq!(pnl.total.amount(), 0.0);
    for (position_id, delta) in &pnl.by_position {
        assert_eq!(delta.amount(), 0.0, "position '{position_id}' must be flat");
    }

    let shock = ScenarioSpec {
        id: "shock".to_string(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD".into(),
            discount_curve_id: None,
            bp: 25.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };
    let market = market_with_usd();
    let config = FinstackConfig::default();
    let batch = scenario_pnl(&portfolio, &[scenario, shock.clone()], &market, &config)
        .expect("scenario batch");
    let ScenarioPnlBatchItem {
        pnl: standalone, ..
    } = one_scenario_pnl(&portfolio, &shock, &market, &config).expect("standalone scenario");

    assert_eq!(
        batch
            .iter()
            .map(|item| item.scenario_id.as_str())
            .collect::<Vec<_>>(),
        vec!["noop", "shock"],
    );
    assert_eq!(batch[0].pnl.total.amount(), 0.0);
    assert!(
        (batch[1].pnl.total.amount() - standalone.total.amount()).abs() < 1e-10,
        "batched and standalone P&L must match"
    );
}

#[derive(Clone)]
struct ScenarioFailureInstrument {
    attributes: Attributes,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    ScenarioFailureInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl ScenarioFailureInstrument {
    fn checked_value(&self, market: &MarketContext) -> finstack_quant_core::Result<Money> {
        let price = market.get_price("SCENARIO_FAILURE_FLAG")?;
        let flag = price
            .get_unitless()
            .or_else(|| price.get_price().map(|value| value.amount()))
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("unsupported scalar".to_string())
            })?;
        if flag <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "earlier scenario valuation failure".to_string(),
            ));
        }
        Ok(Money::new(flag, Currency::USD).expect("valid money fixture"))
    }
}

impl Instrument for ScenarioFailureInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn id(&self) -> &str {
        "SCENARIO_FAILURE_INSTRUMENT"
    }

    fn key(&self) -> InstrumentType {
        InstrumentType::Basket
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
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
        _as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.checked_value(market)
    }

    fn price_with_metrics(
        &self,
        market: &MarketContext,
        as_of: Date,
        _metrics: &[MetricId],
        options: PricingOptions,
    ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError> {
        let config = options.config.as_deref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "scenario test expected the executor request config".to_string(),
            )
        })?;
        Ok(ValuationResult::stamped_with_meta(
            self.id(),
            as_of,
            self.checked_value(market)?,
            finstack_quant_core::config::results_meta(config),
        ))
    }

    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        let mut dependencies = MarketDependencies::new();
        dependencies.add_market_scalar_id("SCENARIO_FAILURE_FLAG");
        Ok(dependencies)
    }
}

#[test]
fn scenario_batch_reports_earliest_error_across_application_and_valuation_phases() {
    let portfolio = Portfolio::builder("ERROR_ORDER_PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("ENTITY"))
        .position(
            Position::new(
                "ERROR_ORDER_POSITION",
                "ENTITY",
                "SCENARIO_FAILURE_INSTRUMENT",
                Arc::new(ScenarioFailureInstrument {
                    attributes: Attributes::new(),
                }),
                1.0,
                PositionUnit::Units,
            )
            .expect("valid error-order position"),
        )
        .build()
        .expect("valid error-order portfolio");
    let market = market_with_usd().insert_price(
        "SCENARIO_FAILURE_FLAG",
        MarketScalar::unitless(1.0).expect("valid scalar"),
    );
    let scenarios = vec![
        ScenarioSpec {
            id: "earlier_valuation_error".to_string(),
            name: None,
            description: None,
            operations: vec![OperationSpec::EquityPricePct {
                ids: vec!["SCENARIO_FAILURE_FLAG".to_string()],
                pct: -100.0,
            }],
            priority: 0,
            resolution_mode: Default::default(),
        },
        ScenarioSpec {
            id: "later_application_error".to_string(),
            name: None,
            description: None,
            operations: vec![OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "MISSING_CURVE".into(),
                discount_curve_id: None,
                bp: 10.0,
            }],
            priority: 0,
            resolution_mode: Default::default(),
        },
    ];

    for _ in 0..8 {
        let error = scenario_pnl(&portfolio, &scenarios, &market, &FinstackConfig::default())
            .expect_err("both scenarios are configured to fail");
        let message = error.to_string();
        assert!(
            message.contains("earlier scenario valuation failure"),
            "the first logical scenario error must win across phases: {message}"
        );
        assert!(
            !message.contains("MISSING_CURVE"),
            "a later application error must not mask an earlier valuation error: {message}"
        );
    }
}

#[test]
fn linked_overnight_pnl_matches_independent_revaluation_and_preserves_clean_cash() {
    use finstack_quant_portfolio::valuation::{
        PortfolioValuationOptions, RequestedMetrics, value_portfolio,
    };
    let crate::linked::LinkedBook {
        portfolio,
        opening,
        bumped,
        ..
    } = crate::linked::fixture();
    let cfg = FinstackConfig::default();
    let options = PortfolioValuationOptions {
        metrics: RequestedMetrics::Only(vec![]),
        strict_risk: true,
    };
    let prior = value_portfolio(&portfolio, &opening, &cfg, &options).expect("opening");
    let fresh = value_portfolio(&portfolio, &bumped, &cfg, &options).expect("independent shock");
    let scenario = ScenarioSpec {
        id: "OIS-UP".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            bp: 10.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };
    let item = one_scenario_pnl(&portfolio, &scenario, &opening, &cfg).expect("scenario");
    assert_eq!(item.scenario_id, "OIS-UP");
    assert_eq!(
        item.pnl.total,
        fresh
            .total_base_currency
            .checked_sub(prior.total_base_currency)
            .expect("difference")
    );
    assert!((item.pnl.total.amount() - 45_473.487_730).abs() < 1e-6);
    assert_eq!(
        item.pnl.by_position["P"],
        fresh.position_values["P"]
            .value_base
            .checked_sub(prior.position_values["P"].value_base)
            .expect("swap difference")
    );
    assert_eq!(
        item.pnl.by_position["CASH"],
        Money::from((0_i64, Currency::USD))
    );
    assert!(item.pnl.by_position.keys().eq(prior.position_values.keys()));
}

#[derive(Clone)]
struct CountingPvInstrument {
    id: String,
    calls: Arc<AtomicUsize>,
    attributes: Attributes,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    CountingPvInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for CountingPvInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    /// Test mock: reads no market data.
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        Ok(finstack_quant_valuations::instruments::MarketDependencies::new())
    }

    fn id(&self) -> &str {
        &self.id
    }

    fn key(&self) -> InstrumentType {
        InstrumentType::Basket
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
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
        _market: &MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Money> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(Money::from((100_i64, Currency::USD)))
    }

    fn price_with_metrics(
        &self,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        metrics: &[finstack_quant_valuations::metrics::MetricId],
        _options: finstack_quant_valuations::instruments::PricingOptions,
    ) -> std::result::Result<
        finstack_quant_valuations::results::ValuationResult,
        finstack_quant_valuations::pricer::PricingError,
    > {
        assert!(metrics.is_empty(), "counting fixture is PV-only");
        Ok(
            finstack_quant_valuations::results::ValuationResult::stamped(
                self.id(),
                as_of,
                self.base_value(market, as_of)?,
            ),
        )
    }
}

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

fn scenario_with(operations: Vec<OperationSpec>) -> ScenarioSpec {
    ScenarioSpec {
        id: "pnl_scenario".to_string(),
        name: None,
        description: None,
        operations,
        priority: 0,
        resolution_mode: Default::default(),
    }
}

#[test]
fn no_op_preserves_pv_and_has_zero_scenario_pnl() {
    let portfolio = single_position_portfolio();
    let market = market_with_usd();
    let config = FinstackConfig::default();
    let scenario = scenario_with(Vec::new());

    let base = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &config,
        &Default::default(),
    )
    .expect("base valuation");
    let direct = apply_scenario_and_revalue(&portfolio, &scenario, &market, &config, None)
        .expect("no-op revaluation");
    assert_eq!(direct.report.operations_applied, 0);
    assert_eq!(
        direct.valuation.total_base_currency,
        base.total_base_currency
    );
    assert_eq!(direct.valuation.position_values.len(), 1);
    assert_eq!(
        direct.valuation.position_values["POS_001"].value_base,
        base.position_values["POS_001"].value_base
    );

    let item = one_scenario_pnl(&portfolio, &scenario, &market, &config).expect("no-op P&L");
    assert_eq!(item.report.operations_applied, 0);
    assert_eq!(item.pnl.total, Money::zero(Currency::USD));
    assert_eq!(item.pnl.by_position.len(), 1);
    assert_eq!(item.pnl.by_position["POS_001"], Money::zero(Currency::USD));
}

#[test]
fn scenario_batch_values_the_base_once_and_reuses_no_op_children() {
    let calls = Arc::new(AtomicUsize::new(0));
    let instrument = CountingPvInstrument {
        id: "COUNTING_PV".to_string(),
        calls: Arc::clone(&calls),
        attributes: Attributes::new(),
    };
    let position = Position::new(
        "POS_COUNT",
        "ENTITY_A",
        "COUNTING_PV",
        Arc::new(instrument),
        1.0,
        PositionUnit::Units,
    )
    .expect("counting position");
    let portfolio = Portfolio::builder("COUNTING_SCENARIO_BATCH")
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("counting portfolio");
    let scenarios: Vec<ScenarioSpec> = (0..10)
        .map(|index| ScenarioSpec {
            id: format!("NO_OP_{index}"),
            name: None,
            description: None,
            operations: Vec::new(),
            priority: 0,
            resolution_mode: Default::default(),
        })
        .collect();

    let results = scenario_pnl(
        &portfolio,
        &scenarios,
        &market_with_usd(),
        &FinstackConfig::default(),
    )
    .expect("no-op batch");

    assert_eq!(results.len(), scenarios.len());
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "the shared base should be the only PV call for no-op children"
    );
    assert!(results.iter().all(|item| item.pnl.total.amount() == 0.0));
}

#[test]
fn scenario_pnl_by_position_reconciles_to_total() {
    let portfolio = single_position_portfolio();
    let market = market_with_usd();
    let config = FinstackConfig::default();

    let scenario = scenario_with(vec![OperationSpec::CurveParallelBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD".into(),
        discount_curve_id: None,
        bp: 50.0,
    }]);

    let ScenarioPnlBatchItem { pnl, report, .. } =
        one_scenario_pnl(&portfolio, &scenario, &market, &config).expect("test should succeed");

    assert!(report.operations_applied > 0);

    let drilldown = pnl
        .by_position
        .values()
        .try_fold(Money::from((0_i64, Currency::USD)), |acc, delta| {
            acc.checked_add(*delta)
        })
        .expect("all deltas share the base currency");

    assert!(
        (drilldown.amount() - pnl.total.amount()).abs() < 1e-6,
        "drill-down {} must foot to total {}",
        drilldown.amount(),
        pnl.total.amount()
    );
}

#[test]
fn scenario_pnl_serializes_for_binding_surfaces() {
    let portfolio = single_position_portfolio();
    let market = market_with_usd();

    let view = one_scenario_pnl(
        &portfolio,
        &scenario_with(vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD".into(),
            discount_curve_id: None,
            bp: 25.0,
        }]),
        &market,
        &FinstackConfig::default(),
    )
    .expect("test should succeed");

    let json = serde_json::to_string(&view).expect("view must serialize");
    assert!(json.contains("\"pnl\""), "missing pnl key: {json}");
    assert!(json.contains("\"report\""), "missing report key: {json}");
    assert!(
        json.contains("\"by_position\""),
        "missing by_position key: {json}"
    );

    // The ladder round-trips so Python/WASM callers can rehydrate it.
    let reparsed: ScenarioPnl =
        serde_json::from_str(&serde_json::to_string(&view.pnl).expect("pnl serializes"))
            .expect("pnl round-trips");
    assert_eq!(reparsed.by_position.len(), view.pnl.by_position.len());
    assert_eq!(reparsed.total.amount(), view.pnl.total.amount());
}
