//! Tests for bucket filtering on volatility and base correlation surfaces.

use finstack_quant_core::dates::{Date, DayCount, DayCountContextState, VolatilityClock};
use finstack_quant_core::market_data::bumps::BumpSpec;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
use finstack_quant_scenarios::{ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec};
use time::Month;

#[test]
fn test_vol_bucket_filtering_by_tenor() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let clock = VolatilityClock::new(
        base_date,
        DayCount::Act365F,
        DayCountContextState::default(),
    )
    .expect("valid clock");
    // ACT/365F from Jan 1, 2025 spans 90, 181, 365 and 730 days respectively.
    let (t_3m, t_6m, t_1y, t_2y) = (0.2465753424657534, 0.4958904109589041, 1.0, 2.0);

    // Create volatility surface with multiple expiries and strikes
    let surface = VolSurface::builder("SPX")
        .expiries(&[t_3m, t_6m, t_1y, t_2y]) // 3M, 6M, 1Y, 2Y
        .secondary_values(&[90.0, 100.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiry_clock(clock)
        .row(&[0.20, 0.18, 0.22]) // 3M row
        .row(&[0.21, 0.19, 0.23]) // 6M row
        .row(&[0.22, 0.20, 0.24]) // 1Y row
        .row(&[0.23, 0.21, 0.25]) // 2Y row
        .build()
        .unwrap();

    let mut market = MarketContext::new().insert_surface(surface);

    // Shock only the 1Y tenor (+10% vol)
    let scenario = ScenarioSpec {
        id: "vol_bucket_tenor".into(),
        name: Some("Vol Bucket by Tenor".into()),
        description: None,
        operations: vec![OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "SPX".into(),
            expiries: Some(vec!["1Y".into()]),
            secondary: None, // All strikes at 1Y
            pct: 10.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    // Verify shocked surface: only 1Y row shocked +10%; 3M, 6M, 2Y unchanged across all strikes.
    let shocked_surface = market.get_surface("SPX").unwrap();
    for (expiry, label, expected_row) in [
        (t_3m, "3M", [0.20, 0.18, 0.22]),
        (t_6m, "6M", [0.21, 0.19, 0.23]),
        (t_1y, "1Y", [0.242, 0.22, 0.264]),
        (t_2y, "2Y", [0.23, 0.21, 0.25]),
    ] {
        for (strike, expected) in [90.0, 100.0, 110.0].into_iter().zip(expected_row) {
            let actual = finstack_quant_models::volatility::get_surface_vol(
                &shocked_surface,
                expiry,
                strike,
            )
            .expect("grid point lookup should succeed");
            assert!(
                (actual - expected).abs() < 1e-12,
                "{label} strike={strike}: expected {expected}, got {actual}"
            );
        }
    }
}

#[test]
fn test_vol_bucket_filtering_by_strike() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let surface = VolSurface::builder("SPX")
        .expiries(&[0.5, 1.0]) // Need at least 2 expiries
        .secondary_values(&[90.0, 100.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.21, 0.19, 0.23]) // 6M row
        .row(&[0.22, 0.20, 0.24]) // 1Y row
        .build()
        .unwrap();

    let mut market = MarketContext::new().insert_surface(surface);

    // Shock only 100 strike
    let scenario = ScenarioSpec {
        id: "vol_bucket_strike".into(),
        name: Some("Vol Bucket by Strike".into()),
        description: None,
        operations: vec![OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "SPX".into(),
            expiries: None,
            secondary: Some(finstack_quant_scenarios::VolSurfaceFilter {
                axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                values: vec![100.0],
            }),
            pct: 20.0, // +20% vol
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    // Verify 100 strike is shocked (+20%) and 90/110 are unchanged on both rows.
    let shocked_surface = market.get_surface("SPX").unwrap();
    for (expiry, row) in [(0.5, [0.21, 0.228, 0.23]), (1.0, [0.22, 0.24, 0.24])] {
        for (strike, expected) in [90.0, 100.0, 110.0].into_iter().zip(row) {
            let actual = finstack_quant_models::volatility::get_surface_vol(
                &shocked_surface,
                expiry,
                strike,
            )
            .expect("grid point lookup should succeed");
            assert!(
                (actual - expected).abs() < 1e-12,
                "expiry={expiry} strike={strike}: expected {expected}, got {actual}"
            );
        }
    }
}

#[test]
fn test_vol_bucket_unfiltered_is_multiplicative() {
    // No tenor/strike filters means "all buckets". Execution must match the
    // adapter's multiplicative preview: vol × (1 + pct/100)
    // .
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let surface = VolSurface::builder("SPX")
        .expiries(&[0.5, 1.0])
        .secondary_values(&[90.0, 100.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.21, 0.19, 0.23]) // 6M row
        .row(&[0.22, 0.20, 0.24]) // 1Y row
        .build()
        .unwrap();
    let preview = surface
        .apply_bucket_bump(None, None, BumpSpec::multiplier(1.10))
        .unwrap();

    let mut market = MarketContext::new().insert_surface(surface);

    let scenario = ScenarioSpec {
        id: "vol_bucket_all".into(),
        name: Some("Vol Bucket All".into()),
        description: None,
        operations: vec![OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "SPX".into(),
            expiries: None,
            secondary: None,
            pct: 10.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    let shocked_surface = market.get_surface("SPX").unwrap();
    for &(expiry, strike, expected) in
        &[(0.5, 90.0, 0.231), (0.5, 100.0, 0.209), (1.0, 110.0, 0.264)]
    {
        let shocked =
            finstack_quant_models::volatility::get_surface_vol(&shocked_surface, expiry, strike)
                .unwrap();
        assert!(
            (shocked - expected).abs() < 1e-12,
            "expected multiplicative shock at ({expiry}, {strike}): {}, got {shocked}",
            expected
        );
        // Preview ≡ execution
        let previewed =
            finstack_quant_models::volatility::get_surface_vol(&preview, expiry, strike).unwrap();
        assert!((previewed - expected).abs() < 1e-12);
        assert!((shocked - previewed).abs() < 1e-12);
    }
}

#[test]
fn calibrated_seven_percent_knot_is_addressable_at_700bp() {
    use finstack_quant_calibration::api::{engine::calibrate, validate::parse_envelope};

    let envelope = parse_envelope(include_str!(
        "../../../calibration/examples/market_bootstrap/05_cdx_base_correlation.json"
    ))
    .expect("CDX calibration envelope");
    let result = calibrate(&envelope).expect("calibrate from fractional tranche quotes");
    let mut market =
        MarketContext::try_from(result.result.final_market).expect("calibrated market");
    let id = "CDX-NA-IG-46_CORR";
    let original = market.get_base_correlation(id).expect("fitted curve");
    assert_eq!(original.detachment_points(), &[3.0, 7.0, 10.0, 15.0, 30.0]);
    // This example's tranche quotes were synthesized by the same pricing
    // library. Check addressing and index rebinding on the calibrated output.
    // The independent numerical case below uses explicit market quotes.
    let scenario = ScenarioSpec {
        id: "fitted_knot".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::BaseCorrBucketPts {
            surface_id: id.into(),
            detachment_bp: Some(vec![700]),
            points: 0.005,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: time::macros::date!(2026 - 05 - 08),
    };
    let report = ScenarioEngine::default()
        .apply(&scenario, &mut ctx)
        .expect("700 bp shock");
    assert!(report.warnings.is_empty());
    let curve = market.get_base_correlation(id).expect("bumped curve");
    let finstack_quant_scenarios::ShockMagnitude::BaseCorrelation {
        index_id,
        bindings,
        fit_fingerprint,
        detachments_bp,
        value,
        ..
    } = &report.applied_shocks[0].shock
    else {
        panic!("missing calibrated delivery");
    };
    // Inputs are the literal CDX series, maturity and quote set of the
    // calibration envelope. The historical fit identity survives a shock.
    assert_eq!(index_id.as_str(), "CDX-NA-IG-46");
    assert_eq!(bindings.len(), 1);
    assert_eq!(bindings[0].series, 46);
    assert_eq!(bindings[0].index_version, 1);
    assert_eq!(bindings[0].maturity, time::macros::date!(2031 - 06 - 20));
    assert_eq!(
        bindings[0].market_origin,
        time::macros::date!(2026 - 05 - 08)
    );
    assert_eq!(
        bindings[0].quote_ids,
        [
            "CDX-IG-46-0-3",
            "CDX-IG-46-3-7",
            "CDX-IG-46-7-10",
            "CDX-IG-46-10-15",
            "CDX-IG-46-15-30",
        ]
    );
    assert_eq!(detachments_bp.as_deref(), Some([700].as_slice()));
    assert_eq!(value.to_bits(), 0.005_f64.to_bits());
    let source_identity = original
        .get_fit_fingerprint()
        .expect("the calibrated source has a fit identity");
    assert_eq!(fit_fingerprint.as_deref(), Some(source_identity));
    assert_eq!(curve.get_fit_fingerprint(), Some(source_identity));
    assert_eq!(curve.detachment_points(), &[3., 7., 10., 15., 30.]);
    assert!(curve.correlations()[1] > original.correlations()[1]);
    for i in [0, 2, 3, 4] {
        assert_eq!(curve.correlations()[i], original.correlations()[i]);
    }
    let index = market
        .get_credit_index("CDX-NA-IG-46")
        .expect("rebound index");
    assert_eq!(
        index.base_correlation_curve().correlations(),
        curve.correlations()
    );

    // Author the same five detachments and the 700 bp selection on an
    // independently quoted ladder. The shock adds 0.005 to the 7% knot.
    use finstack_quant_core::market_data::term_structures::{CreditIndexData, HazardCurve};
    use std::sync::Arc;
    let as_of = time::macros::date!(2026 - 05 - 08);
    let hazard = Arc::new(
        HazardCurve::builder("CDX-NA-IG-46")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.4)
            .knots([(1., 0.01), (5., 0.02)])
            .build()
            .unwrap(),
    );
    let quotes = Arc::new(
        BaseCorrelationCurve::builder(id)
            .knots([
                (3., 0.20),
                (7., 0.21),
                (10., 0.22),
                (15., 0.23),
                (30., 0.24),
            ])
            .build()
            .unwrap(),
    );
    let index = CreditIndexData::builder()
        .homogeneous(125, 0.4)
        .index_credit_curve(Arc::clone(&hazard))
        .base_correlation_curve(Arc::clone(&quotes))
        .numeric_tranche(
            46,
            1,
            time::macros::date!(2031 - 06 - 20),
            as_of,
            finstack_quant_models::correlation::CopulaSpec::Gaussian
                .fingerprint()
                .unwrap(),
        )
        .build()
        .unwrap();
    let mut quoted = MarketContext::new()
        .insert(hazard)
        .unwrap()
        .insert(quotes)
        .unwrap()
        .insert_credit_index("CDX-NA-IG-46", index)
        .unwrap();
    assert_eq!(
        quoted.get_base_correlation(id).unwrap().correlations(),
        &[0.20, 0.21, 0.22, 0.23, 0.24]
    );
    let mut ctx = ExecutionContext {
        market: &mut quoted,
        as_of,
        instruments: None,
        calendar: None,
        model: None,
    };
    ScenarioEngine::default()
        .apply(&scenario, &mut ctx)
        .unwrap();
    let expected = [0.2, 0.215, 0.22, 0.23, 0.24];
    assert_eq!(
        quoted.get_base_correlation(id).unwrap().correlations(),
        &expected
    );
    assert_eq!(
        quoted
            .get_credit_index("CDX-NA-IG-46")
            .unwrap()
            .base_correlation_curve()
            .correlations(),
        &expected
    );
}

#[test]
fn test_basecorr_bucket_filtering() {
    // Create base correlation curve
    let basecorr = BaseCorrelationCurve::builder("CDX_IG")
        .knots(vec![
            (0.07, 0.20),
            (3.0, 0.25),  // 3% detachment
            (7.0, 0.45),  // 7% detachment
            (10.0, 0.60), // 10% detachment
        ])
        .build()
        .unwrap();

    let mut market = MarketContext::new()
        .insert(basecorr)
        .expect("insert market curve");
    crate::common::bind_cdx(&mut market);

    // Shock only 7% detachment (+5 correlation points)
    let scenario = ScenarioSpec {
        id: "basecorr_bucket".into(),
        name: Some("Base Corr Bucket".into()),
        description: None,
        operations: vec![OperationSpec::BaseCorrBucketPts {
            surface_id: "CDX_IG".into(),
            detachment_bp: Some(vec![700]), // 7% = 700bp. Adapter converts 700 -> 7.0
            points: 0.05,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    // Verify shocked curve
    let shocked_curve = market.get_base_correlation("CDX_IG").unwrap();

    // 7% should be shocked
    let shocked_7 = shocked_curve
        .get_correlation(7.0)
        .expect("valid detachment");
    assert_eq!(shocked_curve.correlations(), &[0.20, 0.25, 0.50, 0.60]);
    let expected = 0.50;
    assert!(
        (shocked_7 - expected).abs() < 1e-12,
        "Expected 7% shock: {}, got {}",
        expected,
        shocked_7
    );

    // 3% should be unchanged
    let unchanged_3 = shocked_curve
        .get_correlation(3.0)
        .expect("valid detachment");
    assert!(
        (unchanged_3 - 0.25).abs() < 1e-12,
        "3% should be unchanged: expected 0.25, got {}",
        unchanged_3
    );
}

#[test]
fn test_basecorr_bucket_filtering_uses_tight_detachment_match() {
    let basecorr = BaseCorrelationCurve::builder("CDX_IG")
        .knots(vec![
            (3.0, 0.25),  // 3% detachment
            (3.75, 0.30), // 3.75% detachment
            (7.0, 0.45),  // 7% detachment
        ])
        .build()
        .unwrap();

    let mut market = MarketContext::new()
        .insert(basecorr)
        .expect("insert market curve");
    crate::common::bind_cdx(&mut market);

    let scenario = ScenarioSpec {
        id: "basecorr_tight_bucket".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::BaseCorrBucketPts {
            surface_id: "CDX_IG".into(),
            detachment_bp: Some(vec![300]),
            points: 0.05,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    let shocked_curve = market.get_base_correlation("CDX_IG").unwrap();
    assert!(
        (shocked_curve
            .get_correlation(3.0)
            .expect("valid detachment")
            - 0.30)
            .abs()
            < 1e-12
    );
    assert!(
        (shocked_curve
            .get_correlation(3.75)
            .expect("valid detachment")
            - 0.30)
            .abs()
            < 1e-12,
        "3.75% bucket must not be shocked by a 3% detachment request"
    );
}

#[test]
fn test_basecorr_bucket_filtering_rejects_excessive_and_unmatched_shocks() {
    let basecorr = BaseCorrelationCurve::builder("CDX_IG")
        .knots(vec![(3.0, 0.98), (7.0, 0.99)])
        .build()
        .unwrap();

    let mut market = MarketContext::new()
        .insert(basecorr)
        .expect("insert market curve");
    crate::common::bind_cdx(&mut market);
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let engine = ScenarioEngine::default();

    let clamp_scenario = ScenarioSpec {
        id: "basecorr_clamp".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::BaseCorrBucketPts {
            surface_id: "CDX_IG".into(),
            detachment_bp: Some(vec![300]),
            points: 0.05,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };
    let clamp_err = engine
        .apply(&clamp_scenario, &mut ctx)
        .expect_err("excessive base-corr bucket shift must fail");
    assert!(
        matches!(
            clamp_err,
            finstack_quant_scenarios::Error::Core(finstack_quant_core::Error::Validation(_))
        ),
        "unexpected error: {clamp_err:?}"
    );
    assert!(
        clamp_err
            .to_string()
            .contains("base correlation must be finite and in [0, 1]"),
        "{clamp_err}"
    );

    let no_match_scenario = ScenarioSpec {
        id: "basecorr_no_match".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::BaseCorrBucketPts {
            surface_id: "CDX_IG".into(),
            detachment_bp: Some(vec![300, 500]),
            points: 0.02,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let no_match_err = engine
        .apply(&no_match_scenario, &mut ctx)
        .expect_err("unmatched detachment must fail");
    assert!(
        matches!(
            no_match_err,
            finstack_quant_scenarios::Error::Core(finstack_quant_core::Error::Validation(_))
        ),
        "unexpected error: {no_match_err:?}"
    );
    assert!(
        no_match_err
            .to_string()
            .contains("unknown detachment 5% on CDX_IG"),
        "{no_match_err}"
    );
    assert_eq!(
        ctx.market
            .get_base_correlation("CDX_IG")
            .unwrap()
            .correlations(),
        &[0.98, 0.99]
    );
}

#[test]
fn exact_volatility_selectors_keep_source_clock_and_record_each_selected_sigma() {
    use finstack_quant_scenarios::{ShockMagnitude, ShockUnit, VolCellChange};
    use time::macros::date;

    // ACT/360 from Jan 1 to Apr 1, 2025 spans exactly 90 days. A 1M
    // unadjusted tenor from Mar 1 resolves to the same source quarter.
    let clock = VolatilityClock::new(
        date!(2025 - 01 - 01),
        DayCount::Act360,
        DayCountContextState::default(),
    )
    .expect("ACT/360 clock");
    let grid = VolSurface::builder("SWPN")
        .expiries(&[0.25, 0.5])
        .secondary_axis(VolSurfaceAxis::Tenor)
        .secondary_values(&[2.0, 5.0])
        .quote_type(VolQuoteType::Normal)
        .interpolation_mode(VolInterpolationMode::TotalVariance)
        .expiry_clock(clock)
        .row(&[0.20, 0.30])
        .row(&[0.0, 0.40])
        .build()
        .expect("valid term grid");
    let mut market = MarketContext::new().insert_surface(grid);
    let spec = ScenarioSpec::from_json(r#"{
        "id":"exact",
        "operations":[
            {"kind":"vol_surface_bucket_pct","vol_surface_id":"SWPN","expiries":["2025-04-01"],"secondary":{"axis":"tenor","values":[5]},"pct":-100},
            {"kind":"vol_surface_bucket_pct","vol_surface_id":"SWPN","expiries":["2025-03-01+1M"],"secondary":{"axis":"tenor","values":[5]},"pct":10},
            {"kind":"vol_surface_bucket_pct","vol_surface_id":"SWPN","expiries":["time:0.5"],"secondary":{"axis":"tenor","values":[5,2]},"pct":-50}
        ]
    }"#).expect("checked selector ingress");
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 02 - 01),
    };
    let report = ScenarioEngine::default()
        .apply(&spec, &mut ctx)
        .expect("exact source coordinates");
    assert_eq!(report.changed_actions, 2);
    assert_eq!(report.unchanged_actions, 1);
    assert_eq!(report.changed_effects, 2);
    let delivered = market.get_surface("SWPN").expect("published surface");
    // SCENARIOS-009: only the second quote is wiped out, a further
    // increase leaves it zero, and halving .40 gives exactly .20.
    assert_eq!(delivered.vols(), &[0.20, 0.0, 0.0, 0.20]);
    assert_eq!(
        delivered.interpolation_mode(),
        VolInterpolationMode::TotalVariance
    );
    assert_eq!(
        delivered
            .expiry_clock()
            .expect("clock")
            .get_reference_date(),
        date!(2025 - 01 - 01)
    );
    let [first, second, last] = report.applied_shocks.as_slice() else {
        panic!("all three deliveries, including the unchanged quote, must be reported")
    };
    assert!(matches!(&first.shock, ShockMagnitude::VolBucket {
        axis: VolSurfaceAxis::Tenor, quote_type: VolQuoteType::Normal,
        value: -100.0, factor: 0.0, unit: ShockUnit::Percent, cells, ..
    } if cells == &[VolCellChange { expiry_years: 0.25, secondary_value: 5.0, before: 0.30, after: 0.0 }]));
    assert!(
        matches!(&second.shock, ShockMagnitude::VolBucket { factor: 1.1, cells, .. }
        if cells == &[VolCellChange { expiry_years: 0.25, secondary_value: 5.0, before: 0.0, after: 0.0 }])
    );
    assert!(
        matches!(&last.shock, ShockMagnitude::VolBucket { factor: 0.5, cells, .. }
        if cells == &[
            VolCellChange { expiry_years: 0.5, secondary_value: 2.0, before: 0.0, after: 0.0 },
            VolCellChange { expiry_years: 0.5, secondary_value: 5.0, before: 0.40, after: 0.20 },
        ])
    );
}

#[test]
fn volatility_empty_selection_still_checks_both_filters_and_resolved_collisions() {
    use finstack_quant_scenarios::{ShockMagnitude, VolSurfaceFilter, Warning};
    use time::macros::date;

    let as_of = date!(2025 - 01 - 01);
    let clock = VolatilityClock::new(as_of, DayCount::Act360, DayCountContextState::default())
        .expect("ACT/360");
    let grid = VolSurface::builder("SPX")
        .expiries(&[0.25])
        .secondary_axis(VolSurfaceAxis::Strike)
        .secondary_values(&[100.0])
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiry_clock(clock)
        .row(&[0.2])
        .build()
        .expect("one stored quote");
    let mut market = MarketContext::new().insert_surface(grid);
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    let scenario = |expiries, axis, values| ScenarioSpec {
        id: "empty-check".into(),
        operations: vec![OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "SPX".into(),
            expiries: Some(expiries),
            secondary: Some(VolSurfaceFilter { axis, values }),
            pct: 0.0,
        }],
        ..Default::default()
    };
    let engine = ScenarioEngine::default();
    for (spec, message) in [
        (
            scenario(vec![], VolSurfaceAxis::Strike, vec![100.00000000000001]),
            "matches no stored",
        ),
        (
            scenario(
                vec!["time:0.25000000000000006".into()],
                VolSurfaceAxis::Strike,
                vec![],
            ),
            "matches no stored",
        ),
        (
            scenario(
                vec!["2025-04-01".into(), "time:0.25".into()],
                VolSurfaceAxis::Strike,
                vec![],
            ),
            "duplicate",
        ),
        (
            scenario(
                vec!["2025-04-01".into(), "3M".into()],
                VolSurfaceAxis::Strike,
                vec![],
            ),
            "duplicate",
        ),
        (scenario(vec![], VolSurfaceAxis::Tenor, vec![]), "axis"),
        (
            scenario(vec![], VolSurfaceAxis::Strike, vec![100.0, 100.0]),
            "duplicate",
        ),
    ] {
        let error = engine
            .apply(&spec, &mut ctx)
            .expect_err("invalid selector")
            .to_string();
        assert!(error.contains(message), "{error}");
    }
    let report = engine
        .apply(
            &scenario(vec![], VolSurfaceAxis::Strike, vec![100.0]),
            &mut ctx,
        )
        .expect("explicit empty selection");
    assert!(matches!(
        &report.warnings[..],
        [Warning::VolSurfaceBucketEmptySelection { .. }]
    ));
    assert!(
        matches!(&report.applied_shocks[0].shock, ShockMagnitude::VolBucket { cells, .. } if cells.is_empty())
    );
    assert_eq!(report.changed_effects, 0);
    assert_eq!(report.unchanged_actions, 1);
    assert!(report.changes.market_targets.is_empty());
    assert_eq!(
        ctx.market.get_surface("SPX").expect("unchanged").vols(),
        &[0.2]
    );
}

#[test]
fn volatility_positive_underflow_and_overflow_abort_earlier_shocks() {
    use time::macros::date;
    // The least positive binary64 sigma halves to a tie rounded to zero.
    // Doubling the largest finite sigma overflows. Neither is an elected zero.
    for (quote, pct, message) in [(5e-324, -50.0, "underflowed"), (f64::MAX, 100.0, "finite")] {
        let surface = VolSurface::flat(
            "EDGE",
            quote,
            VolSurfaceAxis::Strike,
            VolQuoteType::BlackLognormal,
        )
        .expect("finite sigma");
        let original = VolSurface::flat(
            "FIRST",
            0.2,
            VolSurfaceAxis::Strike,
            VolQuoteType::BlackLognormal,
        )
        .expect("finite sigma");
        let mut market = MarketContext::new()
            .insert_surface(original)
            .insert_surface(surface);
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: date!(2025 - 01 - 01),
        };
        let spec = ScenarioSpec {
            id: "range".into(),
            operations: vec![
                OperationSpec::VolSurfaceParallelPct {
                    vol_surface_id: "FIRST".into(),
                    pct: -100.0,
                },
                OperationSpec::VolSurfaceParallelPct {
                    vol_surface_id: "EDGE".into(),
                    pct,
                },
            ],
            ..Default::default()
        };
        let error = ScenarioEngine::default()
            .apply(&spec, &mut ctx)
            .expect_err("sigma range")
            .to_string();
        assert!(error.contains(message), "{error}");
        assert_eq!(
            market.get_surface("FIRST").expect("rollback").vols(),
            &[0.2]
        );
        assert_eq!(
            market.get_surface("EDGE").expect("rejected").vols(),
            &[quote]
        );
    }
}

#[test]
fn base_correlation_requires_a_qualified_source_even_for_zero_and_empty_filters() {
    use time::macros::date;
    let curve = BaseCorrelationCurve::builder("CDX_IG")
        .knots([(3.0, 0.25), (7.0, 0.45), (10.0, 0.60)])
        .build()
        .unwrap();
    let mut market = MarketContext::new().insert(curve).unwrap();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let engine = ScenarioEngine::default();
    let shock = |detachment_bp, points| {
        crate::common::scenario(vec![OperationSpec::BaseCorrBucketPts {
            surface_id: "CDX_IG".into(),
            detachment_bp,
            points,
        }])
    };
    for action in [
        shock(None, 0.05),
        shock(Some(vec![700]), 0.0),
        shock(Some(vec![]), 0.05),
    ] {
        let err = engine.apply(&action, &mut ctx).expect_err("unbound source");
        assert!(
            err.to_string().contains("no qualified tranche binding"),
            "{err}"
        );
    }
    crate::common::bind_cdx(ctx.market);
    ctx.as_of = date!(2024 - 12 - 31);
    let err = engine
        .apply(&shock(None, 0.0), &mut ctx)
        .expect_err("future source");
    assert!(err.to_string().contains("originates after"), "{err}");
    ctx.as_of = date!(2025 - 01 - 01);
    for action in [shock(Some(vec![]), 0.05), shock(Some(vec![700]), 0.0)] {
        let report = engine.apply(&action, &mut ctx).unwrap();
        assert_eq!(report.operations_applied, 0);
        assert!(report.changes.market_targets.is_empty());
    }
    let err = engine
        .apply(&shock(Some(vec![701]), 0.0), &mut ctx)
        .expect_err("off-grid");
    assert!(err.to_string().contains("unknown detachment"), "{err}");
    assert_eq!(
        ctx.market
            .get_base_correlation("CDX_IG")
            .unwrap()
            .correlations(),
        &[0.25, 0.45, 0.60]
    );
}

#[test]
fn base_correlation_rebinds_the_tranche_pricer_at_both_gaussian_limits() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::term_structures::{
        CreditIndexData, DiscountCurve, HazardCurve,
    };
    use finstack_quant_core::money::Money;
    use finstack_quant_models::correlation::CopulaSpec;
    use finstack_quant_scenarios::{DetachmentChange, ShockMagnitude};
    use finstack_quant_valuations::instruments::PayReceive;
    use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::{
        CdsTranche, CdsTrancheParams, CdsTranchePricer, TrancheSchedule, TrancheSettlement,
        TrancheTerms,
    };
    use std::sync::Arc;
    use time::macros::date;
    let as_of = date!(2025 - 03 - 19);
    let maturity = date!(2025 - 03 - 20);
    let start = date!(2024 - 12 - 20);
    let hazard =
        Arc::new(HazardCurve::flat("POOL-HZ", as_of, 0.0365, 0.0, DayCount::Act365F).unwrap());
    let corr = Arc::new(
        BaseCorrelationCurve::builder("POOL-BC")
            .knots([(50., 0.0)])
            .build()
            .unwrap(),
    );
    let pool = CreditIndexData::builder()
        .homogeneous(2, 0.0)
        .index_credit_curve(Arc::clone(&hazard))
        .base_correlation_curve(Arc::clone(&corr))
        .numeric_tranche(
            42,
            1,
            maturity,
            as_of,
            CopulaSpec::Gaussian.fingerprint().unwrap(),
        )
        .build()
        .unwrap();
    let mut market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0., DayCount::Act365F).unwrap())
        .unwrap()
        .insert(hazard)
        .unwrap()
        .insert(corr)
        .unwrap()
        .insert_credit_index("POOL", pool)
        .unwrap();
    let params = CdsTrancheParams::gaussian(
        "POOL",
        42,
        0.,
        50.,
        Money::from((1_000_000_i64, Currency::USD)),
        maturity,
        0.,
    )
    .unwrap();
    let tranche = CdsTranche::new(
        "FIRST",
        &params,
        TrancheSchedule::Quarterly {
            first_accrual_day: start,
            calendar_id: "weekends_only".into(),
        },
        TrancheTerms {
            first_covered_day: start,
            settlement: TrancheSettlement::same_day(),
        },
        "USD-OIS",
        "POOL",
        PayReceive::Pay,
    )
    .unwrap();
    // Two equal names, zero recovery, first loss exhausted on either default.
    // One ACT/365F day gives integrated intensity 0.0001. Zero coupon and
    // discounting give USD 1m times 1-exp(-0.0002) under independence,
    // and 1-exp(-0.0001) at perfect dependence. Decimal exponential values
    // below allow 1e-8 USD for binary64 arithmetic and Money conversion.
    let pricer = CdsTranchePricer::gaussian();
    let opening = pricer.price_tranche(&tranche, &market, as_of).unwrap();
    assert!(
        (opening.amount() - 199.98000133326667).abs() <= 1e-8,
        "{opening:?}"
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    let scenario = crate::common::scenario(vec![OperationSpec::BaseCorrBucketPts {
        surface_id: "POOL-BC".into(),
        detachment_bp: Some(vec![5000]),
        points: 1.0,
    }]);
    let report = ScenarioEngine::default()
        .apply(&scenario, &mut ctx)
        .unwrap();
    let ShockMagnitude::BaseCorrelation {
        index_id,
        bindings,
        levels,
        ..
    } = &report.applied_shocks[0].shock
    else {
        panic!("missing delivered correlation");
    };
    assert_eq!(index_id.as_str(), "POOL");
    assert_eq!(bindings[0].maturity, maturity);
    assert_eq!(
        levels,
        &[DetachmentChange {
            detachment_pct: 50.,
            before: 0.,
            after: 1.
        }]
    );
    let outward = crate::common::scenario(vec![OperationSpec::BaseCorrParallelPts {
        surface_id: "POOL-BC".into(),
        points: 1e-30,
    }]);
    let error = ScenarioEngine::default()
        .apply(&outward, &mut ctx)
        .expect_err("a positive shift at perfect dependence must not round to a silent no-op");
    assert!(error.to_string().contains("correlation exceeds one"));
    let final_price = pricer.price_tranche(&tranche, &market, as_of).unwrap();
    assert!(
        (final_price.amount() - 99.9950001666625).abs() <= 1e-8,
        "{final_price:?}"
    );
}

#[test]
fn shifted_vol_sigma_replay_preserves_displacements_order_and_cancelled_effects() {
    use finstack_quant_scenarios::{ApplicationResult, ScenarioOptions, apply_scenario};
    use time::macros::date;
    let grid = VolSurface::builder("SHIFT")
        .expiries(&[0.25, 0.5])
        .secondary_axis(VolSurfaceAxis::Strike)
        .secondary_values(&[-0.01])
        .quote_type(VolQuoteType::ShiftedBlackLognormal)
        .displacements(&[0.04, 0.02])
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20])
        .row(&[0.30])
        .build()
        .expect("positive displaced strike in each row");
    let spec = ScenarioSpec::from_json(r#"{
        "id":"ordered",
        "operations":[
            {"kind":"vol_surface_parallel_pct","vol_surface_id":"SHIFT","pct":100},
            {"kind":"vol_surface_bucket_pct","vol_surface_id":"SHIFT","expiries":["time:0.5"],"secondary":{"axis":"strike","values":[-0.01]},"pct":-50}
        ]
    }"#).expect("exact selectors");
    let options = ScenarioOptions {
        replay_build_id: Some("shifted-grid-test".into()),
        ..Default::default()
    };
    let application = apply_scenario(
        &spec,
        MarketContext::new().insert_surface(grid),
        date!(2025 - 01 - 01),
        None,
        None,
        None,
        Some(options),
    )
    .expect("application");
    let json = serde_json::to_string(application.to_envelope()).expect("serialize");
    let restored = ApplicationResult::from_json(&json).expect("admitted snapshot");
    let replay = restored.replay("shifted-grid-test").expect("replay");
    // Doubling both quotes, then halving the second, leaves the second
    // unchanged overall. Scaling by powers of two is exact at these levels.
    for result in [application, restored, replay] {
        let surface = result.market.get_surface("SHIFT").expect("published");
        assert_eq!(surface.vols(), &[0.40, 0.30]);
        assert_eq!(surface.displacements(), Some([0.04, 0.02].as_slice()));
        assert_eq!(result.report.changed_actions, 2);
        assert_eq!(result.report.changed_effects, 3);
    }
}

#[test]
fn elected_calendar_diagnostic_reports_matched_forward_coverage_on_delivered_volatility() {
    use finstack_quant_models::volatility::arbitrage::{
        ArbitrageCheckConfig, ArbitrageStatus, ArbitrageType, check_surface,
    };
    use time::macros::date;

    let grid = VolSurface::builder("EQ")
        .expiries(&[1.0, 2.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .secondary_values(&[80.0, 100.0, 120.0])
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20, 0.20, 0.20])
        .row(&[0.30, 0.20, 0.30])
        .build()
        .expect("unshifted Black grid");
    let spec = ScenarioSpec::from_json(r#"{
        "id":"matched",
        "operations":[{"kind":"vol_surface_bucket_pct","vol_surface_id":"EQ","expiries":["time:2"],"secondary":{"axis":"strike","values":[100]},"pct":-50}]
    }"#).expect("exact strike");
    let mut market = MarketContext::new().insert_surface(grid);
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let report = ScenarioEngine::default()
        .apply(&spec, &mut ctx)
        .expect("sigma delivered");
    assert!(report.warnings.is_empty());
    let source = market.get_surface("EQ").expect("shocked grid");
    // Deterministic proportional carry with forwards 100 and 110.
    // The common K/F union is 4/5, 10/11, 1 and 12/11. Only 10/11
    // falls: total variance .04 at 1Y and .02 at 2Y, after halving
    // sigma at K=100. Allow 1e-15 for binary64 variance arithmetic.
    let diagnostic = check_surface(
        &source,
        &ArbitrageCheckConfig {
            forward_prices: Some(vec![100.0, 110.0]),
            total_variance_abs_tol: Some(0.0),
            ..Default::default()
        },
    )
    .expect("selected calendar diagnostic");
    assert_eq!(diagnostic.status, ArbitrageStatus::Failed);
    assert_eq!(diagnostic.coverage.len(), 1);
    assert_eq!(diagnostic.coverage[0].evaluated, 4);
    assert_eq!(diagnostic.coverage[0].required, 4);
    assert_eq!(diagnostic.violations.len(), 1);
    let breach = &diagnostic.violations[0];
    assert_eq!(breach.violation_type, ArbitrageType::CalendarSpread);
    assert_eq!(breach.location.expiry, 2.0);
    assert_eq!(breach.location.strike, 100.0);
    assert!((breach.magnitude - 0.02).abs() <= 1e-15);
    assert_eq!(source.vols(), &[0.2, 0.2, 0.2, 0.3, 0.1, 0.3]);
}

#[test]
fn vol_shock_binds_only_the_sampled_grid_and_preserves_its_fx_construction() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::surfaces::{
        FxDeltaVolSurface, FxDeltaVolSurfaceParams, VolConstruction,
    };
    use finstack_quant_core::money::fx::CurrencyPair;
    use finstack_quant_models::volatility::materialize_fx_delta_surface;
    use finstack_quant_scenarios::{ApplicationResult, apply_scenario};
    use time::macros::date;

    let as_of = date!(2025 - 01 - 01);
    let delta = FxDeltaVolSurface::from_params(FxDeltaVolSurfaceParams {
        id: "EURUSD".into(),
        pair: CurrencyPair::new(Currency::EUR, Currency::USD).expect("distinct currencies"),
        expiries: vec![1.0],
        atm_vols: vec![0.09],
        rr_25d: vec![0.0],
        bf_25d: vec![0.0],
        rr_10d: None,
        bf_10d: None,
        expiry_clock: None,
    })
    .expect("flat delta smile");
    let source = MarketContext::new().insert_fx_delta_vol_surface(delta.clone());
    let spec = |pct| ScenarioSpec {
        id: "sampled".into(),
        operations: vec![OperationSpec::VolSurfaceParallelPct {
            vol_surface_id: "EURUSD".into(),
            pct,
        }],
        ..Default::default()
    };
    let Err(wrong_source) =
        apply_scenario(&spec(0.0), source.clone(), as_of, None, None, None, None)
    else {
        panic!("a zero shock still requires the grid")
    };
    assert!(wrong_source.to_string().contains("FxDeltaVolSurface"));

    // With zero risk reversal and butterfly, both 25-delta wing vols
    // equal the 9% ATM quote. Doubling at fixed strikes gives exactly
    // 18% at each pillar. The delta source remains at its opening level.
    let grid =
        materialize_fx_delta_surface(&delta, &[1.1], VolInterpolationMode::Vol, "EURUSD", 1e-3)
            .expect("three native strike pillars");
    let result = apply_scenario(
        &spec(100.0),
        source.insert_surface(grid),
        as_of,
        None,
        None,
        None,
        None,
    )
    .expect("same identifier in distinct volatility namespaces");
    let json = serde_json::to_string(result.to_envelope()).expect("serialize grid lineage");
    let restored = ApplicationResult::from_json(&json).expect("admissible shocked grid");
    for snapshot in [result, restored] {
        let grid = snapshot.market.get_surface("EURUSD").expect("sampled grid");
        assert_eq!(grid.vols(), &[0.18; 3]);
        assert_eq!(
            grid.construction(),
            Some(&VolConstruction::FxDelta {
                surface: delta.clone(),
                delivery_forwards: vec![1.1],
                delta_rel_tol: 1e-3,
            })
        );
        assert_eq!(
            snapshot
                .market
                .get_fx_delta_vol_surface("EURUSD")
                .expect("delta source")
                .atm_vols(),
            &[0.09]
        );
    }
}

#[test]
fn vol_calendar_at_equal_forward_moneyness_avoids_false_fixed_strike_breaches() {
    use finstack_quant_models::volatility::arbitrage::{
        ArbitrageCheckConfig, ArbitrageStatus, check_surface,
    };
    use finstack_quant_scenarios::apply_scenario;
    use time::macros::date;

    // Forwards double as expiry goes from one to four years. At K/F = 1,
    // (K1,K2) = (64,128), sigmas .125 and .0625 give W = .015625.
    // At K/F = 2, (128,256), sigmas .25 and .125 give W = .0625.
    // Each fixed strike instead shows a 75% fall in total variance.
    let grid = VolSurface::builder("MATCH")
        .expiries(&[1.0, 4.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .secondary_values(&[64.0, 128.0, 256.0])
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.125, 0.25, 0.5])
        .row(&[0.0625, 0.125, 0.25])
        .build()
        .expect("Black grid");
    let spec = ScenarioSpec::from_json(r#"{
        "id":"drifting",
        "operations":[{"kind":"vol_surface_bucket_pct","vol_surface_id":"MATCH","expiries":["time:4"],"pct":-50}]
    }"#).expect("one expiry row");
    let result = apply_scenario(
        &spec,
        MarketContext::new().insert_surface(grid),
        date!(2025 - 01 - 01),
        None,
        None,
        None,
        None,
    )
    .expect("admitted grid");
    let surface = result.market.get_surface("MATCH").expect("published");
    assert_eq!(surface.vols(), &[0.125, 0.25, 0.5, 0.03125, 0.0625, 0.125]);
    assert!(result.report.warnings.is_empty());
    assert_eq!(surface.calendar_violations().len(), 3);
    let report = check_surface(
        &surface,
        &ArbitrageCheckConfig {
            forward_prices: Some(vec![64.0, 128.0]),
            total_variance_abs_tol: Some(0.0),
            ..Default::default()
        },
    )
    .expect("explicit calendar check");
    assert_eq!(report.status, ArbitrageStatus::Passed);
    assert_eq!(report.coverage.len(), 1);
    assert_eq!(report.coverage[0].evaluated, 2);
    assert_eq!(report.coverage[0].required, 2);
    assert!(report.violations.is_empty());
}

#[test]
fn vol_flat_surface_cancellation_retains_both_changes_without_final_invalidation() {
    use finstack_quant_scenarios::{ShockMagnitude, apply_scenario};
    use time::macros::date;

    let surface = VolSurface::flat(
        "V",
        0.20,
        VolSurfaceAxis::Strike,
        VolQuoteType::BlackLognormal,
    )
    .expect("flat annual level");
    let spec = ScenarioSpec::from_json(
        r#"{
        "id":"cancel",
        "operations":[
            {"kind":"vol_surface_parallel_pct","vol_surface_id":"V","pct":100},
            {"kind":"vol_surface_bucket_pct","vol_surface_id":"V","pct":-50}
        ]
    }"#,
    )
    .expect("all quotes selected twice");
    let result = apply_scenario(
        &spec,
        MarketContext::new().insert_surface(surface),
        date!(2025 - 01 - 01),
        None,
        None,
        None,
        None,
    )
    .expect("admitted inverse shocks");
    // Doubling then halving exactly restores this normal-range binary64 level.
    assert_eq!(
        result.market.get_surface("V").expect("delivered").vols(),
        &[0.2]
    );
    assert_eq!(result.report.changed_actions, 2);
    assert_eq!(result.report.changed_effects, 2);
    assert!(result.report.changes.market_targets.is_empty());
    assert_eq!(result.report.applied_shocks.len(), 2);
    for (shock, (before, after)) in result
        .report
        .applied_shocks
        .iter()
        .zip([(0.2, 0.4), (0.4, 0.2)])
    {
        assert!(
            matches!(&shock.shock, ShockMagnitude::VolBucket { flat: true, cells, .. }
            if cells.len() == 1 && cells[0].before == before && cells[0].after == after)
        );
    }
}

#[test]
fn asset_correlation_reprices_a_single_period_conditional_waterfall_at_both_limits() {
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, PrepaymentModelSpec, RateSpec, RecoveryModelSpec,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_models::credit::pool::{PoolGranularity, StochasticDefaultSpec};
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
        AssetPool, DealType, PoolAsset, StandardDealParams, StructuredCredit, Tranche,
        TrancheStructure,
    };
    use finstack_quant_valuations::results::structured_credit::TrancheSeniority;
    use time::macros::date;

    let as_of = date!(2025 - 01 - 15);
    let maturity = date!(2026 - 01 - 15);
    let mut pool = AssetPool::new("P", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "COLLATERAL",
        Money::from((100_000_i64, Currency::USD)),
        0.0,
        maturity,
        DayCount::Act365F,
    ));
    let tranches = TrancheStructure::from_balances(vec![
        Tranche::from_balance(
            "A",
            TrancheSeniority::Senior,
            Money::from((50_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: Default::default(),
            },
            maturity,
        )
        .unwrap(),
        Tranche::from_balance(
            "E",
            TrancheSeniority::Equity,
            Money::from((50_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: Default::default(),
            },
            maturity,
        )
        .unwrap(),
    ])
    .unwrap();
    let mut deal = StructuredCredit::new_standard(
        DealType::Abs,
        StandardDealParams {
            id: "COPULA".into(),
            pool,
            tranches,
            closing_date: as_of,
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .unwrap()
    .with_calendar_id("nyse");
    deal.first_payment_date = maturity;
    deal.frequency = Tenor::annual();
    // Preserve the original explicit eight-path ticket, including its single
    // persistent factor and the pre-merge COPULA / 2025-01-15 seed.
    deal.stochastic_seed = Some(13_538_627_617_570_133_540);
    deal.credit_model.factor_mean_reversion = Some(0.0);
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.5).unwrap();
    deal.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).unwrap();
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.0, 0).unwrap();
    deal.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.5, 0.0));
    deal.instrument_pricing_overrides
        .model_config
        .structured_credit_pool_granularity = Some(PoolGranularity::ConditionalFraction);
    let mut market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).unwrap())
        .unwrap();

    // One contractual year, 50% default probability, no recovery, fees,
    // coupon, discounting or prepayment. At zero correlation the conditional
    // loss is exactly half the pool in every path. Only senior par survives.
    // USD 1e-8 covers binary64 and Money conversion on USD 100,000.
    let opening = deal
        .price_stochastic(&market, as_of, Some(8), Some(true), None)
        .unwrap();
    let senior = opening
        .tranche_results
        .iter()
        .find(|row| row.tranche_id == "A")
        .unwrap();
    let equity = opening
        .tranche_results
        .iter()
        .find(|row| row.tranche_id == "E")
        .unwrap();
    assert!((senior.npv.amount() - 50_000.0).abs() <= 1e-8, "{senior:?}");
    assert!(equity.npv.amount().abs() <= 1e-8, "{equity:?}");

    let mut inventory: Vec<Box<dyn Instrument>> = vec![Box::new(deal)];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        as_of,
        instruments: Some(&mut inventory),
        calendar: None,
    };
    let scenario = crate::common::scenario(vec![OperationSpec::AssetCorrelationPts {
        instrument_ids: vec!["COPULA".into()],
        delta_pts: 1.0,
    }]);
    ScenarioEngine::default()
        .apply(&scenario, &mut ctx)
        .unwrap();
    let shocked = inventory[0]
        .as_any()
        .downcast_ref::<StructuredCredit>()
        .unwrap();
    // At perfect dependence the median Gaussian barrier is zero. Each
    // antithetic pair therefore has one full loss and one full repayment.
    // Both tranches receive exactly half their face on average.
    let closing = shocked
        .price_stochastic(&market, as_of, Some(8), Some(true), None)
        .unwrap();
    let senior = closing
        .tranche_results
        .iter()
        .find(|row| row.tranche_id == "A")
        .unwrap();
    let equity = closing
        .tranche_results
        .iter()
        .find(|row| row.tranche_id == "E")
        .unwrap();
    assert!((senior.npv.amount() - 25_000.0).abs() <= 1e-8, "{senior:?}");
    assert!((equity.npv.amount() - 25_000.0).abs() <= 1e-8, "{equity:?}");
}

#[test]
fn base_correlation_snapshot_checks_overlapping_transitions_and_unchanged_actions() {
    use finstack_quant_scenarios::{ApplicationResult, ShockMagnitude, apply_scenario};
    let mut market = MarketContext::new()
        .insert(
            BaseCorrelationCurve::builder("CDX_IG")
                .knots([(3., 0.25), (7., 0.50), (10., 0.75)])
                .build()
                .unwrap(),
        )
        .unwrap();
    crate::common::bind_cdx(&mut market);
    let scenario = crate::common::scenario(vec![
        OperationSpec::BaseCorrBucketPts {
            surface_id: "CDX_IG".into(),
            detachment_bp: Some(vec![1000, 300]),
            points: 0.125,
        },
        OperationSpec::BaseCorrParallelPts {
            surface_id: "CDX_IG".into(),
            points: -0.125,
        },
        OperationSpec::BaseCorrBucketPts {
            surface_id: "CDX_IG".into(),
            detachment_bp: Some(vec![]),
            points: 0.125,
        },
        OperationSpec::BaseCorrParallelPts {
            surface_id: "CDX_IG".into(),
            points: 0.0,
        },
    ]);
    let result = apply_scenario(
        &scenario,
        market,
        time::macros::date!(2025 - 01 - 15),
        None,
        None,
        None,
        None,
    )
    .unwrap();
    let wire = serde_json::to_string(result.to_envelope()).unwrap();
    let snapshot = ApplicationResult::from_json(&wire).unwrap();
    assert_eq!(
        snapshot
            .market
            .get_base_correlation("CDX_IG")
            .unwrap()
            .correlations(),
        &[0.25, 0.375, 0.75]
    );
    assert_eq!(snapshot.report.changed_actions, 2);
    assert_eq!(snapshot.report.unchanged_actions, 2);
    assert_eq!(snapshot.report.changed_effects, 5);
    let ShockMagnitude::BaseCorrelation { levels, .. } = &snapshot.report.applied_shocks[0].shock
    else {
        panic!("missing detachment delivery");
    };
    assert_eq!(levels.len(), 2);
    assert_eq!(levels[0].detachment_pct.to_bits(), 10.0_f64.to_bits());
    assert_eq!(levels[0].after.to_bits(), 0.875_f64.to_bits());
    assert_eq!(levels[1].detachment_pct.to_bits(), 3.0_f64.to_bits());
    assert_eq!(levels[1].after.to_bits(), 0.375_f64.to_bits());
    let mut wrong = serde_json::to_value(result.to_envelope()).unwrap();
    wrong["report"]["applied_shocks"][1]["shock"]["levels"][1]["after"] = serde_json::json!(0.25);
    assert!(ApplicationResult::from_json(&wrong.to_string()).is_err());
}
