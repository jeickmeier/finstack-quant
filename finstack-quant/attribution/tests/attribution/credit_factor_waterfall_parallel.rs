//! Credit-factor hierarchy detail for waterfall and parallel attribution.

use crate::attribution_support::calibrated_hazard_curve;
use finstack_quant_attribution::{
    AttributionEnvelope, AttributionMethod, AttributionSpec, CreditFactorDetailOptions,
    attribute_pnl_envelope, default_waterfall_order,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, create_date};
use finstack_quant_core::market_data::context::{CurveState, MarketContextState};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, IssuerId};
use finstack_quant_factor::credit::hierarchy::{
    AdderVolSource, CreditCalibrationDiagnostics, CreditFactorModel, CreditHierarchySpec,
    DateRange, FactorCorrelationMatrix, GenericFactorSpec, HierarchyDimension, IssuerBetaMode,
    IssuerBetaPolicy, IssuerBetaRow, IssuerBetas, IssuerTags, LevelsAtAnchor, VolState,
};
use finstack_quant_factor::{FactorCovarianceMatrix, FactorModelConfig, MatchingConfig};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use std::collections::BTreeMap;
use time::Month;

// ─────────────────────────── Helpers ───────────────────────────

fn issuer_tags(rating: &str, region: &str) -> IssuerTags {
    let mut m = BTreeMap::new();
    m.insert("rating".into(), rating.into());
    m.insert("region".into(), region.into());
    // Carry sector too so the same issuer can be reused with sector-aware
    // hierarchies in tests that vary the level set.
    m.insert("sector".into(), "FIN".into());
    IssuerTags(m)
}

fn empty_factor_config() -> FactorModelConfig {
    FactorModelConfig {
        factors: vec![],
        covariance: FactorCovarianceMatrix::new(vec![], vec![]).unwrap(),
        matching: MatchingConfig::MappingTable(vec![]),

        risk_measure: Default::default(),
        bump_config: None,
        unmatched_policy: None,
    }
}

fn issuer_row(id: &str, rating: &str, region: &str, pc: f64, lv: Vec<f64>) -> IssuerBetaRow {
    IssuerBetaRow {
        issuer_id: IssuerId::new(id),
        tags: issuer_tags(rating, region),
        mode: IssuerBetaMode::IssuerBeta,
        betas: IssuerBetas { pc, levels: lv },
        adder_at_anchor: 0.0,
        adder_vol_annualized: 0.01,
        adder_vol_source: AdderVolSource::Default,
        fit_quality: None,
        level_fit_quality: vec![],
        spread_duration: 1.0,
    }
}

fn make_model(levels: Vec<HierarchyDimension>) -> CreditFactorModel {
    let n = levels.len();
    CreditFactorModel {
        schema: finstack_quant_factor::credit::hierarchy::CreditFactorModelSchema::CURRENT,
        as_of: create_date(2024, Month::March, 29).unwrap(),
        calibration_window: DateRange {
            start: create_date(2022, Month::March, 29).unwrap(),
            end: create_date(2024, Month::March, 29).unwrap(),
        },
        policy: IssuerBetaPolicy::GloballyOff,
        generic_factor: GenericFactorSpec {
            name: "CDX IG 5Y".into(),
            series_id: "cdx.ig.5y".into(),
        },
        hierarchy: CreditHierarchySpec { levels },
        panel_frequency: finstack_quant_factor::credit::calibration::PanelFrequency::Monthly,
        use_returns_or_levels: finstack_quant_factor::credit::calibration::PanelSpace::Returns,
        bucket_weighting: finstack_quant_factor::credit::calibration::BucketWeighting::Equal,
        config: empty_factor_config(),
        issuer_betas: vec![issuer_row(
            "ISSUER-A",
            "IG",
            "EU",
            1.10,
            vec![0.90; n.max(1)],
        )],
        anchor_state: LevelsAtAnchor {
            pc: 0.0,
            by_level: vec![],
        },
        static_correlation: FactorCorrelationMatrix::identity(vec![]),
        vol_state: VolState {
            factors: BTreeMap::new(),
            idiosyncratic: BTreeMap::new(),
        },
        factor_histories: None,
        diagnostics: CreditCalibrationDiagnostics {
            mode_counts: BTreeMap::new(),
            bucket_sizes_per_level: vec![],
            fold_ups: vec![],
            r_squared_histogram: None,
            tag_taxonomy: BTreeMap::new(),
            covariance: None,
        },
    }
}

fn make_bond() -> Bond {
    let mut bond = Bond::fixed(
        "BOND-ISSUER-A",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05_f64).expect("valid rate fixture"),
        create_date(2024, Month::January, 1).unwrap(),
        create_date(2034, Month::January, 1).unwrap(),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("bond construction");
    bond.credit_curve_id = Some(CurveId::new("ISSUER-A-HAZ"));
    bond.attributes = Attributes::new().with_meta("credit::issuer_id", "ISSUER-A");
    bond
}

fn flat_discount(base: finstack_quant_core::dates::Date) -> DiscountCurve {
    let r = 0.05_f64;
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0_f64, 1.0_f64),
            (1.0_f64, (-r).exp()),
            (5.0_f64, (-r * 5.0).exp()),
            (10.0_f64, (-r * 10.0).exp()),
            (30.0_f64, (-r * 30.0).exp()),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

fn make_market_state(disc: DiscountCurve, haz: HazardCurve) -> MarketContextState {
    MarketContextState {
        published_fixings: Default::default(),
        schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
        curves: vec![CurveState::Discount(disc), CurveState::Hazard(haz)],
        fx: None,
        surfaces: vec![],
        prices: BTreeMap::new(),
        series: vec![],
        inflation_indices: vec![],
        dividends: vec![],
        credit_indices: vec![],
        fx_delta_vol_surfaces: vec![],
        hierarchy: None,
        overnight_projections: Default::default(),
        student_t_fits: Vec::new(),
        cap_floor_hw1f_models: Vec::new(),
        vol_cubes: vec![],
    }
}

fn flat_market_state(base: finstack_quant_core::dates::Date, rate: f64) -> MarketContextState {
    let discount = flat_discount(base);
    let convention = CdsConventionKey {
        currency: Currency::USD,
        doc_clause: CdsDocClause::IsdaNa,
    };
    let spread_bp = rate * (1.0 - 0.4) * 10_000.0;
    let hazard = calibrated_hazard_curve(
        &discount,
        base,
        "ISSUER-A-HAZ",
        "ISSUER-A",
        0.4,
        convention,
        &[
            (1, spread_bp),
            (3, spread_bp),
            (5, spread_bp),
            (10, spread_bp),
        ],
    )
    .expect("replayable hazard curve");
    make_market_state(discount, hazard)
}

fn standard_period() -> (
    finstack_quant_core::dates::Date,
    finstack_quant_core::dates::Date,
) {
    (
        create_date(2025, Month::January, 1).unwrap(),
        create_date(2025, Month::January, 2).unwrap(),
    )
}

/// Twisted calibrated hazard curve whose quote deltas relative to 120 bp flat
/// sum to zero (`+60, +20, -20, -60` bp), isolating non-parallel curve-shape risk.
fn twisted_hazard(
    base: finstack_quant_core::dates::Date,
    spreads_bp: &[(u32, f64)],
) -> HazardCurve {
    let discount = flat_discount(base);
    let convention = CdsConventionKey {
        currency: Currency::USD,
        doc_clause: CdsDocClause::IsdaNa,
    };
    calibrated_hazard_curve(
        &discount,
        base,
        "ISSUER-A-HAZ",
        "ISSUER-A",
        0.4,
        convention,
        spreads_bp,
    )
    .expect("twisted calibrated hazard curve")
}

// ─────────────────────────── Tests ───────────────────────────

/// PR-8a test 1: waterfall reconciliation invariant.
#[test]
fn waterfall_credit_factor_detail_reconciles_to_credit_curves_pnl() {
    let (as_of_t0, as_of_t1) = standard_period();
    let bond = make_bond();
    let model = make_model(vec![HierarchyDimension::Rating, HierarchyDimension::Region]);

    let market_t0 = flat_market_state(as_of_t0, 0.01);
    let market_t1 = flat_market_state(as_of_t1, 0.02);

    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0,
            market_t1,
            options: finstack_quant_attribution::AttributionOptions {
                credit_factor_model: Some(Box::new(model)),
                ..finstack_quant_attribution::AttributionOptions::new(
                    as_of_t0,
                    as_of_t1,
                    AttributionMethod::Waterfall(default_waterfall_order()),
                )
            },
        },
    };

    let result = attribute_pnl_envelope(&AttributionEnvelope::new(spec))
        .expect("waterfall attribution should succeed");
    let attribution = result.result.attribution;

    // The cascade is one CreditCurves row in the exported step chain.
    super::audit_steps::assert_waterfall_steps_reconcile(&attribution);

    let detail = attribution
        .credit_factor_detail
        .as_ref()
        .expect("credit_factor_detail must be Some for waterfall + model");

    // Reconciliation invariant (audit item #1): the non-parallel hazard
    // residual is now its own `curve_shape_pnl` component, so the closing
    // sum is generic + Σlevels + adder + curve_shape.
    let attributed = detail.generic_pnl.amount()
        + detail.levels.iter().map(|l| l.total.amount()).sum::<f64>()
        + detail.adder_pnl_total.amount()
        + detail.curve_shape_pnl.amount();
    let expected = attribution.credit_curves_pnl.amount();
    assert!(
        (attributed - expected).abs() < 1e-8,
        "waterfall reconciliation: attributed={attributed}, credit_curves_pnl={expected}"
    );
    // For a flat (parallel) hazard move the curve-shape component is ~0.
    assert!(
        detail.curve_shape_pnl.amount().abs() < 1e-4 * expected.abs().max(1.0),
        "a flat hazard move must leave curve_shape ~0, got {}",
        detail.curve_shape_pnl.amount()
    );
    assert!(
        detail.adder_pnl_by_issuer.is_none(),
        "default detail must omit the per-issuer adder breakdown"
    );
    assert!(
        detail
            .levels
            .iter()
            .any(|level| !level.by_bucket.is_empty()),
        "default detail must include the per-bucket level breakdown"
    );
}

/// Audit item #1: a NON-PARALLEL (twisted) hazard-curve move must be
/// attributed to the `curve_shape` component, not absorbed into the per-issuer
/// adder. With the standard tenors flat at 200 bp at T0 and a twist at T1
/// (short tenors up, long tenors down, signed average ≈ 0), the parallel
/// cascade steps (generic / level / adder) see essentially no parallel move,
/// so almost all of the credit P&L must land in `curve_shape_pnl`.
#[test]
fn waterfall_twisted_hazard_attributes_curve_shape_not_adder() {
    let (as_of_t0, as_of_t1) = standard_period();
    let bond = make_bond();
    let model = make_model(vec![HierarchyDimension::Rating, HierarchyDimension::Region]);

    // T0 flat at 200 bp; T1 twisted with shifts (+100,+100,+50,+50,0,-50,-50,
    // -100,-100) bp — signed average exactly 0, large L1.
    let market_t0 = flat_market_state(as_of_t0, 0.02);
    let market_t1 = make_market_state(
        flat_discount(as_of_t1),
        twisted_hazard(as_of_t1, &[(1, 180.0), (3, 140.0), (5, 100.0), (10, 60.0)]),
    );

    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0,
            market_t1,
            options: finstack_quant_attribution::AttributionOptions {
                credit_factor_model: Some(Box::new(model)),
                credit_factor_detail_options: CreditFactorDetailOptions {
                    include_per_issuer_adder: true,
                    ..CreditFactorDetailOptions::default()
                },
                ..finstack_quant_attribution::AttributionOptions::new(
                    as_of_t0,
                    as_of_t1,
                    AttributionMethod::Waterfall(default_waterfall_order()),
                )
            },
        },
    };

    let result = attribute_pnl_envelope(&AttributionEnvelope::new(spec))
        .expect("waterfall attribution should succeed");
    let attribution = result.result.attribution;
    let detail = attribution
        .credit_factor_detail
        .as_ref()
        .expect("credit_factor_detail must be Some for waterfall + model");
    assert!(
        detail
            .adder_pnl_by_issuer
            .as_ref()
            .is_some_and(|by_issuer| by_issuer.contains_key(&IssuerId::new("ISSUER-A"))),
        "enabled per-issuer detail must contain the attributed issuer"
    );

    // Reconciliation still closes with the curve-shape component included.
    let attributed = detail.generic_pnl.amount()
        + detail.levels.iter().map(|l| l.total.amount()).sum::<f64>()
        + detail.adder_pnl_total.amount()
        + detail.curve_shape_pnl.amount();
    let expected = attribution.credit_curves_pnl.amount();
    assert!(
        (attributed - expected).abs() < 1e-8,
        "reconciliation must hold: attributed={attributed}, credit_curves_pnl={expected}"
    );

    // The credit P&L is non-trivial (the curve genuinely moved).
    assert!(
        expected.abs() > 1.0,
        "twisted curve must produce a material credit P&L, got {expected}"
    );

    // The curve-shape component must carry essentially all of it: the parallel
    // generic / level / adder steps see a ~0 signed move.
    let parallel_part = detail.generic_pnl.amount()
        + detail.levels.iter().map(|l| l.total.amount()).sum::<f64>()
        + detail.adder_pnl_total.amount();
    assert!(
        detail.curve_shape_pnl.amount().abs() > parallel_part.abs(),
        "curve-shape component ({}) must dominate the parallel components ({}) \
         for a twisted hazard move",
        detail.curve_shape_pnl.amount(),
        parallel_part
    );
    // And specifically: the adder must NOT be where the curve-shape risk went.
    assert!(
        detail.adder_pnl_total.amount().abs() < detail.curve_shape_pnl.amount().abs(),
        "non-parallel risk must land in curve_shape ({}), not the adder ({})",
        detail.curve_shape_pnl.amount(),
        detail.adder_pnl_total.amount()
    );
}

/// PR-8a test 2: parallel reconciliation including cross-effects.
#[test]
fn parallel_credit_detail_plus_cross_effects_preserves_total() {
    let (as_of_t0, as_of_t1) = standard_period();
    let bond = make_bond();
    let model = make_model(vec![HierarchyDimension::Rating, HierarchyDimension::Region]);

    let market_t0 = flat_market_state(as_of_t0, 0.01);
    let market_t1 = flat_market_state(as_of_t1, 0.02);

    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0,
            market_t1,
            options: finstack_quant_attribution::AttributionOptions {
                credit_factor_model: Some(Box::new(model)),
                credit_factor_detail_options: CreditFactorDetailOptions {
                    include_per_bucket_breakdown: false,
                    ..CreditFactorDetailOptions::default()
                },
                ..finstack_quant_attribution::AttributionOptions::new(
                    as_of_t0,
                    as_of_t1,
                    AttributionMethod::Parallel,
                )
            },
        },
    };

    let result = attribute_pnl_envelope(&AttributionEnvelope::new(spec))
        .expect("parallel attribution should succeed");
    let attribution = result.result.attribution;

    let detail = attribution
        .credit_factor_detail
        .as_ref()
        .expect("credit_factor_detail must be Some for parallel + model");
    assert!(
        detail.levels.iter().all(|level| level.by_bucket.is_empty()),
        "disabled per-bucket detail must omit every bucket breakdown"
    );

    // Audit item #1: the parallel path now back-solves the non-parallel
    // hazard residual into the `curve_shape_pnl` cascade component, so
    // `generic + Σlevels + adder + curve_shape ≡ credit_curves_pnl` closes
    // exactly — there is no longer a `CreditCascadeResidual` cross-factor
    // entry to add back in.
    let credit_detail_total = detail.generic_pnl.amount()
        + detail.levels.iter().map(|l| l.total.amount()).sum::<f64>()
        + detail.adder_pnl_total.amount()
        + detail.curve_shape_pnl.amount();

    assert!(
        attribution
            .cross_factor_detail
            .as_ref()
            .and_then(|d| d.by_pair.get("CreditCascadeResidual"))
            .is_none(),
        "CreditCascadeResidual cross-effect is replaced by the curve_shape component"
    );

    let expected = attribution.credit_curves_pnl.amount();
    assert!(
        (credit_detail_total - expected).abs() < 1e-6,
        "parallel reconciliation: detail={credit_detail_total}, credit_curves_pnl={expected}"
    );
}

/// PR-8a test 3: no-model waterfall keeps the legacy single Credit step.
/// The default factor order length and credit-step P&L stay unchanged byte-
/// identical between two runs that omit the credit factor model.
#[test]
fn waterfall_no_model_keeps_default_credit_step() {
    // Default order is length 9 with CreditCurves at index 2.
    let order = default_waterfall_order();
    assert_eq!(order.len(), 9);

    let (as_of_t0, as_of_t1) = standard_period();
    let bond = make_bond();
    let market_t0 = flat_market_state(as_of_t0, 0.01);
    let market_t1 = flat_market_state(as_of_t1, 0.02);

    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0,
            market_t1,
            options: finstack_quant_attribution::AttributionOptions::new(
                as_of_t0,
                as_of_t1,
                AttributionMethod::Waterfall(default_waterfall_order()),
            ),
        },
    };

    let result = attribute_pnl_envelope(&AttributionEnvelope::new(spec))
        .expect("waterfall attribution should succeed");
    let attribution = result.result.attribution;

    super::audit_steps::assert_waterfall_steps_reconcile(&attribution);

    // No credit factor detail when no model.
    assert!(attribution.credit_factor_detail.is_none());
    // Credit step still produced a value (non-zero).
    assert!(attribution.credit_curves_pnl.amount().abs() > 0.0);
}

#[test]
fn parallel_model_with_unmapped_issuer_adds_diagnostic_note() {
    let (as_of_t0, as_of_t1) = standard_period();
    let bond = make_bond();
    let mut model = make_model(vec![HierarchyDimension::Rating]);
    model.issuer_betas.clear();

    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: flat_market_state(as_of_t0, 0.01),
            market_t1: flat_market_state(as_of_t1, 0.02),
            options: finstack_quant_attribution::AttributionOptions {
                credit_factor_model: Some(Box::new(model)),
                ..finstack_quant_attribution::AttributionOptions::new(
                    as_of_t0,
                    as_of_t1,
                    AttributionMethod::Parallel,
                )
            },
        },
    };

    let attribution = attribute_pnl_envelope(&AttributionEnvelope::new(spec))
        .expect("parallel attribution should succeed")
        .result
        .attribution;

    assert!(attribution.credit_factor_detail.is_none());
    assert!(
        attribution
            .meta
            .notes
            .iter()
            .any(|note| note.contains("credit_factor_model supplied")
                && note.contains("credit_factor_detail omitted")),
        "unmapped issuer should be visible in notes: {:?}",
        attribution.meta.notes
    );
}

/// PR-8a test 4: same credit total, different hierarchies → different details.
#[test]
fn same_credit_total_different_hierarchy_different_detail() {
    let (as_of_t0, as_of_t1) = standard_period();

    let market_t0 = flat_market_state(as_of_t0, 0.01);
    let market_t1 = flat_market_state(as_of_t1, 0.02);

    let run = |levels: Vec<HierarchyDimension>| {
        let bond = make_bond();
        let model = make_model(levels);
        let spec = AttributionSpec {
            instrument: InstrumentJson::Bond(bond),
            inputs: finstack_quant_attribution::AttributionInputs {
                market_t0: market_t0.clone(),
                market_t1: market_t1.clone(),
                options: finstack_quant_attribution::AttributionOptions {
                    credit_factor_model: Some(Box::new(model)),
                    ..finstack_quant_attribution::AttributionOptions::new(
                        as_of_t0,
                        as_of_t1,
                        AttributionMethod::Waterfall(default_waterfall_order()),
                    )
                },
            },
        };
        attribute_pnl_envelope(&AttributionEnvelope::new(spec))
            .expect("waterfall attribution should succeed")
            .result
            .attribution
    };

    let a = run(vec![HierarchyDimension::Rating, HierarchyDimension::Region]);
    let b = run(vec![HierarchyDimension::Sector]);

    // Same total credit P&L (waterfall snaps to T1 hazard at adder step).
    assert!(
        (a.credit_curves_pnl.amount() - b.credit_curves_pnl.amount()).abs() < 1e-8,
        "credit_curves_pnl should be identical: a={}, b={}",
        a.credit_curves_pnl.amount(),
        b.credit_curves_pnl.amount()
    );

    let detail_a = a.credit_factor_detail.as_ref().unwrap();
    let detail_b = b.credit_factor_detail.as_ref().unwrap();
    // Different hierarchy depths → different number of LevelPnl entries.
    assert_ne!(detail_a.levels.len(), detail_b.levels.len());

    // Both reconcile to credit_curves_pnl.
    for attribution in [&a, &b] {
        let detail = attribution.credit_factor_detail.as_ref().unwrap();
        let attributed = detail.generic_pnl.amount()
            + detail.levels.iter().map(|l| l.total.amount()).sum::<f64>()
            + detail.adder_pnl_total.amount()
            + detail.curve_shape_pnl.amount();
        assert!(
            (attributed - attribution.credit_curves_pnl.amount()).abs() < 1e-8,
            "reconciliation failed for one of the runs"
        );
    }
}

/// Regression (audit C1 → cumulative cascade): the parallel credit cascade
/// uses **cumulative bumps** that telescope to `credit_curves_pnl`, mirroring
/// the waterfall cascade. The step P&L is the marginal `V_k − V_{k−1}` along
/// the chain `base → +bp_1 → +bp_1+bp_2 → … → snap(T1)`. For a perfectly
/// parallel hazard move, only the generic step does meaningful work — the
/// subsequent levels / adder add 0 bp, and the curve-shape snap lands on the
/// same hazard state the cumulative bumps already produced — so
/// `curve_shape_pnl ≈ 0` and `parallel.generic_pnl ≡ waterfall.generic_pnl`.
///
/// A buggy non-telescoping formulation (`val_t1 − V_step` or
/// `V_step − base` summed without cumulative chaining) would either drive
/// every moved factor's P&L toward zero, dump a spurious offset into
/// `curve_shape_pnl`, or — in the CS-gamma case — silently route cross-bp
/// convexity into `curve_shape_pnl` and trip the curve-shape tracing warn
/// on a perfectly parallel hazard move.
#[test]
fn parallel_credit_cascade_attributes_each_step_to_its_own_contribution() {
    let (as_of_t0, as_of_t1) = standard_period();
    let market_t0 = flat_market_state(as_of_t0, 0.01);
    let market_t1 = flat_market_state(as_of_t1, 0.02);

    let run = |method: AttributionMethod| {
        let spec = AttributionSpec {
            instrument: InstrumentJson::Bond(make_bond()),
            inputs: finstack_quant_attribution::AttributionInputs {
                market_t0: market_t0.clone(),
                market_t1: market_t1.clone(),
                options: finstack_quant_attribution::AttributionOptions {
                    credit_factor_model: Some(Box::new(make_model(vec![
                        HierarchyDimension::Rating,
                        HierarchyDimension::Region,
                    ]))),
                    ..finstack_quant_attribution::AttributionOptions::new(
                        as_of_t0, as_of_t1, method,
                    )
                },
            },
        };
        attribute_pnl_envelope(&AttributionEnvelope::new(spec))
            .expect("attribution should succeed")
            .result
            .attribution
    };

    let parallel = run(AttributionMethod::Parallel);
    let waterfall = run(AttributionMethod::Waterfall(default_waterfall_order()));

    let p = parallel
        .credit_factor_detail
        .as_ref()
        .expect("parallel credit detail");
    let w = waterfall
        .credit_factor_detail
        .as_ref()
        .expect("waterfall credit detail");
    let credit_pnl = parallel.credit_curves_pnl.amount();
    assert!(
        credit_pnl.abs() > 1.0,
        "flat hazard move must produce material credit P&L, got {credit_pnl}"
    );

    // (1) A flat (parallel) hazard move has essentially no curve-shape residual.
    // The buggy complement formula instead produced curve_shape ≈ -2 × credit_pnl.
    assert!(
        p.curve_shape_pnl.amount().abs() <= 1e-6 + 0.05 * credit_pnl.abs(),
        "flat move must leave curve_shape ~0, got {} vs credit_pnl {credit_pnl}",
        p.curve_shape_pnl.amount()
    );

    // (2) The parallel bp-bump steps must themselves sum to ~credit_pnl, not
    // ~N × credit_pnl as the complement formula produced.
    let parallel_part = p.generic_pnl.amount()
        + p.levels.iter().map(|l| l.total.amount()).sum::<f64>()
        + p.adder_pnl_total.amount();
    assert!(
        (parallel_part - credit_pnl).abs() <= 1e-6 + 0.05 * credit_pnl.abs(),
        "parallel steps must sum to ~credit_pnl, got {parallel_part} vs {credit_pnl}"
    );

    // (3) The generic step reprices an identical market in both methods (a
    // generic-sized bump applied to the same T0-hazard base), so its P&L must
    // match the waterfall generic component. The buggy complement formula made
    // the parallel generic component the full credit P&L instead.
    assert!(
        (p.generic_pnl.amount() - w.generic_pnl.amount()).abs()
            <= 1e-6 + 1e-6 * w.generic_pnl.amount().abs(),
        "parallel generic_pnl {} must match waterfall generic_pnl {}",
        p.generic_pnl.amount(),
        w.generic_pnl.amount()
    );

    // Sum still reconciles (the back-solve guarantees this with or without the
    // bug — kept as a sanity check, not the regression guard).
    assert!(
        (parallel_part + p.curve_shape_pnl.amount() - credit_pnl).abs() < 1e-6,
        "credit_factor_detail must reconcile to credit_curves_pnl"
    );
}

/// Regression: with the discount curve drifting between T0 and T1, the
/// linear-path CS01 (used by metrics-based / Taylor) must be measured at the
/// SAME baseline as `credit_curves_pnl` — `market_t1` with the issuer's
/// hazard curves restored to T0, priced at `as_of_t1`. Before the M2 fix the
/// linear path measured CS01 at (market_t0, as_of_t0), and any rate drift
/// silently distorted the generic / level / adder split.
///
/// This test exercises a 100bp parallel rate move alongside a 100bp parallel
/// hazard move. With the fix in place, the metrics-based decomposition must
/// reconcile to `credit_curves_pnl` AND its `generic_pnl` must agree closely
/// with the parallel cascade's `generic_pnl` (which uses the correct baseline
/// natively via cumulative bumps).
#[test]
fn metrics_based_credit_factor_detail_uses_t1_cs01_baseline() {
    let (as_of_t0, as_of_t1) = standard_period();
    let bond = make_bond();
    let model = make_model(vec![HierarchyDimension::Rating, HierarchyDimension::Region]);

    // Rate drift: 5% → 6% (100 bp parallel).
    let drift_discount = |base: finstack_quant_core::dates::Date, r: f64| {
        DiscountCurve::builder("USD-OIS")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0_f64, 1.0_f64),
                (1.0_f64, (-r).exp()),
                (5.0_f64, (-r * 5.0).exp()),
                (10.0_f64, (-r * 10.0).exp()),
                (30.0_f64, (-r * 30.0).exp()),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve")
    };
    let disc_t0 = drift_discount(as_of_t0, 0.05);
    let disc_t1 = drift_discount(as_of_t1, 0.06);
    let convention = CdsConventionKey {
        currency: Currency::USD,
        doc_clause: CdsDocClause::IsdaNa,
    };
    let haz_t0 = calibrated_hazard_curve(
        &disc_t0,
        as_of_t0,
        "ISSUER-A-HAZ",
        "ISSUER-A",
        0.4,
        convention.clone(),
        &[(1, 100.0), (3, 100.0), (5, 100.0), (10, 100.0)],
    )
    .expect("T0 hazard calibration");
    let haz_t1 = calibrated_hazard_curve(
        &disc_t1,
        as_of_t1,
        "ISSUER-A-HAZ",
        "ISSUER-A",
        0.4,
        convention,
        &[(1, 200.0), (3, 200.0), (5, 200.0), (10, 200.0)],
    )
    .expect("T1 hazard calibration");
    let market_t0 = make_market_state(disc_t0, haz_t0);
    let market_t1 = make_market_state(disc_t1, haz_t1);

    let run = |method: AttributionMethod| {
        let spec = AttributionSpec {
            instrument: InstrumentJson::Bond(bond.clone()),
            inputs: finstack_quant_attribution::AttributionInputs {
                market_t0: market_t0.clone(),
                market_t1: market_t1.clone(),
                options: finstack_quant_attribution::AttributionOptions {
                    credit_factor_model: Some(Box::new(model.clone())),
                    ..finstack_quant_attribution::AttributionOptions::new(
                        as_of_t0, as_of_t1, method,
                    )
                },
            },
        };
        attribute_pnl_envelope(&AttributionEnvelope::new(spec))
            .expect("attribution should succeed")
            .result
            .attribution
    };

    let metrics = run(AttributionMethod::MetricsBased);
    let parallel = run(AttributionMethod::Parallel);

    let m = metrics
        .credit_factor_detail
        .as_ref()
        .expect("metrics-based credit detail");
    let p = parallel
        .credit_factor_detail
        .as_ref()
        .expect("parallel credit detail");

    // Reconciliation: generic + Σlevels + adder + curve_shape ≡ credit_curves_pnl
    // — must hold even with the rate drift (M2 fix preserved this exactly).
    let m_attributed = m.generic_pnl.amount()
        + m.levels.iter().map(|l| l.total.amount()).sum::<f64>()
        + m.adder_pnl_total.amount()
        + m.curve_shape_pnl.amount();
    let m_total = metrics.credit_curves_pnl.amount();
    assert!(
        (m_attributed - m_total).abs() < 1e-8,
        "metrics-based reconciliation: attributed={m_attributed}, credit={m_total}"
    );

    // Substantive check: the metrics-based CS01 (now measured against T1
    // markets with T0 hazard) and the parallel cascade's CS01 (measured at
    // T1 markets natively) should agree on the per-factor split to a tight
    // tolerance. Before M2, the rate drift would have pushed an O(ΔDV01 ×
    // Δs) wedge between them and shifted that wedge into curve_shape.
    let m_generic = m.generic_pnl.amount();
    let p_generic = p.generic_pnl.amount();
    let agree = |a: f64, b: f64| {
        let scale = m_total.abs().max(1.0);
        (a - b).abs() <= 5e-3 * scale
    };
    assert!(
        agree(m_generic, p_generic),
        "metrics-based generic_pnl {m_generic} must agree with parallel generic_pnl {p_generic} \
         to within 0.5% of credit_pnl {m_total} (M2: same CS01 baseline)"
    );
}

/// The cascade's factor-unit guard reaches `meta.notes` on the reprice
/// methods too, not only on the linear back-solve. A generic series quoted
/// in percent (1.00 -> 1.10, meant as 10bp) explains at least 99x less than
/// the issuer's 60bp par-spread move.
#[test]
fn reprice_methods_surface_the_factor_unit_mismatch_note() {
    use finstack_quant_core::market_data::scalars::MarketScalar;

    let (as_of_t0, as_of_t1) = standard_period();
    let mut market_t0 = flat_market_state(as_of_t0, 0.01);
    let mut market_t1 = flat_market_state(as_of_t1, 0.02);
    market_t0.prices.insert(
        "cdx.ig.5y".to_string(),
        MarketScalar::unitless(1.00).expect("valid scalar"),
    );
    market_t1.prices.insert(
        "cdx.ig.5y".to_string(),
        MarketScalar::unitless(1.10).expect("valid scalar"),
    );

    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
    ] {
        let spec = AttributionSpec {
            instrument: InstrumentJson::Bond(make_bond()),
            inputs: finstack_quant_attribution::AttributionInputs {
                market_t0: market_t0.clone(),
                market_t1: market_t1.clone(),
                options: finstack_quant_attribution::AttributionOptions {
                    credit_factor_model: Some(Box::new(make_model(vec![
                        HierarchyDimension::Rating,
                    ]))),
                    ..finstack_quant_attribution::AttributionOptions::new(
                        as_of_t0,
                        as_of_t1,
                        method.clone(),
                    )
                },
            },
        };
        let attribution = attribute_pnl_envelope(&AttributionEnvelope::new(spec))
            .expect("attribution should succeed")
            .result
            .attribution;
        assert!(
            attribution.credit_factor_detail.is_some(),
            "{method:?}: cascade should run"
        );
        assert!(
            attribution
                .meta
                .notes
                .iter()
                .any(|note| note.contains("scale mismatch")),
            "{method:?}: unit-mismatch note missing from {:?}",
            attribution.meta.notes
        );
    }
}

/// `attribute_pnl` called directly (not through a spec) runs the same
/// pipeline: the linear methods back-solve the credit-factor detail from the
/// request's credit model.
#[test]
fn request_path_back_solves_credit_detail_for_linear_methods() {
    use finstack_quant_attribution::{AttributionRequest, TaylorAttributionConfig, attribute_pnl};
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_valuations::instruments::Instrument;
    use std::sync::Arc;

    let (as_of_t0, as_of_t1) = standard_period();
    let market_t0 =
        MarketContext::try_from(flat_market_state(as_of_t0, 0.01)).expect("opening market");
    let market_t1 =
        MarketContext::try_from(flat_market_state(as_of_t1, 0.02)).expect("closing market");
    let instrument: Arc<dyn Instrument> = Arc::new(make_bond());
    let model = make_model(vec![HierarchyDimension::Rating]);
    let config = FinstackConfig::default();

    for method in [
        AttributionMethod::MetricsBased,
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ] {
        let request = AttributionRequest {
            credit_factor_model: Some(&model),
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &config,
            )
        };
        let attribution = attribute_pnl(&method, &request).expect("attribution");
        assert!(
            attribution.credit_factor_detail.is_some(),
            "{method:?}: no credit_factor_detail; notes = {:?}",
            attribution.meta.notes
        );
    }
}

/// Audit 2026-12-06 Q5 / decision D4: a credit-detail failure is soft in every
/// repricing method. A hand-built hazard curve has no calibration recipe, so
/// the par-spread cascade cannot replay it. Parallel and Waterfall must still
/// return their attribution, with `credit_factor_detail = None`, a note, and
/// the same `credit_curves_pnl` as the run without a model (the linear methods
/// already behaved this way).
#[test]
fn credit_detail_failure_is_soft_in_every_method() {
    let (as_of_t0, as_of_t1) = standard_period();
    let hand_built = |base, lambda: f64| {
        HazardCurve::builder("ISSUER-A-HAZ")
            .base_date(base)
            .recovery_rate(0.4)
            .knots([(1.0, lambda), (10.0, lambda)])
            .day_count(DayCount::Act365F)
            .build()
            .expect("hand-built hazard")
    };
    let market_t0 = make_market_state(flat_discount(as_of_t0), hand_built(as_of_t0, 0.010));
    let market_t1 = make_market_state(flat_discount(as_of_t1), hand_built(as_of_t1, 0.015));
    let run = |method: AttributionMethod, with_model: bool| {
        let spec = AttributionSpec {
            instrument: InstrumentJson::Bond(make_bond()),
            inputs: finstack_quant_attribution::AttributionInputs {
                market_t0: market_t0.clone(),
                market_t1: market_t1.clone(),
                options: finstack_quant_attribution::AttributionOptions {
                    credit_factor_model: with_model.then(|| {
                        Box::new(make_model(vec![
                            HierarchyDimension::Rating,
                            HierarchyDimension::Region,
                        ]))
                    }),
                    ..finstack_quant_attribution::AttributionOptions::new(
                        as_of_t0, as_of_t1, method,
                    )
                },
            },
        };
        attribute_pnl_envelope(&AttributionEnvelope::new(spec))
            .unwrap_or_else(|e| panic!("attribution with a hand-built hazard: {e}"))
            .result
            .attribution
    };
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
    ] {
        let without = run(method.clone(), false);
        let with = run(method.clone(), true);
        assert!(with.credit_factor_detail.is_none(), "{method:?}");
        assert!(
            with.meta
                .notes
                .iter()
                .any(|note| note.contains("credit_factor_detail computation failed")),
            "{method:?}: {:?}",
            with.meta.notes
        );
        assert!(
            (with.credit_curves_pnl.amount() - without.credit_curves_pnl.amount()).abs() < 1e-9,
            "{method:?}: credit {} with model vs {} without",
            with.credit_curves_pnl.amount(),
            without.credit_curves_pnl.amount()
        );
    }
}

/// Audit minor (repricing methods): the first cascade step absorbed the
/// replay effect of a rates move. With the same CDS quotes on both dates and
/// only the discount curve moving, the hazard curve still changes (the quotes
/// re-bootstrap on the new rates), so `credit_curves_pnl` is non-zero, but no
/// spread moved: the generic, level and adder steps must book nothing and the
/// curve-shape step holds the replay effect.
#[test]
fn cascade_keeps_the_rates_replay_out_of_the_spread_steps() {
    let (as_of_t0, as_of_t1) = standard_period();
    let discount = |base, rate: f64| {
        DiscountCurve::builder("USD-OIS")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0_f64, 1.0_f64),
                (1.0_f64, (-rate).exp()),
                (10.0_f64, (-rate * 10.0).exp()),
                (30.0_f64, (-rate * 30.0).exp()),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve")
    };
    let state = |base, rate: f64| {
        let curve = discount(base, rate);
        let hazard = calibrated_hazard_curve(
            &curve,
            base,
            "ISSUER-A-HAZ",
            "ISSUER-A",
            0.4,
            CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
            &[(1, 150.0), (3, 150.0), (5, 150.0), (10, 150.0)],
        )
        .expect("replayable hazard curve");
        make_market_state(curve, hazard)
    };
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
    ] {
        let spec = AttributionSpec {
            instrument: InstrumentJson::Bond(make_bond()),
            inputs: finstack_quant_attribution::AttributionInputs {
                market_t0: state(as_of_t0, 0.05),
                market_t1: state(as_of_t1, 0.08),
                options: finstack_quant_attribution::AttributionOptions {
                    credit_factor_model: Some(Box::new(make_model(vec![
                        HierarchyDimension::Rating,
                    ]))),
                    ..finstack_quant_attribution::AttributionOptions::new(
                        as_of_t0,
                        as_of_t1,
                        method.clone(),
                    )
                },
            },
        };
        let attribution = attribute_pnl_envelope(&AttributionEnvelope::new(spec))
            .unwrap_or_else(|e| panic!("{method:?}: {e}"))
            .result
            .attribution;
        let detail = attribution
            .credit_factor_detail
            .as_ref()
            .unwrap_or_else(|| panic!("{method:?}: {:?}", attribution.meta.notes));
        let credit = attribution.credit_curves_pnl.amount();
        assert!(
            credit.abs() > 1.0,
            "{method:?}: the replay must move credit: {credit}"
        );
        let spread_steps = detail.generic_pnl.amount()
            + detail.levels.iter().map(|l| l.total.amount()).sum::<f64>()
            + detail.adder_pnl_total.amount();
        assert!(
            spread_steps.abs() < 1e-6 * credit.abs().max(1.0),
            "{method:?}: no spread moved, but the spread steps booked {spread_steps}"
        );
        assert!(
            (detail.curve_shape_pnl.amount() - credit).abs() < 1e-8,
            "{method:?}: curve shape {} vs credit {credit}",
            detail.curve_shape_pnl.amount()
        );
    }
}
