//! Tests for bucket filtering on volatility and base correlation surfaces.

use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContextState, Tenor, VolatilityClock,
};
use finstack_quant_core::market_data::bumps::BumpSpec;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
use finstack_quant_scenarios::{ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec};
use finstack_quant_statements::types::FinancialModelSpec;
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
    let map_tenor = |t: &str| -> f64 {
        let d = Tenor::parse(t)
            .unwrap()
            .add_to_date(base_date, None, BusinessDayConvention::Unadjusted)
            .unwrap();
        clock.expiry_time(d).unwrap()
    };
    let t_3m = map_tenor("3M");
    let t_6m = map_tenor("6M");
    let t_1y = map_tenor("1Y");
    let t_2y = map_tenor("2Y");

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
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    // Shock only the 1Y tenor (+10% vol)
    let scenario = ScenarioSpec {
        id: "vol_bucket_tenor".into(),
        name: Some("Vol Bucket by Tenor".into()),
        description: None,
        operations: vec![OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "SPX".into(),
            tenors: Some(vec!["1Y".into()]),
            strikes: None, // All strikes at 1Y
            pct: 10.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    // Verify shocked surface
    let shocked_surface = market.get_surface("SPX").unwrap();

    // 1Y expiry should be shocked (+10%)
    let shocked_1y_100k =
        finstack_quant_models::volatility::get_surface_vol(&shocked_surface, t_1y, 100.0)
            .expect("grid point lookup should succeed");
    let expected_1y = 0.22;
    assert!(
        (shocked_1y_100k - expected_1y).abs() < 1e-6,
        "Expected 1Y shock: {}, got {}",
        expected_1y,
        shocked_1y_100k
    );

    // Other expiries should be unchanged
    let unchanged_3m_100k =
        finstack_quant_models::volatility::get_surface_vol(&shocked_surface, t_3m, 100.0)
            .expect("grid point lookup should succeed");
    assert!(
        (unchanged_3m_100k - 0.18).abs() < 1e-6,
        "3M should be unchanged: expected 0.18, got {}",
        unchanged_3m_100k
    );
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
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    // Shock only 100 strike
    let scenario = ScenarioSpec {
        id: "vol_bucket_strike".into(),
        name: Some("Vol Bucket by Strike".into()),
        description: None,
        operations: vec![OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "SPX".into(),
            tenors: None,
            strikes: Some(vec![100.0]),
            pct: 20.0, // +20% vol
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    // Verify 100 strike is shocked
    let shocked_surface = market.get_surface("SPX").unwrap();
    let shocked_100 =
        finstack_quant_models::volatility::get_surface_vol(&shocked_surface, 1.0, 100.0)
            .expect("grid point lookup should succeed");
    let expected = 0.24;
    assert!((shocked_100 - expected).abs() < 1e-6);

    // 90 and 110 should be unchanged
    let unchanged_90 =
        finstack_quant_models::volatility::get_surface_vol(&shocked_surface, 1.0, 90.0)
            .expect("grid point lookup should succeed");
    assert!((unchanged_90 - 0.22).abs() < 1e-6);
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
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let scenario = ScenarioSpec {
        id: "vol_bucket_all".into(),
        name: Some("Vol Bucket All".into()),
        description: None,
        operations: vec![OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "SPX".into(),
            tenors: None,
            strikes: None,
            pct: 10.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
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
        .num_constituents(125)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::clone(&hazard))
        .base_correlation_curve(Arc::clone(&quotes))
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
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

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
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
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
        (shocked_7 - expected).abs() < 1e-6,
        "Expected 7% shock: {}, got {}",
        expected,
        shocked_7
    );

    // 3% should be unchanged
    let unchanged_3 = shocked_curve
        .get_correlation(3.0)
        .expect("valid detachment");
    assert!(
        (unchanged_3 - 0.25).abs() < 1e-6,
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
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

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
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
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
            < 1e-6
    );
    assert!(
        (shocked_curve
            .get_correlation(3.75)
            .expect("valid detachment")
            - 0.30)
            .abs()
            < 1e-6,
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
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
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
        resolution_mode: Default::default(),
    };

    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };
    assert!(engine.apply(&clamp_scenario, &mut ctx).is_err());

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
        resolution_mode: Default::default(),
    };

    assert!(engine.apply(&no_match_scenario, &mut ctx).is_err());
    assert_eq!(
        ctx.market
            .get_base_correlation("CDX_IG")
            .unwrap()
            .correlations(),
        &[0.98, 0.99]
    );
}
