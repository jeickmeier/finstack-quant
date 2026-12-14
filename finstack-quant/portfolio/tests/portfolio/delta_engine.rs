use crate::common::{sensitivity_spot_market, test_fx_market, with_other_curve};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::FxQuery;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use finstack_quant_factor::{BumpSizeConfig, FactorDefinition, MarketMapping};
use finstack_quant_portfolio::sensitivity::DeltaBasedEngine;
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
enum MockKind {
    CurveZero { curve_id: CurveId, tenor_years: f64 },
    Spot { spot_id: String },
    FxCross { base: Currency, quote: Currency },
    NonFiniteRaw,
}

#[derive(Clone)]
struct MockInstrument {
    id: String,
    attributes: Attributes,
    kind: MockKind,
    scale: f64,
    raw_value_calls: Option<Arc<AtomicUsize>>,
    dependencies_fail: bool,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    MockInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl MockInstrument {
    fn curve_zero(id: &str, curve_id: &str, tenor_years: f64, scale: f64) -> Self {
        Self {
            id: id.to_string(),
            attributes: Attributes::new(),
            kind: MockKind::CurveZero {
                curve_id: CurveId::new(curve_id),
                tenor_years,
            },
            scale,
            raw_value_calls: None,
            dependencies_fail: false,
        }
    }

    fn spot(id: &str, spot_id: &str, scale: f64) -> Self {
        Self {
            id: id.to_string(),
            attributes: Attributes::new(),
            kind: MockKind::Spot {
                spot_id: spot_id.to_string(),
            },
            scale,
            raw_value_calls: None,
            dependencies_fail: false,
        }
    }

    fn non_finite_raw(id: &str) -> Self {
        Self {
            id: id.to_string(),
            attributes: Attributes::new(),
            kind: MockKind::NonFiniteRaw,
            scale: 1.0,
            raw_value_calls: None,
            dependencies_fail: false,
        }
    }

    fn fx_cross(id: &str, base: Currency, quote: Currency, scale: f64) -> Self {
        Self {
            id: id.to_string(),
            attributes: Attributes::new(),
            kind: MockKind::FxCross { base, quote },
            scale,
            raw_value_calls: None,
            dependencies_fail: false,
        }
    }

    fn with_raw_value_calls(mut self, calls: Arc<AtomicUsize>) -> Self {
        self.raw_value_calls = Some(calls);
        self
    }

    fn with_dependency_failure(mut self) -> Self {
        self.dependencies_fail = true;
        self
    }

    fn raw_value(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        match &self.kind {
            MockKind::CurveZero {
                curve_id,
                tenor_years,
            } => Ok(market.get_discount(curve_id.as_str())?.zero_rate(
                *tenor_years,
                finstack_quant_core::math::Compounding::Continuous,
            )? * self.scale),
            MockKind::Spot { spot_id } => {
                let price = market.get_price(spot_id)?;
                let value = price
                    .get_unitless()
                    .or_else(|| price.get_price().map(|money| money.amount()))
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation(format!(
                            "unsupported scalar for '{spot_id}'"
                        ))
                    })?;
                Ok(value * self.scale)
            }
            MockKind::FxCross { base, quote } => Ok(market
                .fx_required()?
                .rate(FxQuery::new(
                    *base,
                    *quote,
                    as_of,
                    finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                ))?
                .rate
                * self.scale),
            MockKind::NonFiniteRaw => Ok(f64::NAN),
        }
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
        let amount = if matches!(self.kind, MockKind::NonFiniteRaw) {
            1.0
        } else {
            self.raw_value(market, as_of)?
        };
        Ok(Money::new(amount, Currency::USD).expect("valid money fixture"))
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
        Ok((self.base_value_raw(market, as_of)?, Currency::USD))
    }

    fn market_dependencies(&self) -> Result<MarketDependencies> {
        if self.dependencies_fail {
            return Err(Error::Validation(
                "mock dependency introspection failed".to_string(),
            ));
        }
        let mut dependencies = MarketDependencies::new();
        match &self.kind {
            MockKind::CurveZero { curve_id, .. } => {
                dependencies.curves.discount_curves.push(curve_id.clone());
            }
            MockKind::Spot { spot_id } => dependencies.market_scalar_ids.push(spot_id.clone()),
            MockKind::FxCross { base, quote } => {
                dependencies.add_fx_pair(*base, *quote);
            }
            MockKind::NonFiniteRaw => dependencies
                .curves
                .discount_curves
                .push(CurveId::new("USD-OIS")),
        }
        Ok(dependencies)
    }
}

#[test]
fn test_delta_based_engine_curve_parallel_sensitivity() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_spot_market(as_of)?;
    let instrument = MockInstrument::curve_zero("curve-inst", "USD-OIS", 5.0, 10_000.0);
    let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("rates"),
        factor_type: finstack_quant_factor::FactorType::Rates,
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

    assert_eq!(matrix.n_positions(), 1);
    assert_eq!(matrix.n_factors(), 1);
    assert!((matrix.delta(0, 0).expect("in range") - 1.0).abs() < 1e-3);
    Ok(())
}

#[test]
fn minor15_delta_engine_rejects_non_finite_bumped_pv() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_spot_market(as_of)?;
    let instrument = MockInstrument::non_finite_raw("bad-inst");
    let positions = vec![("bad-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("rates"),
        factor_type: finstack_quant_factor::FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let err = DeltaBasedEngine::new(BumpSizeConfig::default())
        .compute_sensitivities(&positions, &factors, &market, as_of, Currency::USD)
        .expect_err("minor 15: non-finite bumped PV must fail fast");
    assert!(
        err.to_string().contains("minor 15"),
        "unexpected error: {err}"
    );
    Ok(())
}

#[test]
fn delta_engine_reports_factor_errors_in_input_order() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_spot_market(as_of)?;
    let instrument = MockInstrument::curve_zero("curve-inst", "USD-OIS", 5.0, 10_000.0);
    let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![
        FactorDefinition {
            id: finstack_quant_factor::FactorId::new("first-factor"),
            factor_type: finstack_quant_factor::FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("MISSING-FIRST")],
                units: BumpUnits::RateBp,
            },
            description: None,
        },
        FactorDefinition {
            id: finstack_quant_factor::FactorId::new("second-factor"),
            factor_type: finstack_quant_factor::FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("MISSING-SECOND")],
                units: BumpUnits::RateBp,
            },
            description: None,
        },
    ];

    let error = DeltaBasedEngine::new(BumpSizeConfig::default())
        .compute_sensitivities(&positions, &factors, &market, as_of, Currency::USD)
        .expect_err("both factor mappings reference missing curves");
    let message = error.to_string();
    assert!(
        message.contains("MISSING-FIRST"),
        "logical first factor must win: {message}"
    );
    assert!(
        !message.contains("MISSING-SECOND"),
        "later factor error must not win: {message}"
    );
    Ok(())
}

#[test]
fn test_delta_based_engine_equity_spot_sensitivity() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_spot_market(as_of)?;
    let instrument = MockInstrument::spot("spot-inst", "SPOT", 1.0);
    let positions = vec![("spot-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("equity"),
        factor_type: finstack_quant_factor::FactorType::Equity,
        market_mapping: MarketMapping::EquitySpot {
            tickers: vec!["SPOT".to_string()],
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

    assert!((matrix.delta(0, 0).expect("in range") - 1.0).abs() < 1e-9);
    Ok(())
}

#[test]
fn delta_engine_reprices_triangulated_fx_cross_for_any_leg_change() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = test_fx_market()?;
    let instrument = MockInstrument::fx_cross("eur-jpy", Currency::EUR, Currency::JPY, 1.0);
    let positions = vec![("eur-jpy".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("usd-eur"),
        factor_type: finstack_quant_factor::FactorType::Fx,
        market_mapping: MarketMapping::FxRate {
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
fn delta_engine_skips_proven_unaffected_positions_with_parity() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = with_other_curve(sensitivity_spot_market(as_of)?, as_of)?;
    let affected_calls = Arc::new(AtomicUsize::new(0));
    let unaffected_calls = Arc::new(AtomicUsize::new(0));
    let affected = MockInstrument::curve_zero("affected", "USD-OIS", 5.0, 10_000.0)
        .with_raw_value_calls(Arc::clone(&affected_calls));
    let unaffected = MockInstrument::curve_zero("unaffected", "USD-OTHER", 5.0, 10_000.0)
        .with_raw_value_calls(Arc::clone(&unaffected_calls));
    let positions = vec![
        ("affected".to_string(), &affected as &dyn Instrument, 1.0),
        (
            "unaffected".to_string(),
            &unaffected as &dyn Instrument,
            1.0,
        ),
    ];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("rates"),
        factor_type: finstack_quant_factor::FactorType::Rates,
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
    let reference = MockInstrument::curve_zero("reference", "USD-OIS", 5.0, 10_000.0);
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
    assert_eq!(affected_calls.load(Ordering::Relaxed), 2);
    assert_eq!(
        unaffected_calls.load(Ordering::Relaxed),
        0,
        "a resolved position on another curve must not be bumped"
    );
    Ok(())
}

#[test]
fn delta_engine_reprices_dependency_failures_conservatively() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = with_other_curve(sensitivity_spot_market(as_of)?, as_of)?;
    let calls = Arc::new(AtomicUsize::new(0));
    let unresolved = MockInstrument::curve_zero("unresolved", "USD-OTHER", 5.0, 10_000.0)
        .with_dependency_failure()
        .with_raw_value_calls(Arc::clone(&calls));
    let positions = vec![(
        "unresolved".to_string(),
        &unresolved as &dyn Instrument,
        1.0,
    )];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("rates"),
        factor_type: finstack_quant_factor::FactorType::Rates,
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
        "failed dependency introspection must fall back to full repricing"
    );
    Ok(())
}

#[test]
fn delta_engine_routes_curve_mapping_by_actual_market_storage() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = with_other_curve(sensitivity_spot_market(as_of)?, as_of)?;
    let calls = Arc::new(AtomicUsize::new(0));
    let instrument = MockInstrument::curve_zero("custom", "USD-OTHER", 5.0, 10_000.0)
        .with_raw_value_calls(Arc::clone(&calls));
    let positions = vec![("custom".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("custom"),
        factor_type: finstack_quant_factor::FactorType::Custom("curve".to_string()),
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
