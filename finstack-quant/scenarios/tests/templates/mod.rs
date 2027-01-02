//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_scenarios::{
    AssetClass, OperationSpec, ScenarioSpec, build_from_template, build_template_component,
    compose_scenarios, list_builtin_template_metadata,
};

fn builtin_ids() -> Vec<&'static str> {
    vec![
        "gfc_2008",
        "covid_2020",
        "rate_shock_2022",
        "svb_2023",
        "ltcm_1998",
    ]
}

#[test]
fn embedded_registry_contains_all_five_builtins_end_to_end() {
    let metadata = list_builtin_template_metadata()
        .unwrap_or_else(|error| panic!("failed to load embedded templates: {error}"));
    let listed_ids: Vec<_> = metadata
        .iter()
        .map(|metadata| metadata.id.as_str())
        .collect();

    assert_eq!(listed_ids, builtin_ids());

    for metadata in metadata {
        let template_id = metadata.id.as_str();
        let scenario = build_from_template(template_id)
            .unwrap_or_else(|error| panic!("missing builtin template {template_id}: {error}"));
        assert_eq!(scenario.id, template_id);
        assert!(!scenario.operations.is_empty());
        assert_eq!(metadata.components.len(), 5);

        for component_id in &metadata.components {
            let component = build_template_component(template_id, component_id)
                .unwrap_or_else(|error| panic!("missing component {component_id}: {error}"));
            assert_eq!(&component.id, component_id);
            assert!(!component.operations.is_empty());
        }
    }
}

#[test]
fn embedded_registry_filters_historical_cross_asset_builtins() {
    let metadata = list_builtin_template_metadata()
        .unwrap_or_else(|error| panic!("failed to load embedded templates: {error}"));
    let historical_ids: Vec<_> = metadata
        .iter()
        .filter(|metadata| metadata.tags.iter().any(|tag| tag == "historical"))
        .map(|metadata| metadata.id.as_str())
        .collect();
    let fx_ids: Vec<_> = metadata
        .iter()
        .filter(|metadata| metadata.asset_classes.contains(&AssetClass::FX))
        .map(|metadata| metadata.id.as_str())
        .collect();

    assert_eq!(historical_ids, builtin_ids());
    assert_eq!(fx_ids, builtin_ids());
}

#[test]
fn cross_template_component_composition_still_works() {
    let rate_spec = build_template_component("rate_shock_2022", "rate_shock_2022_rates")
        .unwrap_or_else(|error| panic!("missing rate_shock_2022_rates: {error}"));
    let svb_credit_spec = build_template_component("svb_2023", "svb_2023_credit")
        .unwrap_or_else(|error| panic!("missing svb_2023_credit: {error}"));

    let composed = compose_scenarios(
        "cross_template",
        vec![rate_spec.clone(), svb_credit_spec.clone()],
    )
    .unwrap_or_else(|error| panic!("failed to compose scenarios: {error}"));
    assert_eq!(composed.template_lineage.len(), 2);
    assert_eq!(composed.template_lineage[0].operation_start, 0);
    assert_eq!(
        composed.template_lineage[0].components,
        ["rate_shock_2022_rates"]
    );
    assert_eq!(composed.template_lineage[1].operation_start, 1);
    assert_eq!(composed.template_lineage[1].components, ["svb_2023_credit"]);
    composed
        .validate()
        .unwrap_or_else(|error| panic!("failed to validate composed scenario: {error}"));

    assert_eq!(composed.id, "cross_template");
    assert_eq!(composed.operations.len(), 2);
    assert_eq!(
        composed.operations.len(),
        rate_spec.operations.len() + svb_credit_spec.operations.len()
    );
}

#[test]
fn embedded_registry_svb_credit_component_contains_attr_spread_shock() {
    let credit = build_template_component("svb_2023", "svb_2023_credit")
        .unwrap_or_else(|error| panic!("missing svb_2023_credit: {error}"));

    assert!(credit.operations.iter().any(|operation| {
        matches!(
            operation,
            OperationSpec::InstrumentSpreadBpByAttr { attrs, bp }
                if attrs.get("sector").map(String::as_str) == Some("regional_banks")
                    && (*bp - 150.0).abs() < f64::EPSILON
        )
    }));
}

#[test]
fn embedded_registry_built_scenario_roundtrips_through_serde_and_validation() {
    let scenario = build_from_template("ltcm_1998")
        .unwrap_or_else(|error| panic!("missing ltcm_1998: {error}"));

    let json = serde_json::to_string(&scenario)
        .unwrap_or_else(|error| panic!("failed to serialize scenario: {error}"));
    let roundtrip: ScenarioSpec = serde_json::from_str(&json)
        .unwrap_or_else(|error| panic!("failed to deserialize scenario: {error}"));

    roundtrip
        .validate()
        .unwrap_or_else(|error| panic!("roundtrip scenario should validate: {error}"));
    assert_eq!(roundtrip.id, "ltcm_1998");
    assert_eq!(roundtrip.operations.len(), scenario.operations.len());
}

/// Everything the built-in registry exposes, in registry order: metadata,
/// the composite scenario, and every component scenario.
fn built_registry_snapshot() -> serde_json::Value {
    let templates = list_builtin_template_metadata()
        .unwrap_or_else(|error| panic!("failed to load embedded templates: {error}"))
        .into_iter()
        .map(|metadata| {
            let id = metadata.id.as_str();
            let scenario =
                build_from_template(id).unwrap_or_else(|error| panic!("build {id}: {error}"));
            let components = metadata
                .components
                .iter()
                .map(|component_id| {
                    build_template_component(id, component_id)
                        .unwrap_or_else(|error| panic!("component {component_id}: {error}"))
                })
                .collect::<Vec<_>>();
            serde_json::json!({
                "metadata": metadata,
                "scenario": scenario,
                "components": components,
            })
        })
        .collect::<Vec<_>>();
    serde_json::Value::Array(templates)
}

/// Pins what the built-in templates produce, so a change to the embedded
/// document format or the loader cannot change a host-visible scenario.
/// Review the snapshot against the authored operations when templates change.
/// The fixed c2 digests use the complete source documents with null optional
/// descriptions and explicit effective hierarchy modes. Independently encoded
/// with Python sorted compact UTF-8 JSON and SHA-256 of the finstack-canon/c2
/// prefix, a NUL byte and those bytes, outside test execution.
#[test]
fn embedded_registry_output_matches_snapshot() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/templates_built.json"
    );
    let rendered = serde_json::to_string_pretty(&built_registry_snapshot())
        .unwrap_or_else(|error| panic!("serialize snapshot: {error}"))
        + "\n";
    let snapshot =
        std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {path}: {error}"));
    assert_eq!(
        rendered, snapshot,
        "built-in template output drifted from {path}"
    );
}

/// Every built-in par-CDS shock names its discount curve, so applying it never
/// guesses one (SCENARIOS-007 §3 requires an explicit discount binding).
#[test]
fn builtin_par_cds_shocks_carry_a_discount_curve() {
    let mut par_cds = 0;
    for id in builtin_ids() {
        let scenario = build_from_template(id).unwrap_or_else(|error| panic!("{id}: {error}"));
        for op in &scenario.operations {
            if let OperationSpec::CurveParallelBp {
                curve_kind: finstack_quant_scenarios::CurveKind::ParCDS,
                curve_id,
                discount_curve_id,
                ..
            } = op
            {
                par_cds += 1;
                assert_eq!(
                    discount_curve_id.as_ref().map(|id| id.as_str()),
                    Some("USD-SOFR"),
                    "{id}: {curve_id}"
                );
            }
        }
    }
    // 2 + 2 + 2 + 0 + 3 par-CDS shocks in GFC, COVID, 2022, SVB and LTCM.
    assert_eq!(par_cds, 9);
}

/// `retarget` replaces every bound market identifier (curve, discount curve,
/// volatility surface and equity IDs), keeps unbound ones and the scenario
/// identity, and ignores bindings that name nothing in the scenario.
#[test]
fn retarget_binds_template_placeholders_to_market_identifiers() {
    let template = build_from_template("gfc_2008").unwrap_or_else(|error| panic!("{error}"));
    let bindings = indexmap::IndexMap::from(
        [
            ("USD-SOFR", "USD-OIS"),
            ("USD-HY", "ACME-HZD"),
            ("SPX", "SPX-SPOT"),
            ("SPX_VOL", "SPX-VOL"),
            ("NOT-IN-TEMPLATE", "ANYTHING"),
        ]
        .map(|(from, to)| (from.to_string(), to.to_string())),
    );

    let bound = template
        .retarget(&bindings)
        .unwrap_or_else(|error| panic!("{error}"));

    assert_eq!(bound.id, template.id);
    assert_eq!(bound.operations.len(), template.operations.len());
    let mut targets = Vec::new();
    for op in &bound.operations {
        match op {
            OperationSpec::CurveParallelBp {
                curve_id,
                discount_curve_id,
                ..
            }
            | OperationSpec::CurveNodeBp {
                curve_id,
                discount_curve_id,
                ..
            } => {
                targets.push(curve_id.as_str().to_string());
                if let Some(discount) = discount_curve_id {
                    targets.push(format!("discount:{}", discount.as_str()));
                }
            }
            OperationSpec::EquityPricePct { ids, .. } => targets.extend(ids.iter().cloned()),
            OperationSpec::VolSurfaceParallelPct { vol_surface_id, .. } => {
                targets.push(vol_surface_id.as_str().to_string());
            }
            OperationSpec::MarketFxPct { .. } => {}
            other => panic!("unexpected operation {}", other.kind()),
        }
    }
    assert_eq!(
        targets,
        vec![
            "USD-OIS",
            "USD-OIS",
            "USD-IG",
            "discount:USD-OIS",
            "ACME-HZD",
            "discount:USD-OIS",
            "SPX-SPOT",
            "RTY",
            "SPX-VOL",
        ]
    );
}

/// A binding to a blank identifier fails validation instead of producing an
/// unusable scenario.
#[test]
fn retarget_rejects_a_blank_target() {
    let template = build_from_template("gfc_2008").unwrap_or_else(|error| panic!("{error}"));
    let bindings = indexmap::IndexMap::from([("USD-SOFR".to_string(), " ".to_string())]);

    let Err(error) = template.retarget(&bindings) else {
        panic!("a blank target must be rejected");
    };
    assert!(
        matches!(error, finstack_quant_scenarios::Error::Validation(_)),
        "{error:?}"
    );
    // In the credit component the blank lands only on the discount curve.
    let credit = build_template_component("gfc_2008", "gfc_2008_credit")
        .unwrap_or_else(|error| panic!("{error}"));
    let Err(error) = credit.retarget(&bindings) else {
        panic!("a blank discount curve must be rejected");
    };
    assert!(error.to_string().contains("Operation 0"), "{error}");
}

/// SCENARIOS-016 fixes each relative sigma shock. 20% annual sigma becomes
/// 60%, 70%, 30%, 35% and 40% respectively. Allow one binary64 rounding
/// epsilon at unit scale for multiplication and storage.
#[test]
fn each_selected_vol_component_delivers_its_stylized_shock() {
    use finstack_quant_core::dates::{DayCount, DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_scenarios::{ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let as_of = date!(2025 - 01 - 01);
    let clock = VolatilityClock::new(as_of, DayCount::Act365F, DayCountContextState::default())
        .expect("ACT/365F clock");
    let surface = VolSurface::builder("SPX-VOL")
        .expiries(&[0.5, 1.0])
        .secondary_values(&[4500.0, 5000.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiry_clock(clock)
        .row(&[0.20, 0.20])
        .row(&[0.20, 0.20])
        .build()
        .expect("quoted sigma grid");
    let bindings = indexmap::IndexMap::from([("SPX_VOL".to_string(), "SPX-VOL".to_string())]);
    for (template, component, expected) in [
        ("gfc_2008", "gfc_2008_vol", 0.60),
        ("covid_2020", "covid_2020_vol", 0.70),
        ("rate_shock_2022", "rate_shock_2022_vol", 0.30),
        ("svb_2023", "svb_2023_vol", 0.35),
        ("ltcm_1998", "ltcm_1998_vol", 0.40),
    ] {
        let spec = build_template_component(template, component)
            .expect("component")
            .retarget(&bindings)
            .expect("binding");
        let mut market = MarketContext::new().insert_surface(surface.clone());
        let mut context = ExecutionContext {
            market: &mut market,
            as_of,
            instruments: None,
            calendar: None,
            model: None,
        };
        let report = ScenarioEngine::default()
            .apply(&spec, &mut context)
            .expect("apply");
        assert_eq!(report.template_lineage.len(), 1);
        assert_eq!(report.template_lineage[0].template_id, template);
        assert_eq!(report.template_lineage[0].components, [component]);
        assert_eq!(report.template_lineage[0].bindings["SPX_VOL"], "SPX-VOL");
        let result = market.get_surface("SPX-VOL").expect("shocked surface");
        assert_eq!(result.vols().len(), 4);
        for sigma in result.vols() {
            assert!(
                (*sigma - expected).abs() <= f64::EPSILON,
                "{component}: {sigma}"
            );
        }
    }
}

#[test]
fn restoration_rejects_stale_templates_altered_blocks_and_spurious_bindings() {
    let original = build_from_template("gfc_2008").expect("template");
    let mut changed = original.clone();
    changed.template_lineage[0].content_hash = "sha256:stale".into();
    let wire = serde_json::to_string(&changed).expect("serialize");
    assert!(ScenarioSpec::from_json(&wire).is_err());

    let mut changed = original.clone();
    changed.template_lineage[0]
        .bindings
        .insert("UNUSED".into(), "SPX".into());
    assert!(changed.validate().is_err());

    let mut changed = original.clone();
    changed.template_lineage[0].operation_start = usize::MAX;
    assert!(changed.validate().is_err());

    let mut changed = original.clone();
    changed
        .template_lineage
        .push(original.template_lineage[0].clone());
    assert!(changed.validate().is_err());

    let mut changed = original.clone();
    changed.operations.swap(0, 1);
    assert!(changed.validate().is_err());

    let mut changed = original;
    changed.template_lineage[0].components.swap(0, 1);
    assert!(changed.validate().is_err());
}

#[test]
fn custom_selection_cannot_claim_a_canonical_composite_id() {
    assert!(compose_scenarios("svb_2023", Vec::new()).is_err());
    assert!(ScenarioSpec::from_json(r#"{"id":"svb_2023","operations":[]}"#).is_err());
    assert!(ScenarioSpec::from_json(r#"{"id":"svb_2023_credit","operations":[]}"#).is_err());
    let mut stripped = build_from_template("svb_2023").expect("template");
    stripped.template_lineage.clear();
    assert!(stripped.validate().is_err());
    let credit = build_template_component("gfc_2008", "gfc_2008_credit").expect("credit");
    let error = compose_scenarios("gfc_2008", vec![credit]).expect_err("partial selection");
    assert!(error.to_string().contains("distinct scenario ID"));
}

#[test]
fn svb_credit_requires_inventory() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_scenarios::{Error, ExecutionContext, ScenarioEngine};
    use time::macros::date;
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        as_of: date!(2025 - 01 - 01),
        calendar: None,
        instruments: None,
        model: None,
    };
    let credit = build_template_component("svb_2023", "svb_2023_credit").expect("credit");
    let error = ScenarioEngine::default()
        .apply(&credit, &mut ctx)
        .expect_err("missing inventory");
    assert!(
        matches!(error, Error::Validation(message) if message.contains("no instruments were supplied"))
    );
}

/// SCENARIOS-016: GFC cuts SPX by 50% and RTY by 55%. USD 100 and 80
/// therefore become exactly USD 50 and 36. A missing second quote must not
/// publish the first move. Both marks are exact integral Money amounts.
#[test]
fn retargeted_gfc_equity_is_atomic_and_requires_every_price() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::{context::MarketContext, scalars::MarketScalar};
    use finstack_quant_core::money::Money;
    use finstack_quant_scenarios::{Error, ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let spec = build_template_component("gfc_2008", "gfc_2008_equity")
        .expect("equity")
        .retarget(&indexmap::IndexMap::from([
            ("SPX".into(), "SPX-SPOT".into()),
            ("RTY".into(), "RTY-SPOT".into()),
        ]))
        .expect("retarget");
    let mut market = MarketContext::new().insert_price(
        "SPX-SPOT",
        MarketScalar::price(Money::from((100_i64, Currency::USD))),
    );
    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        as_of: date!(2025 - 01 - 15),
        calendar: None,
        instruments: None,
        model: None,
    };
    let err = engine.apply(&spec, &mut ctx).expect_err("missing RTY");
    assert!(matches!(err, Error::MarketDataNotFound { id } if id == "RTY-SPOT"));
    assert_eq!(
        market.get_price("SPX-SPOT").expect("SPX").get_price(),
        Some(Money::from((100_i64, Currency::USD)))
    );

    let mut complete = market.insert_price(
        "RTY-SPOT",
        MarketScalar::price(Money::from((80_i64, Currency::USD))),
    );
    let applied = finstack_quant_scenarios::apply_scenario(
        &spec,
        complete.clone(),
        date!(2025 - 01 - 15),
        None,
        None,
        None,
        Some(finstack_quant_scenarios::ScenarioOptions {
            replay_build_id: Some("stress-2027-01".into()),
            ..Default::default()
        }),
    )
    .expect("apply and capture");
    let json = serde_json::to_string(applied.to_envelope()).expect("serialize");
    let restored = finstack_quant_scenarios::ApplicationResult::from_json(&json).expect("restore");
    let replay = restored.replay("stress-2027-01").expect("replay");
    assert_eq!(
        replay
            .market
            .get_price("SPX-SPOT")
            .expect("SPX")
            .get_price(),
        Some(Money::from((50_i64, Currency::USD)))
    );
    assert_eq!(
        replay
            .market
            .get_price("RTY-SPOT")
            .expect("RTY")
            .get_price(),
        Some(Money::from((36_i64, Currency::USD)))
    );
    assert_eq!(
        replay.report.template_lineage[0].components,
        ["gfc_2008_equity"]
    );
    let mut ctx = ExecutionContext {
        market: &mut complete,
        as_of: date!(2025 - 01 - 15),
        calendar: None,
        instruments: None,
        model: None,
    };
    let report = engine
        .apply(&spec, &mut ctx)
        .expect("fully bound selection");
    assert_eq!(report.scenario_id, "gfc_2008_equity");
    assert_eq!(report.template_lineage[0].components, ["gfc_2008_equity"]);
    assert_eq!(report.template_lineage[0].bindings["RTY"], "RTY-SPOT");
    report
        .validate_evidence()
        .expect("standalone template report");
    let mut stale = report.clone();
    stale.template_lineage.clear();
    assert!(stale.validate_evidence().is_err());
    let mut stale = report.clone();
    stale.scenario_id = "svb_2023".into();
    assert!(stale.validate_evidence().is_err());
    let mut stale = report.clone();
    stale.template_lineage[0].content_hash = "sha256:stale".into();
    assert!(stale.validate_evidence().is_err());
    let mut stale = report.clone();
    stale.template_lineage[0].operation_start = 1;
    assert!(stale.validate_evidence().is_err());
    let mut stale = report;
    stale.template_lineage[0]
        .bindings
        .insert("RTY".into(), "OTHER".into());
    assert!(stale.validate_evidence().is_err());
    assert_eq!(
        complete.get_price("SPX-SPOT").expect("SPX").get_price(),
        Some(Money::from((50_i64, Currency::USD)))
    );
    assert_eq!(
        complete.get_price("RTY-SPOT").expect("RTY").get_price(),
        Some(Money::from((36_i64, Currency::USD)))
    );
}

#[test]
fn full_svb_requires_a_regional_bank_after_its_rates_actions() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::{
        context::MarketContext, term_structures::DiscountCurve,
    };
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_scenarios::{Error, ExecutionContext, ScenarioEngine};
    use time::macros::date;
    let as_of = date!(2025 - 01 - 15);
    let discount = DiscountCurve::builder("USD-SOFR")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (2.0, 0.94), (11.0, 0.71)])
        .build()
        .expect("discount");
    let mut market = MarketContext::new().insert(discount).expect("insert");
    let mut inventory = Vec::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        as_of,
        calendar: None,
        instruments: Some(&mut inventory),
        model: None,
    };
    let spec = build_from_template("svb_2023").expect("SVB");
    let err = ScenarioEngine::default()
        .apply(&spec, &mut ctx)
        .expect_err("empty inventory");
    assert!(
        matches!(err, Error::NoInstrumentMatch { selector } if selector.contains("regional_banks"))
    );
    let after = market.get_discount("USD-SOFR").expect("discount");
    // Opening native pillars, with only log/exp evaluation rounding allowed.
    assert!((after.df(2.0).expect("2y") - 0.94).abs() <= f64::EPSILON);
    assert!((after.df(11.0).expect("11y") - 0.71).abs() <= f64::EPSILON);
}
