use super::super::model::tests::{CountedBond, NonFiniteRawBond, zero};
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

    // USD 100k face, 365 days at a 0.98 DF. The ±1 bp central
    // difference is -9.800000016333334 per unit. Rate variance is 0.04.
    assert!((result.before.total_risk - 15.366400051221335).abs() < 1e-8);
    assert!((result.after.total_risk - 61.46560020488534).abs() < 1e-8);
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
    // Discount the USD 200k redemption at the 1bp higher continuous rate.
    assert!((stress_result.pnl.total_pnl + 19.59902003266585).abs() < 1e-9);
    assert!((stress_result.pnl.position_pnl[0].1 + 19.59902003266585).abs() < 1e-9);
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
    for report in [pnl, full.pnl] {
        assert!((report.total_pnl + 19.59902003266585).abs() < 1e-9);
        assert!((report.position_pnl[0].1 + 19.59902003266585).abs() < 1e-9);
    }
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
    assert!((pnl_units + 4.899755008166463).abs() < 1e-9);
    assert!((pnl_pct + 4.899755008166463).abs() < 1e-9);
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
        Arc::new(zero("inst-raw", "USD-OIS", 100, Currency::USD)),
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
    // Sub-cent shock on a 100 dollar redemption. No cent rounding.
    assert!((base_raw - 98.0).abs() < 1e-12);
    assert!((stressed_raw - 97.99020048998366).abs() < 1e-12);
    assert!((result.pnl.total_pnl + 0.01959902003266585).abs() < 1e-12);
    assert!((result.pnl.position_pnl[0].1 + 0.01959902003266585).abs() < 1e-12);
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
        Arc::new(zero(
            "inst-cancellation",
            "USD-OIS",
            10_000_000_000_000_000,
            Currency::USD,
        )),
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
    // One-year 98% discounted redemption and one bp continuous shock,
    // each rounded once to binary64 before applying the fractional lot.
    assert_eq!(base_raw, 9_800_000_000_000_000.);
    assert_eq!(stressed_raw, 9_799_020_048_998_366.);
    assert_eq!(result.pnl.total_pnl, -97_995_100_163.400_01);
    assert_eq!(result.pnl.position_pnl[0].1, -97_995_100_163.400_01);
}

#[test]
fn factor_stress_rejects_an_instrument_that_returns_a_non_finite_raw_pv() {
    // `Instrument` is a public trait, so a caller's own pricer can hand the
    // shared executor a raw PV that is not a number. The whole public
    // `factor_stress` path must return the M-1 validation error naming the
    // position, for each kind of non-finite amount.
    let Some((model, _, market)) = build_test_model() else {
        panic!("setup");
    };
    let as_of = date!(2024 - 01 - 01);
    for amount in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let position = Position::new(
            "pos-non-finite",
            DUMMY_ENTITY_ID,
            "inst-non-finite",
            Arc::new(NonFiniteRawBond(
                zero("inst-non-finite", "USD-OIS", 100, Currency::USD),
                amount,
            )),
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
        for error in [
            model
                .factor_stress(&portfolio, &market, as_of, &[(FactorId::new("Rates"), 1.0)])
                .map(|_| ())
                .expect_err("non-finite raw PV must be a validation error"),
            model
                .factor_stress_pnl(&portfolio, &market, as_of, &[(FactorId::new("Rates"), 1.0)])
                .map(|_| ())
                .expect_err("non-finite raw PV must be a validation error"),
        ] {
            let message = error.to_string();
            assert!(
                message.contains("M-1") && message.contains("pos-non-finite"),
                "{amount}: unexpected error: {message}"
            );
        }
    }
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
        Arc::new(zero("inst-eur", "USD-OIS", 100_000, Currency::EUR)),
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
fn factor_stress_reprices_combined_credit_hierarchy_shocks() {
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
            proxies: Default::default(),
            horizon_years: 1.0,
            dependency_filter: Default::default(),
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Rating],
            },
            issuer_betas: vec![{
                let betas = IssuerBetas {
                    pc: 9.0,
                    levels: vec![11.0],
                };
                IssuerBetaRow {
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
                    spread_duration: 1.0,
                }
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
    let shocks = [
        (FactorId::new("credit::level0::Rating::B"), 25.0),
        (FactorId::new("credit::generic"), 5.0),
    ];
    let result = model
        .factor_stress(&portfolio, &market, as_of, &shocks)
        .expect("stress");
    let pnl = model
        .factor_stress_pnl(&portfolio, &market, as_of, &shocks)
        .expect("pnl");
    // Independent CR14 worksheet documented on credit_market. 100 to
    // 420 bp clean par fit with level beta 11 and generic beta 9.
    for report in [result.pnl, pnl] {
        assert_eq!(report.position_pnl.len(), 1);
        assert_eq!(report.position_pnl[0].0.as_str(), "pos-credit");
        assert!(
            (report.total_pnl + 133_265.675557369).abs() < 2e-6,
            "{}",
            report.total_pnl
        );
        assert!((report.position_pnl[0].1 + 133_265.675557369).abs() < 2e-6);
    }
}

#[test]
fn factor_stress_reuses_unaffected_prepared_endpoint() {
    let Some((model, _, base_market)) = build_test_model() else {
        panic!("model setup");
    };
    let as_of = date!(2024 - 01 - 01);
    let other_curve = DiscountCurve::builder("USD-OTHER")
        .base_date(as_of)
        .knots([(0., 1.), (1., 0.9704455335485082)]) // one year at 3%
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
        Arc::new(CountedBond(
            zero("inst-affected", "USD-OIS", 100_000, Currency::USD),
            Arc::clone(&affected_calls),
        )),
        1.0,
        PositionUnit::Units,
    )
    .expect("affected position");
    let unaffected = Position::new(
        "pos-unaffected",
        DUMMY_ENTITY_ID,
        "inst-unaffected",
        Arc::new(CountedBond(
            zero("inst-unaffected", "USD-OTHER", 100_000, Currency::USD),
            Arc::clone(&unaffected_calls),
        )),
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
    assert!((result.pnl.position_pnl[0].1 + 9.799510016332926).abs() < 1e-9);
    assert_eq!(result.pnl.position_pnl[1].1, 0.);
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
        Arc::new(zero("inst-1", "USD-OIS", 100_000, Currency::USD)),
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
