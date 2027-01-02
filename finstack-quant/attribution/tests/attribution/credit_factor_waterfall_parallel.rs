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

        horizon_years: 1.0,
        risk_measure: finstack_quant_factor::RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: None,
    }
}

fn issuer_row(id: &str, rating: &str, region: &str, pc: f64, lv: Vec<f64>) -> IssuerBetaRow {
    let betas = IssuerBetas { pc, levels: lv };
    IssuerBetaRow {
        issuer_id: IssuerId::new(id),
        tags: issuer_tags(rating, region),
        mode: IssuerBetaMode::IssuerBeta,
        loadings: betas.supplied_loadings(),
        betas,
        adder_at_anchor: 0.0,
        adder_vol_annualized: 0.01,
        adder_vol_source: AdderVolSource::CallerSupplied,
        fit_quality: None,
        level_fit_quality: vec![],
        spread_duration: Some(1.0),
    }
}

fn make_model(levels: Vec<HierarchyDimension>) -> CreditFactorModel {
    let n = levels.len();
    CreditFactorModel::try_from(finstack_quant_factor::credit::hierarchy::CreditModelData {
        schema: finstack_quant_factor::credit::hierarchy::CreditFactorModelSchema::CURRENT,
        source: finstack_quant_factor::credit::hierarchy::CreditModelSource::Supplied,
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
        issuer_betas: vec![issuer_row("ISSUER-A", "IG", "EU", 1.10, vec![0.90; n])],
        anchor_state: LevelsAtAnchor {
            pc: 0.0,
            by_level: vec![],
        },
        static_correlation: FactorCorrelationMatrix::identity(vec![]).expect("empty correlation"),
        vol_state: VolState {
            factors: BTreeMap::new(),
            idiosyncratic: std::collections::BTreeMap::from([(
                IssuerId::new("ISSUER-A"),
                finstack_quant_factor::credit::hierarchy::VolModel::Sample { variance: 0.0001 },
            )]),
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
    })
    .expect("valid supplied credit model")
}

fn make_bond() -> Bond {
    let mut bond = {
    let __issue = create_date(2024, Month::January, 1).unwrap();
    let __maturity = create_date(2034, Month::January, 1).unwrap();
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05_f64).expect("valid rate fixture");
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
            .id("BOND-ISSUER-A".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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
            (
                1.0_f64,
                finstack_quant_core::cashflow::flat_discount_factor(r, 1.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                5.0_f64,
                finstack_quant_core::cashflow::flat_discount_factor(r, 5.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                10.0_f64,
                finstack_quant_core::cashflow::flat_discount_factor(r, 10.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                30.0_f64,
                finstack_quant_core::cashflow::flat_discount_factor(r, 30.0)
                    .expect("valid continuous zero quote"),
            ),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

fn make_market_state(disc: DiscountCurve, haz: HazardCurve) -> MarketContextState {
    MarketContextState {
        fixing_cutoff: None,
        fixings_known_through: None,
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
        swaption_hw1f_models: Vec::new(),
        stochastic_vol_models: Vec::new(),
        vol_cubes: vec![],
    }
}

fn flat_market_state(base: finstack_quant_core::dates::Date, spread_bp: f64) -> MarketContextState {
    let discount = flat_discount(base);
    let convention = CdsConventionKey {
        currency: Currency::USD,
        doc_clause: CdsDocClause::IsdaNa,
    };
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

// Independent USD controls from a Python worksheet. The CDS2015 quarterly
// schedule uses QuantLib Federal Reserve dates, ACT/360 premiums including
// default accrual, a T+3 accrued rebate, 40% recovery and flat ACT/365F rates.
// Bisection fits piecewise intensities to the par quotes. Integrate recovery of
// par analytically between knots and discount the surviving semiannual coupons.
// Key-rate changes re-quote the opening contracts on January 2. Their
// opening-curve par spreads are 60.000719, 60.000248, 60.000157 and
// 60.000090 bp for the original flat 60 bp case. A cent covers numerical
// error in the bootstrap and one-bp differences.
pub(super) fn assert_usd(actual: Money, expected: f64) {
    assert_eq!(actual.currency(), Currency::USD);
    let tolerance = if expected == 0.0 { 1e-8 } else { 0.01 };
    assert!(
        (actual.amount() - expected).abs() < tolerance,
        "{actual:?}, expected USD {expected}"
    );
}

pub(super) fn check_credit(
    result: &finstack_quant_attribution::PnlAttribution,
    [generic, adder, shape, total]: [f64; 4],
    levels: &[(&str, Option<&str>, f64)],
) {
    let detail = result
        .credit_factor_detail
        .as_ref()
        .expect("credit factor detail");
    assert_usd(result.credit_curves_pnl, total);
    assert_usd(detail.generic_pnl, generic);
    assert_usd(detail.adder_pnl_total, adder);
    assert_usd(detail.curve_shape_pnl, shape);
    assert_eq!(detail.levels.len(), levels.len());
    for (line, &(name, bucket, amount)) in detail.levels.iter().zip(levels) {
        assert_eq!(line.level_name, name);
        assert_usd(line.total, amount);
        if let Some(key) = bucket {
            assert_eq!(line.by_bucket.len(), 1);
            assert_usd(line.by_bucket[key], amount);
        } else {
            assert!(line.by_bucket.is_empty());
        }
    }
}

// No factor observations are supplied. The entire 60 bp move belongs to
// the issuer adder. The shape amount is the one-day change in CDS dates.
const FLAT: [f64; 4] = [0., -39_277.13697417907, 0.11951776582, -39_277.01745641325];
const IG_EU: &[(&str, Option<&str>, f64)] =
    &[("rating", Some("IG"), 0.), ("region", Some("IG.EU"), 0.)];
const IG: &[(&str, Option<&str>, f64)] = &[("rating", Some("IG"), 0.)];

/// Check the default waterfall credit step and both hierarchy levels.
#[test]
fn waterfall_credit_factor_detail_reconciles_to_credit_curves_pnl() {
    let (as_of_t0, as_of_t1) = standard_period();
    let bond = make_bond();
    let model = make_model(vec![HierarchyDimension::Rating, HierarchyDimension::Region]);

    let market_t0 = flat_market_state(as_of_t0, 60.0);
    let market_t1 = flat_market_state(as_of_t1, 120.0);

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
    super::audit_steps::assert_waterfall_structure(&attribution);

    let detail = attribution
        .credit_factor_detail
        .as_ref()
        .expect("credit_factor_detail must be Some for waterfall + model");

    check_credit(&attribution, FLAT, IG_EU);
    assert!(
        detail.adder_pnl_by_issuer.is_none(),
        "default detail must omit the per-issuer adder breakdown"
    );
}

/// The twist has zero mean and changes the term structure alone.
#[test]
fn waterfall_twisted_hazard_attributes_curve_shape_not_adder() {
    let (as_of_t0, as_of_t1) = standard_period();
    let bond = make_bond();
    let model = make_model(vec![HierarchyDimension::Rating, HierarchyDimension::Region]);

    // Shifts from 120 bp flat are +60, +20, -20 and -60 bp.
    let market_t0 = flat_market_state(as_of_t0, 120.0);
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
    check_credit(
        &attribution,
        [0., 0., 37_302.25233802281, 37_302.25233802281],
        IG_EU,
    );
    let adders = detail
        .adder_pnl_by_issuer
        .as_ref()
        .expect("issuer disclosure");
    assert_eq!(adders.len(), 1);
    assert_usd(adders[&IssuerId::new("ISSUER-A")], 0.);
}

/// PR-8a test 2: parallel reconciliation including cross-effects.
#[test]
fn parallel_credit_detail_plus_cross_effects_preserves_total() {
    let (as_of_t0, as_of_t1) = standard_period();
    let bond = make_bond();
    let model = make_model(vec![HierarchyDimension::Rating, HierarchyDimension::Region]);

    let market_t0 = flat_market_state(as_of_t0, 60.0);
    let market_t1 = flat_market_state(as_of_t1, 120.0);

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

    check_credit(
        &attribution,
        FLAT,
        &[("rating", None, 0.), ("region", None, 0.)],
    );
    assert!(
        attribution
            .cross_factor_detail
            .as_ref()
            .and_then(|d| d.by_pair.get("CreditCascadeResidual"))
            .is_none(),
        "CreditCascadeResidual cross-effect is replaced by the curve_shape component"
    );
}

/// The unpartitioned waterfall reports the same independently priced move.
#[test]
fn waterfall_no_model_keeps_default_credit_step() {
    // Default order is length 9 with CreditCurves at index 2.
    let order = default_waterfall_order();
    assert_eq!(order.len(), 9);

    let (as_of_t0, as_of_t1) = standard_period();
    let bond = make_bond();
    let market_t0 = flat_market_state(as_of_t0, 60.0);
    let market_t1 = flat_market_state(as_of_t1, 120.0);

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

    super::audit_steps::assert_waterfall_structure(&attribution);

    // No credit factor detail when no model.
    assert!(attribution.credit_factor_detail.is_none());
    assert_usd(attribution.credit_curves_pnl, -39_277.01745641325);
}

#[test]
fn parallel_model_with_unmapped_issuer_adds_diagnostic_note() {
    let (as_of_t0, as_of_t1) = standard_period();
    let bond = make_bond();
    let mut model = make_model(vec![HierarchyDimension::Rating]);
    model.issuer_betas.clear();
    model.vol_state.idiosyncratic.clear();

    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: flat_market_state(as_of_t0, 60.0),
            market_t1: flat_market_state(as_of_t1, 120.0),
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
    assert_usd(attribution.credit_curves_pnl, -39_277.01745641325);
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

    let market_t0 = flat_market_state(as_of_t0, 60.0);
    let market_t1 = flat_market_state(as_of_t1, 120.0);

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

    check_credit(&a, FLAT, IG_EU);
    check_credit(&b, FLAT, &[("sector", Some("FIN"), 0.)]);
}

/// The two repricing methods allocate the flat move to the issuer adder.
#[test]
fn parallel_credit_cascade_attributes_each_step_to_its_own_contribution() {
    let (as_of_t0, as_of_t1) = standard_period();
    let market_t0 = flat_market_state(as_of_t0, 60.0);
    let market_t1 = flat_market_state(as_of_t1, 120.0);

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

    check_credit(&parallel, FLAT, IG_EU);
    check_credit(&waterfall, FLAT, IG_EU);
}

/// Rate drift changes the closing CS01 used to allocate the issuer's move.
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
                (
                    1.0_f64,
                    finstack_quant_core::cashflow::flat_discount_factor(r, 1.0)
                        .expect("valid continuous zero quote"),
                ),
                (
                    5.0_f64,
                    finstack_quant_core::cashflow::flat_discount_factor(r, 5.0)
                        .expect("valid continuous zero quote"),
                ),
                (
                    10.0_f64,
                    finstack_quant_core::cashflow::flat_discount_factor(r, 10.0)
                        .expect("valid continuous zero quote"),
                ),
                (
                    30.0_f64,
                    finstack_quant_core::cashflow::flat_discount_factor(r, 30.0)
                        .expect("valid continuous zero quote"),
                ),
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

    // The T0 bucket sensitivities price the 100 bp move, while the credit
    // detail uses closing 6% discounting and a symmetric one-bp parallel CS01.
    // Full repricing includes the nonlinear move and the change in the CDS fit.
    check_credit(
        &metrics,
        [
            0.,
            -57_597.50079995138,
            -6_952.07228835672,
            -64_549.5730883081,
        ],
        IG_EU,
    );
    check_credit(
        &parallel,
        [
            0.,
            -53_753.72890048451,
            74.24415404058527,
            -53_679.48474644392,
        ],
        IG_EU,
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
    let mut market_t0 = flat_market_state(as_of_t0, 60.0);
    let mut market_t1 = flat_market_state(as_of_t1, 120.0);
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
        // 0.11 bp of systematic spread after applying the issuer loading.
        check_credit(
            &attribution,
            [
                -75.0581522243,
                -39_202.07882195478,
                0.11951776582,
                -39_277.01745641325,
            ],
            IG,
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
        MarketContext::try_from(flat_market_state(as_of_t0, 60.0)).expect("opening market");
    let market_t1 =
        MarketContext::try_from(flat_market_state(as_of_t1, 120.0)).expect("closing market");
    let instrument: Arc<dyn Instrument> = Arc::new(make_bond());
    let model = make_model(vec![HierarchyDimension::Rating]);
    let config = FinstackConfig::default();

    // Opening key rates for metrics, rolled key rates for Taylor.
    for (method, control) in [
        (
            AttributionMethod::MetricsBased,
            [
                0.,
                -40_943.96918417886,
                -9.1185494556994,
                -40_953.08773363456,
            ],
        ),
        (
            AttributionMethod::Taylor(TaylorAttributionConfig::default()),
            [0., -40_943.96918417886, 0.14346947664, -40_943.825714702216],
        ),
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
        check_credit(&attribution, control, IG);

        let mut changed = model.clone();
        changed.issuer_betas[0].betas.pc = 2.0;
        let invalid = AttributionRequest {
            credit_factor_model: Some(&changed),
            ..request
        };
        let error = attribute_pnl(&method, &invalid).expect_err("mutated credit loading");
        assert!(error.to_string().contains("ISSUER-A"));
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
        // Closed-form fractional recovery of par for constant intensities.
        assert_usd(with.credit_curves_pnl, -19_916.48717973486);
        assert_usd(without.credit_curves_pnl, -19_916.48717973486);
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
                (
                    1.0_f64,
                    finstack_quant_core::cashflow::flat_discount_factor(rate, 1.0)
                        .expect("valid continuous zero quote"),
                ),
                (
                    10.0_f64,
                    finstack_quant_core::cashflow::flat_discount_factor(rate, 10.0)
                        .expect("valid continuous zero quote"),
                ),
                (
                    30.0_f64,
                    finstack_quant_core::cashflow::flat_discount_factor(rate, 30.0)
                        .expect("valid continuous zero quote"),
                ),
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
        check_credit(&attribution, [0., 0., 245.91676500265, 245.91676500265], IG);
    }
}
