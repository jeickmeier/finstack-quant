use super::engine::*;
use crate::Portfolio;
use crate::position::{Position, PositionUnit};
use crate::sensitivity::DeltaBasedEngine;
use crate::types::{DUMMY_ENTITY_ID, PositionId};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId};
use finstack_quant_factor::{
    BumpSizeConfig, CurveType, DependencyType, FactorCovarianceMatrix, FactorDefinition, FactorId,
    FactorModelConfig, FactorType, MarketDependency, MarketMapping, MatchingConfig, RiskMeasure,
    UnmatchedPolicy,
};
use finstack_quant_factor::{DependencyFilter, MappingRule};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::MarketDependencies;
use finstack_quant_valuations::pricer::InstrumentType;
use std::any::Any;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use time::macros::date;

fn bumps() -> BumpSizeConfig {
    BumpSizeConfig {
        rates_bp: Some(1.0),
        credit_bp: Some(1.0),
        equity_pct: Some(1.0),
        ..Default::default()
    }
}

fn simple_config() -> FactorModelConfig {
    let covariance = FactorCovarianceMatrix::new(vec![FactorId::new("Rates")], vec![0.04])
        .expect("valid variance");

    FactorModelConfig {
        factors: vec![FactorDefinition {
            id: FactorId::new("Rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }],
        covariance,
        matching: MatchingConfig::MappingTable(vec![MappingRule {
            dependency_filter: DependencyFilter {
                dependency_type: Some(DependencyType::Discount),
                curve_type: Some(CurveType::Discount),
                id: None,
            },
            attribute_filter: finstack_quant_factor::AttributeFilter::default(),
            factor_id: FactorId::new("Rates"),
        }]),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    }
}

#[test]
fn test_from_config_rejects_covariance_axes_not_aligned_to_factors() {
    let covariance_result = FactorCovarianceMatrix::new(
        vec![FactorId::new("Credit"), FactorId::new("Rates")],
        vec![0.09, 0.01, 0.01, 0.04],
    );
    assert!(covariance_result.is_ok());
    let Ok(covariance) = covariance_result else {
        return;
    };

    let result = FactorModel::from_config(FactorModelConfig {
        factors: vec![
            FactorDefinition {
                id: FactorId::new("Rates"),
                factor_type: FactorType::Rates,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("USD-OIS")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            },
            FactorDefinition {
                id: FactorId::new("Credit"),
                factor_type: FactorType::Credit,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("ACME-HAZARD")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            },
        ],
        covariance,
        matching: MatchingConfig::MappingTable(vec![]),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    });

    assert!(result.is_err());
}

#[test]
fn test_from_config_matches_builder_and_validates() {
    let model = FactorModel::from_config(simple_config()).expect("valid config");
    let mut config = simple_config();
    assert_eq!(model.factors().len(), config.factors.len());
    assert_eq!(model.factors().len(), 1);
    assert_eq!(model.factors()[0].id, FactorId::new("Rates"));

    config.matching = MatchingConfig::MappingTable(vec![MappingRule {
        dependency_filter: DependencyFilter::default(),
        attribute_filter: finstack_quant_factor::AttributeFilter::default(),
        factor_id: FactorId::new("MissingFactor"),
    }]);
    let Err(error) = FactorModel::from_config(config) else {
        panic!("from_config must validate matching factor IDs");
    };
    assert!(error.to_string().contains("MissingFactor"), "{error}");
}

#[test]
fn test_assign_factors_collects_matches_and_unmatched() {
    let build_result = FactorModel::from_config(simple_config());
    assert!(build_result.is_ok());
    let Ok(model) = build_result else {
        return;
    };

    let bond = canonical_credit_bond(CurveId::new("ISSUER-B-HAZ"));
    let instrument_id = bond.id().to_owned();
    let position_result = Position::new(
        "pos-1",
        DUMMY_ENTITY_ID,
        instrument_id,
        Arc::new(bond),
        2.0,
        PositionUnit::Units,
    );
    assert!(position_result.is_ok());
    let Ok(position) = position_result else {
        return;
    };

    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .position(position)
        .build()
        .expect("test should succeed");

    let report_result = model.assign_factors(&portfolio, &MarketContext::new());
    assert!(report_result.is_ok());
    let Ok(report) = report_result else {
        return;
    };

    assert_eq!(report.assignments.len(), 1);
    assert_eq!(report.assignments[0].position_id, PositionId::new("pos-1"));
    assert_eq!(report.assignments[0].mappings.len(), 1);
    assert_eq!(report.assignments[0].mappings[0].1, FactorId::new("Rates"));
    assert_eq!(report.unmatched.len(), 1);
    assert_eq!(report.unmatched[0].position_id, PositionId::new("pos-1"));
}

#[test]
fn test_analyze_with_sensitivities_runs_sensitivity_pass_once() {
    let covariance_result = FactorCovarianceMatrix::new(vec![FactorId::new("Rates")], vec![0.04]);
    assert!(covariance_result.is_ok());
    let Ok(covariance) = covariance_result else {
        return;
    };

    let model = FactorModel::from_config(FactorModelConfig {
        factors: vec![FactorDefinition {
            id: FactorId::new("Rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }],
        covariance,
        matching: MatchingConfig::MappingTable(vec![]),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    })
    .expect("model should build");

    let raw_calls = Arc::new(AtomicUsize::new(0));
    let position = Position::new(
        "pos-1",
        DUMMY_ENTITY_ID,
        "inst-1",
        Arc::new(CountedBond(
            zero("inst-1", "USD-OIS", 100_000, Currency::USD),
            Arc::clone(&raw_calls),
        )),
        1.0,
        PositionUnit::Units,
    )
    .expect("position should build");

    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .position(position)
        .build()
        .expect("test should succeed");
    let market = test_curve_market(&["USD-OIS"]);
    let (actual, sensitivities) = model
        .analyze_with_sensitivities(&portfolio, &market, date!(2024 - 01 - 01))
        .expect("combined analysis should succeed");

    assert!((sensitivities.delta(0, 0).unwrap() + 9.607894407536389).abs() < 1e-8);
    assert!((actual.total_risk - 3.692465397854761).abs() < 1e-8);
    assert_eq!(actual.measure, RiskMeasure::Variance);
    assert_eq!(sensitivities.n_factors(), 1);
    assert_eq!(
        raw_calls.load(Ordering::SeqCst),
        2,
        "combined analysis must price each position once per up/down bump (2 calls total, not 4)"
    );
}

#[test]
fn test_analyze_fails_when_strict_policy_has_unmatched_dependencies() {
    let covariance_result = FactorCovarianceMatrix::new(vec![FactorId::new("Rates")], vec![0.04]);
    assert!(covariance_result.is_ok());
    let Ok(covariance) = covariance_result else {
        return;
    };

    let model_result = FactorModel::from_config(FactorModelConfig {
        factors: vec![FactorDefinition {
            id: FactorId::new("Rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }],
        covariance,
        matching: MatchingConfig::MappingTable(vec![]),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Strict),
    });
    assert!(model_result.is_ok());
    let Ok(model) = model_result else {
        return;
    };

    let position_result = Position::new(
        "pos-1",
        DUMMY_ENTITY_ID,
        "inst-1",
        Arc::new(zero("inst-1", "USD-OIS", 100_000, Currency::USD)),
        1.0,
        PositionUnit::Units,
    );
    assert!(position_result.is_ok());
    let Ok(position) = position_result else {
        return;
    };

    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .position(position)
        .build()
        .expect("test should succeed");

    let analysis_result = model.analyze(&portfolio, &MarketContext::new(), date!(2024 - 01 - 01));
    assert!(analysis_result.is_err());
}

fn test_curve_market(curve_ids: &[&str]) -> MarketContext {
    let mut market = MarketContext::new();
    for id in curve_ids {
        let curve = DiscountCurve::builder(*id)
            .base_date(date!(2024 - 01 - 01))
            .knots([(0.0, 1.0), (1.0, 0.9607894391523232)]) // continuous 4%
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("test discount curve");
        market = market.insert(curve).expect("insert curve");
    }
    market
}

use finstack_quant_valuations::instruments::fixed_income::bond::Bond;

// USD one-year redemption under ACT/365F. Reference delta is the
// central 1 bp difference of the redemption discounted at 4% ±1 bp.
// The 1e-8 bounds allow subtraction of six-figure marks.
pub(crate) fn zero(id: &str, curve: &str, face: i64, currency: Currency) -> Bond {
    Bond::zero_coupon(
        id,
        Money::from((face, currency)),
        date!(2023 - 12 - 31),
        date!(2024 - 12 - 31),
        finstack_quant_core::math::Compounding::Continuous,
        curve,
    )
    .expect("one-year redemption")
}

// Observe raw endpoint requests without changing pricing or dependencies.
#[derive(Clone)]
pub(crate) struct CountedBond(pub(crate) Bond, pub(crate) Arc<AtomicUsize>);
impl finstack_quant_cashflows::CashflowScheduleSource for CountedBond {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        self.0.notional()
    }
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.0.raw_cashflow_schedule(market, as_of)
    }
}
impl Instrument for CountedBond {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.0.includes_valuation_date_cashflows()
    }
    fn id(&self) -> &str {
        self.0.id()
    }
    fn key(&self) -> InstrumentType {
        self.0.key()
    }
    fn default_model(&self) -> finstack_quant_valuations::pricer::ModelKey {
        self.0.default_model()
    }
    fn as_any(&self) -> &dyn Any {
        &self.0
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        &mut self.0
    }
    fn attributes(&self) -> &Attributes {
        self.0.attributes()
    }
    fn attributes_mut(&mut self) -> &mut Attributes {
        self.0.attributes_mut()
    }
    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }
    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.0.validate_invariants()
    }
    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.base_value(market, as_of)
    }
    fn base_value_raw(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.base_value_raw(market, as_of)
    }
    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.base_value_raw_with_currency(market, as_of)
    }
    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        self.0.market_dependencies()
    }
}

// A caller's own `Instrument` whose raw value is not finite. Everything but
// the two raw-value methods is the wrapped bond; those return the stated
// invalid amount and nothing else.
#[derive(Clone)]
pub(crate) struct NonFiniteRawBond(pub(crate) Bond, pub(crate) f64);
impl finstack_quant_cashflows::CashflowScheduleSource for NonFiniteRawBond {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        self.0.notional()
    }
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.0.raw_cashflow_schedule(market, as_of)
    }
}
impl Instrument for NonFiniteRawBond {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.0.includes_valuation_date_cashflows()
    }
    fn id(&self) -> &str {
        self.0.id()
    }
    fn key(&self) -> InstrumentType {
        self.0.key()
    }
    fn default_model(&self) -> finstack_quant_valuations::pricer::ModelKey {
        self.0.default_model()
    }
    fn as_any(&self) -> &dyn Any {
        &self.0
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        &mut self.0
    }
    fn attributes(&self) -> &Attributes {
        self.0.attributes()
    }
    fn attributes_mut(&mut self) -> &mut Attributes {
        self.0.attributes_mut()
    }
    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }
    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.0.validate_invariants()
    }
    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.0.base_value(market, as_of)
    }
    fn base_value_raw(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        Ok(self.1)
    }
    fn base_value_raw_with_currency(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        Ok((self.1, Currency::USD))
    }
    fn value_raw_with_currency(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        Ok((self.1, Currency::USD))
    }
    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        self.0.market_dependencies()
    }
}

#[test]
fn test_b1_percentage_position_uses_scale_factor_for_sensitivities() {
    let model = FactorModel::from_config(simple_config()).expect("model should build");

    let position = Position::new(
        "pos-100pct",
        DUMMY_ENTITY_ID,
        "inst-1",
        Arc::new(zero("inst-1", "USD-OIS", 10_000, Currency::USD)),
        100.0,
        PositionUnit::Percentage,
    )
    .expect("percentage position should build");

    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .position(position)
        .build()
        .expect("portfolio should build");

    let market = test_curve_market(&["USD-OIS"]);
    let decomp = model
        .analyze(&portfolio, &market, date!(2024 - 01 - 01))
        .expect("analysis should succeed");
    // 100% is one USD 10,000 face bond.
    assert!(
        (decomp.total_risk - 0.03692465397854761).abs() < 1e-8,
        "percentage position risk should use scale factor, got {}",
        decomp.total_risk
    );
}

#[test]
fn test_analyze_end_to_end_single_factor_with_real_decomposer() {
    let covariance_result = FactorCovarianceMatrix::new(vec![FactorId::new("Rates")], vec![0.04]);
    assert!(covariance_result.is_ok());
    let Ok(covariance) = covariance_result else {
        return;
    };

    let model_result = FactorModel::from_config(FactorModelConfig {
        factors: vec![FactorDefinition {
            id: FactorId::new("Rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }],
        covariance,
        matching: MatchingConfig::MappingTable(vec![]),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    });
    assert!(model_result.is_ok());
    let Ok(model) = model_result else {
        return;
    };

    let position_result = Position::new(
        "pos-1",
        DUMMY_ENTITY_ID,
        "inst-1",
        Arc::new(zero("inst-1", "USD-OIS", 100_000, Currency::USD)),
        1.0,
        PositionUnit::Units,
    );
    assert!(position_result.is_ok());
    let Ok(position) = position_result else {
        return;
    };

    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .position(position)
        .build()
        .expect("test should succeed");

    let market = test_curve_market(&["USD-OIS"]);
    let result = model.analyze(&portfolio, &market, date!(2024 - 01 - 01));
    assert!(result.is_ok());
    let Ok(decomp) = result else {
        return;
    };
    let expected_variance = 3.692465397854761;
    assert!(
        (decomp.total_risk - expected_variance).abs() < 1e-8,
        "total_risk {} != expected {}",
        decomp.total_risk,
        expected_variance,
    );
    assert_eq!(decomp.measure, RiskMeasure::Variance);
    assert_eq!(decomp.factor_contributions.len(), 1);
    assert!(
        (decomp.factor_contributions[0].absolute_risk - expected_variance).abs() < 1e-8,
        "factor absolute_risk {} != expected {}",
        decomp.factor_contributions[0].absolute_risk,
        expected_variance,
    );
}

#[test]
fn test_analyze_end_to_end_two_factors_with_real_decomposer() {
    let covariance_result = FactorCovarianceMatrix::new(
        vec![FactorId::new("Rates"), FactorId::new("OtherRates")],
        vec![0.04, 0.03, 0.03, 0.09],
    );
    assert!(covariance_result.is_ok());
    let Ok(covariance) = covariance_result else {
        return;
    };

    let model_result = FactorModel::from_config(FactorModelConfig {
        factors: vec![
            FactorDefinition {
                id: FactorId::new("Rates"),
                factor_type: FactorType::Rates,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("USD-OIS")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            },
            FactorDefinition {
                id: FactorId::new("OtherRates"),
                factor_type: FactorType::Rates,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("USD-OTHER")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            },
        ],
        covariance,
        matching: MatchingConfig::MappingTable(vec![]),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    });
    assert!(model_result.is_ok());
    let Ok(model) = model_result else {
        return;
    };

    let position_result = Position::new(
        "pos-1",
        DUMMY_ENTITY_ID,
        "inst-1",
        Arc::new(zero("inst-1", "USD-OIS", 100_000, Currency::USD)),
        1.0,
        PositionUnit::Units,
    );
    assert!(position_result.is_ok());
    let Ok(position) = position_result else {
        return;
    };

    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .position(position)
        .position(
            Position::new(
                "pos-2",
                DUMMY_ENTITY_ID,
                "inst-2",
                Arc::new(zero("inst-2", "USD-OTHER", 50_000, Currency::USD)),
                1.,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .build()
        .expect("test should succeed");

    let market = test_curve_market(&["USD-OIS", "USD-OTHER"]);
    let result = model.analyze_with_sensitivities(&portfolio, &market, date!(2024 - 01 - 01));
    assert!(result.is_ok());
    let Ok((decomp, matrix)) = result else {
        return;
    };
    // One-year redemptions of USD 100k and 50k. Euler contributions
    // use the stated covariance matrix and signed per-bp cash deltas.
    assert!((matrix.delta(0, 0).unwrap() + 9.607894407536389).abs() < 1e-8);
    assert_eq!(matrix.delta(0, 1).unwrap(), 0.);
    assert_eq!(matrix.delta(1, 0).unwrap(), 0.);
    assert!((matrix.delta(1, 1).unwrap() + 4.803_947_203_768_194).abs() < 1e-8);
    let expected_variance = 8.538826232539133;
    assert!(
        (decomp.total_risk - expected_variance).abs() < 1e-8,
        "total_risk {} != expected {}",
        decomp.total_risk,
        expected_variance,
    );
    assert_eq!(decomp.factor_contributions.len(), 2);

    let rates_contrib = 5.0771399220502955;
    let other_contrib = 3.461686310488838;
    assert!(
        (decomp.factor_contributions[0].absolute_risk - rates_contrib).abs() < 1e-8,
        "Rates absolute_risk {} != expected {}",
        decomp.factor_contributions[0].absolute_risk,
        rates_contrib,
    );
    assert!(
        (decomp.factor_contributions[1].absolute_risk - other_contrib).abs() < 1e-8,
        "OtherRates absolute_risk {} != expected {}",
        decomp.factor_contributions[1].absolute_risk,
        other_contrib,
    );
}

fn canonical_credit_bond(
    curve_id: CurveId,
) -> finstack_quant_valuations::instruments::fixed_income::bond::Bond {
    use finstack_quant_factor::ISSUER_ID_META_KEY;
    let mut bond = {
    let __issue = date!(2024 - 01 - 01);
    let __maturity = date!(2030 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BOND-ISSUER-B".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("canonical bond should build");
    bond.credit_curve_id = Some(curve_id);
    bond.attributes = Attributes::new().with_meta(ISSUER_ID_META_KEY, "ISSUER-B");
    bond
}

// Credit controls below were prepared independently by bisection of the
// CR14 clean par equations on Mar 20 2025/29/34. Eight-point Gauss-Legendre
// integration with ACT/360 half-day default accrual, T+3 rebate, 40% recovery.
// Bond PV uses the twelve USNY-adjusted 25k coupons through Jan 2 2030,
// continuous 5% discount and exact segment integrals for recovery of par.
// Allow micro-dollars for the hazard solve and cents squared on variances.
pub(crate) fn credit_market(as_of: Date, curve_id: CurveId) -> MarketContext {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, Seniority};
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.951229424500714),
            (5.0, 0.7788007830714049),
            (10.0, 0.6065306597126334),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    use finstack_quant_calibration::api::{
        engine, market_datum::MarketDatum, prior_market::PriorMarketObject, schema::*,
    };
    use finstack_quant_calibration::quotes::{CdsQuote, MarketQuote, Pillar, QuoteId};
    use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};
    let quotes: Vec<MarketQuote> = [
        ("CDS-1", date!(2025 - 03 - 20)),
        ("CDS-5", date!(2029 - 03 - 20)),
        ("CDS-10", date!(2034 - 03 - 20)),
    ]
    .into_iter()
    .map(|(id, date)| {
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new(id),
            entity: "ISSUER-B".into(),
            pillar: Pillar::Date(date),
            spread_bp: 100.0,
            recovery_rate: 0.4,
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::Cr14,
            },
        })
    })
    .collect();
    let quote_ids = quotes
        .iter()
        .map(|quote| QuoteId::new(quote.id()))
        .collect();
    let request = CalibrationEnvelope::new(
        CalibrationPlan {
            id: "credit-factor-test".into(),
            description: None,
            quote_sets: indexmap::IndexMap::from([("credit".into(), quote_ids)]),
            settings: Default::default(),
            steps: vec![CalibrationStep {
                id: "hazard".into(),
                quote_set: "credit".into(),
                params: StepParams::Hazard(HazardCurveParams {
                    curve_id,
                    entity: "ISSUER-B".into(),
                    seniority: Seniority::Senior,
                    currency: Currency::USD,
                    base_date: as_of,
                    discount_curve_id: "USD-OIS".into(),
                    recovery_rate: 0.4,
                    notional: 1.0,
                    method: Default::default(),
                    doc_clause: Some("cr14".into()),
                    cds_valuation_convention: None,
                }),
            }],
        },
        quotes.into_iter().map(MarketDatum::from).collect(),
        vec![PriorMarketObject::DiscountCurve(discount)],
    );
    let result = engine::calibrate(&request).expect("calibrate issuer spreads");
    MarketContext::try_from(result.result.final_market).expect("calibrated market")
}

#[test]
fn credit_exposures_use_spread_quotes_and_reporting_currency() {
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    let as_of = date!(2024 - 01 - 01);
    let id = CurveId::new("ISSUER-B-HAZ");
    let fx = Arc::new(SimpleFxProvider::new());
    fx.set_quotes(&[(Currency::EUR, Currency::USD, 1.1)])
        .unwrap();
    let market = credit_market(as_of, id.clone()).insert_fx(FxMatrix::new(fx, None));
    let provider = CachedRecalibrationProvider::default();
    let shared = Arc::new(market.clone());
    let bumped = bump_credit_spreads(&provider, &shared, &id, 1.0).unwrap();
    let base = market.get_hazard(id.as_str()).unwrap();
    let base_recipe = base.hazard_calibration().unwrap();
    let bumped_recipe = bumped.hazard_calibration().unwrap();
    for (old_input, new_input) in base_recipe
        .spread_risk_inputs()
        .iter()
        .zip(bumped_recipe.spread_risk_inputs().iter())
    {
        let old = old_input
            .quote
            .get("spread_bp")
            .and_then(|v| v.as_f64())
            .unwrap();
        let new = new_input
            .quote
            .get("spread_bp")
            .and_then(|v| v.as_f64())
            .unwrap();
        assert_eq!(old, 100.);
        assert!((new - 101.).abs() < 1e-8);
    }
    let bond = canonical_credit_bond(id.clone());
    let usd = CreditExposureMatrix::new(&market, Currency::USD)
        .exposure(0, &bond, 1.0, as_of, &id, 1.0)
        .unwrap();
    let eur = CreditExposureMatrix::new(&market, Currency::EUR)
        .exposure(0, &bond, 1.0, as_of, &id, 1.0)
        .unwrap();
    // Central 99/101 bp par quote risk. EUR/USD = 1.10.
    assert!((usd + 483.287225200445).abs() < 1e-6, "USD {usd}");
    assert!((eur + 439.352022909496).abs() < 1e-6, "EUR {eur}");
    let raw = finstack_quant_core::market_data::term_structures::HazardCurve::builder("RAW")
        .base_date(as_of)
        .knots([(1.0, 0.01), (5.0, 0.01)])
        .recovery_rate(0.4)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();
    let error = bump_credit_spreads(
        &provider,
        &Arc::new(market.insert(raw).expect("insert market curve")),
        &CurveId::new("RAW"),
        1.0,
    )
    .unwrap_err();
    assert!(error.to_string().contains("calibration recipe"));
}

#[test]
fn credit_bump_contexts_are_reused_by_curve_and_bump() {
    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let mut contexts = CreditBumpContexts::new(&market);

    {
        let _ = contexts
            .get(&curve_id, 1.0)
            .expect("first credit bump context");
    }
    {
        let _ = contexts
            .get(&curve_id, 1.0)
            .expect("reused credit bump context");
    }
    assert_eq!(contexts.contexts.len(), 1);

    {
        let _ = contexts
            .get(&curve_id, 5.0)
            .expect("different bump context");
    }
    assert_eq!(contexts.contexts.len(), 2);
}

#[test]
fn credit_exposure_matrix_reuses_endpoint_pvs_for_identical_requests() {
    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let calls = Arc::new(AtomicUsize::new(0));
    let instrument = CountedBond(canonical_credit_bond(curve_id.clone()), Arc::clone(&calls));
    let mut exposures = CreditExposureMatrix::new(&market, Currency::USD);

    let first = exposures
        .exposure(3, &instrument, 1.0, as_of, &curve_id, 1.0)
        .expect("first exposure");
    let repeated = exposures
        .exposure(3, &instrument, 1.0, as_of, &curve_id, 1.0)
        .expect("reused exposure");
    assert!((first + 483.287225200445).abs() < 1e-6);
    assert!((repeated + 483.287225200445).abs() < 1e-6);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(exposures.bump_contexts.contexts.len(), 1);
    assert_eq!(exposures.exposures.len(), 1);

    let wider = exposures
        .exposure(3, &instrument, 1.0, as_of, &curve_id, 5.0)
        .expect("different bump exposure");
    assert!((wider + 483.289041629736).abs() < 1e-6);
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    assert_eq!(exposures.bump_contexts.contexts.len(), 2);
    assert_eq!(exposures.exposures.len(), 2);
}

#[test]
fn credit_hierarchy_sensitivities_scale_cs01_by_calibrated_betas() {
    use finstack_quant_factor::CreditHierarchicalConfig;
    use finstack_quant_factor::credit::hierarchy::{
        AdderVolSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaMode, IssuerBetaRow,
        IssuerBetas, IssuerTags,
    };
    use std::collections::BTreeMap;

    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let mut tags = BTreeMap::new();
    tags.insert("rating".to_string(), "B".to_string());
    let betas = IssuerBetas {
        pc: 5.0,
        levels: vec![7.0],
    };
    let issuer_row = IssuerBetaRow {
        issuer_id: finstack_quant_core::types::IssuerId::new("ISSUER-B"),
        tags: IssuerTags(tags),
        mode: IssuerBetaMode::IssuerBeta,
        loadings: betas.supplied_loadings(),
        betas,
        adder_at_anchor: 0.0,
        adder_vol_annualized: 0.0,
        adder_vol_source: AdderVolSource::CallerSupplied,
        fit_quality: None,
        level_fit_quality: vec![],
        spread_duration: Some(1.0),
    };
    let factors = vec![
        FactorDefinition {
            id: FactorId::new("credit::generic"),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::AssignmentCredit,
            description: None,
        },
        FactorDefinition {
            id: FactorId::new("credit::level0::Rating::B"),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::AssignmentCredit,
            description: None,
        },
    ];
    let covariance = FactorCovarianceMatrix::new(
        factors.iter().map(|f| f.id.clone()).collect(),
        vec![1.0, 0.0, 0.0, 1.0],
    )
    .unwrap();
    let model = FactorModel::from_config(FactorModelConfig {
        factors,
        covariance,
        matching: MatchingConfig::CreditHierarchical(CreditHierarchicalConfig {
            proxies: Default::default(),
            horizon_years: 1.0,
            dependency_filter: Default::default(),
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Rating],
            },
            issuer_betas: vec![issuer_row],
            require_issuer_id: false,
        }),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    })
    .unwrap();
    let bond = canonical_credit_bond(curve_id);
    let instrument_id = bond.id().to_owned();
    let position = Position::new(
        "pos-credit",
        DUMMY_ENTITY_ID,
        instrument_id,
        Arc::new(bond),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(position)
        .build()
        .unwrap();

    let sensitivities = model
        .compute_sensitivities(&portfolio, &market, as_of)
        .expect("sensitivities");

    let generic = sensitivities.delta(0, 0).expect("in range");
    let rating = sensitivities.delta(0, 1).expect("in range");
    // Independently tabulated USD per factor bp. Calibrated loadings 5 and 7.
    assert!(
        (generic + 2_416.436126002227).abs() < 5e-6,
        "generic {generic}"
    );
    assert!(
        (rating + 3_383.010576403118).abs() < 7e-6,
        "rating {rating}"
    );
}

#[test]
fn strict_policy_rejects_runtime_tags_without_authorized_loadings() {
    use finstack_quant_core::types::Attributes;
    use finstack_quant_factor::credit::hierarchy::{
        AdderVolSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaMode, IssuerBetaRow,
        IssuerBetas, IssuerTags,
    };
    use finstack_quant_factor::{CreditHierarchicalConfig, ISSUER_ID_META_KEY};
    use std::collections::BTreeMap;

    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("NEWCO-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let mut tags = BTreeMap::new();
    tags.insert("rating".to_string(), "B".to_string());
    // Calibrated universe knows only ISSUER-B / rating B.
    let betas = IssuerBetas {
        pc: 1.0,
        levels: vec![1.0],
    };
    let issuer_row = IssuerBetaRow {
        issuer_id: finstack_quant_core::types::IssuerId::new("ISSUER-B"),
        tags: IssuerTags(tags),
        mode: IssuerBetaMode::BucketOnly,
        loadings: betas.supplied_loadings(),
        betas,
        adder_at_anchor: 0.0,
        adder_vol_annualized: 0.0,
        adder_vol_source: AdderVolSource::CallerSupplied,
        fit_quality: None,
        level_fit_quality: vec![],
        spread_duration: Some(1.0),
    };
    let factors = vec![
        FactorDefinition {
            id: FactorId::new("credit::generic"),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::AssignmentCredit,
            description: None,
        },
        FactorDefinition {
            id: FactorId::new("credit::level0::Rating::B"),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::AssignmentCredit,
            description: None,
        },
        FactorDefinition {
            id: FactorId::new("rates::usd"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        },
    ];
    let covariance = FactorCovarianceMatrix::new(
        factors.iter().map(|f| f.id.clone()).collect(),
        vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    )
    .unwrap();
    let build = |policy: UnmatchedPolicy| {
        FactorModel::from_config(FactorModelConfig {
            factors: factors.clone(),
            covariance: covariance.clone(),
            // Cascade: credit deps hit the hierarchy; everything else
            // (the discount curve) falls through to a catch-all rates
            // rule so the only unmatched surface is the credit drop.
            matching: MatchingConfig::Cascade(vec![
                MatchingConfig::CreditHierarchical(CreditHierarchicalConfig {
                    proxies: Default::default(),
                    horizon_years: 1.0,
                    dependency_filter: Default::default(),
                    hierarchy: CreditHierarchySpec {
                        levels: vec![HierarchyDimension::Rating],
                    },
                    issuer_betas: vec![issuer_row.clone()],
                    require_issuer_id: false,
                }),
                MatchingConfig::MappingTable(vec![finstack_quant_factor::MappingRule {
                    dependency_filter: Default::default(),
                    attribute_filter: Default::default(),
                    factor_id: FactorId::new("rates::usd"),
                }]),
            ]),

            horizon_years: 1.0,
            risk_measure: RiskMeasure::Variance,
            bump_config: Some(bumps()),
            unmatched_policy: Some(policy),
        })
        .unwrap()
    };

    // Runtime tags cannot authorize an uncalibrated issuer exposure.
    let mut bond = canonical_credit_bond(curve_id);
    bond.attributes = Attributes::new()
        .with_meta(ISSUER_ID_META_KEY, "NEWCO")
        .with_meta("credit::rating", "HY");
    let instrument_id = bond.id().to_owned();
    let position = Position::new(
        "pos-newco",
        DUMMY_ENTITY_ID,
        instrument_id,
        Arc::new(bond),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(position)
        .build()
        .unwrap();

    let err = build(UnmatchedPolicy::Strict)
        .compute_sensitivities(&portfolio, &market, as_of)
        .expect_err("Strict must reject unauthorised credit exposure");
    assert!(
        err.to_string().contains("NEWCO"),
        "error must name the unmatched issuer: {err}"
    );

    // A wildcard cannot turn an unauthorized issuer into a second rates match.
    let warn = build(UnmatchedPolicy::Warn);
    let coverage = warn.assign_factors(&portfolio, &market).unwrap();
    assert_eq!(coverage.unmatched.len(), 1);
    assert_eq!(coverage.unmatched[0].position_id.as_str(), "pos-newco");
    assert_eq!(coverage.assignments[0].mappings.len(), 1);
    assert_eq!(coverage.assignments[0].mappings[0].1.as_str(), "rates::usd");
    // PORTFOLIO-ATTRIBUTION-012 §3 permits incomplete assignment reports
    // under Warn. Numerical publication still requires the issuer loading.
    for error in [
        warn.compute_sensitivities(&portfolio, &market, as_of)
            .expect_err("missing issuer sensitivity"),
        warn.analyze(&portfolio, &market, as_of)
            .expect_err("missing issuer risk"),
        warn.analyze_systematic(&portfolio, &market, as_of)
            .expect_err("missing issuer systematic loading"),
    ] {
        assert!(error.to_string().contains("pos-newco"), "{error}");
    }
}

#[test]
fn credit_factor_stress_scales_curve_shift_by_calibrated_beta() {
    use finstack_quant_factor::CreditHierarchicalConfig;
    use finstack_quant_factor::credit::hierarchy::{
        AdderVolSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaMode, IssuerBetaRow,
        IssuerBetas, IssuerTags,
    };
    use std::collections::BTreeMap;

    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let mut tags = BTreeMap::new();
    tags.insert("rating".to_string(), "B".to_string());
    let betas = IssuerBetas {
        pc: 5.0,
        levels: vec![7.0],
    };
    let issuer_row = IssuerBetaRow {
        issuer_id: finstack_quant_core::types::IssuerId::new("ISSUER-B"),
        tags: IssuerTags(tags),
        mode: IssuerBetaMode::IssuerBeta,
        loadings: betas.supplied_loadings(),
        betas,
        adder_at_anchor: 0.0,
        adder_vol_annualized: 0.0,
        adder_vol_source: AdderVolSource::CallerSupplied,
        fit_quality: None,
        level_fit_quality: vec![],
        spread_duration: Some(1.0),
    };
    let factors = vec![
        FactorDefinition {
            id: FactorId::new("credit::generic"),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::AssignmentCredit,
            description: None,
        },
        FactorDefinition {
            id: FactorId::new("credit::level0::Rating::B"),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::AssignmentCredit,
            description: None,
        },
    ];
    let covariance = FactorCovarianceMatrix::new(
        factors.iter().map(|f| f.id.clone()).collect(),
        vec![1.0, 0.0, 0.0, 1.0],
    )
    .unwrap();
    let model = FactorModel::from_config(FactorModelConfig {
        factors,
        covariance,
        matching: MatchingConfig::CreditHierarchical(CreditHierarchicalConfig {
            proxies: Default::default(),
            horizon_years: 1.0,
            dependency_filter: Default::default(),
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Rating],
            },
            issuer_betas: vec![issuer_row],
            require_issuer_id: false,
        }),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    })
    .unwrap();
    let bond = canonical_credit_bond(curve_id);
    let instrument_id = bond.id().to_owned();
    let position = Position::new(
        "pos-credit",
        DUMMY_ENTITY_ID,
        instrument_id,
        Arc::new(bond),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(position)
        .build()
        .unwrap();

    // A +2bp shock to the generic factor moves the issuer spread by
    // β_pc × 2bp = 10bp under the model Δs_i = β_pc·ΔG + …, so the
    // stressed market must reflect recalibration at 110 bp CDS par spreads.
    let (stressed, _) = model
        .stressed_market_with_factor_keys(
            &portfolio,
            &market,
            as_of,
            &[(FactorId::new("credit::generic"), 2.0)],
        )
        .expect("stressed market");
    let bond = &portfolio.positions()[0].instrument;
    let stressed_value = bond.value_raw(&stressed, as_of).expect("stressed value");
    let base_value = bond.value_raw(&market, as_of).expect("base value");
    // Generic +2 bp, beta 5. Independent clean par fits at 100 and 110 bp.
    assert!(
        (base_value - 945_697.3474615654).abs() < 1e-6,
        "base {base_value}"
    );
    assert!(
        (stressed_value - 940_887.5268177777).abs() < 1e-6,
        "stress {stressed_value}"
    );
}

/// Credit-hierarchical model with a single issuer (`ISSUER-B`, unit
/// betas, `adder_vol_annualized = 3.0`) used by the idiosyncratic
/// residual-variance tests.
pub(crate) fn credit_hierarchy_model() -> FactorModel {
    credit_hierarchy_model_with(UnmatchedPolicy::Warn)
}

fn credit_hierarchy_model_with(unmatched_policy: UnmatchedPolicy) -> FactorModel {
    FactorModel::from_config(credit_hierarchy_config(unmatched_policy)).unwrap()
}

/// The hierarchy config plus a rates factor on USD-OIS, cascaded ahead of
/// the credit matcher, so a Strict run matches every dependency of
/// `canonical_credit_bond`.
fn credit_hierarchy_model_with_rates(unmatched_policy: UnmatchedPolicy) -> FactorModel {
    let mut config = credit_hierarchy_config(unmatched_policy);
    let rates = FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    };
    config.matching = MatchingConfig::Cascade(vec![
        MatchingConfig::MappingTable(vec![MappingRule {
            dependency_filter: DependencyFilter {
                id: Some("USD-OIS".into()),
                ..Default::default()
            },
            attribute_filter: Default::default(),
            factor_id: rates.id.clone(),
        }]),
        config.matching,
    ]);
    config.factors.push(rates);
    config.covariance = FactorCovarianceMatrix::new(
        config.factors.iter().map(|f| f.id.clone()).collect(),
        vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    )
    .unwrap();
    FactorModel::from_config(config).unwrap()
}

fn credit_hierarchy_config(unmatched_policy: UnmatchedPolicy) -> FactorModelConfig {
    use finstack_quant_factor::CreditHierarchicalConfig;
    use finstack_quant_factor::credit::hierarchy::{
        AdderVolSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaMode, IssuerBetaRow,
        IssuerBetas, IssuerTags,
    };
    use std::collections::BTreeMap;

    let mut tags = BTreeMap::new();
    tags.insert("rating".to_string(), "B".to_string());
    let betas = IssuerBetas {
        pc: 1.0,
        levels: vec![1.0],
    };
    let issuer_row = IssuerBetaRow {
        issuer_id: finstack_quant_core::types::IssuerId::new("ISSUER-B"),
        tags: IssuerTags(tags),
        mode: IssuerBetaMode::IssuerBeta,
        loadings: betas.supplied_loadings(),
        betas,
        adder_at_anchor: 0.0,
        adder_vol_annualized: 3.0,
        adder_vol_source: AdderVolSource::CallerSupplied,
        fit_quality: None,
        level_fit_quality: vec![],
        spread_duration: Some(1.0),
    };
    let factors = vec![
        FactorDefinition {
            id: FactorId::new("credit::generic"),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::AssignmentCredit,
            description: None,
        },
        FactorDefinition {
            id: FactorId::new("credit::level0::Rating::B"),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::AssignmentCredit,
            description: None,
        },
    ];
    let covariance = FactorCovarianceMatrix::new(
        factors.iter().map(|f| f.id.clone()).collect(),
        vec![1.0, 0.0, 0.0, 1.0],
    )
    .unwrap();
    FactorModelConfig {
        factors,
        covariance,
        matching: MatchingConfig::CreditHierarchical(CreditHierarchicalConfig {
            proxies: Default::default(),
            horizon_years: 1.0,
            dependency_filter: Default::default(),
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Rating],
            },
            issuer_betas: vec![issuer_row],
            require_issuer_id: false,
        }),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(bumps()),
        unmatched_policy: Some(unmatched_policy),
    }
}

/// Portfolio holding `canonical_credit_bond` positions with the given
/// `(position_id, quantity)` pairs, all on the same issuer curve.
pub(crate) fn credit_bond_portfolio(
    as_of: Date,
    curve_id: &CurveId,
    holdings: &[(&str, f64)],
) -> Portfolio {
    let mut builder = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(as_of);
    for (position_id, quantity) in holdings {
        let bond = canonical_credit_bond(curve_id.clone());
        let instrument_id = bond.id().to_owned();
        builder = builder.position(
            Position::new(
                *position_id,
                DUMMY_ENTITY_ID,
                instrument_id,
                Arc::new(bond),
                *quantity,
                PositionUnit::Units,
            )
            .unwrap(),
        );
    }
    builder.build().unwrap()
}

#[test]
fn credit_hierarchy_sensitivities_reject_finite_quantity_and_beta_overflow() {
    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let model = credit_hierarchy_model();
    let unit_portfolio = credit_bond_portfolio(as_of, &curve_id, &[("credit", 1.0)]);
    let unit_matrix = model
        .compute_sensitivities(&unit_portfolio, &market, as_of)
        .expect("ordinary quote-space credit sensitivities remain finite");
    assert!((unit_matrix.delta(0, 0).expect("in range") + 483.287225200445).abs() < 1e-6);

    let huge_portfolio = credit_bond_portfolio(as_of, &curve_id, &[("credit", 1e308)]);
    let error = model
        .compute_sensitivities(&huge_portfolio, &market, as_of)
        .expect_err("finite endpoints and finite quantity must not return infinite risk");
    assert!(
        error
            .to_string()
            .contains("non-finite weighted credit sensitivity")
    );

    // A supplied, finite loading can overflow an otherwise admissible CS01.
    // Route the loading through full admission and the public matching path.
    let mut config = credit_hierarchy_config(UnmatchedPolicy::Warn);
    let MatchingConfig::CreditHierarchical(credit) = &mut config.matching else {
        unreachable!("credit hierarchy fixture")
    };
    let issuer = &mut credit.issuer_betas[0];
    issuer.betas = finstack_quant_factor::credit::hierarchy::IssuerBetas {
        pc: 1e308,
        levels: vec![1e308],
    };
    issuer.loadings = issuer.betas.supplied_loadings();
    let error = FactorModel::from_config(config)
        .expect("finite supplied loading")
        .compute_sensitivities(&unit_portfolio, &market, as_of)
        .expect_err("finite cached exposure times finite beta must not overflow the matrix");
    assert!(
        error
            .to_string()
            .contains("non-finite assignment-weighted credit sensitivity")
    );
}

#[test]
fn forecast_scales_systematic_and_residual_variance_once() {
    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let portfolio = credit_bond_portfolio(as_of, &curve_id, &[("long", 2.0), ("hedge", -1.0)]);
    // Independent net-one-bond variance schedule. Two orthogonal unit
    // systematic loadings and annual 3 bp issuer volatility. The factor
    // column is the variance contribution from each individual factor.
    for (years, covariance, factor, residual, total) in [
        (0., [0., 0., 0., 0.], 0., 0., 0.),
        (
            0.03968253968253968,
            [0.03968253968253968, 0., 0., 0.03968253968253968],
            9_268.513573093,
            83_416.622157838,
            101_953.649304024,
        ),
        (
            0.25,
            [0.25, 0., 0., 0.25],
            58_391.635510487,
            525_524.719594379,
            642_307.990615352,
        ),
        (
            1.,
            [1., 0., 0., 1.],
            233_566.542041946,
            2_102_098.878377514,
            2_569_231.962461406,
        ),
        (
            2.,
            [2., 0., 0., 2.],
            467_133.084083892,
            4_204_197.756755029,
            5_138_463.924922813,
        ),
    ] {
        let mut config = credit_hierarchy_config(UnmatchedPolicy::Warn);
        let MatchingConfig::CreditHierarchical(credit) = &mut config.matching else {
            unreachable!("credit hierarchy fixture")
        };
        credit.horizon_years = years;
        config.horizon_years = years;
        config.covariance = FactorCovarianceMatrix::new(
            config.covariance.factor_ids().to_vec(),
            covariance.to_vec(),
        )
        .unwrap();
        let restored = serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        let model = FactorModel::from_config(restored).unwrap();
        let actual = model.analyze(&portfolio, &market, as_of).unwrap();
        assert_eq!(actual.factor_contributions.len(), 2);
        assert_eq!(actual.basis.horizon_years, years);
        assert_eq!(actual.basis.reporting_currency, Currency::USD);
        assert_eq!(actual.position_residual_contributions.len(), 2);
        assert_eq!(actual.residual_sources.as_ref().unwrap().len(), 1);
        if years == 0.0 {
            assert_eq!(actual.residual_sources.as_ref().unwrap()[0].variance, 0.0);
            for row in &actual.position_residual_contributions {
                assert_eq!(row.residual_variance, 0.0);
                assert_eq!(row.risk_contribution, 0.0);
            }
        }
        for entry in &actual.factor_contributions {
            assert!(
                (entry.absolute_risk - factor).abs() < 0.002,
                "{years}: {entry:?}"
            );
        }
        assert!(
            (actual.total_risk - total).abs() < 0.02,
            "{years}: {}",
            actual.total_risk
        );
        assert!((actual.residual_risk - residual).abs() < 0.02);
    }
}

#[test]
fn credit_hierarchy_analysis_adds_idiosyncratic_residual_variance() {
    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let model = credit_hierarchy_model();
    let portfolio = credit_bond_portfolio(as_of, &curve_id, &[("pos-credit", 1.0)]);

    let decomposition = model.analyze(&portfolio, &market, as_of).expect("analysis");

    assert_eq!(decomposition.factor_contributions.len(), 2);
    for factor in &decomposition.factor_contributions {
        assert!((factor.absolute_risk - 233_566.542041946).abs() < 0.001);
    }
    assert_eq!(decomposition.position_residual_contributions.len(), 1);
    assert!(
        (decomposition.position_residual_contributions[0].residual_variance - 2_102_098.878377514)
            .abs()
            < 0.01
    );
    assert!((decomposition.residual_risk - 2_102_098.878377514).abs() < 0.01);
    assert!((decomposition.total_risk - 2_569_231.962461406).abs() < 0.01);
}

// B3 regression: the idiosyncratic diagonal is per ISSUER, not per
// position. Positions on the same issuer load the same residual shock,
// so their exposures must be netted before squaring.

#[test]
fn credit_idiosyncratic_variance_nets_positions_sharing_an_issuer() {
    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let model = credit_hierarchy_model();

    let single = credit_bond_portfolio(as_of, &curve_id, &[("pos-1", 2.0)]);
    let split = credit_bond_portfolio(as_of, &curve_id, &[("pos-a", 1.0), ("pos-b", 1.0)]);

    let single_decomposition = model.analyze(&single, &market, as_of).expect("single");
    let split_decomposition = model.analyze(&split, &market, as_of).expect("split");

    for result in [single_decomposition, split_decomposition] {
        assert!((result.residual_risk - 8_408_395.513510058).abs() < 0.04);
        assert!((result.total_risk - 10_276_927.849845625).abs() < 0.04);
        for factor in &result.factor_contributions {
            assert!((factor.absolute_risk - 934_266.168167784).abs() < 0.004);
        }
        for row in &result.position_residual_contributions {
            let expected = match row.position_id.as_str() {
                "pos-1" => 8_408_395.513510058,
                "pos-a" | "pos-b" => 4_204_197.756755029,
                id => panic!("unexpected row {id}"),
            };
            assert!((row.residual_variance - expected).abs() < 0.04);
        }
    }
}

#[test]
fn issuer_hedge_preserves_a_small_nonzero_residual() {
    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let book = credit_bond_portfolio(
        as_of,
        &curve_id,
        &[("long", 1.0), ("short", -1.0), ("small", 1e-13)],
    );
    let result = credit_hierarchy_model()
        .analyze(&book, &market, as_of)
        .expect("hedged book");

    // CR14 unit-bond variance references above, with a net 10^-13 holding.
    // Issuer variance scales quadratically, and Euler rows scale by holding
    // times net. The 0.01 USD² solve allowance scales by the same powers.
    assert!((result.residual_variance - 2.102098878377514e-20).abs() < 1e-28);
    assert!((result.residual_risk - 2.102098878377514e-20).abs() < 1e-28);
    let rows = &result.position_residual_contributions;
    assert_eq!(rows.len(), 3);
    assert!((rows[0].residual_variance - 2.102098878377514e-7).abs() < 1e-15);
    assert!((rows[1].residual_variance + 2.102098878377514e-7).abs() < 1e-15);
    assert!((rows[2].residual_variance - 2.102098878377514e-20).abs() < 1e-28);
}

#[test]
fn portfolio_requires_an_explicit_shared_quote_bump() {
    let mut missing = simple_config();
    missing.bump_config = None;
    assert!(FactorModel::from_config(missing).is_err());

    let mut conflicting = credit_hierarchy_config(UnmatchedPolicy::Warn);
    conflicting
        .bump_config
        .as_mut()
        .unwrap()
        .overrides
        .insert(FactorId::new("credit::generic"), 2.0);
    let Err(error) = FactorModel::from_config(conflicting) else {
        panic!("mixed assignment secants cannot be reused for issuer residuals");
    };
    assert!(error.to_string().contains("same quote bump"));
}

#[test]
fn credit_idiosyncratic_variance_is_zero_for_flat_issuer_book() {
    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let model = credit_hierarchy_model();

    // +1 / -1 on the same issuer: the net spread exposure is zero, so
    // the issuer-level idiosyncratic shock cannot move the book.
    let flat = credit_bond_portfolio(as_of, &curve_id, &[("pos-long", 1.0), ("pos-short", -1.0)]);
    let decomposition = model.analyze(&flat, &market, as_of).expect("flat book");
    assert!(decomposition.total_risk.abs() < 1e-9);
    assert!(
        decomposition.residual_risk.abs() < 1e-9,
        "flat single-name book must carry zero idio risk, got {}",
        decomposition.residual_risk
    );
    assert_eq!(decomposition.position_residual_contributions.len(), 2);
    for contribution in &decomposition.position_residual_contributions {
        assert!(
            contribution.residual_variance.abs() < 1e-9,
            "flat-book rows must be present with zero residual variance, got {} for {}",
            contribution.residual_variance,
            contribution.position_id
        );
    }
}

#[test]
fn credit_index_factor_routing_matches_independent_tranche_risk() {
    let (tranche, market, as_of) = crate::dependencies::tests::credit_index_fixture();
    let factors: Vec<_> = [
        ("discount", "USD-OIS", FactorType::Rates),
        (
            "correlation",
            "INDEX-BC",
            FactorType::Custom {
                name: "correlation".into(),
                units: BumpUnits::RateBp,
            },
        ),
    ]
    .into_iter()
    .map(|(id, curve_id, factor_type)| FactorDefinition {
        id: FactorId::new(id),
        factor_type,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new(curve_id)],
            units: BumpUnits::RateBp,
        },
        description: None,
    })
    .collect();
    let model = FactorModel::from_config(FactorModelConfig {
        covariance: FactorCovarianceMatrix::new(
            factors.iter().map(|factor| factor.id.clone()).collect(),
            vec![1.0, 0.0, 0.0, 1.0],
        )
        .expect("covariance"),
        matching: MatchingConfig::MappingTable(
            [("discount", "USD-OIS"), ("correlation", "INDEX-BC")]
                .into_iter()
                .map(|(factor, curve)| MappingRule {
                    dependency_filter: DependencyFilter {
                        id: Some(curve.into()),
                        ..Default::default()
                    },
                    attribute_filter: Default::default(),
                    factor_id: FactorId::new(factor),
                })
                .collect(),
        ),
        factors: factors.clone(),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(BumpSizeConfig {
            overrides: [(FactorId::new("correlation"), 1.0)].into(),
            ..bumps()
        }),
        // INDEX-HZ is outside this discount/correlation-only model.
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    })
    .expect("factor model");
    let portfolio = Portfolio::builder("tranche-book")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(
            Position::new(
                "tranche",
                DUMMY_ENTITY_ID,
                tranche.id(),
                Arc::new(tranche.clone()),
                1.0,
                PositionUnit::Units,
            )
            .expect("position"),
        )
        .build()
        .expect("portfolio");
    let assignments = model
        .assign_factors(&portfolio, &market)
        .expect("assignment");
    assert_eq!(assignments.unmatched.len(), 1);
    assert_eq!(assignments.assignments[0].mappings.len(), 2);
    let matrix = model
        .compute_sensitivities(&portfolio, &market, as_of)
        .expect("sensitivities");
    let engine = DeltaBasedEngine::new(BumpSizeConfig {
        overrides: [(FactorId::new("correlation"), 1.0)].into(),
        ..bumps()
    });
    let positions = [("tranche".into(), &tranche as &dyn Instrument, 1.0)];
    let full_matrix = engine
        .compute_sensitivities(&positions, &factors, &market, as_of, Currency::USD)
        .expect("full matrix");
    // CREDIT-18 daily protection and opening ACT/360 premium balances.
    // SciPy 1.18.1, 125-name conditional binomial sum for 0–6 defaults
    // (seven exhaust the band), 256-point Gauss-Legendre on [-10,10].
    // Hagan-West forwards integrated as piecewise quadratic arcs, quarterly
    // Following coupon payments. Buyer PVs for 24.99%, 25% and 25.01%
    // are 6031283.402051, 6030451.776329 and 6029620.247715 USD.
    // The 128- and 192-point controls agree to better than USD 0.000001.
    // Allow the 1e-4 USD quadrature budget of the tranche risk tests.
    for delta in [matrix.delta(0, 1), full_matrix.delta(0, 1)] {
        let value = delta.expect("correlation delta");
        assert!((value + 831.577_167_630).abs() < 1e-4, "{value}");
    }
    let pnl = model
        .factor_stress_pnl(
            &portfolio,
            &market,
            as_of,
            &[(FactorId::new("correlation"), 1.)],
        )
        .expect("correlation stress");
    assert!(
        (pnl.total_pnl + 831.528_613_512).abs() < 1e-4,
        "{}",
        pnl.total_pnl
    );
    assert!((pnl.position_pnl[0].1 + 831.528_613_512).abs() < 1e-4);
}

#[test]
fn default_unmatched_policy_rejects_unmapped_risk() {
    let portfolio = Portfolio::builder("unmapped-book")
        .base_currency(Currency::USD)
        .as_of(date!(2025 - 01 - 01))
        .position(
            Position::new(
                "unmapped",
                DUMMY_ENTITY_ID,
                "unmapped",
                Arc::new(zero("unmapped", "USD-OTHER", 100_000, Currency::USD)),
                1.0,
                PositionUnit::Units,
            )
            .expect("position"),
        )
        .build()
        .expect("portfolio");
    let mut config = simple_config();
    config.unmatched_policy = None;
    config.matching = MatchingConfig::MappingTable(vec![]);
    let model = FactorModel::from_config(config).expect("strict model");
    let error = model
        .analyze(&portfolio, &MarketContext::new(), date!(2025 - 01 - 01))
        .expect_err("unmapped risk must not be returned as zero risk");
    assert!(error.to_string().contains("No factor matched"));
}

/// S15 (S-2, D6). Explicit CDS replay and assignment credit both move
/// par spreads. Native hazard moves annual intensity. At 40% recovery one
/// spread bp implies roughly 1.67 intensity bp on a flat 100 bp issuer.
#[test]
fn curve_mapped_credit_factor_is_a_par_spread_bp() {
    use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let bond = canonical_credit_bond(curve_id.clone());
    // Control the distinct intensity coordinates independently. ±1 bp
    // instantaneous hazard on the calibrated ACT/360 curve, no quote refit.
    for (bp, pv) in [(1., 945_405.604493910), (-1., 945_989.259170268)] {
        let shifted = market
            .bump([MarketDataTarget::HazardCurve(curve_id.clone())
                .into_bump(BumpSpec::parallel_bp(bp))])
            .expect("intensity bump");
        let mark = bond.value_raw(&shifted, as_of).expect("intensity PV");
        assert!((mark - pv).abs() < 1e-6, "{bp}: {mark}");
    }

    let factor = FactorDefinition {
        id: FactorId::new("credit::issuer-b"),
        factor_type: FactorType::Credit,
        market_mapping: MarketMapping::CreditSpread {
            curve_ids: vec![curve_id.clone()],
        },
        description: None,
    };
    let engine = DeltaBasedEngine::new(bumps());
    let positions = [("bond".into(), &bond as &dyn Instrument, 1.0)];
    let portfolio = credit_bond_portfolio(as_of, &curve_id, &[("bond", 1.)]);
    // Same independent intensity endpoint controls above imply a central
    // secant of -291.827338179 USD per bp. A singleton bucket of unit
    // weight applies over the entire curve and has the same exposure.
    for mapping in [
        MarketMapping::CurveParallel {
            curve_ids: vec![curve_id.clone()],
            units: BumpUnits::RateBp,
        },
        MarketMapping::CurveBucketed {
            curve_id: curve_id.clone(),
            tenor_weights: vec![(5., 1.)],
        },
    ] {
        let native = FactorDefinition {
            market_mapping: mapping,
            ..factor.clone()
        };
        assert_eq!(
            native.coordinate(),
            finstack_quant_factor::FactorCoordinate::HazardBp
        );
        let matrix = engine
            .compute_sensitivities(
                &positions,
                std::slice::from_ref(&native),
                &market,
                as_of,
                Currency::USD,
            )
            .expect("native intensity sensitivity");
        assert!((matrix.delta(0, 0).unwrap() + 291.827338179).abs() < 1e-6);
        // Same identifier, differing shock coordinates. With one bp of
        // intensity volatility, the volatility equals the absolute secant.
        let intensity = finstack_quant_factor::FactorBasis::from_definitions(
            std::slice::from_ref(&native),
            Currency::USD,
            1.,
        );
        let spread = finstack_quant_factor::FactorBasis::from_definitions(
            std::slice::from_ref(&factor),
            Currency::USD,
            1.,
        );
        let covariance = FactorCovarianceMatrix::new(vec![native.id.clone()], vec![1.]).unwrap();
        let wire = finstack_quant_factor::SensitivityMatrixJson::from_matrix(&matrix).unwrap();
        let restored = finstack_quant_factor::SensitivityMatrix::try_from(wire).unwrap();
        for source in [&matrix, &restored] {
            let error = finstack_quant_factor::risk::decompose_factors(
                source,
                &covariance,
                &RiskMeasure::Volatility,
                &spread,
            )
            .unwrap_err();
            assert!(error.to_string().contains("original shock units"));
            let actual = finstack_quant_factor::risk::decompose_factors(
                source,
                &covariance,
                &RiskMeasure::Volatility,
                &intensity,
            )
            .unwrap();
            assert!((actual.total_risk - 291.827338179).abs() < 1e-6);
        }
        let profiles = crate::sensitivity::compute_pnl_profiles(
            &portfolio,
            &[native],
            &market,
            as_of,
            Some(bumps()),
            Some(3),
        )
        .unwrap();
        assert_eq!(
            profiles[0].coordinate,
            finstack_quant_factor::FactorCoordinate::HazardBp
        );
        // Independent CR14 zero-shock PV 945697.3474615654 USD.
        assert!((profiles[0].position_pnls[0][0] - 291.9117087026).abs() < 1e-6);
        assert_eq!(profiles[0].position_pnls[1][0], 0.);
        assert!((profiles[0].position_pnls[2][0] + 291.7429676554).abs() < 1e-6);
    }
    assert_eq!(
        factor.coordinate(),
        finstack_quant_factor::FactorCoordinate::CreditBp
    );
    let spread_model = FactorModel::from_config(FactorModelConfig {
        factors: vec![factor.clone()],
        covariance: FactorCovarianceMatrix::new(vec![factor.id.clone()], vec![1.]).unwrap(),
        matching: MatchingConfig::MappingTable(vec![]),
        horizon_years: 1.,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    })
    .unwrap();
    let stressed = spread_model
        .factor_stress_pnl(&portfolio, &market, as_of, &[(factor.id.clone(), 10.)])
        .unwrap();
    // Independent CR14 110 bp replay gives PV 940887.5268177777 USD.
    assert!((stressed.total_pnl + 4809.8206437877).abs() < 1e-6);
    let spread_matrix = engine
        .compute_sensitivities(&positions, &[factor], &market, as_of, Currency::USD)
        .expect("sensitivities");
    assert_eq!(
        spread_matrix.get_sensitivity_units().unwrap()[0],
        finstack_quant_factor::FactorCoordinate::CreditBp
    );
    let curve_mapped = spread_matrix.delta(0, 0).expect("in range");
    assert!(
        (curve_mapped + 483.287225200445).abs() < 1e-6,
        "{curve_mapped}"
    );

    // The hierarchy path with β = 1 reports the same number.
    let hierarchy_matrix = credit_hierarchy_model()
        .compute_sensitivities(
            &credit_bond_portfolio(as_of, &curve_id, &[("bond", 1.0)]),
            &market,
            as_of,
        )
        .expect("hierarchy sensitivities");
    assert_eq!(
        hierarchy_matrix.get_sensitivity_units().unwrap()[0],
        finstack_quant_factor::FactorCoordinate::CreditBp
    );
    let hierarchy = hierarchy_matrix.delta(0, 0).expect("in range");
    assert!((hierarchy + 483.287225200445).abs() < 1e-6, "{hierarchy}");
}

/// S15 (D6). A hazard curve with no calibration recipe has no par spreads to
/// bump, so explicit spread replay fails, naming the curve,
/// instead of silently bumping intensity.
#[test]
fn curve_mapped_credit_factor_without_a_recipe_fails() {
    let (tranche, market, as_of) = crate::dependencies::tests::credit_index_fixture();
    let factor = FactorDefinition {
        id: FactorId::new("hazard"),
        factor_type: FactorType::Credit,
        market_mapping: MarketMapping::CreditSpread {
            curve_ids: vec![CurveId::new("INDEX-HZ")],
        },
        description: None,
    };
    let engine = DeltaBasedEngine::new(bumps());
    let positions = [("tranche".into(), &tranche as &dyn Instrument, 1.0)];
    let err = engine
        .compute_sensitivities(&positions, &[factor], &market, as_of, Currency::USD)
        .expect_err("no recipe, no par spreads");
    assert!(err.to_string().contains("INDEX-HZ"), "{err}");
}

/// S15 (S-3). The free sensitivity entry point takes factors with no config:
/// an equity factor with no tickers bumps nothing and would report a zero
/// column, so it is rejected naming the factor.
#[test]
fn free_sensitivities_reject_a_factor_naming_no_market_object() {
    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let portfolio = credit_bond_portfolio(as_of, &curve_id, &[("bond", 1.0)]);
    let factor = FactorDefinition {
        id: FactorId::new("equity::typo"),
        factor_type: FactorType::Equity,
        market_mapping: MarketMapping::EquitySpot { tickers: vec![] },
        description: None,
    };
    let err = crate::sensitivity::compute_factor_sensitivities(
        &portfolio,
        &[factor],
        &market,
        as_of,
        Some(bumps()),
    )
    .expect_err("empty mapping");
    assert!(err.to_string().contains("equity::typo"), "{err}");
}

/// A bond on issuer `issuer_id` (a name the hierarchy model has no calibrated
/// row for unless it is ISSUER-B), on the calibrated ISSUER-B-HAZ curve.
fn issuer_bond_portfolio(as_of: Date, curve_id: &CurveId, issuer_id: &str) -> Portfolio {
    use finstack_quant_factor::ISSUER_ID_META_KEY;
    let mut bond = canonical_credit_bond(curve_id.clone());
    bond.attributes = Attributes::new()
        .with_meta(ISSUER_ID_META_KEY, issuer_id)
        .with_meta("rating", "B");
    let instrument_id = bond.id().to_owned();
    Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(
            Position::new(
                "pos-new-issuer",
                DUMMY_ENTITY_ID,
                instrument_id,
                Arc::new(bond),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .build()
        .unwrap()
}

/// Specific risk needs a calibrated issuer, irrespective of proxy authority.
#[test]
fn uncalibrated_issuer_specific_risk_is_reported_or_rejected() {
    use finstack_quant_factor::risk::UnmodelledReason;
    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    let portfolio = issuer_bond_portfolio(as_of, &curve_id, "ISSUER-NEW");

    let unknown = credit_hierarchy_model();
    let unsupported = unknown.assign_factors(&portfolio, &market).unwrap();
    assert!(unsupported.assignments[0].mappings.is_empty());
    assert!(!unsupported.unmatched.is_empty());

    let mut config = credit_hierarchy_config(UnmatchedPolicy::Warn);
    let MatchingConfig::CreditHierarchical(credit) = &mut config.matching else {
        unreachable!("credit hierarchy fixture")
    };
    use finstack_quant_factor::credit::hierarchy::{IssuerBetas, IssuerProxy, IssuerTags};
    credit.proxies.insert(
        finstack_quant_core::types::IssuerId::new("ISSUER-NEW"),
        IssuerProxy {
            source: "Desk rating map".to_string(),
            tags: IssuerTags(std::collections::BTreeMap::from([(
                "rating".to_string(),
                "B".to_string(),
            )])),
            betas: IssuerBetas {
                pc: 0.5,
                levels: vec![0.75],
            },
            spread_duration: Some(3.5),
        },
    );
    let authorized = FactorModel::from_config(config).unwrap();
    let supported = authorized.assign_factors(&portfolio, &market).unwrap();
    assert_eq!(supported.assignments[0].mappings.len(), 2);
    assert_eq!(supported.assignments[0].mappings[0].2, 0.5);
    assert_eq!(supported.assignments[0].mappings[1].2, 0.75);
    let error = authorized
        .analyze(&portfolio, &market, as_of)
        .expect_err("a systematic proxy has no issuer variance");
    assert!(error.to_string().contains("ISSUER-NEW"));
    let decomposition = authorized
        .analyze_systematic(&portfolio, &market, as_of)
        .expect("authorized systematic-only proxy");
    // Independent CR14 unit-bond variance 233566.542041946 USD² times
    // squared loadings 0.25 and 0.5625, identity factor covariance.
    // The 0.001 USD² allowance covers the original hazard bisection.
    assert!(
        (decomposition.factor_contributions[0].absolute_risk - 58_391.6355104865).abs() < 0.001
    );
    assert!(
        (decomposition.factor_contributions[1].absolute_risk - 131_381.1798985946).abs() < 0.001
    );
    assert!((decomposition.total_risk - 189_772.8154090811).abs() < 0.001);
    assert_eq!(decomposition.residual_risk, 0.0);
    assert!(decomposition.residual_sources.is_none());
    assert!(
        decomposition.unmodelled_risk.iter().any(|entry| {
            entry.position_id == "pos-new-issuer"
                && entry.reason
                    == UnmodelledReason::UncalibratedIssuer {
                        issuer_id: Some("ISSUER-NEW".to_string()),
                    }
        }),
        "{:?}",
        decomposition.unmodelled_risk
    );

    let err = credit_hierarchy_model_with_rates(UnmatchedPolicy::Strict)
        .analyze(&portfolio, &market, as_of)
        .expect_err("Strict run");
    assert!(err.to_string().contains("ISSUER-NEW"), "{err}");

    // A calibrated issuer leaves nothing unmodelled.
    let calibrated = credit_hierarchy_model_with_rates(UnmatchedPolicy::Strict)
        .analyze(
            &issuer_bond_portfolio(as_of, &curve_id, "ISSUER-B"),
            &market,
            as_of,
        )
        .expect("calibrated issuer");
    assert!(calibrated.unmodelled_risk.is_empty());
}

/// Under Warn a dependency no factor matches is dropped from the risk; the
/// decomposition lists it instead of only logging it.
#[test]
fn warn_policy_lists_unmatched_dependencies_in_the_decomposition() {
    use finstack_quant_factor::risk::UnmodelledReason;
    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());
    // A rates-only model: the bond's hazard curve matches no factor.
    let factor = FactorDefinition {
        id: FactorId::new("rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    };
    let model = FactorModel::from_config(FactorModelConfig {
        covariance: FactorCovarianceMatrix::new(vec![factor.id.clone()], vec![1.0]).unwrap(),
        matching: MatchingConfig::MappingTable(vec![MappingRule {
            dependency_filter: DependencyFilter {
                id: Some("USD-OIS".into()),
                ..Default::default()
            },
            attribute_filter: Default::default(),
            factor_id: factor.id.clone(),
        }]),
        factors: vec![factor],
        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    })
    .unwrap();
    let portfolio = credit_bond_portfolio(as_of, &curve_id, &[("bond", 1.0)]);

    let decomposition = model.analyze(&portfolio, &market, as_of).expect("Warn run");
    assert!(
        decomposition.unmodelled_risk.iter().any(|entry| {
            entry.position_id == "bond"
                && matches!(
                    &entry.reason,
                    UnmodelledReason::UnmatchedDependency { dependency }
                        if dependency.contains("ISSUER-B-HAZ")
                )
        }),
        "{:?}",
        decomposition.unmodelled_risk
    );
}

#[test]
fn factor_stress_and_pnl_reject_duplicate_factor_ids() {
    let as_of = date!(2024 - 01 - 01);
    let model = FactorModel::from_config(simple_config()).expect("valid model");
    let market = crate::test_utils::build_test_market_at(as_of);
    let portfolio = Portfolio::builder("dup-stress")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(
            Position::new(
                "pos-1",
                DUMMY_ENTITY_ID,
                "inst-1",
                Arc::new(zero("inst-1", "USD-OIS", 100_000, Currency::USD)),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .build()
        .unwrap();
    let dup_stresses = [(FactorId::new("Rates"), 1.0), (FactorId::new("Rates"), 2.0)];

    for err in [
        model
            .factor_stress_pnl(&portfolio, &market, as_of, &dup_stresses)
            .expect_err("duplicate stress factor ID must fail"),
        model
            .factor_stress(&portfolio, &market, as_of, &dup_stresses)
            .expect_err("duplicate stress factor ID must fail"),
    ] {
        let msg = err.to_string();
        assert!(
            matches!(err, crate::Error::InvalidInput(_))
                && msg.contains("Rates")
                && msg.contains("Duplicate"),
            "{msg}"
        );
    }
}

#[test]
fn credit_stress_respects_unmatched_policy_for_uncalibrated_issuer() {
    let as_of = date!(2024 - 01 - 01);
    let curve_b = CurveId::new("ISSUER-B-HAZ");
    let curve_new = CurveId::new("ISSUER-NEW-HAZ");
    let market_b = credit_market(as_of, curve_b.clone());
    let market_new = credit_market(as_of, curve_new.clone());
    let hazard_new = market_new.get_hazard(curve_new.as_str()).unwrap();
    let market = market_b
        .insert(hazard_new.as_ref().clone())
        .expect("combined credit market");

    let bond_b = canonical_credit_bond(curve_b.clone());
    let mut bond_new = canonical_credit_bond(curve_new);
    bond_new.id = "bond-new".into();
    bond_new.attributes = Attributes::new()
        .with_meta(finstack_quant_factor::ISSUER_ID_META_KEY, "ISSUER-NEW")
        .with_meta("rating", "B");

    let portfolio = Portfolio::builder("mixed-issuers")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(
            Position::new(
                "pos-calibrated",
                DUMMY_ENTITY_ID,
                bond_b.id().to_owned(),
                Arc::new(bond_b),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .position(
            Position::new(
                "pos-uncalibrated",
                DUMMY_ENTITY_ID,
                bond_new.id().to_owned(),
                Arc::new(bond_new),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .build()
        .unwrap();

    let warn_model = credit_hierarchy_model_with(UnmatchedPolicy::Warn);
    let report = warn_model.assign_factors(&portfolio, &market).unwrap();
    assert!(report.unmatched.iter().any(|row| {
        row.position_id.as_str() == "pos-uncalibrated"
            && matches!(&row.dependency, MarketDependency::CreditCurve { id } if id.as_str() == "ISSUER-NEW-HAZ")
    }));
    let stress = [(FactorId::new("credit::generic"), 10.0)];
    for error in [
        warn_model
            .factor_stress_pnl(&portfolio, &market, as_of, &stress)
            .expect_err("Warn cannot publish an uncovered credit P&L"),
        warn_model
            .factor_stress(&portfolio, &market, as_of, &stress)
            .expect_err("full stress also requires complete credit routing"),
    ] {
        assert!(matches!(error, crate::Error::InvalidInput(_)));
        assert!(error.to_string().contains("ISSUER-NEW"), "{error}");
    }

    // A rulebook excluding the second curve produces an ordinary no-match,
    // distinct from a recognized dependency with no authorized issuer.
    let mut filtered = credit_hierarchy_config(UnmatchedPolicy::Warn);
    let MatchingConfig::CreditHierarchical(credit) = &mut filtered.matching else {
        unreachable!("credit hierarchy fixture")
    };
    credit.dependency_filter.id = Some("ISSUER-B-HAZ".into());
    let filtered = FactorModel::from_config(filtered).unwrap();
    let error = filtered
        .factor_stress_pnl(&portfolio, &market, as_of, &stress)
        .expect_err("a missing curve match cannot imply zero exposure");
    assert!(error.to_string().contains("ISSUER-NEW-HAZ"), "{error}");

    // An explicitly authorized zero generic beta leaves the second bond
    // unchanged. The first moves from a 100 bp quote to 110 bp. Independent
    // clean par marks are 945697.3474615654 and 940887.5268177777 USD.
    use finstack_quant_factor::credit::hierarchy::{IssuerBetas, IssuerProxy, IssuerTags};
    let mut config = credit_hierarchy_config(UnmatchedPolicy::Warn);
    let MatchingConfig::CreditHierarchical(credit) = &mut config.matching else {
        unreachable!("credit hierarchy fixture")
    };
    credit.proxies.insert(
        finstack_quant_core::types::IssuerId::new("ISSUER-NEW"),
        IssuerProxy {
            source: "Desk authorization for rating-only exposure".into(),
            tags: IssuerTags([("rating".to_owned(), "B".to_owned())].into()),
            betas: IssuerBetas {
                pc: 0.0,
                levels: vec![1.0],
            },
            spread_duration: None,
        },
    );
    let authorized = FactorModel::from_config(config).unwrap();
    let pnl = authorized
        .factor_stress_pnl(&portfolio, &market, as_of, &stress)
        .expect("fully covered generic stress");
    assert!(
        (pnl.position_pnl[0].1 + 4_809.820_643_787_7).abs() < 1e-4,
        "calibrated P&L: {}",
        pnl.position_pnl[0].1
    );
    assert_eq!(pnl.position_pnl[1].1, 0.0);
    assert!((pnl.total_pnl + 4_809.820_643_787_7).abs() < 1e-4);

    // Both rating betas are one, giving the same independent quote change
    // on both holdings. Ignoring proxy shocks would lose the second loss.
    let rating = authorized
        .factor_stress_pnl(
            &portfolio,
            &market,
            as_of,
            &[(FactorId::new("credit::level0::Rating::B"), 10.0)],
        )
        .expect("fully covered rating stress");
    assert!((rating.position_pnl[0].1 + 4_809.820_643_787_7).abs() < 1e-4);
    assert!((rating.position_pnl[1].1 + 4_809.820_643_787_7).abs() < 1e-4);
    assert!((rating.total_pnl + 9_619.641_287_575_4).abs() < 1e-4);

    // Under Strict, ISSUER-NEW fails admission.
    let strict_model = credit_hierarchy_model_with(UnmatchedPolicy::Strict);
    let err = strict_model
        .factor_stress_pnl(
            &portfolio,
            &market,
            as_of,
            &[(FactorId::new("credit::generic"), 10.0)],
        )
        .expect_err("Strict policy must reject uncalibrated issuer during credit stress");
    assert!(
        matches!(err, crate::Error::InvalidInput(_)) && err.to_string().contains("ISSUER-NEW"),
        "{err}"
    );

    // Hard matching errors (MissingRequiredTag) must still fail even under Warn.
    let mut require_id_cfg = credit_hierarchy_config(UnmatchedPolicy::Warn);
    if let MatchingConfig::CreditHierarchical(ref mut credit) = require_id_cfg.matching {
        credit.require_issuer_id = true;
    }
    let require_id_model = FactorModel::from_config(require_id_cfg).unwrap();
    let mut untagged_bond = canonical_credit_bond(curve_b);
    untagged_bond.attributes = Attributes::new().with_meta("rating", "B");
    let untagged_pf = Portfolio::builder("missing-tag")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(
            Position::new(
                "pos-untagged",
                DUMMY_ENTITY_ID,
                untagged_bond.id().to_owned(),
                Arc::new(untagged_bond),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .build()
        .unwrap();
    let err = require_id_model
        .factor_stress_pnl(
            &untagged_pf,
            &market,
            as_of,
            &[(FactorId::new("credit::generic"), 10.0)],
        )
        .expect_err("MissingRequiredTag must fail even under Warn");
    assert!(matches!(err, crate::Error::InvalidInput(_)), "{err}");
}

#[test]
fn conflicting_betas_on_shared_hazard_curve_are_rejected() {
    use finstack_quant_factor::credit::hierarchy::{
        AdderVolSource, IssuerBetaMode, IssuerBetaRow, IssuerBetas, IssuerTags,
    };
    use std::collections::BTreeMap;

    let as_of = date!(2024 - 01 - 01);
    let shared_curve = CurveId::new("SHARED-HAZ");
    let market = credit_market(as_of, shared_curve.clone());

    let make_row = |issuer: &str, pc: f64, lvl: f64| {
        let betas = IssuerBetas {
            pc,
            levels: vec![lvl],
        };
        IssuerBetaRow {
            issuer_id: finstack_quant_core::types::IssuerId::new(issuer),
            tags: IssuerTags(BTreeMap::from([("rating".to_string(), "B".to_string())])),
            mode: IssuerBetaMode::IssuerBeta,
            loadings: betas.supplied_loadings(),
            betas,
            adder_at_anchor: 0.0,
            adder_vol_annualized: 3.0,
            adder_vol_source: AdderVolSource::CallerSupplied,
            fit_quality: None,
            level_fit_quality: vec![],
            spread_duration: Some(1.0),
        }
    };

    let make_portfolio = |issuer_a: &str, issuer_b: &str| {
        let mut bond_a = canonical_credit_bond(shared_curve.clone());
        bond_a.id = "bond-a".into();
        bond_a.attributes = Attributes::new()
            .with_meta(finstack_quant_factor::ISSUER_ID_META_KEY, issuer_a)
            .with_meta("rating", "B");
        let mut bond_b = canonical_credit_bond(shared_curve.clone());
        bond_b.id = "bond-b".into();
        bond_b.attributes = Attributes::new()
            .with_meta(finstack_quant_factor::ISSUER_ID_META_KEY, issuer_b)
            .with_meta("rating", "B");
        Portfolio::builder("shared-curve")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .position(
                Position::new(
                    "pos-a",
                    DUMMY_ENTITY_ID,
                    bond_a.id().to_owned(),
                    Arc::new(bond_a),
                    1.0,
                    PositionUnit::Units,
                )
                .unwrap(),
            )
            .position(
                Position::new(
                    "pos-b",
                    DUMMY_ENTITY_ID,
                    bond_b.id().to_owned(),
                    Arc::new(bond_b),
                    1.0,
                    PositionUnit::Units,
                )
                .unwrap(),
            )
            .build()
            .unwrap()
    };

    let mut conflict_cfg = credit_hierarchy_config(UnmatchedPolicy::Warn);
    if let MatchingConfig::CreditHierarchical(ref mut credit) = conflict_cfg.matching {
        credit.issuer_betas = vec![
            make_row("ISSUER-A", 1.0, 1.0),
            make_row("ISSUER-B", 2.0, 2.0),
        ];
    }
    let conflict_model = FactorModel::from_config(conflict_cfg).unwrap();
    let conflict_pf = make_portfolio("ISSUER-A", "ISSUER-B");
    let stress = [(FactorId::new("credit::generic"), 5.0)];

    for err in [
        conflict_model
            .compute_sensitivities(&conflict_pf, &market, as_of)
            .expect_err("compute_sensitivities must reject conflicting shared-curve betas"),
        conflict_model
            .analyze(&conflict_pf, &market, as_of)
            .expect_err("analyze must reject conflicting shared-curve betas"),
        conflict_model
            .factor_stress_pnl(&conflict_pf, &market, as_of, &stress)
            .expect_err("factor_stress_pnl must reject conflicting shared-curve betas"),
        conflict_model
            .factor_stress(&conflict_pf, &market, as_of, &stress)
            .expect_err("factor_stress must reject conflicting shared-curve betas"),
    ] {
        let msg = err.to_string();
        assert!(
            matches!(err, crate::Error::InvalidInput(_))
                && msg.contains("SHARED-HAZ")
                && msg.contains("credit::generic"),
            "{msg}"
        );
    }

    let mut close = credit_hierarchy_config(UnmatchedPolicy::Warn);
    if let MatchingConfig::CreditHierarchical(ref mut credit) = close.matching {
        credit.issuer_betas = vec![
            make_row("ISSUER-A", 0.0, 1.0),
            make_row("ISSUER-B", 1e-14, 1.0),
        ];
    }
    let err = FactorModel::from_config(close)
        .unwrap()
        .compute_sensitivities(&conflict_pf, &market, as_of)
        .expect_err("a nonzero loading conflicts with structural zero");
    assert!(err.to_string().contains("SHARED-HAZ"));

    let mut sparse = credit_hierarchy_config(UnmatchedPolicy::Warn);
    if let MatchingConfig::CreditHierarchical(ref mut credit) = sparse.matching {
        credit.issuer_betas = vec![
            make_row("ISSUER-A", 1.0, 0.0),
            make_row("ISSUER-B", 1.0, 1.0),
        ];
    }
    let sparse_model = FactorModel::from_config(sparse).unwrap();
    let level_shock = [(FactorId::new("credit::level0::Rating::B"), 5.0)];
    for err in [
        sparse_model
            .compute_sensitivities(&conflict_pf, &market, as_of)
            .expect_err("omitted zero level conflicts with a nonzero level"),
        sparse_model
            .factor_stress_pnl(&conflict_pf, &market, as_of, &level_shock)
            .expect_err("the same conflict blocks a shared-curve shock"),
    ] {
        assert!(
            err.to_string().contains("credit::level0::Rating::B"),
            "{err}"
        );
    }

    // Identical betas (including +0.0 vs -0.0) on a shared curve must succeed.
    let mut matching_cfg = credit_hierarchy_config(UnmatchedPolicy::Warn);
    if let MatchingConfig::CreditHierarchical(ref mut credit) = matching_cfg.matching {
        credit.issuer_betas = vec![
            make_row("ISSUER-POS0", 0.0, 1.0),
            make_row("ISSUER-NEG0", -0.0, 1.0),
        ];
    }
    let matching_model = FactorModel::from_config(matching_cfg).unwrap();
    let matching_pf = make_portfolio("ISSUER-POS0", "ISSUER-NEG0");
    matching_model
        .compute_sensitivities(&matching_pf, &market, as_of)
        .expect("+0.0 and -0.0 betas must not conflict");
    matching_model
        .factor_stress_pnl(&matching_pf, &market, as_of, &stress)
        .expect("+0.0 and -0.0 betas must not conflict in stress");
}

#[derive(Clone)]
struct DepAndValueCountedBond {
    inner: finstack_quant_valuations::instruments::fixed_income::bond::Bond,
    dep_calls: Arc<AtomicUsize>,
    val_calls: Arc<AtomicUsize>,
}

impl finstack_quant_cashflows::CashflowScheduleSource for DepAndValueCountedBond {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        self.inner.notional()
    }
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.inner.raw_cashflow_schedule(market, as_of)
    }
}

impl Instrument for DepAndValueCountedBond {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.inner.includes_valuation_date_cashflows()
    }
    fn id(&self) -> &str {
        self.inner.id()
    }
    fn key(&self) -> InstrumentType {
        self.inner.key()
    }
    fn default_model(&self) -> finstack_quant_valuations::pricer::ModelKey {
        self.inner.default_model()
    }
    fn as_any(&self) -> &dyn Any {
        &self.inner
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        &mut self.inner
    }
    fn attributes(&self) -> &Attributes {
        self.inner.attributes()
    }
    fn attributes_mut(&mut self) -> &mut Attributes {
        self.inner.attributes_mut()
    }
    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }
    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.inner.validate_invariants()
    }
    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.val_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.base_value(market, as_of)
    }
    fn base_value_raw(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.val_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.base_value_raw(market, as_of)
    }
    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        self.val_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.base_value_raw_with_currency(market, as_of)
    }
    fn value_raw(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<f64> {
        self.val_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.value_raw(market, as_of)
    }
    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        self.dep_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.market_dependencies()
    }
}

#[test]
fn analyze_and_what_if_cache_dependencies_and_credit_bumps_and_preserve_mixed_columns() {
    use crate::factor_model::PositionChange;

    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = credit_market(as_of, curve_id.clone());

    // 1. Pure credit-hierarchy model: analyze extracts dependencies once and
    // position_what_if reuses both dependencies and cached unit credit exposures.
    let dep_calls = Arc::new(AtomicUsize::new(0));
    let val_calls = Arc::new(AtomicUsize::new(0));
    let bond = DepAndValueCountedBond {
        inner: canonical_credit_bond(curve_id.clone()),
        dep_calls: Arc::clone(&dep_calls),
        val_calls: Arc::clone(&val_calls),
    };
    let inst_id = bond.id().to_owned();
    let portfolio = Portfolio::builder("cached-credit")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(
            Position::new(
                "pos-1",
                DUMMY_ENTITY_ID,
                inst_id,
                Arc::new(bond),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .build()
        .unwrap();
    // Reset counter after Portfolio::builder dependency indexing.
    dep_calls.store(0, Ordering::SeqCst);
    val_calls.store(0, Ordering::SeqCst);

    let credit_only = credit_hierarchy_model();
    let result = credit_only
        .position_what_if(
            &portfolio,
            &market,
            as_of,
            &[PositionChange::Resize {
                position_id: PositionId::new("pos-1"),
                new_quantity: 2.0,
            }],
        )
        .expect("credit hierarchy what-if");
    assert_eq!(
        dep_calls.load(Ordering::SeqCst),
        1,
        "position_what_if must extract factor dependencies once (not in residual pass or clone)"
    );
    assert_eq!(
        val_calls.load(Ordering::SeqCst),
        2,
        "position_what_if must reuse cached unit credit exposures (2 endpoint pricings total)"
    );
    assert!((result.before.residual_risk - 2_102_098.878377514).abs() < 0.01);
    assert!((result.after.residual_risk - 8_408_395.513510056).abs() < 0.04);

    // 2. Mixed market-mapped rates + assignment-driven credit hierarchy model:
    // preserves declared column order after filtering assignment-driven factors out of DeltaBasedEngine.
    let mixed_model = credit_hierarchy_model_with_rates(UnmatchedPolicy::Strict);
    let simple_pf = credit_bond_portfolio(as_of, &curve_id, &[("pos-1", 1.0)]);
    let matrix = mixed_model
        .compute_sensitivities(&simple_pf, &market, as_of)
        .expect("mixed model sensitivities");
    assert_eq!(
        matrix.factor_ids(),
        &[
            FactorId::new("credit::generic"),
            FactorId::new("credit::level0::Rating::B"),
            FactorId::new("rates"),
        ]
    );
    assert!((matrix.delta(0, 0).unwrap() + 483.287225200445).abs() < 1e-6);
    assert!((matrix.delta(0, 1).unwrap() + 483.287225200445).abs() < 1e-6);
    assert!(matrix.delta(0, 2).unwrap() < 0.0);
}

#[test]
fn equity_factor_stress_rejects_full_downward_move() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_valuations::instruments::equity::spot::Equity;

    let as_of = date!(2024 - 01 - 01);
    let market = MarketContext::new().insert_price("SPX", MarketScalar::unitless(100.0).unwrap());
    let spx = Equity::new("SPX", "SPX", Currency::USD, 1.0, "USD").with_spot_id("SPX");
    let portfolio = Portfolio::builder("eq-stress")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(
            Position::new(
                "pos-spx",
                DUMMY_ENTITY_ID,
                "SPX",
                Arc::new(spx),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        )
        .build()
        .unwrap();
    let factor = FactorDefinition {
        id: FactorId::new("SPX"),
        factor_type: FactorType::Equity,
        market_mapping: MarketMapping::EquitySpot {
            tickers: vec!["SPX".into()],
        },
        description: None,
    };
    let model = FactorModel::from_config(FactorModelConfig {
        factors: vec![factor.clone()],
        covariance: FactorCovarianceMatrix::new(vec![factor.id], vec![1.0]).unwrap(),
        matching: MatchingConfig::MappingTable(vec![]),
        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    })
    .unwrap();

    for shift in [-100.0, -150.0] {
        let err = model
            .factor_stress(&portfolio, &market, as_of, &[(FactorId::new("SPX"), shift)])
            .expect_err("equity stress of -100% or worse must be rejected");
        assert!(err.to_string().contains("1.0 + fraction > 0.0"), "{err}");
    }
}
