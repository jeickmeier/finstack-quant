use finstack_quant_core::dates::Date;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::{currency::Currency, market_data::context::MarketContext, money::Money};
use finstack_quant_valuations::instruments::{Instrument, PricingOptions, equity::spot::Equity};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::InstrumentType;
use finstack_quant_valuations::results::ValuationResult;
use std::any::Any;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

// Observe request shape and configuration without changing either the
// production equity's price or its validation and cashflow behavior.
#[derive(Clone)]
pub(crate) struct ObservedEquity {
    pub(crate) equity: Equity,
    pub(crate) pv_only_calls: Arc<AtomicUsize>,
    pub(crate) metric_calls: Arc<AtomicUsize>,
    pub(crate) base_value_calls: Arc<AtomicUsize>,
    pub(crate) configured_calls: Arc<AtomicUsize>,
}
impl finstack_quant_cashflows::CashflowScheduleSource for ObservedEquity {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        self.equity.notional()
    }
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.equity.raw_cashflow_schedule(market, as_of)
    }
}
impl Instrument for ObservedEquity {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.equity.includes_valuation_date_cashflows()
    }
    fn id(&self) -> &str {
        self.equity.id()
    }
    fn key(&self) -> InstrumentType {
        self.equity.key()
    }
    fn default_model(&self) -> finstack_quant_valuations::pricer::ModelKey {
        self.equity.default_model()
    }
    fn as_any(&self) -> &dyn Any {
        &self.equity
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        &mut self.equity
    }
    fn attributes(&self) -> &Attributes {
        self.equity.attributes()
    }
    fn attributes_mut(&mut self) -> &mut Attributes {
        self.equity.attributes_mut()
    }
    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }
    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.equity.validate_invariants()
    }
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        self.equity.market_dependencies()
    }
    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.base_value_calls.fetch_add(1, Ordering::SeqCst);
        self.equity.base_value(market, as_of)
    }
    fn price_with_metrics(
        &self,
        market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
        options: PricingOptions,
    ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError> {
        if metrics.is_empty() {
            self.pv_only_calls.fetch_add(1, Ordering::SeqCst);
        } else {
            self.metric_calls.fetch_add(1, Ordering::SeqCst);
        }
        if options
            .config
            .as_ref()
            .is_some_and(|config| config.output_scale_overrides().get(&Currency::USD) == Some(&4))
        {
            self.configured_calls.fetch_add(1, Ordering::SeqCst);
        }
        self.equity
            .price_with_metrics(market, as_of, metrics, options)
    }
}
