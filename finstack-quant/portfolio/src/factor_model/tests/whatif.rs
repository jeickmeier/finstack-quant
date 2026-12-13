use super::*;
use crate::Portfolio;
use crate::factor_model::FactorModel;
use crate::position::{Position, PositionUnit};
use crate::test_utils::build_test_market_at;
use crate::types::{DUMMY_ENTITY_ID, PositionId};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId};
use finstack_quant_factor::{
    CurveType, DependencyType, FactorCovarianceMatrix, FactorDefinition, FactorId,
    FactorModelConfig, FactorType, MarketMapping, RiskMeasure, UnmatchedPolicy,
};
use finstack_quant_factor::{DependencyFilter, MappingRule, MatchingConfig};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::MarketDependencies;
use finstack_quant_valuations::pricer::InstrumentType;
use std::any::Any;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use time::macros::date;

#[test]
fn test_position_resize_scales_total_risk() {
    let setup = build_test_model();
    assert!(setup.is_some());
    let Some((model, portfolio, market)) = setup else {
        return;
    };
    let result = model.position_what_if(
        &portfolio,
        &market,
        date!(2024 - 01 - 01),
        &[PositionChange::Resize {
            position_id: PositionId::new("pos-1"),
            new_quantity: 4.0,
        }],
    );
    assert!(result.is_ok());
    let Ok(result) = result else {
        return;
    };

    assert!(result.after.total_risk > result.before.total_risk);
}

#[test]
fn test_position_remove_zeroes_risk() {
    let setup = build_test_model();
    assert!(setup.is_some());
    let Some((model, portfolio, market)) = setup else {
        return;
    };
    let result = model.position_what_if(
        &portfolio,
        &market,
        date!(2024 - 01 - 01),
        &[PositionChange::Remove {
            position_id: PositionId::new("pos-1"),
        }],
    );
    assert!(result.is_ok());
    let Ok(result) = result else {
        return;
    };

    assert!((result.after.total_risk).abs() < 1e-12);
}

#[test]
fn position_what_if_rejects_unknown_position() {
    let (model, portfolio, market) = build_test_model().expect("setup");
    let error = model
        .position_what_if(
            &portfolio,
            &market,
            date!(2024 - 01 - 01),
            &[PositionChange::Remove {
                position_id: PositionId::new("missing"),
            }],
        )
        .expect_err("unknown position");
    assert!(error.to_string().contains("Unknown position"));
}

#[test]
fn unsupported_position_add_is_rejected_at_deserialization() {
    let error = serde_json::from_value::<PositionChange>(serde_json::json!({
        "kind": "add", "position": {}
    }))
    .expect_err("unsupported position operation");
    assert!(error.to_string().contains("unknown variant `add`"));
}

#[test]
fn repeated_position_changes_are_rejected() {
    let (model, portfolio, market) = build_test_model().expect("setup");
    let as_of = date!(2024 - 01 - 01);
    let changes = [20.0, 30.0].map(|new_quantity| PositionChange::Resize {
        position_id: PositionId::new("pos-1"),
        new_quantity,
    });
    let error = model
        .position_what_if(&portfolio, &market, as_of, &changes)
        .expect_err("duplicate changes");
    assert!(error.to_string().contains("Multiple what-if changes"));
}

#[test]
fn test_m1_position_resize_rejects_non_finite_quantity() {
    let Some((model, portfolio, market)) = build_test_model() else {
        panic!("setup");
    };
    let result = model.position_what_if(
        &portfolio,
        &market,
        date!(2024 - 01 - 01),
        &[PositionChange::Resize {
            position_id: PositionId::new("pos-1"),
            new_quantity: f64::NAN,
        }],
    );

    let err = result.expect_err("M-1 non-finite resize quantity must fail at input boundary");
    assert!(
        err.to_string().contains("new_quantity"),
        "resize validation should name new_quantity, got {err}"
    );
}

#[test]
fn test_factor_stress_returns_position_pnl() {
    let setup = build_test_model();
    assert!(setup.is_some());
    let Some((model, portfolio, market)) = setup else {
        return;
    };
    let stress_result = model.factor_stress(
        &portfolio,
        &market,
        date!(2024 - 01 - 01),
        &[(FactorId::new("Rates"), 1.0)],
    );
    assert!(stress_result.is_ok());
    let Ok(stress_result) = stress_result else {
        return;
    };

    assert_eq!(stress_result.pnl.position_pnl.len(), 1);
    assert!(stress_result.pnl.total_pnl.is_finite());
}

#[test]
fn factor_stress_pnl_matches_factor_stress_totals() {
    let Some((model, portfolio, market)) = build_test_model() else {
        panic!("setup");
    };
    let as_of = date!(2024 - 01 - 01);
    let stresses = [(FactorId::new("Rates"), 1.0)];
    let full = model
        .factor_stress(&portfolio, &market, as_of, &stresses)
        .expect("full factor stress");
    let pnl = model
        .factor_stress_pnl(&portfolio, &market, as_of, &stresses)
        .expect("pnl-only factor stress");
    assert_eq!(pnl.total_pnl, full.pnl.total_pnl);
    assert_eq!(pnl.position_pnl, full.pnl.position_pnl);
}

#[test]
fn test_factor_stress_percentage_unit_scales_by_one_hundredth() {
    // Regression for C5: `factor_stress` previously multiplied by
    // `position.quantity` directly, which over-scaled Percentage
    // positions by 100x. Routing through `scale_factor` must make
    // quantity=50.0/Percentage produce the same P&L as
    // quantity=0.5/Units (both represent a 0.5 effective multiplier).
    let Some((model_u, portfolio_u, market)) = build_test_model_with_unit(0.5, PositionUnit::Units)
    else {
        panic!("units setup");
    };
    let Some((model_p, portfolio_p, _)) =
        build_test_model_with_unit(50.0, PositionUnit::Percentage)
    else {
        panic!("percentage setup");
    };

    let run = |model: &FactorModel, portfolio: &Portfolio| -> f64 {
        model
            .factor_stress(
                portfolio,
                &market,
                date!(2024 - 01 - 01),
                &[(FactorId::new("Rates"), 1.0)],
            )
            .expect("stress")
            .pnl
            .total_pnl
    };

    let pnl_units = run(&model_u, &portfolio_u);
    let pnl_pct = run(&model_p, &portfolio_p);
    assert!(
        (pnl_units - pnl_pct).abs() < 1e-9,
        "units={pnl_units}, percentage={pnl_pct}"
    );
}

#[test]
fn factor_stress_preserves_raw_pv_precision_in_shared_executor() {
    let Some((model, _, market)) = build_test_model() else {
        panic!("setup");
    };
    let as_of = date!(2024 - 01 - 01);
    let position = Position::new(
        "pos-raw",
        DUMMY_ENTITY_ID,
        "inst-raw",
        Arc::new(
            MockInstrument::new("inst-raw", "USD-OIS", 100.0).with_reported_value_override(42.0),
        ),
        2.0,
        PositionUnit::Units,
    )
    .expect("position");
    let portfolio = Portfolio::builder("raw-factor-stress")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(position)
        .build()
        .expect("portfolio");

    let result = model
        .factor_stress(&portfolio, &market, as_of, &[(FactorId::new("Rates"), 1.0)])
        .expect("factor stress");
    let (stressed_market, _) = model
        .stressed_market_with_factor_keys(
            &portfolio,
            &market,
            as_of,
            &[(FactorId::new("Rates"), 1.0)],
        )
        .expect("stressed market");
    let base_raw = portfolio.positions[0]
        .instrument
        .value_raw(&market, as_of)
        .expect("base raw");
    let stressed_raw = portfolio.positions[0]
        .instrument
        .value_raw(&stressed_market, as_of)
        .expect("stressed raw");
    let expected = (stressed_raw - base_raw) * portfolio.positions[0].scale_factor();

    assert!(expected.abs() > 1e-12);
    assert!((result.pnl.total_pnl - expected).abs() < 1e-12);
}

#[test]
fn factor_stress_subtracts_raw_endpoints_before_position_scaling() {
    let Some((model, _, market)) = build_test_model() else {
        panic!("setup");
    };
    let as_of = date!(2024 - 01 - 01);
    let position = Position::new(
        "pos-cancellation",
        DUMMY_ENTITY_ID,
        "inst-cancellation",
        Arc::new(
            MockInstrument::new("inst-cancellation", "USD-OIS", 20_000.0).with_raw_offset(1.0e16),
        ),
        0.1,
        PositionUnit::Units,
    )
    .expect("position");
    let portfolio = Portfolio::builder("cancellation-factor-stress")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(position)
        .build()
        .expect("portfolio");

    let result = model
        .factor_stress(&portfolio, &market, as_of, &[(FactorId::new("Rates"), 1.0)])
        .expect("factor stress");
    let (stressed_market, _) = model
        .stressed_market_with_factor_keys(
            &portfolio,
            &market,
            as_of,
            &[(FactorId::new("Rates"), 1.0)],
        )
        .expect("stressed market");
    let base_raw = portfolio.positions[0]
        .instrument
        .value_raw(&market, as_of)
        .expect("base raw");
    let stressed_raw = portfolio.positions[0]
        .instrument
        .value_raw(&stressed_market, as_of)
        .expect("stressed raw");
    let expected = (stressed_raw - base_raw) * portfolio.positions[0].scale_factor();

    assert!(expected.abs() > 1e-12);
    assert_eq!(result.pnl.total_pnl, expected);
}

#[test]
fn factor_stress_rejects_non_finite_raw_pv_without_panicking() {
    let Some((model, _, market)) = build_test_model() else {
        panic!("setup");
    };
    let as_of = date!(2024 - 01 - 01);
    let position = Position::new(
        "pos-non-finite",
        DUMMY_ENTITY_ID,
        "inst-non-finite",
        Arc::new(MockInstrument::new("inst-non-finite", "USD-OIS", f64::NAN)),
        1.0,
        PositionUnit::Units,
    )
    .expect("position");
    let portfolio = Portfolio::builder("non-finite-factor-stress")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(position)
        .build()
        .expect("portfolio");

    let error = model
        .factor_stress(&portfolio, &market, as_of, &[(FactorId::new("Rates"), 1.0)])
        .expect_err("non-finite raw PV must be a validation error");

    assert!(
        error.to_string().contains("M-1"),
        "unexpected error: {error}"
    );
    assert!(
        error.to_string().contains("pos-non-finite"),
        "unexpected error: {error}"
    );
}

#[test]
fn factor_stress_fails_when_cross_currency_fx_is_missing() {
    let Some((model, _portfolio, market)) = build_test_model() else {
        panic!("setup");
    };
    let position = Position::new(
        "pos-eur",
        DUMMY_ENTITY_ID,
        "inst-eur",
        Arc::new(MockInstrument::new("inst-eur", "USD-OIS", 100.0).with_currency(Currency::EUR)),
        1.0,
        PositionUnit::Units,
    )
    .expect("position");
    let portfolio = Portfolio::builder("portfolio-eur")
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .position(position)
        .build()
        .expect("portfolio");
    let err = model
        .factor_stress(
            &portfolio,
            &market,
            date!(2024 - 01 - 01),
            &[(FactorId::new("Rates"), 1.0)],
        )
        .expect_err("cross-currency factor stress without FX must fail");
    let message = err.to_string();
    assert!(
        message.contains("FX matrix") || message.contains("FX conversion"),
        "unexpected error: {message}"
    );
}

#[test]
fn factor_stress_matches_manually_stressed_market_for_credit_hierarchy() {
    use finstack_quant_factor::credit::hierarchy::{
        AdderVolSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaMode, IssuerBetaRow,
        IssuerBetas, IssuerTags,
    };
    use finstack_quant_factor::{CreditHierarchicalConfig, ISSUER_ID_META_KEY};
    use std::collections::BTreeMap;

    let as_of = date!(2024 - 01 - 01);
    let curve_id = CurveId::new("ISSUER-B-HAZ");
    let market = super::super::model::tests::credit_market(as_of, curve_id.clone());
    let factors = vec![
        FactorDefinition {
            id: FactorId::new("credit::level0::Rating::B"),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![],
                units: BumpUnits::RateBp,
            },
            description: None,
        },
        FactorDefinition {
            id: FactorId::new("credit::generic"),
            factor_type: FactorType::Credit,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![],
                units: BumpUnits::RateBp,
            },
            description: None,
        },
    ];
    let covariance = FactorCovarianceMatrix::new(
        factors.iter().map(|factor| factor.id.clone()).collect(),
        vec![1.0, 0.0, 0.0, 1.0],
    )
    .expect("covariance");
    let mut tags = BTreeMap::new();
    tags.insert("rating".to_string(), "B".to_string());
    let model = FactorModel::from_config(FactorModelConfig {
        factors,
        covariance,
        matching: MatchingConfig::CreditHierarchical(CreditHierarchicalConfig {
            horizon_years: 1.0,
            dependency_filter: Default::default(),
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Rating],
            },
            issuer_betas: vec![IssuerBetaRow {
                issuer_id: finstack_quant_core::types::IssuerId::new("ISSUER-B"),
                tags: IssuerTags(tags),
                mode: IssuerBetaMode::IssuerBeta,
                betas: IssuerBetas {
                    pc: 9.0,
                    levels: vec![11.0],
                },
                adder_at_anchor: 0.0,
                adder_vol_annualized: 0.0,
                adder_vol_source: AdderVolSource::Default,
                fit_quality: None,
                level_fit_quality: vec![],
                spread_duration: 1.0,
            }],
            require_issuer_id: false,
        }),

        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    })
    .expect("model");
    let mut bond = finstack_quant_valuations::instruments::fixed_income::bond::Bond::fixed(
        "BOND-ISSUER-B",
        Money::from((1_000_000_i64, Currency::USD)),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        date!(2030 - 01 - 01),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("bond");
    bond.credit_curve_id = Some(curve_id);
    bond.attributes = Attributes::new().with_meta(ISSUER_ID_META_KEY, "ISSUER-B");
    let position = Position::new(
        "pos-credit",
        DUMMY_ENTITY_ID,
        "bond-credit",
        Arc::new(bond),
        1.0,
        PositionUnit::Units,
    )
    .expect("position");
    let portfolio = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(position)
        .build()
        .expect("portfolio");
    let result = model
        .factor_stress(
            &portfolio,
            &market,
            as_of,
            &[
                (FactorId::new("credit::level0::Rating::B"), 25.0),
                (FactorId::new("credit::generic"), 5.0),
            ],
        )
        .expect("stress");
    let (manually_stressed, _) = model
        .stressed_market_with_factor_keys(
            &portfolio,
            &market,
            as_of,
            &[
                (FactorId::new("credit::level0::Rating::B"), 25.0),
                (FactorId::new("credit::generic"), 5.0),
            ],
        )
        .expect("manual stress");
    let base_value = portfolio.positions[0]
        .instrument
        .value_raw(&market, as_of)
        .expect("base value");
    let stressed_value = portfolio.positions[0]
        .instrument
        .value_raw(&manually_stressed, as_of)
        .expect("stressed value");

    assert!((result.pnl.total_pnl - (stressed_value - base_value)).abs() < 1e-8);
    assert!(result.pnl.total_pnl.abs() > 1e-8);
}

#[test]
fn factor_stress_reuses_unaffected_prepared_endpoint() {
    let Some((model, _, base_market)) = build_test_model() else {
        panic!("model setup");
    };
    let as_of = date!(2024 - 01 - 01);
    let other_curve = DiscountCurve::builder("USD-OTHER")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, (-0.03_f64).exp())])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("other discount curve");
    let market = base_market
        .insert(other_curve)
        .expect("insert market curve");
    let affected_calls = Arc::new(AtomicUsize::new(0));
    let unaffected_calls = Arc::new(AtomicUsize::new(0));
    let affected = Position::new(
        "pos-affected",
        DUMMY_ENTITY_ID,
        "inst-affected",
        Arc::new(
            MockInstrument::new("inst-affected", "USD-OIS", 100.0)
                .with_call_counter(Arc::clone(&affected_calls)),
        ),
        1.0,
        PositionUnit::Units,
    )
    .expect("affected position");
    let unaffected = Position::new(
        "pos-unaffected",
        DUMMY_ENTITY_ID,
        "inst-unaffected",
        Arc::new(
            MockInstrument::new("inst-unaffected", "USD-OTHER", 100.0)
                .with_call_counter(Arc::clone(&unaffected_calls)),
        ),
        1.0,
        PositionUnit::Units,
    )
    .expect("unaffected position");
    let portfolio = Portfolio::builder("selective-factor-stress")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(affected)
        .position(unaffected)
        .build()
        .expect("portfolio");
    let result = model
        .factor_stress(&portfolio, &market, as_of, &[(FactorId::new("Rates"), 1.0)])
        .expect("factor stress");

    assert_eq!(
        result
            .pnl
            .position_pnl
            .iter()
            .map(|(position_id, _)| position_id.as_str())
            .collect::<Vec<_>>(),
        vec!["pos-affected", "pos-unaffected"]
    );
    // Affected position: base PV + stressed PV + 2 central-difference bumps for stressed risk.
    // Unaffected position: base PV only (reused for stressed PV and skipped by sensitivity routing).
    assert_eq!(affected_calls.load(Ordering::SeqCst), 4);
    assert_eq!(unaffected_calls.load(Ordering::SeqCst), 1);
    assert_eq!(result.pnl.position_pnl[1].1, 0.0);
}

fn build_test_model() -> Option<(FactorModel, Portfolio, MarketContext)> {
    build_test_model_with_unit(2.0, PositionUnit::Units)
}

fn build_test_model_with_unit(
    quantity: f64,
    unit: PositionUnit,
) -> Option<(FactorModel, Portfolio, MarketContext)> {
    let covariance_result = FactorCovarianceMatrix::new(vec![FactorId::new("Rates")], vec![0.04]);
    assert!(covariance_result.is_ok());
    let Ok(covariance) = covariance_result else {
        return None;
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
        matching: MatchingConfig::MappingTable(vec![MappingRule {
            dependency_filter: DependencyFilter {
                dependency_type: Some(DependencyType::Discount),
                curve_type: Some(CurveType::Discount),
                id: None,
            },
            attribute_filter: finstack_quant_factor::AttributeFilter::default(),
            factor_id: FactorId::new("Rates"),
        }]),

        risk_measure: RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    });
    assert!(model_result.is_ok());
    let Ok(model) = model_result else {
        return None;
    };

    let position_result = Position::new(
        "pos-1",
        DUMMY_ENTITY_ID,
        "inst-1",
        Arc::new(MockInstrument::new("inst-1", "USD-OIS", 100.0)),
        quantity,
        unit,
    );
    assert!(position_result.is_ok());
    let Ok(position) = position_result else {
        return None;
    };

    let portfolio_result = Portfolio::builder("portfolio")
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .position(position)
        .build();
    assert!(portfolio_result.is_ok());
    let Ok(portfolio) = portfolio_result else {
        return None;
    };

    Some((
        model,
        portfolio,
        build_test_market_at(date!(2024 - 01 - 01)),
    ))
}

#[derive(Clone)]
struct MockInstrument {
    id: String,
    attributes: Attributes,
    discount_curve: CurveId,
    scale: f64,
    currency: Currency,
    call_counter: Option<Arc<AtomicUsize>>,
    reported_value_override: Option<f64>,
    raw_offset: f64,
}

impl MockInstrument {
    fn new(id: &str, discount_curve: &str, scale: f64) -> Self {
        Self {
            id: id.to_string(),
            attributes: Attributes::default(),
            discount_curve: CurveId::new(discount_curve),
            scale,
            currency: Currency::USD,
            call_counter: None,
            reported_value_override: None,
            raw_offset: 0.0,
        }
    }

    fn with_currency(mut self, currency: Currency) -> Self {
        self.currency = currency;
        self
    }

    fn with_call_counter(mut self, call_counter: Arc<AtomicUsize>) -> Self {
        self.call_counter = Some(call_counter);
        self
    }

    fn with_reported_value_override(mut self, amount: f64) -> Self {
        self.reported_value_override = Some(amount);
        self
    }

    fn with_raw_offset(mut self, amount: f64) -> Self {
        self.raw_offset = amount;
        self
    }
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    MockInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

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

    fn base_value(
        &self,
        market: &MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Money> {
        if let Some(call_counter) = &self.call_counter {
            call_counter.fetch_add(1, Ordering::SeqCst);
        }
        if let Some(amount) = self.reported_value_override {
            return Ok(Money::new(amount, self.currency).expect("valid money fixture"));
        }
        let pv = self.raw_offset
            + market
                .get_discount(self.discount_curve.as_str())?
                .zero_rate(1.0, finstack_quant_core::math::Compounding::Continuous)?
                * self.scale;
        Ok(Money::new(pv, self.currency).expect("valid money fixture"))
    }

    fn base_value_raw(
        &self,
        market: &MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        Ok(self.raw_offset
            + market
                .get_discount(self.discount_curve.as_str())?
                .zero_rate(1.0, finstack_quant_core::math::Compounding::Continuous)?
                * self.scale)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        if let Some(call_counter) = &self.call_counter {
            call_counter.fetch_add(1, Ordering::SeqCst);
        }
        Ok((self.base_value_raw(market, as_of)?, self.currency))
    }

    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        let mut dependencies = MarketDependencies::new();
        dependencies
            .curves
            .discount_curves
            .push(self.discount_curve.clone());
        Ok(dependencies)
    }
}
