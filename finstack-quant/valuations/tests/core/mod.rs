//! Framework tests that exercise the generic pricing and metric machinery
//! over built-in instruments. The machinery lives in the valuations core;
//! these tests need the instrument families and therefore run here.

mod breakeven;
mod cashflow_export;
mod cross_factor;
mod dv01;
mod enrichment;
mod fd_greeks;
mod financial_builder;
mod generic_pricer;
mod hvar;
mod lifecycle;
mod metric_registry;
mod period_cash;
mod registry;
mod theta;
mod var_calculator;

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::{MetricContext, MetricId};
use finstack_quant_valuations::pricer::{
    Pricer, PricerKey, PricerRegistry, PricingDispatch, PricingError, STANDARD,
};
use finstack_quant_valuations::results::ValuationResult;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Observe calls to the actual registered kernel without changing inputs or outputs.
struct CountingPricer {
    inner: &'static dyn Pricer,
    calls: Arc<AtomicUsize>,
}

impl Pricer for CountingPricer {
    fn key(&self) -> PricerKey {
        self.inner.key()
    }

    fn seed_metric_context(
        &self,
        context: &mut MetricContext,
        metrics: &[MetricId],
    ) -> finstack_quant_core::Result<()> {
        self.inner.seed_metric_context(context, metrics)
    }

    fn price_for_metrics_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
    ) -> Result<ValuationResult, PricingError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.inner
            .price_for_metrics_dyn(instrument, market, as_of, metrics)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<ValuationResult, PricingError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.inner.price_dyn(instrument, market, as_of)
    }

    fn price_raw_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64, PricingError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.inner.price_raw_dyn(instrument, market, as_of)
    }
}

fn counted_registry(key: PricerKey) -> (PricerRegistry, Arc<AtomicUsize>) {
    let inner = STANDARD
        .pricers()
        .get_pricer(key)
        .expect("registered price kernel");
    let mut registry = STANDARD.pricers().clone();
    let calls = Arc::new(AtomicUsize::new(0));
    registry.replace(CountingPricer {
        inner,
        calls: Arc::clone(&calls),
    });
    (registry, calls)
}

fn counted_dispatch(instrument: &dyn Instrument) -> (PricingDispatch, Arc<AtomicUsize>) {
    let model = instrument.default_model();
    let (registry, calls) = counted_registry(PricerKey::new(instrument.key(), model));
    (
        PricingDispatch::registered(model, Arc::new(registry)),
        calls,
    )
}
