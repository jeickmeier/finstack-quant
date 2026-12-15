//! Private metric enrichment for registry-dispatched valuation results.

use super::registry::attach_metric_measures;
use super::{ModelKey, PricerRegistry, PricingError, PricingErrorContext};
use crate::instruments::Instrument;
use crate::instruments::lifecycle::{MetricBuildOptions, compute_metrics_dyn};
use crate::metrics::risk::MarketHistory;
use crate::metrics::{MetricId, MetricRegistry};
use crate::results::ValuationResult;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct EnrichmentRequest<'a> {
    pub(super) instrument: &'a dyn Instrument,
    pub(super) instrument_owner: Option<Arc<dyn Instrument>>,
    pub(super) model: ModelKey,
    pub(super) market: &'a MarketContext,
    pub(super) as_of: Date,
    pub(super) cfg: Option<Arc<FinstackConfig>>,
    pub(super) market_history: Option<Arc<MarketHistory>>,
    pub(super) metric_registry: Option<Arc<MetricRegistry>>,
    pub(super) recalibration_provider: Option<Arc<dyn crate::recalibration::RecalibrationProvider>>,
    pub(super) pricer_registry: Arc<PricerRegistry>,
    pub(super) retain_base_on_metric_failure: bool,
    pub(super) shared_market: Option<Arc<MarketContext>>,
    pub(super) base_result: ValuationResult,
}

pub(super) fn enrich(
    request: EnrichmentRequest<'_>,
    metrics: &[MetricId],
) -> std::result::Result<ValuationResult, PricingError> {
    let EnrichmentRequest {
        instrument,
        instrument_owner,
        model,
        market,
        as_of,
        cfg,
        market_history,
        metric_registry,
        recalibration_provider,
        pricer_registry,
        retain_base_on_metric_failure,
        shared_market,
        mut base_result,
    } = request;
    let err_ctx = || PricingErrorContext::from_instrument(instrument).model(model);
    if !base_result.measures.is_empty() {
        for (metric_id, &value) in &base_result.measures {
            crate::metrics::registry::validate_measure(metric_id, value)
                .map_err(|error| PricingError::from_core(error, err_ctx()))?;
        }
    }
    // The pricer's seed serves this request's metric evaluation only; the
    // returned result does not carry it.
    let pricer_seed = base_result.metric_seed.take();

    // Keep the producer convention with each normalized output through
    // serialization, including pricer-published measures in a partial result.
    let finish = |mut result: ValuationResult| {
        stamp_metric_conventions(&mut result, instrument, metric_registry.as_deref());
        result
    };
    let retain = retain_base_on_metric_failure && !metrics.is_empty();
    if metrics.is_empty()
        || matches!(
            base_result.details,
            Some(crate::results::ValuationDetails::Composite(_))
        )
    {
        return Ok(finish(base_result));
    }
    let market = shared_market.unwrap_or_else(|| Arc::new(market.clone()));

    // An override may forward its options to another instrument. Only the
    // exact allocation and concrete type of this borrow can supply ownership.
    let native = || {
        instrument_owner
            .filter(|owner| {
                std::ptr::addr_eq(owner.as_ref(), instrument)
                    && owner.as_any().type_id() == instrument.as_any().type_id()
            })
            .unwrap_or_else(|| Arc::from(instrument.clone_box()))
    };

    let compute = |instrument, metrics: &[MetricId], pricer_seed| {
        compute_metrics_dyn(
            instrument,
            Arc::clone(&market),
            as_of,
            base_result.value,
            metrics,
            MetricBuildOptions {
                pricing: crate::instruments::PricingOptions {
                    config: cfg.clone(),
                    market_history: market_history.clone(),
                    recalibration_provider: recalibration_provider.clone(),
                    metric_registry: metric_registry.clone(),
                    ..crate::instruments::PricingOptions::default()
                },
                pricing_dispatch: crate::pricer::PricingDispatch::registered(
                    model,
                    Arc::clone(&pricer_registry),
                ),
                pricer_measures: base_result.measures.clone(),
                pricer_seed,
            },
        )
    };

    let equivalent = (model != ModelKey::Discounting
        && metrics
            .iter()
            .any(|metric| MetricId::SPREAD_EQUIVALENT_METRICS.contains(metric)))
    .then(|| instrument.metrics_equivalent())
    .flatten();

    // Both the normalized spread and native paths publish as one batch.
    let batch = if let Some(equivalent) = equivalent {
        let (spread_metrics, risk_metrics): (Vec<_>, Vec<_>) = metrics
            .iter()
            .cloned()
            .partition(|metric| MetricId::SPREAD_EQUIVALENT_METRICS.contains(metric));
        // A native pricer seed cannot be installed into a normalized equivalent.
        compute(Arc::from(equivalent), &spread_metrics, None).and_then(|mut measures| {
            if !risk_metrics.is_empty() {
                measures.extend(compute(native(), &risk_metrics, pricer_seed)?);
            }
            Ok(measures)
        })
    } else {
        compute(native(), metrics, pricer_seed)
    };
    match batch.and_then(|measures| attach_metric_measures(&mut base_result, measures)) {
        Ok(()) => Ok(finish(base_result)),
        Err(error) if retain => Ok(finish(withheld_batch(
            base_result,
            metrics,
            error,
            err_ctx(),
        ))),
        Err(error) => Err(PricingError::from_core(error, err_ctx())),
    }
}

pub(super) fn stamp_metric_conventions(
    result: &mut ValuationResult,
    instrument: &dyn Instrument,
    metric_registry: Option<&crate::metrics::MetricRegistry>,
) {
    if result.measures.is_empty() {
        return;
    }
    let registry = metric_registry.unwrap_or_else(|| instrument.family().metrics());
    let kind = instrument.key();
    for key in result.measures.keys() {
        let mut convention = registry
            .declared_convention(key, kind)
            .unwrap_or_else(|| key.convention_for(kind));
        if key == &MetricId::Breakeven
            && let Some(config) = instrument
                .get_metric_pricing_overrides()
                .and_then(|o| o.breakeven_config)
        {
            // The target selects the quote unit only at pricing time.
            convention.unit = config.target.unit();
            result.metric_conventions.insert(key.clone(), convention);
        } else if convention.normalization.is_some() {
            result.metric_conventions.insert(key.clone(), convention);
        }
    }
}

pub(super) fn withheld_batch(
    mut base: ValuationResult,
    metrics: &[MetricId],
    error: finstack_quant_core::Error,
    context: PricingErrorContext,
) -> ValuationResult {
    use finstack_quant_core::Error;
    let metric_id = match &error {
        Error::MetricCalculationFailed { metric_id, .. }
        | Error::MetricNotApplicable { metric_id, .. }
        | Error::UnknownMetric { metric_id, .. } => metric_id.parse().ok(),
        _ => None,
    };
    let withheld_metrics = metrics
        .iter()
        .filter(|id| Some(*id) != metric_id.as_ref() && !base.measures.contains_key(*id))
        .cloned()
        .collect();
    base.metric_failure = Some(Box::new(crate::results::MetricFailure {
        metric_id,
        withheld_metrics,
        cause: error.kind(),
        message: PricingError::from_core(error, context).to_string(),
    }));
    base
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::MarketDependencies;
    use crate::metrics::{MetricCalculator, MetricContext, MetricSeed};
    use crate::pricer::InstrumentType;
    use finstack_quant_core::{currency::Currency, money::Money, types::Attributes};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use time::macros::date;

    #[derive(Clone, Default)]
    struct Probe {
        attrs: Attributes,
        clones: Arc<AtomicUsize>,
        hooks: Arc<AtomicUsize>,
        visits: Arc<std::sync::Mutex<Vec<(bool, bool)>>>,
        normalizes: bool,
        equivalent: bool,
    }

    crate::impl_empty_cashflow_provider!(
        Probe,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );

    impl Instrument for Probe {
        fn includes_valuation_date_cashflows(&self) -> bool {
            true
        }
        fn id(&self) -> &str {
            "probe"
        }
        fn key(&self) -> InstrumentType {
            InstrumentType::Bond
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
        fn attributes(&self) -> &Attributes {
            &self.attrs
        }
        fn attributes_mut(&mut self) -> &mut Attributes {
            &mut self.attrs
        }
        fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
            Ok(MarketDependencies::new())
        }
        fn base_value(&self, _: &MarketContext, _: Date) -> finstack_quant_core::Result<Money> {
            Money::new(100.0, Currency::USD)
        }
        fn clone_box(&self) -> Box<dyn Instrument> {
            self.clones.fetch_add(1, Ordering::SeqCst);
            Box::new(self.clone())
        }
        fn metrics_equivalent(&self) -> Option<Box<dyn Instrument>> {
            self.hooks.fetch_add(1, Ordering::SeqCst);
            self.normalizes.then(|| {
                let mut equivalent = self.clone();
                equivalent.equivalent = true;
                Box::new(equivalent) as Box<dyn Instrument>
            })
        }
        fn seed_metric_context(&self, context: &mut MetricContext, _: &MarketContext, _: Date) {
            self.visits
                .lock()
                .expect("visits")
                .push((self.equivalent, context.ext::<NativeSeed>().is_some()));
        }
    }

    #[derive(Debug)]
    struct NativeSeed;
    impl MetricSeed for NativeSeed {
        fn seed(&self, context: &mut MetricContext) {
            context.set_ext(NativeSeed);
        }
    }

    struct BasisMetric;
    impl MetricCalculator for BasisMetric {
        fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
            let instrument = context
                .instrument
                .as_any()
                .downcast_ref::<Probe>()
                .expect("probe");
            assert_eq!(context.base_value.amount(), 123.0);
            Ok(if instrument.equivalent { 1.0 } else { 2.0 })
        }
    }

    fn run(probe: &Probe, model: ModelKey, metrics: &[MetricId]) -> ValuationResult {
        let result = run_with_policy(probe, model, metrics, false, None);
        assert!(result.metric_failure.is_none());
        result
    }

    fn run_with_policy(
        probe: &Probe,
        model: ModelKey,
        metrics: &[MetricId],
        retain_base_on_metric_failure: bool,
        instrument_owner: Option<Arc<dyn Instrument>>,
    ) -> ValuationResult {
        let mut registry = MetricRegistry::new();
        for metric in [MetricId::ZSpread, MetricId::Dv01, MetricId::ExpectedLoss] {
            registry
                .register_metric(metric, Arc::new(BasisMetric), &[])
                .expect("register");
        }
        let as_of = date!(2026 - 01 - 01);
        let mut base_result = ValuationResult::stamped(
            "probe",
            as_of,
            Money::new(123.0, Currency::USD).expect("money"),
        )
        .with_metric_seed(Arc::new(NativeSeed));
        base_result.measures.insert(MetricId::ExpectedLoss, 42.0);
        let original_meta = serde_json::to_value(&base_result.meta).expect("metadata");
        let result = enrich(
            EnrichmentRequest {
                instrument: probe,
                instrument_owner,
                model,
                market: &MarketContext::new(),
                as_of,
                cfg: None,
                market_history: None,
                metric_registry: Some(Arc::new(registry)),
                recalibration_provider: None,
                pricer_registry: Arc::new(PricerRegistry::new()),
                retain_base_on_metric_failure,
                shared_market: None,
                base_result,
            },
            metrics,
        )
        .expect("enrichment");
        assert!(result.metric_seed.is_none());
        assert_eq!(result.value.amount(), 123.0);
        assert_eq!(
            serde_json::to_value(&result.meta).expect("metadata"),
            original_meta
        );
        assert_eq!(result.metric(MetricId::ExpectedLoss), Some(42.0));
        result
    }

    #[test]
    fn equivalent_hook_is_only_resolved_for_non_discounting_spread_requests() {
        for (model, metrics, hooks, clones, visits) in [
            (ModelKey::HazardRate, vec![], 0, 0, vec![]),
            (
                ModelKey::Discounting,
                vec![MetricId::ZSpread],
                0,
                1,
                vec![(false, true)],
            ),
            (
                ModelKey::HazardRate,
                vec![MetricId::Dv01],
                0,
                1,
                vec![(false, true)],
            ),
            (
                ModelKey::HazardRate,
                vec![MetricId::ZSpread],
                1,
                0,
                vec![(true, false)],
            ),
        ] {
            let probe = Probe {
                normalizes: true,
                ..Probe::default()
            };
            run(&probe, model, &metrics);
            assert_eq!(probe.hooks.load(Ordering::SeqCst), hooks);
            assert_eq!(probe.clones.load(Ordering::SeqCst), clones);
            assert_eq!(*probe.visits.lock().expect("visits"), visits);
        }
    }

    #[test]
    fn absent_equivalent_uses_one_native_pass_and_clone() {
        let probe = Probe::default();
        let result = run(
            &probe,
            ModelKey::HazardRate,
            &[MetricId::ZSpread, MetricId::Dv01],
        );
        assert_eq!(probe.hooks.load(Ordering::SeqCst), 1);
        assert_eq!(probe.clones.load(Ordering::SeqCst), 1);
        assert_eq!(*probe.visits.lock().expect("visits"), vec![(false, true)]);
        assert_eq!(result.metric(MetricId::ZSpread), Some(2.0));
        assert_eq!(result.metric(MetricId::Dv01), Some(2.0));
    }

    #[test]
    fn split_metrics_keep_native_seed_and_spread_first_merge_order() {
        let probe = Probe {
            normalizes: true,
            ..Probe::default()
        };
        let result = run(
            &probe,
            ModelKey::HazardRate,
            &[MetricId::Dv01, MetricId::ZSpread, MetricId::ExpectedLoss],
        );
        assert_eq!(
            *probe.visits.lock().expect("visits"),
            vec![(true, false), (false, true)]
        );
        assert_eq!(probe.clones.load(Ordering::SeqCst), 1);
        assert_eq!(result.metric(MetricId::ZSpread), Some(1.0));
        assert_eq!(result.metric(MetricId::Dv01), Some(2.0));
        assert_eq!(
            result.measures.keys().cloned().collect::<Vec<_>>(),
            vec![MetricId::ZSpread, MetricId::Dv01, MetricId::ExpectedLoss]
        );
    }

    #[test]
    fn shared_owner_stays_on_the_native_side_of_a_split_request() {
        let probe = Arc::new(Probe {
            normalizes: true,
            ..Probe::default()
        });
        let result = run_with_policy(
            &probe,
            ModelKey::HazardRate,
            &[MetricId::Dv01, MetricId::ZSpread],
            false,
            Some(Arc::<Probe>::clone(&probe)),
        );
        assert_eq!(probe.clones.load(Ordering::SeqCst), 0);
        assert_eq!(Arc::strong_count(&probe), 1);
        assert_eq!(
            *probe.visits.lock().expect("visits"),
            vec![(true, false), (false, true)]
        );
        assert_eq!(result.metric(MetricId::ZSpread), Some(1.0));
        assert_eq!(result.metric(MetricId::Dv01), Some(2.0));
    }

    #[test]
    fn native_failure_withholds_the_completed_normalized_pass() {
        let probe = Probe {
            normalizes: true,
            ..Probe::default()
        };
        let result = run_with_policy(
            &probe,
            ModelKey::HazardRate,
            &[MetricId::ZSpread, MetricId::ExpectedLoss, MetricId::Gamma],
            true,
            None,
        );
        assert_eq!(
            *probe.visits.lock().expect("visits"),
            vec![(true, false), (false, true)]
        );
        assert_eq!(result.measures.len(), 1);
        assert_eq!(result.metric(MetricId::ExpectedLoss), Some(42.0));
        let failure = result.metric_failure.expect("missing native calculator");
        assert_eq!(failure.metric_id, Some(MetricId::Gamma));
        assert_eq!(failure.withheld_metrics, [MetricId::ZSpread]);
    }

    #[test]
    fn model_measure_must_be_finite_even_without_requested_metrics() {
        let as_of = date!(2026 - 01 - 01);
        let mut base_result = ValuationResult::stamped(
            "probe",
            as_of,
            Money::new(123.0, Currency::USD).expect("money"),
        );
        base_result
            .measures
            .insert(MetricId::ExpectedLoss, f64::NAN);
        let err = enrich(
            EnrichmentRequest {
                instrument: &Probe::default(),
                instrument_owner: None,
                model: ModelKey::Discounting,
                market: &MarketContext::new(),
                as_of,
                cfg: None,
                market_history: None,
                metric_registry: None,
                recalibration_provider: None,
                pricer_registry: Arc::new(PricerRegistry::new()),
                retain_base_on_metric_failure: false,
                shared_market: None,
                base_result,
            },
            &[],
        )
        .expect_err("a nonfinite model measure must fail pricing");
        assert!(err.to_string().contains("expected_loss"));
    }

    #[test]
    fn failed_scratch_calculation_discards_unreverted_market_changes() {
        use finstack_quant_core::market_data::scalars::MarketScalar;

        let market = Arc::new(
            MarketContext::new()
                .insert_price("SPOT", MarketScalar::unitless(100.0).expect("valid scalar")),
        );
        let mut context = MetricContext::new(
            Arc::new(Probe::default()),
            Arc::clone(&market),
            date!(2026 - 01 - 01),
            Money::new(123.0, Currency::USD).expect("money"),
            MetricContext::default_config(),
        );
        // A successful calculation may retain harmless request-local state.
        context
            .with_market_scratch(|_, scratch| {
                *scratch = scratch
                    .clone()
                    .insert_price("CACHE", MarketScalar::unitless(1.0).expect("valid scalar"));
                Ok(())
            })
            .expect("successful scratch calculation");
        let failed: finstack_quant_core::Result<()> = context.with_market_scratch(|_, scratch| {
            assert!(
                scratch.get_price("CACHE").is_ok(),
                "successful scratch is reused"
            );
            *scratch = scratch
                .clone()
                .insert_price("SPOT", MarketScalar::unitless(999.0).expect("valid scalar"));
            Err(finstack_quant_core::Error::Validation(
                "failed before restoring bump".into(),
            ))
        });
        assert!(failed.is_err());
        context
            .with_market_scratch(|_, scratch| {
                assert_eq!(
                    scratch
                        .get_price("SPOT")
                        .ok()
                        .and_then(|scalar| scalar.get_unitless()),
                    Some(100.0)
                );
                assert!(
                    scratch.get_price("CACHE").is_err(),
                    "failed scratch is discarded completely"
                );
                Ok(())
            })
            .expect("fresh scratch calculation");
        assert_eq!(
            market
                .get_price("SPOT")
                .ok()
                .and_then(|scalar| scalar.get_unitless()),
            Some(100.0)
        );
    }
}
