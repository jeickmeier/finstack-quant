//! Private metric enrichment for registry-dispatched valuation results.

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
                pricer_measures: base_result.get_measures().clone(),
                pricer_seed,
            },
        )
    };

    let equivalent = instrument.metrics_equivalent(model, metrics);

    // Both the normalized equivalent and native paths publish as one batch,
    // rejecting any conflicting producer for the same metric identity.
    let batch = if let Some(equivalent) = equivalent {
        let eq_metrics = equivalent.metrics;
        let eq_set: finstack_quant_core::FxHashSet<&MetricId> = eq_metrics.iter().collect();
        let risk_metrics: Vec<_> = metrics
            .iter()
            .filter(|metric| !eq_set.contains(metric))
            .cloned()
            .collect();
        // A native pricer seed cannot be installed into a normalized equivalent.
        compute(Arc::from(equivalent.instrument), &eq_metrics, None).and_then(|mut measures| {
            if !risk_metrics.is_empty() {
                for (id, value) in compute(native(), &risk_metrics, pricer_seed)? {
                    if measures.contains_key(&id) {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "conflicting metric producers for '{id}'"
                        )));
                    }
                    measures.insert(id, value);
                }
            }
            Ok(measures)
        })
    } else {
        compute(native(), metrics, pricer_seed)
    };
    match batch.and_then(|measures| base_result.attach_metric_measures(measures)) {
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
    if result.get_measures().is_empty() {
        return;
    }
    let registry = metric_registry.unwrap_or_else(|| instrument.family().metrics());
    let kind = instrument.key();
    result.stamp_conventions(|key| {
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
            Some(convention)
        } else {
            convention.normalization.is_some().then_some(convention)
        }
    });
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
        .filter(|id| Some(*id) != metric_id.as_ref() && !base.get_measures().contains_key(*id))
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
        fn default_model(&self) -> ModelKey {
            ModelKey::Discounting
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
        fn metrics_equivalent(
            &self,
            model: ModelKey,
            metrics: &[MetricId],
        ) -> Option<crate::instruments::MetricsEquivalent> {
            self.hooks.fetch_add(1, Ordering::SeqCst);
            if !self.normalizes || model == ModelKey::Discounting {
                return None;
            }
            let authorized: Vec<MetricId> = metrics
                .iter()
                .filter(|metric| MetricId::SPREAD_EQUIVALENT_METRICS.contains(metric))
                .cloned()
                .collect();
            if authorized.is_empty() {
                return None;
            }
            let mut equivalent = self.clone();
            equivalent.equivalent = true;
            Some(crate::instruments::MetricsEquivalent {
                instrument: Box::new(equivalent) as Box<dyn Instrument>,
                metrics: authorized,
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
        base_result
            .set_measure(MetricId::ExpectedLoss, 42.0)
            .expect("finite measure");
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
    fn equivalent_hook_is_product_authorized_and_isolated() {
        for (model, metrics, hooks, clones, visits) in [
            (ModelKey::HazardRate, vec![], 0, 0, vec![]),
            (
                ModelKey::Discounting,
                vec![MetricId::ZSpread],
                1,
                1,
                vec![(false, true)],
            ),
            (
                ModelKey::HazardRate,
                vec![MetricId::Dv01],
                1,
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
            result.get_measures().keys().cloned().collect::<Vec<_>>(),
            vec![MetricId::ExpectedLoss, MetricId::ZSpread, MetricId::Dv01]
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
        assert_eq!(result.get_measures().len(), 1);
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
        let err = base_result
            .set_measure(MetricId::ExpectedLoss, f64::NAN)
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

    #[test]
    fn set_instrument_clears_all_cached_context_state() {
        let mut context = MetricContext::new(
            Arc::new(Probe::default()),
            Arc::new(MarketContext::new()),
            date!(2026 - 01 - 01),
            Money::new(100.0, Currency::USD).expect("money"),
            MetricContext::default_config(),
        );
        context
            .insert_computed(MetricId::Dv01, 42.0)
            .expect("insert");
        context.cashflows = Some(Vec::new());
        context.tagged_cashflows = Some(Vec::new());
        context.discount_curve_id = Some(finstack_quant_core::types::CurveId::new("USD-OIS"));
        context.day_count = Some(finstack_quant_core::dates::DayCount::Act365F);
        context.notional = Some(Money::from((1_000_i64, Currency::USD)));
        context.set_ext(NativeSeed);

        context.set_instrument(Arc::new(Probe::default()));

        assert!(context.computed.is_empty());
        assert!(context.cashflows.is_none());
        assert!(context.tagged_cashflows.is_none());
        assert!(context.internal_schedule.is_none());
        assert!(context.discount_curve_id.is_none());
        assert!(context.day_count.is_none());
        assert!(context.notional.is_none());
        assert!(context.ext::<NativeSeed>().is_none());
    }

    #[test]
    fn with_instrument_preserves_original_extensions_and_computed() {
        let mut context = MetricContext::new(
            Arc::new(Probe::default()),
            Arc::new(MarketContext::new()),
            date!(2026 - 01 - 01),
            Money::new(100.0, Currency::USD).expect("money"),
            MetricContext::default_config(),
        );
        context.set_ext(NativeSeed);
        context
            .insert_computed(MetricId::Dv01, 42.0)
            .expect("insert");
        context
            .with_instrument(Arc::new(Probe::default()), |ctx| {
                assert!(ctx.ext::<NativeSeed>().is_none());
                assert_eq!(ctx.computed.get(&MetricId::Dv01), Some(&42.0));
                Ok(())
            })
            .expect("scoped view");
        assert!(context.ext::<NativeSeed>().is_some());
        assert_eq!(context.computed.get(&MetricId::Dv01), Some(&42.0));
    }

    #[test]
    fn metric_registry_rejects_missing_required_dependency_and_skips_optional() {
        struct DependentCalc {
            deps: Vec<MetricId>,
            optional: Vec<MetricId>,
        }
        impl MetricCalculator for DependentCalc {
            fn calculate(&self, _context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
                Ok(7.0)
            }
            fn dependencies(&self) -> &[MetricId] {
                &self.deps
            }
            fn optional_dependencies<'a>(
                &'a self,
                _context: &MetricContext,
            ) -> std::borrow::Cow<'a, [MetricId]> {
                std::borrow::Cow::Borrowed(&self.optional)
            }
        }

        let mut context = MetricContext::new(
            Arc::new(Probe::default()),
            Arc::new(MarketContext::new()),
            date!(2026 - 01 - 01),
            Money::new(100.0, Currency::USD).expect("money"),
            MetricContext::default_config(),
        );

        let mut req_registry = MetricRegistry::new();
        req_registry
            .register_metric(
                MetricId::Dv01,
                Arc::new(DependentCalc {
                    deps: vec![MetricId::Ytm],
                    optional: vec![],
                }),
                &[],
            )
            .expect("register");
        req_registry
            .register_metric(
                MetricId::Ytm,
                Arc::new(DependentCalc {
                    deps: vec![],
                    optional: vec![],
                }),
                &[InstrumentType::Irs],
            )
            .expect("register inapplicable dep");
        let err = req_registry
            .compute(&[MetricId::Dv01], &mut context)
            .expect_err("missing/inapplicable required dependency must fail loudly");
        assert!(matches!(
            err,
            finstack_quant_core::Error::MetricNotApplicable { .. }
        ));

        let mut opt_registry = MetricRegistry::new();
        opt_registry
            .register_metric(
                MetricId::Dv01,
                Arc::new(DependentCalc {
                    deps: vec![MetricId::Ytm],
                    optional: vec![MetricId::Ytm],
                }),
                &[],
            )
            .expect("register");
        opt_registry
            .register_metric(
                MetricId::Ytm,
                Arc::new(DependentCalc {
                    deps: vec![],
                    optional: vec![],
                }),
                &[InstrumentType::Irs],
            )
            .expect("register inapplicable optional dep");
        let out = opt_registry
            .compute(&[MetricId::Dv01], &mut context)
            .expect("declared optional dependency may be skipped");
        assert_eq!(out.get(&MetricId::Dv01), Some(&7.0));
    }

    #[test]
    fn apply_scenario_raw_value_validates_bounds_overflow_and_underflow() {
        use crate::instruments::lifecycle::apply_scenario_raw_value;
        use crate::instruments::pricing_overrides::ScenarioPricingOverrides;

        #[derive(Clone)]
        struct ShockedProbe {
            inner: Probe,
            scenario: ScenarioPricingOverrides,
        }
        crate::impl_empty_cashflow_provider!(
            ShockedProbe,
            finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
        );
        impl Instrument for ShockedProbe {
            fn includes_valuation_date_cashflows(&self) -> bool {
                true
            }
            fn id(&self) -> &str {
                "shocked"
            }
            fn key(&self) -> InstrumentType {
                InstrumentType::Bond
            }
            fn default_model(&self) -> ModelKey {
                ModelKey::Discounting
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }
            fn attributes(&self) -> &Attributes {
                &self.inner.attrs
            }
            fn attributes_mut(&mut self) -> &mut Attributes {
                &mut self.inner.attrs
            }
            fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
                Ok(MarketDependencies::new())
            }
            fn base_value(&self, _: &MarketContext, _: Date) -> finstack_quant_core::Result<Money> {
                Money::new(100.0, Currency::USD)
            }
            fn clone_box(&self) -> Box<dyn Instrument> {
                Box::new(self.clone())
            }
            fn get_scenario_pricing_overrides(&self) -> Option<&ScenarioPricingOverrides> {
                Some(&self.scenario)
            }
        }

        let probe = |shock| ShockedProbe {
            inner: Probe::default(),
            scenario: ScenarioPricingOverrides::default().with_scenario_price_shock_decimal(shock),
        };
        assert!(apply_scenario_raw_value(&probe(-1.1), 100.0).is_err());
        assert_eq!(apply_scenario_raw_value(&probe(0.0), 42.5).unwrap(), 42.5);
        assert_eq!(apply_scenario_raw_value(&probe(-1.0), 42.5).unwrap(), 0.0);
        assert!(apply_scenario_raw_value(&probe(10.0), 1e308).is_err());
        assert!(apply_scenario_raw_value(&probe(-0.9999999999), 1e-323).is_err());
    }
}
