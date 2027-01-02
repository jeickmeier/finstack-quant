//! Credit factor hierarchy detail for metrics-based and Taylor attribution.
//!
//! Three focused tests:
//!  1. `metrics_based_no_model_matches_existing_credit_total`
//!  2. `taylor_credit_detail_reconciles_to_credit_curves_pnl`
//!  3. `twisted_hazard_curve_does_not_omit_or_explode_credit_detail`

use crate::attribution_support::calibrated_hazard_curve;
use finstack_quant_attribution::{
    AttributionEnvelope, AttributionMethod, AttributionSpec, PnlAttribution, attribute_pnl_envelope,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, create_date};
use finstack_quant_core::market_data::context::{CurveState, MarketContextState};
use finstack_quant_core::market_data::scalars::MarketScalar;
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
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use std::collections::BTreeMap;
use time::Month;

// ─────────────────────────── Helpers ───────────────────────────

fn issuer_tags(rating: &str, region: &str) -> IssuerTags {
    let mut m = BTreeMap::new();
    m.insert("rating".into(), rating.into());
    m.insert("region".into(), region.into());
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

fn make_model() -> CreditFactorModel {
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
        hierarchy: CreditHierarchySpec {
            levels: vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        },
        panel_frequency: finstack_quant_factor::credit::calibration::PanelFrequency::Monthly,
        use_returns_or_levels: finstack_quant_factor::credit::calibration::PanelSpace::Returns,
        bucket_weighting: finstack_quant_factor::credit::calibration::BucketWeighting::Equal,
        config: empty_factor_config(),
        issuer_betas: vec![
            issuer_row("ISSUER-A", "IG", "EU", 1.10, vec![0.90, 1.05]),
            issuer_row("ISSUER-B", "IG", "EU", 1.15, vec![0.95, 1.00]),
            issuer_row("ISSUER-C", "HY", "NA", 0.85, vec![1.05, 0.92]),
        ],
        anchor_state: LevelsAtAnchor {
            pc: 0.0,
            by_level: vec![],
        },
        static_correlation: FactorCorrelationMatrix::identity(vec![]).expect("empty correlation"),
        vol_state: VolState {
            factors: BTreeMap::new(),
            idiosyncratic: std::collections::BTreeMap::from([
                (
                    IssuerId::new("ISSUER-A"),
                    finstack_quant_factor::credit::hierarchy::VolModel::Sample { variance: 0.0001 },
                ),
                (
                    IssuerId::new("ISSUER-B"),
                    finstack_quant_factor::credit::hierarchy::VolModel::Sample { variance: 0.0001 },
                ),
                (
                    IssuerId::new("ISSUER-C"),
                    finstack_quant_factor::credit::hierarchy::VolModel::Sample { variance: 0.0001 },
                ),
            ]),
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

// ─────────────────────────── Tests ───────────────────────────

/// When no credit factor model is supplied, the canonical optional detail is
/// absent and the aggregate credit P&L survives a wire round trip unchanged.
#[test]
fn metrics_based_no_model_matches_existing_credit_total() {
    let mut attribution = PnlAttribution::new(
        Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        "NO-MODEL",
        create_date(2025, Month::January, 15).unwrap(),
        create_date(2025, Month::January, 16).unwrap(),
        AttributionMethod::MetricsBased,
    );
    attribution.credit_curves_pnl = Money::new(-250.5, Currency::USD).expect("valid money fixture");
    let json = serde_json::to_string(&attribution).expect("serialize attribution");
    let parsed: PnlAttribution = serde_json::from_str(&json).expect("deserialize attribution");
    assert!(parsed.credit_factor_detail.is_none());
    assert!((parsed.credit_curves_pnl.amount() - (-250.5)).abs() < 1e-12);
}

/// The parallel one-bp repricing and the four individual quote sensitivities
/// have distinct finite-difference errors even under a flat quote move.
#[test]
fn taylor_credit_detail_reconciles_to_credit_curves_pnl() {
    use finstack_quant_attribution::TaylorAttributionConfig;

    let as_of_t0 = create_date(2025, Month::January, 1).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 2).unwrap();

    // Build a fixed-rate bond that has a credit curve dependency.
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
    // Wire the credit curve and the issuer ID used by compute_credit_factor_detail.
    bond.credit_curve_id = Some(CurveId::new("ISSUER-A-HAZ"));
    bond.attributes = Attributes::new().with_meta("credit::issuer_id", "ISSUER-A");

    // Flat discount curves (same at T0 and T1 — interest rate move is zero
    // so all Taylor P&L is credit).
    let make_discount = |base| {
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
    };

    let disc_t0 = make_discount(as_of_t0);
    let disc_t1 = make_discount(as_of_t1);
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
        &[(1, 60.0), (3, 60.0), (5, 60.0), (10, 60.0)],
    )
    .expect("T0 hazard calibration");
    let haz_t1 = calibrated_hazard_curve(
        &disc_t1,
        as_of_t1,
        "ISSUER-A-HAZ",
        "ISSUER-A",
        0.4,
        convention,
        &[(1, 120.0), (3, 120.0), (5, 120.0), (10, 120.0)],
    )
    .expect("T1 hazard calibration");

    let make_market_state =
        |disc: DiscountCurve, haz: HazardCurve, prices: BTreeMap<String, MarketScalar>| {
            MarketContextState {
                fixing_cutoff: None,
                fixings_known_through: None,
                published_fixings: Default::default(),
                schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                curves: vec![CurveState::Discount(disc), CurveState::Hazard(haz)],
                fx: None,
                surfaces: vec![],
                prices,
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
        };
    let prices_t0 = BTreeMap::from([
        (
            "cdx.ig.5y".to_string(),
            MarketScalar::unitless(100.0).expect("valid scalar"),
        ),
        (
            "credit::level0::Rating::IG".to_string(),
            MarketScalar::unitless(0.0).expect("valid scalar"),
        ),
        (
            "credit::level1::Rating.Region::IG.EU".to_string(),
            MarketScalar::unitless(0.0).expect("valid scalar"),
        ),
    ]);
    let prices_t1 = BTreeMap::from([
        (
            "cdx.ig.5y".to_string(),
            MarketScalar::unitless(110.0).expect("valid scalar"),
        ),
        (
            "credit::level0::Rating::IG".to_string(),
            MarketScalar::unitless(25.0).expect("valid scalar"),
        ),
        (
            "credit::level1::Rating.Region::IG.EU".to_string(),
            MarketScalar::unitless(15.0).expect("valid scalar"),
        ),
    ]);

    let model = make_model();
    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: make_market_state(disc_t0, haz_t0, prices_t0),
            market_t1: make_market_state(disc_t1, haz_t1, prices_t1),
            options: finstack_quant_attribution::AttributionOptions {
                credit_factor_model: Some(Box::new(model)),
                ..finstack_quant_attribution::AttributionOptions::new(
                    as_of_t0,
                    as_of_t1,
                    AttributionMethod::Taylor(TaylorAttributionConfig::default()),
                )
            },
        },
    };

    let result = attribute_pnl_envelope(&AttributionEnvelope::new(spec))
        .expect("taylor attribution with credit detail should succeed");
    let attribution = result.result.attribution;

    // Independent quarterly CDS and recovery-of-par worksheet documented in
    // credit_factor_waterfall_parallel. The generic and hierarchy spreads
    // widen by 11, 22.5 and 15.75 bp after applying the issuer loadings.
    // The remaining 10.75 bp are idiosyncratic. Taylor uses rolled key rates.
    super::credit_factor_waterfall_parallel::check_credit(
        &attribution,
        [
            -7_506.394350432791,
            -7_335.794478832046,
            0.14346947664,
            -40_943.825714702216,
        ],
        &[
            ("rating", Some("IG"), -15_353.988444067072),
            ("region", Some("IG.EU"), -10_747.79191084695),
        ],
    );
}

/// The twist moves the issuer average by 20 bp. A seven-pillar sensitivity
/// calculation separately prices the nonparallel move.
#[test]
fn twisted_hazard_curve_does_not_omit_or_explode_credit_detail() {
    use finstack_quant_attribution::TaylorAttributionConfig;

    let as_of_t0 = create_date(2025, Month::January, 1).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 2).unwrap();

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

    let make_discount = |base| {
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
    };

    // Use lossless quote recipes on both dates: T0 is flat, while T1 has a
    // pronounced short-end widening and long-end tightening.
    let disc_t0 = make_discount(as_of_t0);
    let disc_t1 = make_discount(as_of_t1);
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
        &[
            (1, 120.0),
            (2, 120.0),
            (3, 120.0),
            (5, 120.0),
            (7, 120.0),
            (10, 120.0),
            (30, 120.0),
        ],
    )
    .expect("T0 hazard calibration");
    let haz_t1 = calibrated_hazard_curve(
        &disc_t1,
        as_of_t1,
        "ISSUER-A-HAZ",
        "ISSUER-A",
        0.4,
        convention,
        &[
            (1, 180.0),
            (2, 165.0),
            (3, 150.0),
            (5, 135.0),
            (7, 125.0),
            (10, 115.0),
            (30, 110.0),
        ],
    )
    .expect("T1 hazard calibration");

    let make_market_state =
        |disc: DiscountCurve, haz: HazardCurve, prices: BTreeMap<String, MarketScalar>| {
            MarketContextState {
                fixing_cutoff: None,
                fixings_known_through: None,
                published_fixings: Default::default(),
                schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                curves: vec![CurveState::Discount(disc), CurveState::Hazard(haz)],
                fx: None,
                surfaces: vec![],
                prices,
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
        };
    let prices = || {
        BTreeMap::from([
            (
                "cdx.ig.5y".to_string(),
                MarketScalar::unitless(100.0).expect("valid scalar"),
            ),
            (
                "credit::level0::Rating::IG".to_string(),
                MarketScalar::unitless(0.0).expect("valid scalar"),
            ),
            (
                "credit::level1::Rating.Region::IG.EU".to_string(),
                MarketScalar::unitless(0.0).expect("valid scalar"),
            ),
        ])
    };

    let model = make_model();
    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: make_market_state(disc_t0, haz_t0, prices()),
            market_t1: make_market_state(disc_t1, haz_t1, prices()),
            options: finstack_quant_attribution::AttributionOptions {
                credit_factor_model: Some(Box::new(model)),
                ..finstack_quant_attribution::AttributionOptions::new(
                    as_of_t0,
                    as_of_t1,
                    AttributionMethod::Taylor(TaylorAttributionConfig::default()),
                )
            },
        },
    };

    let result = attribute_pnl_envelope(&AttributionEnvelope::new(spec))
        .expect("attribution should succeed even with a twisted hazard curve");
    let attribution = result.result.attribution;

    // Independent central differences at the seven CDS quotes, with
    // the systematic factors held fixed. All amounts are in USD.
    super::credit_factor_waterfall_parallel::check_credit(
        &attribution,
        [
            0.,
            -12_552.658403490204,
            14_931.639991261149,
            2_378.981587770944,
        ],
        &[("rating", Some("IG"), 0.), ("region", Some("IG.EU"), 0.)],
    );
}
