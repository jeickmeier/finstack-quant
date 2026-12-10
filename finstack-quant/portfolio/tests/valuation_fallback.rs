//! Canonical portfolio PV and atomic risk failure tests.

use crate::common::*;
use finstack_quant_core::Error;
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
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::{
    MetricCalculator, MetricContext, MetricId, MetricRegistry,
};
use finstack_quant_valuations::pricer::{
    Family, InstrumentType, ModelKey, Pricer, PricerKey, PricerRegistry, PricingError, expect_inst,
};
use finstack_quant_valuations::results::{FxValuationDetails, ValuationDetails, ValuationResult};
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

#[derive(Clone)]
struct RegisteredProbe {
    id: String,
    fail_base: bool,
    attributes: Attributes,
    original: std::sync::Weak<Self>,
    counts: Arc<OwnershipCounts>,
}

#[derive(Clone, Default)]
struct CanonicalPvInstrument {
    pricing_calls: Arc<AtomicUsize>,
    alternate_calls: Arc<AtomicUsize>,
    successful_metrics: Arc<AtomicUsize>,
    attributes: Attributes,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    CanonicalPvInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for CanonicalPvInstrument {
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
        "CANONICAL_PV"
    }
    fn key(&self) -> InstrumentType {
        InstrumentType::Bond
    }
    fn applicable_metrics(&self, menu: &[MetricId], _: &MetricRegistry) -> Vec<MetricId> {
        menu.iter()
            .filter(|id| **id != MetricId::Delta)
            .cloned()
            .collect()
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
        _as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.alternate_calls.fetch_add(1, Ordering::SeqCst);
        Ok(Money::from((1_i64, Currency::USD)))
    }
    fn price_with_metrics(
        &self,
        market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
        options: finstack_quant_valuations::instruments::PricingOptions,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let mut pricers = PricerRegistry::new();
        pricers.register(self.clone()).unwrap();
        let mut registry = MetricRegistry::new();
        registry
            .register_metric(MetricId::Ytm, Arc::new(self.clone()), &[])
            .unwrap();
        registry
            .register_metric(MetricId::Dv01, Arc::new(NeedsGamma), &[])
            .unwrap();
        registry
            .register_metric(MetricId::Gamma, Arc::new(FailedGamma), &[])
            .unwrap();
        pricers.price_with_metrics(
            self,
            ModelKey::Discounting,
            market,
            as_of,
            metrics,
            options.with_metric_registry(Arc::new(registry)),
        )
    }
}

impl Pricer for CanonicalPvInstrument {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Bond, ModelKey::Discounting)
    }
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        _: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        self.pricing_calls.fetch_add(1, Ordering::SeqCst);
        let mut result = ValuationResult::stamped(
            instrument.id(),
            as_of,
            Money::from((777_i64, Currency::USD)),
        )
        .with_details(ValuationDetails::Fx(FxValuationDetails {
            fx_triangulated: Some(true),
        }));
        result.measures.insert(MetricId::ExpectedLoss, 9.0);
        Ok(result)
    }
}

impl MetricCalculator for CanonicalPvInstrument {
    fn calculate(&self, _: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        self.successful_metrics.fetch_add(1, Ordering::SeqCst);
        Ok(0.0)
    }
}

struct NeedsGamma;

impl MetricCalculator for NeedsGamma {
    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::Gamma]
    }
    fn calculate(&self, _: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        panic!("a failed dependency must block its caller")
    }
}

struct FailedGamma;

impl MetricCalculator for FailedGamma {
    fn calculate(&self, _: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        Err(finstack_quant_core::InputError::NotFound {
            id: "GAMMA-INPUT".to_owned(),
        }
        .into())
    }
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    RegisteredProbe,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl RegisteredProbe {
    fn shared(id: &str, fail_base: bool) -> Arc<Self> {
        Arc::new_cyclic(|original| Self {
            id: id.to_string(),
            fail_base,
            attributes: Attributes::new(),
            original: std::sync::Weak::clone(original),
            counts: Arc::default(),
        })
    }
}

struct CountingPricer;

impl Pricer for CountingPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Deposit, ModelKey::Discounting)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        _: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let probe = expect_inst::<RegisteredProbe>(instrument, InstrumentType::Deposit)?;
        probe.counts.calls.fetch_add(1, Ordering::SeqCst);
        probe
            .counts
            .owners_at_price
            .store(probe.original.strong_count(), Ordering::SeqCst);
        if probe.fail_base {
            return Err(Error::Validation("pricing always fails".into()).into());
        }
        Ok(ValuationResult::stamped(
            probe.id(),
            as_of,
            Money::from((100_i64, Currency::USD)),
        ))
    }
}

impl Instrument for RegisteredProbe {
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
        // Deposit DV01 has no product-specific prerequisite calculators to
        // obscure the owner passed into this fixture's seed hook.
        InstrumentType::Deposit
    }
    fn as_any(&self) -> &dyn Any {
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
        self.counts.clones.fetch_add(1, Ordering::SeqCst);
        Box::new(self.clone())
    }

    fn base_value(&self, _: &MarketContext, _: Date) -> finstack_quant_core::Result<Money> {
        Ok(Money::from((1_i64, Currency::USD)))
    }

    fn family(&self) -> &'static Family {
        static FAMILY: Family = Family::new(
            "ownership_probe",
            |pricers| pricers.register(CountingPricer),
            |_| Ok(()),
        );
        &FAMILY
    }

    fn seed_metric_context(&self, context: &mut MetricContext, _: &MarketContext, _: Date) {
        self.counts
            .owners_at_seed
            .store(Arc::strong_count(&context.instrument), Ordering::SeqCst);
        context.computed.insert(MetricId::Dv01, 2.5);
    }
}

#[test]
fn native_portfolio_borrows_the_same_instrument_for_signed_lots_and_risk() {
    use finstack_quant_portfolio::valuation::value_portfolio;
    let probe = RegisteredProbe::shared("B", false);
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
    let market = market_with_usd();
    let config = FinstackConfig::default();
    let owners = Arc::strong_count(&probe);
    let counts = &probe.counts;
    for risk in [false, true] {
        let menu = if risk {
            vec![MetricId::Dv01]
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
        assert_eq!(long.metric(MetricId::Dv01), risk.then_some(2.5));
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
    let probe = RegisteredProbe::shared("B", false);
    let borrowed: &dyn Instrument = probe.as_ref();
    let market = market_with_usd();
    let options = PricingOptions::default()
        .with_explain(finstack_quant_core::explain::ExplainOpts::enabled());
    let pv = borrowed
        .price_with_metrics(&market, base_date(), &[], options.clone())
        .unwrap();
    assert!(pv.explanation.is_some());
    assert_eq!(probe.counts.clones.load(Ordering::SeqCst), 0);
    let other = RegisteredProbe::shared("B", false);
    for owner in [None, Some(Arc::clone(&other) as Arc<dyn Instrument>)] {
        let mut options = options.clone();
        options.instrument_owner = owner;
        let result = borrowed
            .price_with_metrics(&market, base_date(), &[MetricId::Dv01], options)
            .unwrap();
        assert_eq!(result.metric(MetricId::Dv01), Some(2.5));
        assert!(result.explanation.is_some());
    }
    assert_eq!(probe.counts.clones.load(Ordering::SeqCst), 2);
    assert_eq!(other.counts.owners_at_seed.load(Ordering::SeqCst), 0);
}

#[test]
fn best_effort_withholds_a_failed_batch_without_repricing_the_base() {
    use finstack_quant_portfolio::valuation::{PortfolioValuation, value_portfolio};
    let instrument = Arc::new(CanonicalPvInstrument::default());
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
                Arc::<CanonicalPvInstrument>::clone(&instrument),
                quantity,
                PositionUnit::Units,
            )
            .unwrap(),
        );
    }
    let book = builder.build().unwrap();
    let mut config = FinstackConfig::default();
    config
        .rounding
        .output_scale
        .set_scale(Currency::USD, 4)
        .unwrap();
    let market = market_with_usd();
    let mut options = PortfolioValuationOptions {
        strict_risk: false,
        metrics: RequestedMetrics::Only(vec![MetricId::Ytm, MetricId::Delta, MetricId::Dv01]),
    };
    let valuation = value_portfolio(&book, &market, &config, &options).unwrap();
    assert_eq!(instrument.pricing_calls.load(Ordering::SeqCst), 1);
    assert_eq!(instrument.successful_metrics.load(Ordering::SeqCst), 1);
    assert_eq!(instrument.alternate_calls.load(Ordering::SeqCst), 0);
    assert_eq!(valuation.total_base_currency.amount(), 777.0);
    assert_eq!(valuation.degraded_positions.len(), 2);
    let restored: PortfolioValuation =
        serde_json::from_value(serde_json::to_value(&valuation).unwrap()).unwrap();
    for report in [&valuation, &restored] {
        use finstack_quant_core::table::TableColumnData;
        let table = finstack_quant_portfolio::dataframe::positions_to_table(report).unwrap();
        for (name, key) in [("failed_metric", "gamma"), ("risk_error_kind", "not_found")] {
            assert_eq!(
                table.column(name).unwrap().data,
                TableColumnData::NullableString(vec![Some(key.to_owned()); 2])
            );
        }
        for (name, keys) in [
            ("withheld_metrics", r#"["ytm","dv01"]"#),
            ("inapplicable_metrics", r#"["delta"]"#),
        ] {
            assert_eq!(
                table.column(name).unwrap().data,
                TableColumnData::String(vec![keys.to_owned(); 2])
            );
        }
        let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(report).unwrap();
        assert_eq!(metrics.degraded_positions, report.degraded_positions);
        assert_eq!(metrics.get_total("dv01"), None);
        assert_eq!(metrics.inapplicable_positions[&MetricId::Delta].len(), 2);
        for (id, value) in [("LONG", 1554.0), ("SHORT", -777.0)] {
            let row = report.get_position_value(id).unwrap();
            assert_eq!(row.value_native.amount(), value);
            assert!(!row.risk_metrics_complete);
            assert!(row.risk_error.as_deref().unwrap().contains("GAMMA-INPUT"));
            assert_eq!(row.inapplicable_metrics, [MetricId::Delta]);
            let result = row.valuation_result.as_ref().unwrap();
            assert_eq!(result.meta.rounding.output_scale(Currency::USD), 4);
            assert_eq!(result.value.amount(), 777.0);
            assert!(result.details.is_some() && result.provenance.is_some());
            assert_eq!(result.measures.len(), 1);
            assert_eq!(result.metric(MetricId::ExpectedLoss), Some(9.0));
            let failure = result.metric_failure.as_ref().unwrap();
            assert_eq!(
                metrics.by_position[id].metric_failure.as_ref(),
                Some(failure)
            );
            assert_eq!(failure.metric_id, Some(MetricId::Gamma));
            assert_eq!(failure.cause, finstack_quant_core::ErrorKind::NotFound);
            assert_eq!(failure.withheld_metrics, [MetricId::Ytm, MetricId::Dv01]);
        }
    }
    options.strict_risk = true;
    let error = value_portfolio(&book, &market, &config, &options).unwrap_err();
    assert!(error.to_string().contains("LONG") && error.to_string().contains("GAMMA-INPUT"));
    assert_eq!(instrument.pricing_calls.load(Ordering::SeqCst), 2);
    assert_eq!(instrument.alternate_calls.load(Ordering::SeqCst), 0);
    options.metrics = RequestedMetrics::Only(vec![MetricId::Ytm]);
    let valid = value_portfolio(&book, &market, &config, &options).unwrap();
    let result = valid
        .get_position_value("LONG")
        .unwrap()
        .valuation_result
        .as_ref()
        .unwrap();
    assert_eq!(result.metric(MetricId::Ytm), Some(0.0));
    assert!(result.metric_failure.is_none() && valid.degraded_positions.is_empty());
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valid).unwrap();
    assert_eq!(metrics.by_position["LONG"].metrics[&MetricId::Ytm], 0.0);
    assert!(metrics.by_position["LONG"].metric_failure.is_none());
}

#[test]
fn canonical_base_failure_aborts_both_policies_with_or_without_risk() {
    let instrument = RegisteredProbe::shared("VO", true);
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
            assert!(error.to_string().contains("pricing always fails"));
        }
    }
    assert_eq!(instrument.counts.calls.load(Ordering::SeqCst), 4);
    assert_eq!(instrument.counts.clones.load(Ordering::SeqCst), 0);
    assert_eq!(instrument.counts.owners_at_seed.load(Ordering::SeqCst), 0);
}

#[test]
fn empty_metric_request_preserves_canonical_valuation_result() {
    let instrument = Arc::new(CanonicalPvInstrument::default());
    let position = Position::new(
        "P_CANONICAL_PV",
        "E_CANONICAL_PV",
        "CANONICAL_PV",
        Arc::<CanonicalPvInstrument>::clone(&instrument),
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
        &market_with_usd(),
        &FinstackConfig::default(),
        &options,
    )
    .expect("canonical PV-only valuation");
    assert_eq!(instrument.pricing_calls.load(Ordering::SeqCst), 1);
    assert_eq!(instrument.alternate_calls.load(Ordering::SeqCst), 0);
    assert_eq!(instrument.successful_metrics.load(Ordering::SeqCst), 0);
    let row = valuation.get_position_value("P_CANONICAL_PV").expect("row");
    assert!(row.inapplicable_metrics.is_empty() && row.risk_metrics_complete);
    let result = row.valuation_result.as_ref().expect("valuation result");
    assert!(result.metric_failure.is_none());

    assert_eq!(result.value.amount(), 777.0);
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
        RegisteredProbe::shared("SCENARIO_STRICT", true),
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
