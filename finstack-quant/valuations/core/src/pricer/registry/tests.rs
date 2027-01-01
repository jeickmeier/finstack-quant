use super::*;
use crate::instruments::Instrument;
use crate::pricer::{InstrumentType, ModelKey, PricerKey, PricingError};
use finstack_quant_core::market_data::context::MarketContext;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

// ─── Parity tests: instrument trait path vs registry path ────────────────

#[derive(Clone)]
struct InvalidTestInstrument {
    id: finstack_quant_core::types::InstrumentId,
    attributes: finstack_quant_core::types::Attributes,
    base_calls: Arc<AtomicUsize>,
    raw_calls: Arc<AtomicUsize>,
}

crate::impl_empty_cashflow_provider!(
    InvalidTestInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for InvalidTestInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    /// Test mock: reads no market data.
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<crate::instruments::MarketDependencies> {
        Ok(crate::instruments::MarketDependencies::new())
    }

    crate::impl_instrument_base!(InstrumentType::Bond, *crate::pricer::Family::unregistered());

    fn default_model(&self) -> ModelKey {
        ModelKey::Discounting
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        Err(finstack_quant_core::Error::Validation(
            "synthetic invalid instrument".to_string(),
        ))
    }

    fn base_value(
        &self,
        _market: &MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        self.base_calls.fetch_add(1, Ordering::SeqCst);
        Ok(finstack_quant_core::money::Money::from((
            100_i64,
            finstack_quant_core::currency::Currency::USD,
        )))
    }

    fn base_value_raw_with_currency(
        &self,
        _market: &MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        self.raw_calls.fetch_add(1, Ordering::SeqCst);
        Ok((
            100.123_456_789,
            finstack_quant_core::currency::Currency::USD,
        ))
    }
}

#[derive(Clone)]
struct RawLifecycleInstrument {
    id: finstack_quant_core::types::InstrumentId,
    attributes: finstack_quant_core::types::Attributes,
    raw_value: f64,
    effective_as_of: finstack_quant_core::dates::Date,
    raw_calls: Arc<AtomicUsize>,
    validation_calls: Arc<AtomicUsize>,
    scenario: crate::instruments::pricing_overrides::ScenarioPricingOverrides,
}

crate::impl_empty_cashflow_provider!(
    RawLifecycleInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for RawLifecycleInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    /// Test mock: reads no market data.
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<crate::instruments::MarketDependencies> {
        Ok(crate::instruments::MarketDependencies::new())
    }

    crate::impl_instrument_base!(InstrumentType::Bond, *crate::pricer::Family::unregistered());

    fn default_model(&self) -> ModelKey {
        ModelKey::Discounting
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validation_calls.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn resolve_pricing_as_of(
        &self,
        _market: &MarketContext,
        _requested: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::dates::Date> {
        Ok(self.effective_as_of)
    }

    fn pricing_as_of_rule(&self) -> &'static str {
        "fixed_effective_as_of"
    }

    fn base_value(
        &self,
        _market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        assert_eq!(as_of, self.effective_as_of);
        Ok(finstack_quant_core::money::Money::new(
            self.raw_value,
            finstack_quant_core::currency::Currency::USD,
        )
        .expect("valid money fixture"))
    }

    fn base_value_raw(
        &self,
        _market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        assert_eq!(as_of, self.effective_as_of);
        self.raw_calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.raw_value)
    }

    fn base_value_raw_with_currency(
        &self,
        _market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        assert_eq!(as_of, self.effective_as_of);
        self.raw_calls.fetch_add(1, Ordering::SeqCst);
        Ok((self.raw_value, finstack_quant_core::currency::Currency::USD))
    }

    fn get_scenario_pricing_overrides(
        &self,
    ) -> Option<&crate::instruments::pricing_overrides::ScenarioPricingOverrides> {
        Some(&self.scenario)
    }
}

struct CountingBondPricer {
    calls: Arc<AtomicUsize>,
}

impl Pricer for CountingBondPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Bond, ModelKey::Discounting)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        _market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<crate::results::ValuationResult, PricingError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(crate::results::ValuationResult::stamped(
            instrument.id(),
            as_of,
            finstack_quant_core::money::Money::from((
                100_i64,
                finstack_quant_core::currency::Currency::USD,
            )),
        ))
    }
}

#[test]
fn canonical_pricing_routes_validate_before_dispatch_or_model_resolution() {
    use crate::instruments::Instrument;
    use time::macros::date;

    let base_calls = Arc::new(AtomicUsize::new(0));
    let raw_calls = Arc::new(AtomicUsize::new(0));
    let pricer_calls = Arc::new(AtomicUsize::new(0));
    let instrument = InvalidTestInstrument {
        id: finstack_quant_core::types::InstrumentId::new("INVALID-TEST"),
        attributes: finstack_quant_core::types::Attributes::default(),
        base_calls: Arc::clone(&base_calls),
        raw_calls: Arc::clone(&raw_calls),
    };
    let market = MarketContext::new();
    let as_of = date!(2025 - 01 - 15);
    let mut registry = PricerRegistry::new();
    registry
        .register(CountingBondPricer {
            calls: Arc::clone(&pricer_calls),
        })
        .expect("unique test pricer registration");

    let registry_err = registry
        .price_with_metrics(
            &instrument,
            ModelKey::Discounting,
            &market,
            as_of,
            &[],
            crate::instruments::PricingOptions::default(),
        )
        .expect_err("invalid registry request must fail validation");
    assert!(matches!(registry_err, PricingError::InvalidInput { .. }));

    let metric_err = registry
        .price_with_metrics(
            &instrument,
            ModelKey::Discounting,
            &market,
            as_of,
            &[crate::metrics::MetricId::Dv01],
            crate::instruments::PricingOptions::default(),
        )
        .expect_err("invalid metric request must fail validation");
    assert!(matches!(metric_err, PricingError::InvalidInput { .. }));

    let raw_err = registry
        .price_raw(&instrument, ModelKey::Discounting, &market, as_of)
        .expect_err("invalid raw request must fail validation");
    assert!(matches!(raw_err, PricingError::InvalidInput { .. }));

    let unknown_model_err = registry
        .price_with_metrics(
            &instrument,
            ModelKey::HazardRate,
            &market,
            as_of,
            &[],
            crate::instruments::PricingOptions::default(),
        )
        .expect_err("validation must precede unknown-model resolution");
    assert!(matches!(
        unknown_model_err,
        PricingError::InvalidInput { .. }
    ));

    let registry = Arc::new(registry);
    let trait_err = instrument
        .price_with_metrics(
            &market,
            as_of,
            &[],
            crate::instruments::PricingOptions::default().with_registry(registry),
        )
        .expect_err("trait pricing request must fail validation");
    assert!(matches!(trait_err, PricingError::InvalidInput { .. }));

    let value_err = instrument
        .value(&market, as_of)
        .expect_err("direct value request must fail validation");
    assert!(matches!(
        value_err,
        finstack_quant_core::Error::Validation(_)
    ));

    let raw_value_err = instrument
        .value_raw(&market, as_of)
        .expect_err("direct raw value request must fail validation");
    assert!(matches!(
        raw_value_err,
        finstack_quant_core::Error::Validation(_)
    ));

    let raw_currency_err = instrument
        .value_raw_with_currency(&market, as_of)
        .expect_err("currency-aware raw value request must fail validation");
    assert!(matches!(
        raw_currency_err,
        finstack_quant_core::Error::Validation(_)
    ));

    assert_eq!(pricer_calls.load(Ordering::SeqCst), 0);
    assert_eq!(base_calls.load(Ordering::SeqCst), 0);
    assert_eq!(raw_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn raw_lifecycle_preserves_precision_resolves_date_and_applies_scenario_once() {
    use crate::instruments::Instrument;
    use time::macros::date;

    let requested_as_of = date!(2025 - 01 - 15);
    let effective_as_of = date!(2025 - 01 - 17);
    let raw_value = 123.456_789_123;
    let raw_calls = Arc::new(AtomicUsize::new(0));
    let validation_calls = Arc::new(AtomicUsize::new(0));
    let instrument = RawLifecycleInstrument {
        id: finstack_quant_core::types::InstrumentId::new("RAW-LIFECYCLE"),
        attributes: finstack_quant_core::types::Attributes::default(),
        raw_value,
        effective_as_of,
        raw_calls: Arc::clone(&raw_calls),
        validation_calls: Arc::clone(&validation_calls),
        scenario: crate::instruments::pricing_overrides::ScenarioPricingOverrides::default()
            .with_scenario_price_shock_decimal(-0.10),
    };
    let market = MarketContext::new();
    let mut registry = PricerRegistry::new();
    registry
        .register(crate::instruments::pricing::GenericInstrumentPricer::<
            RawLifecycleInstrument,
        >::discounting(InstrumentType::Bond))
        .expect("unique test pricer registration");

    let base_raw = instrument
        .base_value_raw(&market, effective_as_of)
        .expect("unchecked raw kernel");
    let direct_raw = instrument
        .value_raw(&market, requested_as_of)
        .expect("direct raw lifecycle");
    let (direct_raw_with_currency, direct_currency) = instrument
        .value_raw_with_currency(&market, requested_as_of)
        .expect("currency-aware direct raw lifecycle");
    let registry_raw = registry
        .price_raw(&instrument, ModelKey::Discounting, &market, requested_as_of)
        .expect("registry raw lifecycle");
    let result = registry
        .price_with_metrics(
            &instrument,
            ModelKey::Discounting,
            &market,
            requested_as_of,
            &[],
            crate::instruments::PricingOptions::default(),
        )
        .expect("registry money lifecycle");
    let before_preparation = validation_calls.load(Ordering::SeqCst);
    let prepared = crate::instruments::lifecycle::ValidatedPricingLifecycle::from_box(Box::new(
        instrument.clone(),
    )
        as Box<dyn Instrument>)
    .expect("prepare pricing lifecycle");
    let prepared_result = registry
        .price_validated_with_metrics(
            prepared.borrowed(),
            ModelKey::Discounting,
            &market,
            requested_as_of,
            &[],
            crate::instruments::PricingOptions::default(),
        )
        .expect("prepared money lifecycle");
    assert_eq!(prepared_result.value, result.value);
    assert_eq!(prepared_result.as_of, result.as_of);
    assert_eq!(
        validation_calls.load(Ordering::SeqCst),
        before_preparation + 1
    );
    let mut metric_context = crate::metrics::MetricContext::new(
        Arc::new(instrument),
        Arc::new(market.clone()),
        effective_as_of,
        result.value,
        crate::metrics::MetricContext::default_config(),
    );
    metric_context.set_pricer_dispatch(PricingDispatch::registered(
        ModelKey::Discounting,
        Arc::new(registry),
    ));
    let metric_reprice = metric_context
        .reprice_money(&market, requested_as_of)
        .expect("metric scenario lifecycle");

    assert_eq!(base_raw, raw_value);
    // The fixture's 10% haircut on 123.456789123 USD, before money
    // rounding, represented at the precision of the binary64 inputs.
    let expected = 111.111_110_210_699_99;
    assert_eq!(direct_raw, expected);
    assert_eq!(direct_raw_with_currency, expected);
    assert_eq!(
        direct_currency,
        finstack_quant_core::currency::Currency::USD
    );
    assert_eq!(registry_raw, expected);
    assert_eq!(result.as_of, effective_as_of);
    assert_eq!(result.value.currency(), direct_currency);
    assert!((result.value.amount() - expected).abs() < 1e-12);
    assert_eq!(metric_reprice, result.value);
    assert_eq!(raw_calls.load(Ordering::SeqCst), 4);
}

#[derive(Clone)]
struct MoneyOnlyInstrument {
    id: finstack_quant_core::types::InstrumentId,
    attributes: finstack_quant_core::types::Attributes,
}

crate::impl_empty_cashflow_provider!(
    MoneyOnlyInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for MoneyOnlyInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<crate::instruments::MarketDependencies> {
        Ok(crate::instruments::MarketDependencies::new())
    }
    crate::impl_instrument_base!(InstrumentType::Bond, *crate::pricer::Family::unregistered());
    fn default_model(&self) -> ModelKey {
        ModelKey::Discounting
    }
    fn base_value(
        &self,
        _market: &MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        Ok(finstack_quant_core::money::Money::from((
            100_i64,
            finstack_quant_core::currency::Currency::USD,
        )))
    }
}

struct MoneyOnlyPricer;

impl Pricer for MoneyOnlyPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Bond, ModelKey::Discounting)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        _market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<crate::results::ValuationResult, PricingError> {
        Ok(crate::results::ValuationResult::stamped(
            instrument.id(),
            as_of,
            finstack_quant_core::money::Money::from((
                100_i64,
                finstack_quant_core::currency::Currency::USD,
            )),
        ))
    }
}

#[test]
fn money_only_instrument_and_pricer_reject_raw_without_fallback() {
    let inst = MoneyOnlyInstrument {
        id: finstack_quant_core::types::InstrumentId::new("MONEY-ONLY"),
        attributes: finstack_quant_core::types::Attributes::default(),
    };
    let market = MarketContext::new();
    let as_of = time::macros::date!(2025 - 01 - 15);

    assert!(inst.base_value(&market, as_of).is_ok());
    assert!(inst.base_value_raw(&market, as_of).is_err());
    assert!(inst.base_value_raw_with_currency(&market, as_of).is_err());
    assert!(inst.value_raw(&market, as_of).is_err());
    assert!(inst.value_raw_with_currency(&market, as_of).is_err());

    let pricer = MoneyOnlyPricer;
    assert!(pricer.price_dyn(&inst, &market, as_of).is_ok());
    assert!(pricer.price_raw_dyn(&inst, &market, as_of).is_err());
    assert!(
        pricer
            .price_raw_with_currency_dyn(&inst, &market, as_of)
            .is_err()
    );
}

#[derive(Clone)]
struct FailingAsOfInstrument {
    id: finstack_quant_core::types::InstrumentId,
    attributes: finstack_quant_core::types::Attributes,
}

crate::impl_empty_cashflow_provider!(
    FailingAsOfInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for FailingAsOfInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<crate::instruments::MarketDependencies> {
        Ok(crate::instruments::MarketDependencies::new())
    }
    crate::impl_instrument_base!(InstrumentType::Bond, *crate::pricer::Family::unregistered());
    fn default_model(&self) -> ModelKey {
        ModelKey::Discounting
    }
    fn resolve_pricing_as_of(
        &self,
        _market: &MarketContext,
        _requested: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::dates::Date> {
        Err(finstack_quant_core::Error::Validation(
            "effective valuation date cannot be resolved".into(),
        ))
    }
    fn base_value(
        &self,
        _market: &MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        Ok(finstack_quant_core::money::Money::from((
            100_i64,
            finstack_quant_core::currency::Currency::USD,
        )))
    }
    fn base_value_raw_with_currency(
        &self,
        _market: &MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((100.0, finstack_quant_core::currency::Currency::USD))
    }
}

#[test]
fn fallible_resolve_pricing_as_of_propagates_across_lifecycle() {
    let inst = FailingAsOfInstrument {
        id: finstack_quant_core::types::InstrumentId::new("FAIL-ASOF"),
        attributes: finstack_quant_core::types::Attributes::default(),
    };
    let market = MarketContext::new();
    let as_of = time::macros::date!(2025 - 01 - 15);
    let mut registry = PricerRegistry::new();
    registry
        .register(crate::instruments::pricing::GenericInstrumentPricer::<
            FailingAsOfInstrument,
        >::discounting(InstrumentType::Bond))
        .expect("register test pricer");

    assert!(inst.value(&market, as_of).is_err());
    assert!(inst.value_raw(&market, as_of).is_err());
    assert!(inst.value_raw_with_currency(&market, as_of).is_err());
    assert!(
        registry
            .price_with_metrics(
                &inst,
                ModelKey::Discounting,
                &market,
                as_of,
                &[],
                crate::instruments::PricingOptions::default(),
            )
            .is_err()
    );
    assert!(
        registry
            .price_raw(&inst, ModelKey::Discounting, &market, as_of)
            .is_err()
    );
}

#[test]
fn family_default_dispatch_rejects_unregistered_instrument_without_direct_value_bypass() {
    let inst = MoneyOnlyInstrument {
        id: finstack_quant_core::types::InstrumentId::new("UNREGISTERED"),
        attributes: finstack_quant_core::types::Attributes::default(),
    };
    let market = MarketContext::new();
    let as_of = time::macros::date!(2025 - 01 - 15);
    // Unregistered family has no registered pricer; FamilyDefault must fail rather than bypass.
    let err = PricingDispatch::FamilyDefault
        .price_money(
            &inst,
            &market,
            as_of,
            crate::instruments::PricingOptions::default(),
        )
        .expect_err("unregistered instrument must not bypass registry via direct value()");
    assert!(
        err.to_string().contains("pricer:bond:discounting"),
        "unexpected error: {err}"
    );
}

#[derive(Clone)]
struct ProvenanceProbeInstrument {
    id: finstack_quant_core::types::InstrumentId,
    attributes: finstack_quant_core::types::Attributes,
    overrides: crate::instruments::pricing_overrides::InstrumentPricingOverrides,
}

crate::impl_empty_cashflow_provider!(
    ProvenanceProbeInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for ProvenanceProbeInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<crate::instruments::MarketDependencies> {
        let mut deps = crate::instruments::MarketDependencies::new();
        deps.add_discount_curve("USD-OIS");
        deps.add_credit_curve("MISSING-OPTIONAL-CREDIT");
        deps.add_volatility_dependency(crate::instruments::VolatilityDependency::new(
            "SPX-VOL",
            None,
            Some(100.0),
        ));
        Ok(deps)
    }
    crate::impl_instrument_base!(
        InstrumentType::EquityOption,
        *crate::pricer::Family::unregistered()
    );
    fn default_model(&self) -> ModelKey {
        ModelKey::Discounting
    }
    fn pricing_as_of_rule(&self) -> &'static str {
        "probe_as_of_rule"
    }
    fn base_value(
        &self,
        _market: &MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        Ok(finstack_quant_core::money::Money::from((
            10_i64,
            finstack_quant_core::currency::Currency::USD,
        )))
    }
    fn base_value_raw_with_currency(
        &self,
        _market: &MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((10.0, finstack_quant_core::currency::Currency::USD))
    }
    fn get_instrument_pricing_overrides(
        &self,
    ) -> Option<&crate::instruments::pricing_overrides::InstrumentPricingOverrides> {
        Some(&self.overrides)
    }
    fn get_instrument_pricing_overrides_mut(
        &mut self,
    ) -> Option<&mut crate::instruments::pricing_overrides::InstrumentPricingOverrides> {
        Some(&mut self.overrides)
    }
}

#[test]
fn valuation_provenance_records_effective_as_of_rule_and_active_bindings() {
    use crate::results::ActiveBindingNamespace;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = time::macros::date!(2025 - 01 - 15);
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc");
    let surface = VolSurface::builder("SPX-VOL")
        .expiries(&[1.0])
        .secondary_values(&[100.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20])
        .build()
        .expect("surface");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert disc")
        .insert_surface(surface);

    let mut registry = PricerRegistry::new();
    registry
        .register(crate::instruments::pricing::GenericInstrumentPricer::<
            ProvenanceProbeInstrument,
        >::discounting(InstrumentType::EquityOption))
        .expect("register probe");

    // Case 1: market vol surface active; absent optional credit curve omitted.
    let probe = ProvenanceProbeInstrument {
        id: finstack_quant_core::types::InstrumentId::new("PROBE-1"),
        attributes: finstack_quant_core::types::Attributes::default(),
        overrides: crate::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
    };
    let res = registry
        .price_with_metrics(
            &probe,
            ModelKey::Discounting,
            &market,
            as_of,
            &[],
            crate::instruments::PricingOptions::default(),
        )
        .expect("price probe");
    let prov = res.provenance.expect("provenance");
    assert_eq!(
        prov.effective_as_of_rule.as_deref(),
        Some("probe_as_of_rule")
    );
    assert!(prov.active_bindings.iter().any(|b| {
        b.namespace == ActiveBindingNamespace::DiscountCurve
            && b.id == "USD-OIS"
            && b.role == "discount"
    }));
    assert!(prov.active_bindings.iter().any(|b| {
        b.namespace == ActiveBindingNamespace::VolSurface
            && b.id == "SPX-VOL"
            && b.role == "volatility"
    }));
    assert!(
        !prov
            .active_bindings
            .iter()
            .any(|b| b.id == "MISSING-OPTIONAL-CREDIT")
    );

    // Case 2: scalar implied_volatility override bypasses market vol surface.
    let mut overridden = probe;
    overridden.overrides.market_quotes.implied_volatility = Some(0.25);
    let res_override = registry
        .price_with_metrics(
            &overridden,
            ModelKey::Discounting,
            &market,
            as_of,
            &[],
            crate::instruments::PricingOptions::default(),
        )
        .expect("price overridden probe");
    let prov_override = res_override.provenance.expect("provenance");
    assert!(prov_override.active_bindings.iter().any(|b| {
        b.namespace == ActiveBindingNamespace::InstrumentOverride && b.role == "volatility"
    }));
    assert!(
        !prov_override
            .active_bindings
            .iter()
            .any(|b| b.namespace == ActiveBindingNamespace::VolSurface)
    );
}
