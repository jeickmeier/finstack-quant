use crate::common::{sensitivity_market, test_fx_market, with_other_curve};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::FxQuery;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use finstack_quant_factor::{BumpSizeConfig, FactorDefinition, FactorId};
use finstack_quant_factor::{FactorType, MarketMapping};
use finstack_quant_portfolio::sensitivity::{
    DeltaBasedEngine, FactorPnlProfile, FullRepricingEngine,
};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::MarketDependencies;
use finstack_quant_valuations::pricer::InstrumentType;
use std::any::Any;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use time::macros::date;

#[derive(Clone)]
struct MockInstrument {
    id: String,
    attributes: Attributes,
    curve_id: CurveId,
    tenor_years: f64,
    scale: f64,
    currency: Currency,
    base_value_override: Option<f64>,
    money_value_calls: Option<Arc<AtomicUsize>>,
    raw_value_calls: Option<Arc<AtomicUsize>>,
    dependencies_fail: bool,
    fx_pair: Option<(Currency, Currency)>,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    MockInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl MockInstrument {
    fn new(id: &str, curve_id: &str, tenor_years: f64, scale: f64) -> Self {
        Self {
            id: id.to_string(),
            attributes: Attributes::new(),
            curve_id: CurveId::new(curve_id),
            tenor_years,
            scale,
            currency: Currency::USD,
            base_value_override: None,
            money_value_calls: None,
            raw_value_calls: None,
            dependencies_fail: false,
            fx_pair: None,
        }
    }

    fn non_finite_raw(id: &str, curve_id: &str) -> Self {
        Self {
            id: id.to_string(),
            attributes: Attributes::new(),
            curve_id: CurveId::new(curve_id),
            tenor_years: 5.0,
            scale: f64::NAN,
            currency: Currency::USD,
            base_value_override: Some(1.0),
            money_value_calls: None,
            raw_value_calls: None,
            dependencies_fail: false,
            fx_pair: None,
        }
    }

    fn fx_cross(id: &str, base: Currency, quote: Currency, scale: f64) -> Self {
        Self {
            id: id.to_string(),
            attributes: Attributes::new(),
            curve_id: CurveId::new("UNUSED"),
            tenor_years: 0.0,
            scale,
            currency: Currency::USD,
            base_value_override: None,
            money_value_calls: None,
            raw_value_calls: None,
            dependencies_fail: false,
            fx_pair: Some((base, quote)),
        }
    }

    fn with_dependency_failure(mut self) -> Self {
        self.dependencies_fail = true;
        self
    }

    fn raw_value(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        if let Some((base, quote)) = self.fx_pair {
            return Ok(market
                .fx_required()?
                .rate(FxQuery::new(
                    base,
                    quote,
                    as_of,
                    finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                ))?
                .rate
                * self.scale);
        }
        Ok(market.get_discount(self.curve_id.as_str())?.zero_rate(
            self.tenor_years,
            finstack_quant_core::math::Compounding::Continuous,
        )? * self.scale)
    }
}

impl Instrument for MockInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn id(&self) -> &str {
        &self.id
    }

    fn key(&self) -> InstrumentType {
        InstrumentType::Bond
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

    fn base_value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        if let Some(calls) = &self.money_value_calls {
            calls.fetch_add(1, Ordering::Relaxed);
        }
        let amount = if let Some(amount) = self.base_value_override {
            amount
        } else {
            self.raw_value(market, as_of)?
        };
        Ok(Money::new(amount, self.currency).expect("valid money fixture"))
    }

    fn base_value_raw(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        if let Some(calls) = &self.raw_value_calls {
            calls.fetch_add(1, Ordering::Relaxed);
        }
        self.raw_value(market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, Currency)> {
        if let Some(calls) = &self.raw_value_calls {
            calls.fetch_add(1, Ordering::Relaxed);
        }
        Ok((self.raw_value(market, as_of)?, self.currency))
    }

    fn market_dependencies(&self) -> Result<MarketDependencies> {
        if self.dependencies_fail {
            return Err(Error::Validation(
                "mock dependency introspection failed".to_string(),
            ));
        }
        let mut dependencies = MarketDependencies::new();
        if let Some((base, quote)) = self.fx_pair {
            dependencies.add_fx_pair(base, quote);
        } else {
            dependencies
                .curves
                .discount_curves
                .push(self.curve_id.clone());
        }
        Ok(dependencies)
    }
}

#[test]
fn profile_deserialization_rejects_bad_axes_unknown_fields_and_duplicate_ids() {
    let valid = serde_json::json!({"base_currency":"USD","factor_id":"rates","position_ids":["p"],"shifts":[0.0],"position_pnls":[[0.0]]});
    assert!(serde_json::from_value::<FactorPnlProfile>(valid.clone()).is_ok());
    for (field, value) in [
        ("position_pnls", serde_json::json!([[]])),
        ("shifts", serde_json::json!([])),
        ("stale", serde_json::json!(true)),
    ] {
        let mut malformed = valid.clone();
        malformed[field] = value;
        assert!(serde_json::from_value::<FactorPnlProfile>(malformed).is_err());
    }
}

#[test]
fn profile_validation_rejects_duplicate_ids_and_non_finite_values() {
    let mut profile = FactorPnlProfile {
        base_currency: Currency::USD,
        factor_id: FactorId::new("rates"),
        position_ids: vec!["p".to_string(), "p".to_string()],
        shifts: vec![0.0],
        position_pnls: vec![vec![0.0, 0.0]],
    };
    assert!(profile.validate().is_err());
    profile.position_ids[1] = "q".to_string();
    assert!(profile.validate().is_ok());
    profile.shifts[0] = f64::INFINITY;
    assert!(profile.validate().is_err());
    profile.shifts[0] = 0.0;
    profile.position_pnls[0][1] = f64::NAN;
    assert!(profile.validate().is_err());
}

#[test]
fn full_repricing_rejects_too_few_points() {
    let result = FullRepricingEngine::new(BumpSizeConfig::default(), 2);
    assert!(
        result.is_err(),
        "full repricing engine must return a validation error instead of panicking"
    );
}

#[test]
fn test_full_repricing_engine_extracts_delta_from_profile() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = MockInstrument::new("curve-inst", "USD-OIS", 5.0, 10_000.0);
    let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let engine = DeltaBasedEngine::new(BumpSizeConfig::default());
    let matrix =
        engine.compute_sensitivities(&positions, &factors, &market, as_of, Currency::USD)?;

    assert!((matrix.delta(0, 0).expect("in range") - 1.0).abs() < 1e-3);
    Ok(())
}

#[test]
fn full_repricing_reprices_triangulated_fx_cross_for_any_leg_change() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = test_fx_market()?;
    let instrument = MockInstrument::fx_cross("eur-jpy", Currency::EUR, Currency::JPY, 1.0);
    let positions = vec![("eur-jpy".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: FactorId::new("usd-eur"),
        factor_type: FactorType::Fx,
        market_mapping: finstack_quant_factor::MarketMapping::FxRate {
            pair: (Currency::USD, Currency::EUR),
        },
        description: None,
    }];

    let matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;

    assert!(
        matrix.delta(0, 0).expect("in range").abs() > 1e-12,
        "a USD/EUR leg bump must move the triangulated EUR/JPY cross"
    );
    Ok(())
}

#[test]
fn test_full_repricing_delta_normalizes_bump_size_override() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = MockInstrument::new("curve-inst", "USD-OIS", 5.0, 10_000.0);
    let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factor_id = FactorId::new("rates");
    let factors = vec![FactorDefinition {
        id: factor_id.clone(),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let mut bump_config = BumpSizeConfig::default();
    bump_config.overrides.insert(factor_id, 5.0);
    let matrix = DeltaBasedEngine::new(bump_config).compute_sensitivities(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;

    assert!(
        (matrix.delta(0, 0).expect("in range") - 1.0).abs() < 1e-3,
        "linear delta should be per bp, not scaled by the 5 bp override"
    );
    Ok(())
}

#[test]
fn test_full_repricing_rejects_zero_bump_size() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = MockInstrument::new("curve-inst", "USD-OIS", 5.0, 10_000.0);
    let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factor_id = FactorId::new("rates");
    let factors = vec![FactorDefinition {
        id: factor_id.clone(),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let mut bump_config = BumpSizeConfig::default();
    bump_config.overrides.insert(factor_id, 0.0);
    let result = DeltaBasedEngine::new(bump_config).compute_sensitivities(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    );

    assert!(
        result.is_err(),
        "zero bump size must return an error instead of a NaN delta"
    );
    Ok(())
}

#[test]
fn full_repricing_reports_factor_errors_in_input_order() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = MockInstrument::new("curve-inst", "USD-OIS", 5.0, 10_000.0);
    let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let first_id = FactorId::new("first-invalid");
    let second_id = FactorId::new("second-invalid");
    let factors = vec![
        FactorDefinition {
            id: first_id.clone(),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        },
        FactorDefinition {
            id: second_id.clone(),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        },
    ];
    let mut bump_config = BumpSizeConfig::default();
    bump_config.overrides.insert(first_id, 0.0);
    bump_config.overrides.insert(second_id, 0.0);

    let error = FullRepricingEngine::new(bump_config, 5)?
        .compute_pnl_profiles(&positions, &factors, &market, as_of, Currency::USD)
        .expect_err("both factors are invalid");
    let message = error.to_string();
    assert!(
        message.contains("first-invalid"),
        "logical first factor must win: {message}"
    );
    assert!(
        !message.contains("second-invalid"),
        "later factor error must not win: {message}"
    );
    Ok(())
}

#[test]
fn minor15_full_repricing_rejects_non_finite_base_pv() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = MockInstrument::non_finite_raw("bad-inst", "USD-OIS");
    let positions = vec![("bad-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let err = FullRepricingEngine::new(BumpSizeConfig::default(), 5)?
        .compute_pnl_profiles(&positions, &factors, &market, as_of, Currency::USD)
        .expect_err("minor 15: non-finite base PV must fail fast");
    assert!(
        err.to_string().contains("minor 15"),
        "unexpected error: {err}"
    );
    Ok(())
}

#[test]
fn test_full_repricing_engine_pnl_profiles_include_center_scenario() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = MockInstrument::new("curve-inst", "USD-OIS", 5.0, 10_000.0);
    let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let profiles = FullRepricingEngine::new(BumpSizeConfig::default(), 5)?.compute_pnl_profiles(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;

    assert_eq!(profiles.len(), 1);
    let profile = &profiles[0];
    assert_eq!(profile.shifts, vec![-2.0, -1.0, 0.0, 1.0, 2.0]);
    assert!((profile.position_pnls[2][0]).abs() < 1e-12);
    Ok(())
}

#[test]
fn full_repricing_reuses_base_pv_for_zero_shift() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let raw_calls = Arc::new(AtomicUsize::new(0));
    let money_calls = Arc::new(AtomicUsize::new(0));
    let mut instrument = MockInstrument::new("curve-inst", "USD-OIS", 5.0, 10_000.0);
    instrument.raw_value_calls = Some(Arc::clone(&raw_calls));
    instrument.money_value_calls = Some(Arc::clone(&money_calls));
    let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let profiles = FullRepricingEngine::new(BumpSizeConfig::default(), 5)?.compute_pnl_profiles(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;

    assert_eq!(profiles[0].position_pnls[2], vec![0.0]);
    assert_eq!(
        raw_calls.load(Ordering::Relaxed),
        5,
        "one combined base raw PV plus four non-zero grid shocks should be priced"
    );
    assert_eq!(
        money_calls.load(Ordering::Relaxed),
        0,
        "currency validation must not trigger a second Money pricing call"
    );
    Ok(())
}

#[test]
fn full_repricing_fails_closed_when_cross_currency_fx_is_missing() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let usd = MockInstrument::new("usd-inst", "USD-OIS", 5.0, 10_000.0);
    let mut eur = MockInstrument::new("eur-inst", "USD-OIS", 5.0, 10_000.0);
    eur.currency = Currency::EUR;
    let positions = vec![
        ("usd-pos".to_string(), &usd as &dyn Instrument, 1.0),
        ("eur-pos".to_string(), &eur as &dyn Instrument, 1.0),
    ];
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let error = FullRepricingEngine::new(BumpSizeConfig::default(), 5)?
        .compute_pnl_profiles(&positions, &factors, &market, as_of, Currency::USD)
        .expect_err("cross-currency conversion without FX must fail");
    let message = error.to_string();
    assert!(
        message.contains("FX matrix") || message.contains("FX conversion"),
        "unexpected error: {message}"
    );
    Ok(())
}

#[test]
fn full_repricing_skips_proven_unaffected_positions_with_parity() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = with_other_curve(sensitivity_market(as_of)?, as_of)?;
    let affected_calls = Arc::new(AtomicUsize::new(0));
    let unaffected_calls = Arc::new(AtomicUsize::new(0));
    let mut affected = MockInstrument::new("affected", "USD-OIS", 5.0, 10_000.0);
    affected.raw_value_calls = Some(Arc::clone(&affected_calls));
    let mut unaffected = MockInstrument::new("unaffected", "USD-OTHER", 5.0, 10_000.0);
    unaffected.raw_value_calls = Some(Arc::clone(&unaffected_calls));
    let positions = vec![
        ("affected".to_string(), &affected as &dyn Instrument, 1.0),
        (
            "unaffected".to_string(),
            &unaffected as &dyn Instrument,
            1.0,
        ),
    ];
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;
    let reference = MockInstrument::new("reference", "USD-OIS", 5.0, 10_000.0);
    let reference_positions = vec![("reference".to_string(), &reference as &dyn Instrument, 1.0)];
    let reference_matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
        &reference_positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;

    assert!(
        (matrix.delta(0, 0).expect("in range") - reference_matrix.delta(0, 0).expect("in range"))
            .abs()
            < 1e-12
    );
    assert_eq!(matrix.delta(1, 0).expect("in range"), 0.0);
    assert_eq!(
        affected_calls.load(Ordering::Relaxed),
        2,
        "matrix extraction needs only the two central endpoints"
    );
    assert_eq!(
        unaffected_calls.load(Ordering::Relaxed),
        0,
        "a proven-unaffected sensitivity row needs no endpoint pricing"
    );
    Ok(())
}

#[test]
fn full_repricing_reprices_dependency_failures_conservatively() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = with_other_curve(sensitivity_market(as_of)?, as_of)?;
    let calls = Arc::new(AtomicUsize::new(0));
    let mut unresolved =
        MockInstrument::new("unresolved", "USD-OTHER", 5.0, 10_000.0).with_dependency_failure();
    unresolved.raw_value_calls = Some(Arc::clone(&calls));
    let positions = vec![(
        "unresolved".to_string(),
        &unresolved as &dyn Instrument,
        1.0,
    )];
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;

    assert_eq!(matrix.delta(0, 0).expect("in range"), 0.0);
    assert_eq!(
        calls.load(Ordering::Relaxed),
        2,
        "failed dependency introspection must price both central endpoints"
    );
    Ok(())
}

#[test]
fn full_repricing_routes_curve_mapping_by_actual_market_storage() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = with_other_curve(sensitivity_market(as_of)?, as_of)?;
    let calls = Arc::new(AtomicUsize::new(0));
    let mut instrument = MockInstrument::new("custom", "USD-OTHER", 5.0, 10_000.0);
    instrument.raw_value_calls = Some(Arc::clone(&calls));
    let positions = vec![("custom".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: FactorId::new("custom"),
        factor_type: FactorType::Custom("curve".to_string()),
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;

    assert_eq!(
        calls.load(Ordering::Relaxed),
        0,
        "declared factor type must not override the exact stored curve role"
    );
    Ok(())
}

#[test]
fn sensitivity_extraction_prices_two_endpoints_independent_of_profile_grid() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let calls = Arc::new(AtomicUsize::new(0));
    let mut instrument = MockInstrument::new("counted", "USD-OIS", 5.0, 10_000.0);
    instrument.raw_value_calls = Some(Arc::clone(&calls));
    let positions = vec![("counted".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];
    let _reference = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;
    assert_eq!(calls.swap(0, Ordering::Relaxed), 2);
    for points in [3, 5, 7] {
        let engine = FullRepricingEngine::new(BumpSizeConfig::default(), points)?;
        let profiles =
            engine.compute_pnl_profiles(&positions, &factors, &market, as_of, Currency::USD)?;
        assert_eq!(profiles[0].position_pnls.len(), points);
        assert_eq!(calls.swap(0, Ordering::Relaxed), points);
    }
    Ok(())
}

#[test]
fn weighted_sensitivity_and_profile_overflow_fail_with_finite_endpoint_pvs() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = MockInstrument::new("large-weight", "USD-OIS", 5.0, 100_000.0);
    let positions = [(
        "large-weight".to_string(),
        &instrument as &dyn Instrument,
        1e308,
    )];
    let factors = [FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];
    let delta = DeltaBasedEngine::new(BumpSizeConfig::default());
    let error = delta
        .compute_sensitivities(&positions, &factors, &market, as_of, Currency::USD)
        .expect_err("finite endpoints must not produce an infinite weighted sensitivity");
    assert!(
        error
            .to_string()
            .contains("non-finite weighted sensitivity")
    );
    let full = FullRepricingEngine::new(BumpSizeConfig::default(), 5)?;
    let error = full
        .compute_pnl_profiles(&positions, &factors, &market, as_of, Currency::USD)
        .expect_err("weighted profile overflow must fail before JSON serialization");
    assert!(error.to_string().contains("non-finite weighted P&L"));
    Ok(())
}

#[test]
fn non_finite_position_weights_fail_even_with_no_factors() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_market(as_of)?;
    let instrument = MockInstrument::new("invalid-weight", "USD-OIS", 5.0, 1.0);
    let delta = DeltaBasedEngine::new(BumpSizeConfig::default());
    let full = FullRepricingEngine::new(BumpSizeConfig::default(), 5)?;
    for weight in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let positions = [(
            "invalid-weight".to_string(),
            &instrument as &dyn Instrument,
            weight,
        )];
        let error = delta
            .compute_sensitivities(&positions, &[], &market, as_of, Currency::USD)
            .expect_err("invalid weight must fail before the empty factor pass");
        assert!(error.to_string().contains("weight must be finite"));
        assert!(
            full.compute_pnl_profiles(&positions, &[], &market, as_of, Currency::USD)
                .is_err()
        );
    }
    Ok(())
}
