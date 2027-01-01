//! Canonical portfolio PV and atomic risk failure tests.

use crate::common::*;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_portfolio::valuation::{PortfolioValuationOptions, RequestedMetrics};
use finstack_quant_valuations::instruments::equity::spot::Equity;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::{MetricContext, MetricId};
use finstack_quant_valuations::pricer::{Family, InstrumentType, ModelKey};
use finstack_quant_valuations::results::{FxValuationDetails, ValuationDetails};
use std::any::Any;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct OwnershipCounts {
    calls: AtomicUsize,
    clones: AtomicUsize,
    owners_at_price: AtomicUsize,
    owners_at_seed: AtomicUsize,
}

/// Observe the production pricing lifecycle, including the original Arc count
/// at date resolution and at risk seeding. The standard equity family handles
/// all validation, pricing, applicability, and risk.
#[derive(Clone)]
struct RegisteredProbe {
    share: Equity,
    original: std::sync::Weak<Self>,
    counts: Arc<OwnershipCounts>,
}

impl RegisteredProbe {
    fn shared(share: Equity) -> Arc<Self> {
        Arc::new_cyclic(|original| Self {
            share,
            original: std::sync::Weak::clone(original),
            counts: Arc::default(),
        })
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for RegisteredProbe {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        self.share.notional()
    }
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.share.raw_cashflow_schedule(market, as_of)
    }
}

impl Instrument for RegisteredProbe {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.share.includes_valuation_date_cashflows()
    }
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        self.share.market_dependencies()
    }
    fn id(&self) -> &str {
        self.share.id()
    }
    fn key(&self) -> InstrumentType {
        self.share.key()
    }
    fn as_any(&self) -> &dyn Any {
        self.share.as_any()
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self.share.as_any_mut()
    }
    fn attributes(&self) -> &Attributes {
        self.share.attributes()
    }
    fn attributes_mut(&mut self) -> &mut Attributes {
        self.share.attributes_mut()
    }
    fn clone_box(&self) -> Box<dyn Instrument> {
        self.counts.clones.fetch_add(1, Ordering::SeqCst);
        Box::new(self.clone())
    }
    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.share.validate_invariants()
    }
    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.share.base_value(market, as_of)
    }
    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        self.share.base_value_raw_with_currency(market, as_of)
    }
    fn default_model(&self) -> ModelKey {
        self.share.default_model()
    }
    fn family(&self) -> &'static Family {
        self.share.family()
    }
    fn resolve_pricing_as_of(
        &self,
        market: &MarketContext,
        requested: Date,
    ) -> finstack_quant_core::Result<Date> {
        self.counts.calls.fetch_add(1, Ordering::SeqCst);
        self.counts
            .owners_at_price
            .store(self.original.strong_count(), Ordering::SeqCst);
        self.share.resolve_pricing_as_of(market, requested)
    }
    fn seed_metric_context(
        &self,
        context: &mut MetricContext,
        market: &MarketContext,
        as_of: Date,
    ) {
        self.counts
            .owners_at_seed
            .store(Arc::strong_count(&context.instrument), Ordering::SeqCst);
        self.share.seed_metric_context(context, market, as_of);
    }
}

#[test]
fn native_portfolio_borrows_the_same_instrument_for_signed_lots_and_risk() {
    use finstack_quant_portfolio::valuation::value_portfolio;
    let probe = RegisteredProbe::shared(
        Equity::new("B", "AAPL", Currency::USD, "USD").with_spot_id("AAPL"),
    );
    let mut builder = Portfolio::builder("PF")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("E"));
    for (id, quantity) in [("LONG", 2.0), ("SHORT", -1.0)] {
        builder = builder.position(
            Position::new(
                id,
                "E",
                "B",
                Arc::<RegisteredProbe>::clone(&probe),
                quantity,
                PositionUnit::Units,
            )
            .unwrap(),
        );
    }
    let book = builder.build().unwrap();
    let market = market_with_usd().insert_price(
        "AAPL",
        finstack_quant_core::market_data::scalars::MarketScalar::price(
            Money::new(100.0, Currency::USD).unwrap(),
        ),
    );
    let config = FinstackConfig::default();
    let owners = Arc::strong_count(&probe);
    let counts = &probe.counts;
    for risk in [false, true] {
        let menu = if risk {
            vec![MetricId::Delta]
        } else {
            Vec::new()
        };
        let options = PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::Only(menu),
        };
        let valuation = value_portfolio(&book, &market, &config, &options).unwrap();
        assert_eq!(valuation.total_base_currency.amount(), 100.0);
        let long = valuation.position_values["LONG"]
            .valuation_result
            .as_ref()
            .unwrap();
        let short = valuation.position_values["SHORT"]
            .valuation_result
            .as_ref()
            .unwrap();
        assert!(Arc::ptr_eq(long, short));
        assert_eq!(long.metric(MetricId::Delta), risk.then_some(1.0));
        assert_eq!(counts.calls.load(Ordering::SeqCst), 1 + usize::from(risk));
        assert_eq!(counts.clones.load(Ordering::SeqCst), 0);
        // One request owner for risk, plus a transient owner while the
        // instrument initializes its own metric context. PV borrows only.
        assert_eq!(
            counts.owners_at_price.load(Ordering::SeqCst),
            owners + usize::from(risk)
        );
        assert_eq!(
            counts.owners_at_seed.load(Ordering::SeqCst),
            if risk { owners + 2 } else { 0 }
        );
        assert_eq!(Arc::strong_count(&probe), owners);
    }
}

#[test]
fn standalone_pricing_borrows_for_pv_and_owns_one_copy_only_for_native_risk() {
    let probe = RegisteredProbe::shared(
        Equity::new("B", "AAPL", Currency::USD, "USD").with_spot_id("AAPL"),
    );
    let borrowed: &dyn Instrument = probe.as_ref();
    let market = market_with_usd().insert_price(
        "AAPL",
        finstack_quant_core::market_data::scalars::MarketScalar::price(
            Money::new(100.0, Currency::USD).unwrap(),
        ),
    );
    let options = PricingOptions::default()
        .with_explain(finstack_quant_core::explain::ExplainOpts::enabled());
    let pv = borrowed
        .price_with_metrics(&market, base_date(), &[], options.clone())
        .unwrap();
    assert!(pv.explanation.is_some());
    assert_eq!(probe.counts.clones.load(Ordering::SeqCst), 0);
    let other = RegisteredProbe::shared(
        Equity::new("B", "AAPL", Currency::USD, "USD").with_spot_id("AAPL"),
    );
    for owner in [None, Some(Arc::clone(&other) as Arc<dyn Instrument>)] {
        let mut options = options.clone();
        options.instrument_owner = owner;
        let result = borrowed
            .price_with_metrics(&market, base_date(), &[MetricId::Delta], options)
            .unwrap();
        assert_eq!(result.metric(MetricId::Delta), Some(1.0));
        assert!(result.explanation.is_some());
    }
    assert_eq!(probe.counts.clones.load(Ordering::SeqCst), 2);
    assert_eq!(other.counts.owners_at_seed.load(Ordering::SeqCst), 0);
}

#[test]
fn best_effort_withholds_a_failed_batch_without_repricing_the_base() {
    use finstack_quant_portfolio::valuation::{PortfolioValuation, value_portfolio};
    // The cash equity needs only its $777 quoted spot. Its forward metric
    // requires a discount curve absent from this market.
    let mut equity = crate::test_optimization_fixes::share("CANONICAL_PV", 777.0);
    equity.discount_curve_id = "MISSING-FORWARD-DISCOUNT".into();
    let probe = crate::evaluation_plan::Probe::default();
    let instrument = crate::evaluation_plan::watch(equity, &probe);
    let mut builder = Portfolio::builder("PF")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("E"));
    for (id, quantity) in [("LONG", 2.0), ("SHORT", -1.0)] {
        builder = builder.position(
            Position::new(
                id,
                "E",
                "CANONICAL_PV",
                Arc::clone(&instrument),
                quantity,
                PositionUnit::Units,
            )
            .unwrap(),
        );
    }
    let book = builder.build().unwrap();
    let mut config = FinstackConfig::default();
    config = config.with_output_scale(Currency::USD, 4).unwrap();
    let market = market_with_usd().insert_price(
        "AAPL-FWD_T",
        finstack_quant_core::market_data::scalars::MarketScalar::unitless(0.5).unwrap(),
    );
    let mut options = PortfolioValuationOptions {
        strict_risk: false,
        metrics: RequestedMetrics::Only(vec![
            MetricId::EquityShares,
            MetricId::EquityPricePerShare,
            MetricId::Ytm,
            MetricId::EquityForwardPrice,
        ]),
    };
    let valuation = value_portfolio(&book, &market, &config, &options).unwrap();
    assert_eq!(probe.metric_calls.load(Ordering::SeqCst), 1);
    assert_eq!(probe.pv_only_calls.load(Ordering::SeqCst), 0);
    assert_eq!(probe.base_calls.load(Ordering::SeqCst), 0);
    assert_eq!(valuation.total_base_currency.amount(), 777.0);
    assert_eq!(valuation.degraded_positions.len(), 2);
    let restored: PortfolioValuation =
        serde_json::from_value(serde_json::to_value(&valuation).unwrap()).unwrap();
    for report in [&valuation, &restored] {
        use finstack_quant_core::table::TableColumnData;
        let table = finstack_quant_portfolio::dataframe::positions_to_table(report).unwrap();
        for (name, key) in [
            ("failed_metric", "equity_forward_price"),
            ("risk_error_kind", "not_found"),
        ] {
            assert_eq!(
                table.column(name).unwrap().data,
                TableColumnData::NullableString(vec![Some(key.to_owned()); 2])
            );
        }
        for (name, keys) in [
            (
                "withheld_metrics",
                r#"["equity_shares","equity_price_per_share"]"#,
            ),
            ("inapplicable_metrics", r#"["ytm"]"#),
        ] {
            assert_eq!(
                table.column(name).unwrap().data,
                TableColumnData::String(vec![keys.to_owned(); 2])
            );
        }
        let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(report).unwrap();
        assert_eq!(metrics.degraded_positions, report.degraded_positions);
        assert_eq!(metrics.get_total("equity_shares"), None);
        assert_eq!(metrics.inapplicable_positions[&MetricId::Ytm].len(), 2);
        for (id, value) in [("LONG", 1554.0), ("SHORT", -777.0)] {
            let row = report.get_position_value(id).unwrap();
            assert_eq!(row.value_native.amount(), value);
            assert!(!row.risk_metrics_complete);
            assert!(
                row.risk_error
                    .as_deref()
                    .unwrap()
                    .contains("MISSING-FORWARD-DISCOUNT")
            );
            assert_eq!(row.inapplicable_metrics, [MetricId::Ytm]);
            let result = row.valuation_result.as_ref().unwrap();
            assert!(
                result.meta.get_rounding_applied().is_none(),
                "requested rounding alone does not establish application"
            );
            assert_eq!(result.value.amount(), 777.0);
            assert!(result.provenance.is_some());
            assert!(result.get_measures().is_empty());
            let failure = result.metric_failure.as_ref().unwrap();
            assert_eq!(
                metrics.by_position[id].metric_failure.as_ref(),
                Some(failure)
            );
            assert_eq!(failure.metric_id, Some(MetricId::EquityForwardPrice));
            assert_eq!(failure.cause, finstack_quant_core::ErrorKind::NotFound);
            assert_eq!(
                failure.withheld_metrics,
                [MetricId::EquityShares, MetricId::EquityPricePerShare]
            );
        }
    }
    options.strict_risk = true;
    let error = value_portfolio(&book, &market, &config, &options).unwrap_err();
    assert!(
        error.to_string().contains("LONG")
            && error.to_string().contains("MISSING-FORWARD-DISCOUNT")
    );
    assert_eq!(probe.metric_calls.load(Ordering::SeqCst), 2);
    assert_eq!(probe.base_calls.load(Ordering::SeqCst), 0);
    options.metrics =
        RequestedMetrics::Only(vec![MetricId::EquityShares, MetricId::EquityPricePerShare]);
    let valid = value_portfolio(&book, &market, &config, &options).unwrap();
    let result = valid
        .get_position_value("LONG")
        .unwrap()
        .valuation_result
        .as_ref()
        .unwrap();
    assert_eq!(result.metric(MetricId::EquityShares), Some(1.0));
    assert_eq!(result.metric(MetricId::EquityPricePerShare), Some(777.0));
    assert!(result.metric_failure.is_none() && valid.degraded_positions.is_empty());
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valid).unwrap();
    assert_eq!(
        metrics.by_position["LONG"].metrics[&MetricId::EquityShares],
        1.0
    );
    assert!(metrics.by_position["LONG"].metric_failure.is_none());
}

#[test]
fn canonical_base_failure_aborts_both_policies_with_or_without_risk() {
    let instrument = RegisteredProbe::shared(
        Equity::new("VO", "UNKNOWN", Currency::USD, "USD").with_spot_id("UNPUBLISHED-SPOT"),
    );
    let position = Position::new(
        "P",
        "E",
        "VO",
        Arc::<RegisteredProbe>::clone(&instrument),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let book = Portfolio::builder("PF")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("E"))
        .position(position)
        .build()
        .unwrap();
    for strict_risk in [false, true] {
        for metrics in [RequestedMetrics::Only(vec![]), RequestedMetrics::Standard] {
            let error = finstack_quant_portfolio::valuation::value_portfolio(
                &book,
                &market_with_usd(),
                &FinstackConfig::default(),
                &PortfolioValuationOptions {
                    strict_risk,
                    metrics,
                },
            )
            .expect_err("an alternate mark cannot stand in for a failed canonical PV");
            assert!(error.to_string().contains("UNPUBLISHED-SPOT"));
        }
    }
    assert_eq!(instrument.counts.calls.load(Ordering::SeqCst), 4);
    assert_eq!(instrument.counts.clones.load(Ordering::SeqCst), 0);
    assert_eq!(instrument.counts.owners_at_seed.load(Ordering::SeqCst), 0);
}

#[test]
fn empty_metric_request_preserves_canonical_valuation_result() {
    // Cash-settled EUR/JPY forward. EUR/USD 1.10 and USD/JPY 150 give
    // 165 JPY/EUR. For EUR 50 bought at 150 with flat curves, PV is JPY 750.
    let probe = crate::evaluation_plan::Probe::default();
    let instrument =
        crate::evaluation_plan::watch(eur_forward("CANONICAL_PV", Currency::JPY, 50, 150.), &probe);
    let position = Position::new(
        "P_CANONICAL_PV",
        "E_CANONICAL_PV",
        "CANONICAL_PV",
        instrument,
        1.0,
        PositionUnit::Units,
    )
    .expect("position");
    let portfolio = Portfolio::builder("PF_CANONICAL_PV")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("E_CANONICAL_PV"))
        .position(position)
        .build()
        .expect("portfolio");
    let options = PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(Vec::new()),
    };

    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &test_fx_market().unwrap(),
        &FinstackConfig::default(),
        &options,
    )
    .expect("canonical PV-only valuation");
    assert_eq!(probe.pv_only_calls.load(Ordering::SeqCst), 1);
    assert_eq!(probe.base_calls.load(Ordering::SeqCst), 0);
    assert_eq!(probe.metric_calls.load(Ordering::SeqCst), 0);
    let row = valuation.get_position_value("P_CANONICAL_PV").expect("row");
    assert!(row.inapplicable_metrics.is_empty() && row.risk_metrics_complete);
    let result = row.valuation_result.as_ref().expect("valuation result");
    assert!(result.metric_failure.is_none());

    assert_eq!(result.value, Money::from((750_i64, Currency::JPY)));
    assert!(matches!(
        result.details.as_ref(),
        Some(ValuationDetails::Fx(FxValuationDetails {
            fx_triangulated: Some(true),
        }))
    ));
}

#[test]
fn scenario_pnl_rejects_noncanonical_pv_fallback() {
    let position = Position::new(
        "P_SCENARIO_STRICT",
        "E_SCENARIO_STRICT",
        "SCENARIO_STRICT",
        RegisteredProbe::shared(
            Equity::new("SCENARIO_STRICT", "UNKNOWN", Currency::USD, "USD")
                .with_spot_id("UNPUBLISHED-SPOT"),
        ),
        1.0,
        PositionUnit::Units,
    )
    .expect("position");
    let portfolio = Portfolio::builder("PF_SCENARIO_STRICT")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("E_SCENARIO_STRICT"))
        .position(position)
        .build()
        .expect("portfolio");
    let scenario = finstack_quant_scenarios::ScenarioSpec {
        id: "strict_pv".into(),
        name: None,
        description: None,
        operations: Vec::new(),
        priority: 0,
        resolution_mode: Default::default(),
    };

    let error = finstack_quant_portfolio::scenarios::scenario_pnl(
        &portfolio,
        std::slice::from_ref(&scenario),
        &market_with_usd(),
        &FinstackConfig::default(),
    )
    .expect_err("scenario P&L must not switch to Instrument::value");

    assert!(error.to_string().contains("P_SCENARIO_STRICT"));
}
