//! Carry decomposition under a calibrated `CreditFactorModel`.

use super::credit_factor_waterfall_parallel::assert_usd;
use crate::attribution_support::calibrated_hazard_curve;
use finstack_quant_attribution::{
    AttributionEnvelope, AttributionMethod, AttributionSpec, PnlAttribution, attribute_pnl_envelope,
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
    IssuerBetaPolicy, IssuerBetaRow, IssuerBetas, IssuerTags, LevelAnchor, LevelsAtAnchor,
    VolState,
};
use finstack_quant_factor::{FactorCovarianceMatrix, FactorModelConfig, MatchingConfig};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use std::collections::BTreeMap;
use time::Month;

// ───────────────────────── Model & market helpers ─────────────────────────

fn make_tags(rating: &str, region: &str) -> IssuerTags {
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

fn issuer_row(
    id: &str,
    rating: &str,
    region: &str,
    pc: f64,
    levels: Vec<f64>,
    adder: f64,
) -> IssuerBetaRow {
    let betas = IssuerBetas { pc, levels };
    IssuerBetaRow {
        issuer_id: IssuerId::new(id),
        tags: make_tags(rating, region),
        mode: IssuerBetaMode::IssuerBeta,
        loadings: betas.supplied_loadings(),
        betas,
        adder_at_anchor: adder,
        adder_vol_annualized: 0.005,
        adder_vol_source: AdderVolSource::CallerSupplied,
        fit_quality: None,
        level_fit_quality: vec![],
        spread_duration: Some(1.0),
    }
}

fn make_model() -> CreditFactorModel {
    // Anchor state: PC=0.005 (50bp), level0(IG)=0.003 (30bp), level1(EU)=0.002.
    // Issuer beta: pc=1.1, levels=[0.9, 1.05]. Adder=0.0008 (8bp).
    // Implied issuer S = 1.1*0.005 + 0.9*0.003 + 1.05*0.002 + 0.0008
    //                  = 0.0055 + 0.0027 + 0.0021 + 0.0008 = 0.0111 (~111 bp).
    let mut by_level = Vec::new();
    let mut rating_values = BTreeMap::new();
    rating_values.insert("IG".into(), 0.003_f64);
    rating_values.insert("HY".into(), 0.012_f64);
    by_level.push(LevelAnchor {
        level_index: 0,
        dimension: HierarchyDimension::Rating,
        values: rating_values,
    });
    let mut region_values = BTreeMap::new();
    region_values.insert("IG.EU".into(), 0.002_f64);
    region_values.insert("IG.NA".into(), 0.0025_f64);
    region_values.insert("HY.NA".into(), 0.005_f64);
    by_level.push(LevelAnchor {
        level_index: 1,
        dimension: HierarchyDimension::Region,
        values: region_values,
    });

    CreditFactorModel::try_from(finstack_quant_factor::credit::hierarchy::CreditModelData {
        schema: finstack_quant_factor::credit::hierarchy::CreditFactorModelSchema::CURRENT,
        source: finstack_quant_factor::credit::hierarchy::CreditModelSource::Supplied,
        as_of: create_date(2024, Month::December, 31).unwrap(),
        calibration_window: DateRange {
            start: create_date(2022, Month::December, 31).unwrap(),
            end: create_date(2024, Month::December, 31).unwrap(),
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
        issuer_betas: vec![issuer_row(
            "ISSUER-A",
            "IG",
            "EU",
            1.1,
            vec![0.9, 1.05],
            0.0008,
        )],
        anchor_state: LevelsAtAnchor {
            pc: 0.005,
            by_level,
        },
        static_correlation: FactorCorrelationMatrix::identity(vec![]).expect("empty correlation"),
        vol_state: VolState {
            factors: BTreeMap::new(),
            idiosyncratic: std::collections::BTreeMap::from([(
                IssuerId::new("ISSUER-A"),
                finstack_quant_factor::credit::hierarchy::VolModel::Sample { variance: 0.000025 },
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

fn build_bond_with_issuer() -> Bond {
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
    .expect("bond");
    bond.credit_curve_id = Some(CurveId::new("ISSUER-A-HAZ"));
    bond.attributes = Attributes::new().with_meta("credit::issuer_id", "ISSUER-A");
    bond
}

fn flat_discount(base: finstack_quant_core::dates::Date, r: f64) -> DiscountCurve {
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

fn run_metrics_based_with_model(model: Option<CreditFactorModel>) -> PnlAttribution {
    let as_of_t0 = create_date(2025, Month::January, 1).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 31).unwrap();
    let bond = build_bond_with_issuer();
    let disc_t0 = flat_discount(as_of_t0, 0.05);
    let disc_t1 = flat_discount(as_of_t1, 0.05);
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
        &[(1, 110.0), (3, 110.0), (5, 110.0), (10, 110.0)],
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
    let credit_factor_model = model.map(Box::new);
    // Request carry-decomposition metrics so MetricsBased populates
    // coupon_income / pull_to_par / roll_down / funding_cost.
    let metrics = vec![
        "theta".to_string(),
        "dv01".to_string(),
        "cs01".to_string(),
        "carry_total".to_string(),
        "coupon_income".to_string(),
        "pull_to_par".to_string(),
        "roll_down".to_string(),
        "funding_cost".to_string(),
    ];
    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: make_market_state(disc_t0, haz_t0),
            market_t1: make_market_state(disc_t1, haz_t1),
            options: finstack_quant_attribution::AttributionOptions {
                credit_factor_model,
                metrics: Some(metrics),
                ..finstack_quant_attribution::AttributionOptions::new(
                    as_of_t0,
                    as_of_t1,
                    AttributionMethod::MetricsBased,
                )
            },
        },
    };
    attribute_pnl_envelope(&AttributionEnvelope::new(spec))
        .expect("attribution should succeed")
        .result
        .attribution
}

// ───────────────────────────── Tests ─────────────────────────────

// Independent USD worksheet. Quarterly CDS2015 premiums and accrued rebates
// on a QuantLib Federal Reserve calendar give a 1.821695% terminal ACT/360
// hazard at 110 bp. Use 40% recovery and continuous 5% discounting to
// price the surviving cash plus integrated recovery of par. T+1 Street
// yield uses semiannual 30/360 on the buyer claim at Jan 2 settlement
// (excluding the detached USD 25,000 Jan 2 coupon) and direct horizon
// constant-yield repricing `VY = F_H * Q_H(y)` at Feb 3 T+1 settlement
// (VALUATIONS-BONDS-19 §4–§5). Allow a cent for bootstrap and yield-solver
// error on USD 1m.
#[test]
fn carry_coupon_total_equals_rates_plus_credit() {
    let attribution = run_metrics_based_with_model(Some(make_model()));
    let detail = attribution.carry_detail.expect("carry");
    let coupon = detail.coupon_income.expect("coupon");
    assert_usd(coupon.total, 25_000.);
    assert_usd(
        coupon.rates_part.expect("coupon rates"),
        20_515.287730967186,
    );
    assert_usd(
        coupon.credit_part.expect("coupon credit"),
        4_484.712269032813,
    );
}

#[test]
fn carry_roll_down_total_equals_rates_plus_credit() {
    let attribution = run_metrics_based_with_model(Some(make_model()));
    let detail = attribution.carry_detail.expect("carry");
    let roll = detail.roll_down.expect("roll");
    assert_usd(roll.total, 20.431622068979777);
    assert_usd(roll.rates_part.expect("roll rates"), 20.431622068979777);
    assert_usd(roll.credit_part.expect("roll credit"), 0.);
}

#[test]
fn credit_carry_total_equals_generic_levels_and_adder() {
    let attribution = run_metrics_based_with_model(Some(make_model()));
    let cc = attribution
        .credit_carry_decomposition
        .expect("credit carry");
    assert_usd(cc.credit_carry_total, 818.7005597310081);
    // The 111 bp spread comprises 55 bp generic, 27 bp rating,
    // 21 bp region and 8 bp idiosyncratic.
    let by = cc.credit_by_level;
    assert_usd(by.generic, 405.662_439_506_355_3);
    assert_eq!(by.levels.len(), 2);
    for (line, (level, key, amount)) in by.levels.iter().zip([
        ("rating", "IG", 199.143379394029),
        ("region", "IG.EU", 154.889_295_084_244_8),
    ]) {
        assert_eq!(line.level_name, level);
        assert_usd(line.total, amount);
        assert_eq!(line.by_bucket.len(), 1);
        assert_usd(line.by_bucket[key], amount);
    }
    assert_usd(by.adder_total, 59.00544574637896);
    assert!(by.adder_by_issuer.is_none());
}

#[test]
fn rates_carry_total_matches_gross_rates_source_lines() {
    let attribution = run_metrics_based_with_model(Some(make_model()));
    let detail = attribution.carry_detail.expect("carry");
    let cc = attribution
        .credit_carry_decomposition
        .expect("credit carry");
    assert_usd(attribution.carry, 4584.272681524162);
    assert_usd(detail.total, 4584.272681524162);
    assert_usd(
        detail.pull_to_par.expect("pull to par"),
        -20_436.158940544818,
    );
    assert_usd(detail.funding_cost.expect("funding"), 0.);
    assert_usd(cc.rates_carry_total, 3765.572121793154);
    assert_usd(cc.credit_carry_total, 818.7005597310081);
}

#[test]
fn carry_no_model_keeps_scalar_source_lines() {
    let attribution = run_metrics_based_with_model(None);
    assert!(attribution.credit_carry_decomposition.is_none());
    let detail = attribution.carry_detail.expect("carry");
    assert_usd(detail.total, 4584.272681524162);
    assert_usd(
        detail.pull_to_par.expect("pull to par"),
        -20_436.158940544818,
    );
    assert_usd(detail.funding_cost.expect("funding"), 0.);
    for (line, amount) in [
        (detail.coupon_income.expect("coupon"), 25_000.),
        (detail.roll_down.expect("roll"), 20.431622068979777),
    ] {
        assert_usd(line.total, amount);
        assert!(line.rates_part.is_none());
        assert!(line.credit_part.is_none());
    }
}

/// For zero and subnormal model spreads, credit belongs to the issuer adder.
#[test]
fn invariant4_holds_when_s_model_is_subnormal() {
    for adder in [0., f64::from_bits(1), 1e-16] {
        let mut model = make_model();
        model.issuer_betas = vec![issuer_row("ISSUER-A", "IG", "EU", 0., vec![0., 0.], adder)];
        let attribution = run_metrics_based_with_model(Some(model));
        let cc = attribution
            .credit_carry_decomposition
            .expect("credit carry");
        assert_usd(cc.credit_carry_total, 818.7005597310081);
        assert_usd(cc.rates_carry_total, 3765.572121793154);
        let by = cc.credit_by_level;
        assert_usd(by.generic, 0.);
        assert_eq!(by.levels.len(), 2);
        assert_usd(by.levels[0].total, 0.);
        assert_usd(by.levels[1].total, 0.);
        assert_usd(by.levels[0].by_bucket["IG"], 0.);
        assert_usd(by.levels[1].by_bucket["IG.EU"], 0.);
        assert_usd(by.adder_total, 818.7005597310081);
    }
}
/// A bare `Money` value is not a valid source line.
#[test]
fn bare_money_carry_detail_is_rejected() {
    use finstack_quant_attribution::{CarryDetail, SourceLine};
    use finstack_quant_core::dates::create_date;

    let mut attr = PnlAttribution::new(
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
        "STRICT-SOURCE-LINE",
        create_date(2025, time::Month::January, 1).unwrap(),
        create_date(2025, time::Month::January, 2).unwrap(),
        AttributionMethod::Parallel,
    );
    attr.carry = Money::new(30.0, Currency::USD).expect("valid money fixture");
    attr.carry_detail = Some(CarryDetail {
        total: Money::new(30.0, Currency::USD).expect("valid money fixture"),
        coupon_income: Some(SourceLine::scalar(
            Money::new(25.0, Currency::USD).expect("valid money fixture"),
        )),
        pull_to_par: None,
        roll_down: Some(SourceLine::scalar(
            Money::new(5.0, Currency::USD).expect("valid money fixture"),
        )),
        funding_cost: None,
    });

    // Serialize then replace the typed source lines with invalid bare Money.
    let mut value = serde_json::to_value(&attr).expect("serialize");
    for key in ["coupon_income", "roll_down"] {
        let line = &mut value["carry_detail"][key];
        *line = line.get("total").expect("typed source line").clone();
    }
    serde_json::from_value::<PnlAttribution>(value)
        .expect_err("bare Money source lines must be rejected");
}
