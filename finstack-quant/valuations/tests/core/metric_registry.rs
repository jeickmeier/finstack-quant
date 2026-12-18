//! Metric registration, ordering, diagnostics and basis discovery over
//! production instruments. Registry probes below have no pricing logic.
use super::registry::{BOND_DV01, fixed_test_bond, flat_discount_curve};
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_valuations::instruments::{Instrument, rates::basis_swap::BasisSwap};
use finstack_quant_valuations::metrics::sensitivities::dv01::{
    Dv01CalculatorConfig, UnifiedDv01Calculator,
};
use finstack_quant_valuations::metrics::{
    DuplicateMetricRegistration, MetricAggregation, MetricBasis, MetricCalculator, MetricContext,
    MetricId, MetricRegistry, ShockBasis,
};
use finstack_quant_valuations::pricer::InstrumentType;
use finstack_quant_valuations_core::metrics::PricerPublishedMetric;
use std::sync::Arc;
use time::macros::date;

fn create_test_context() -> MetricContext {
    let bond = Arc::new(fixed_test_bond());
    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-TREASURY", as_of))
        .expect("market");
    let value = bond.value(&market, as_of).expect("bond value");
    MetricContext::new(
        bond,
        Arc::new(market),
        as_of,
        value,
        MetricContext::default_config(),
    )
}

fn combined() -> UnifiedDv01Calculator {
    UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined())
}

#[test]
fn duplicate_registration_is_rejected_and_replace_is_explicit() {
    let mut registry = MetricRegistry::new();
    registry
        .register_metric(MetricId::Dv01, Arc::new(combined()), &[])
        .expect("first owner");
    let published = Arc::new(PricerPublishedMetric::new(MetricId::Dv01));
    let error = registry
        .register_metric(
            MetricId::Dv01,
            Arc::<PricerPublishedMetric>::clone(&published),
            &[],
        )
        .expect_err("duplicate owner");
    assert_eq!(
        error,
        DuplicateMetricRegistration {
            metric: MetricId::Dv01,
            instrument: None
        }
    );
    let result = registry
        .compute(&[MetricId::Dv01], &mut create_test_context())
        .expect("original rate calculator");
    assert!((result["dv01"] - BOND_DV01).abs() < 1e-9);
    registry.replace_metric(MetricId::Dv01, published, &[]);
    let error = registry
        .compute(&[MetricId::Dv01], &mut create_test_context())
        .expect_err("no published metric");
    assert!(error.to_string().contains("did not produce it"), "{error}");
}

#[test]
fn test_strict_mode_unknown_metric() {
    let registry = MetricRegistry::new();
    let mut context = create_test_context();

    // Request unknown metric in strict mode (default)
    let result = registry.compute(&[MetricId::Dv01], &mut context);

    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(matches!(
        err,
        finstack_quant_core::Error::UnknownMetric { .. }
    ));

    // Extract metric_id from error
    if let finstack_quant_core::Error::UnknownMetric { metric_id, .. } = err {
        assert_eq!(metric_id, "dv01");
    }
}

#[test]
fn test_strict_mode_calculation_failure() {
    let mut registry = MetricRegistry::new();
    registry
        .register_metric(
            MetricId::Dv01,
            Arc::new(PricerPublishedMetric::new(MetricId::Dv01)),
            &[], // Applies to all instruments
        )
        .expect("unique test metric registration");

    let mut context = create_test_context();

    // Request metric that fails in strict mode
    let result = registry.compute(&[MetricId::Dv01], &mut context);

    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(matches!(
        err,
        finstack_quant_core::Error::MetricCalculationFailed { .. }
    ));

    // Extract metric_id from error
    if let finstack_quant_core::Error::MetricCalculationFailed { metric_id, .. } = err {
        assert_eq!(metric_id, "dv01");
    }
}

#[test]
fn nonfinite_metric_output_names_the_metric() {
    // Exercise the registry's validation of an invalid extension output.
    struct NonfiniteOutput;
    impl MetricCalculator for NonfiniteOutput {
        fn calculate(&self, _: &mut MetricContext) -> finstack_quant_core::Result<f64> {
            Ok(f64::NAN)
        }
    }
    let mut registry = MetricRegistry::new();
    let id = MetricId::custom("invalid_output");
    registry
        .register_metric(id.clone(), Arc::new(NonfiniteOutput), &[])
        .expect("register invalid extension");
    let err = registry
        .compute(&[id], &mut create_test_context())
        .expect_err("nonfinite output");
    assert!(
        matches!(err, finstack_quant_core::Error::MetricCalculationFailed { metric_id, .. } if metric_id == "invalid_output")
    );
}

#[test]
fn dv01_rejects_one_missing_forward_curve() {
    let swap = BasisSwap::example().expect("two floating legs");
    let as_of = date!(2024 - 01 - 02);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("discount"))
        .expect("market")
        .insert(
            ForwardCurve::flat("USD-SOFR-3M", as_of, 0.05, DayCount::Act365F)
                .expect("first projection"),
        )
        .expect("market");
    let err = combined()
        .collect_curves(&swap, &market)
        .expect_err("1m projection unavailable");
    assert!(err.to_string().contains("missing: USD-SOFR-1M)"), "{err}");
}

#[test]
fn test_strict_mode_not_applicable() {
    let mut registry = MetricRegistry::new();
    registry
        .register_metric(
            MetricId::Dv01,
            Arc::new(combined()),
            &[InstrumentType::Irs], // Only applies to IRS, not Bond
        )
        .expect("unique test metric registration");

    let mut context = create_test_context();

    // Request metric not applicable to Bond
    let result = registry.compute(&[MetricId::Dv01], &mut context);

    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(matches!(
        err,
        finstack_quant_core::Error::MetricNotApplicable { .. }
    ));

    // Extract fields from error
    if let finstack_quant_core::Error::MetricNotApplicable {
        metric_id,
        instrument_type,
    } = err
    {
        assert_eq!(metric_id, "dv01");
        // InstrumentType::Bond displays as "bond" (snake_case)
        assert_eq!(instrument_type, "bond");
    }
}

// A registry extension may depend on another metric. Reading the actual
// dependent value fails if the registry invokes this node out of order.
struct ReadsDependency(MetricId);

impl MetricCalculator for ReadsDependency {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        context.computed_metric(&self.0)
    }

    fn dependencies(&self) -> &[MetricId] {
        std::slice::from_ref(&self.0)
    }
}

#[test]
fn cyclic_dependencies_report_the_entire_path() {
    for cycle in [
        vec!["metric_a", "metric_b"],
        vec!["metric_a", "metric_b", "metric_c"],
    ] {
        let mut registry = MetricRegistry::new();
        for (&name, &next) in cycle.iter().zip(cycle.iter().cycle().skip(1)) {
            registry
                .register_metric(
                    MetricId::custom(name),
                    Arc::new(ReadsDependency(MetricId::custom(next))),
                    &[],
                )
                .expect("distinct node");
        }
        let error = registry
            .compute(&[MetricId::custom("metric_a")], &mut create_test_context())
            .expect_err("dependency cycle");
        let finstack_quant_core::Error::CircularDependency { path } = error else {
            panic!("unexpected error: {error}")
        };
        for name in cycle {
            assert!(path.iter().any(|entry| entry.contains(name)), "{path:?}");
        }
    }
}

#[test]
fn test_dependency_ordering() {
    let mut registry = MetricRegistry::new();
    let first = MetricId::custom("first");
    let second = MetricId::custom("second");
    registry
        .register_metric(
            first.clone(),
            Arc::new(ReadsDependency(second.clone())),
            &[],
        )
        .expect("first");
    registry
        .register_metric(second, Arc::new(ReadsDependency(MetricId::Dv01)), &[])
        .expect("second");
    registry
        .register_metric(MetricId::Dv01, Arc::new(combined()), &[])
        .expect("DV01");
    let result = registry
        .compute(&[first], &mut create_test_context())
        .expect("all dependencies precede the reader");
    assert!((result["first"] - BOND_DV01).abs() < 1e-9);
}

#[test]
fn aggregation_requires_a_declared_owner_and_a_real_quantity_factor() {
    let mut registry = MetricRegistry::new();
    let bond = fixed_test_bond();
    let calculator = || Arc::new(PricerPublishedMetric::new(MetricId::Delta));
    registry
        .register_metric_as(
            MetricId::Delta,
            calculator(),
            &[bond.key()],
            Some(MetricAggregation::FactorQuantity),
        )
        .unwrap();
    let named = MetricId::composite(&MetricId::Delta, &["AAPL"]);
    let empty = MetricId::composite(&MetricId::Delta, &[""]);
    let anonymous = MetricId::composite(&MetricId::Delta, &["leg1"]);
    let basis = registry.metric_basis(&named, &bond).unwrap();
    assert!(basis.is_additive(&named));
    assert!(!basis.is_additive(&MetricId::Delta));
    assert!(!basis.is_additive(&empty));
    assert!(
        !MetricBasis::new(MetricAggregation::PositionOnly, ShockBasis::None)
            .is_additive(&anonymous)
    );
    assert_eq!(registry.metric_basis(&MetricId::Delta, &bond), Some(basis));
    assert_eq!(registry.metric_basis(&MetricId::Gamma, &bond), None);

    // Exact overrides must not inherit the base owner's unit.
    registry.replace_metric(named.clone(), calculator(), &[bond.key()]);
    assert_eq!(registry.metric_basis(&named, &bond), None);
    registry.replace_metric(MetricId::Delta, calculator(), &[bond.key()]);
    assert_eq!(registry.metric_basis(&MetricId::Delta, &bond), None);
}

#[test]
fn rate_discovery_is_shared_across_buckets_but_never_across_owners() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Replay(AtomicUsize);
    impl MetricCalculator for Replay {
        fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
            UnifiedDv01Calculator::new(Dv01CalculatorConfig::triangular_key_rate())
                .calculate(context)
        }

        fn rate_shock_basis(
            &self,
            _instrument: &dyn Instrument,
            _market: &MarketContext,
        ) -> Option<ShockBasis> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Some(ShockBasis::RateQuote)
        }
    }

    let mut registry = MetricRegistry::new();
    let bond = fixed_test_bond();
    let replay = Arc::new(Replay(AtomicUsize::new(0)));
    registry
        .register_metric(
            MetricId::BucketedDv01,
            Arc::<Replay>::clone(&replay),
            &[bond.key()],
        )
        .unwrap();
    let ids = ["2y", "5y", "10y"]
        .map(|tenor| MetricId::composite(&MetricId::BucketedDv01, &["USD-OIS", tenor]));
    registry
        .register_metric(
            ids[2].clone(),
            Arc::new(PricerPublishedMetric::new(ids[2].clone())),
            &[bond.key()],
        )
        .unwrap();
    let market = MarketContext::new();
    let bases = registry.metric_bases_in_market(ids.iter(), &bond, &market);
    assert_eq!(bases[&ids[0]].shock, ShockBasis::RateQuote);
    assert_eq!(bases[&ids[1]].shock, ShockBasis::RateQuote);
    assert_eq!(bases[&ids[2]].shock, ShockBasis::DirectRate);
    assert_eq!(replay.0.load(Ordering::Relaxed), 1);
    assert_eq!(
        registry.metric_basis_in_market(&ids[0], &bond, &market),
        Some(bases[&ids[0]])
    );
    assert_eq!(replay.0.load(Ordering::Relaxed), 2);
}

#[test]
fn direct_rate_roles_and_separate_curve_reprices_are_distinct() {
    let bond = fixed_test_bond();
    let market = MarketContext::new();
    for (config, expected) in [
        (
            Dv01CalculatorConfig::parallel_combined(),
            ShockBasis::DirectRate,
        ),
        (
            Dv01CalculatorConfig::parallel_discount_only(),
            ShockBasis::DiscountRate,
        ),
        (
            Dv01CalculatorConfig::parallel_forward_only(),
            ShockBasis::ForwardRate,
        ),
        (
            Dv01CalculatorConfig::parallel_per_curve(),
            ShockBasis::PerCurveRate,
        ),
    ] {
        let mut registry = MetricRegistry::new();
        registry
            .register_metric(
                MetricId::Pv01,
                Arc::new(UnifiedDv01Calculator::new(config)),
                &[bond.key()],
            )
            .unwrap();
        let basis = registry
            .metric_basis_in_market(&MetricId::Pv01, &bond, &market)
            .unwrap();
        assert_eq!(basis.shock, expected);
    }
}
